//! Farbpalette (Hell / Dunkel / System), Schriften, gecachte GDI-Brushes und moderne Zeichenhelfer.

use crate::config::ThemeMode;
use crate::util::get_text;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, SystemParametersInfoForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS,
};

/// RGB -> Win32 COLORREF (0x00BBGGRR).
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn cr_r(c: u32) -> u8 {
    (c & 0xFF) as u8
}
const fn cr_g(c: u32) -> u8 {
    ((c >> 8) & 0xFF) as u8
}
const fn cr_b(c: u32) -> u8 {
    ((c >> 16) & 0xFF) as u8
}

pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let ch = |x: u8, y: u8| ((x as f32) + ((y as f32) - (x as f32)) * t).clamp(0.0, 255.0) as u8;
    rgb(ch(cr_r(a), cr_r(b)), ch(cr_g(a), cr_g(b)), ch(cr_b(a), cr_b(b)))
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: u32,
    pub card: u32,
    pub input_bg: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent2: u32,
    pub btn_hover: u32,
    pub toggle_off: u32,
}

const LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(233, 237, 243),
    card: rgb(255, 255, 255),
    input_bg: rgb(243, 246, 250),
    border: rgb(218, 224, 234),
    text: rgb(36, 41, 58),
    muted: rgb(112, 120, 138),
    accent: rgb(66, 99, 235),
    accent2: rgb(92, 124, 250),
    btn_hover: rgb(236, 240, 252),
    toggle_off: rgb(198, 206, 220),
};

const DARK: Palette = Palette {
    dark: true,
    bg: rgb(30, 33, 64),
    card: rgb(38, 42, 79),
    input_bg: rgb(27, 30, 58),
    border: rgb(58, 64, 112),
    text: rgb(236, 239, 250),
    muted: rgb(150, 158, 192),
    accent: rgb(66, 99, 235),
    accent2: rgb(32, 201, 170),
    btn_hover: rgb(48, 53, 98),
    toggle_off: rgb(62, 68, 112),
};

struct Fonts {
    ui: HFONT,
    bold: HFONT,
    title: HFONT,
    small: HFONT,
    mono: HFONT,
}

struct Brushes {
    dark: bool,
    bg: HBRUSH,
    card: HBRUSH,
    input: HBRUSH,
}

thread_local! {
    static MODE: Cell<ThemeMode> = Cell::new(ThemeMode::System);
    static FONTS: RefCell<Option<Fonts>> = RefCell::new(None);
    static BRUSHES: RefCell<Option<Brushes>> = RefCell::new(None);
}

fn system_uses_dark() -> bool {
    let mut val: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    err.0 == 0 && val == 0
}

pub fn mode() -> ThemeMode {
    MODE.with(|m| m.get())
}

pub fn set_mode(m: ThemeMode) {
    MODE.with(|x| x.set(m));
    ensure_brushes();
}

pub fn is_dark() -> bool {
    match mode() {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_uses_dark(),
    }
}

pub fn palette() -> Palette {
    if is_dark() { DARK } else { LIGHT }
}

/// Aktuelle System-DPI (96 = 100%, 144 = 150%, 192 = 200%).
pub fn dpi() -> u32 {
    unsafe { GetDpiForSystem().max(96) }
}

/// Skaliert eine logische Pixelgröße (Basis 96 DPI) auf echte Fensterpixel.
pub fn s(px: i32) -> i32 {
    ((px as f32) * (dpi() as f32 / 96.0)).round() as i32
}

fn system_message_font_height() -> i32 {
    let d = dpi();
    let mut ncm = NONCLIENTMETRICSW::default();
    ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    let ok = unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            ncm.cbSize,
            Some(&mut ncm as *mut NONCLIENTMETRICSW as *mut c_void),
            0,
            d,
        )
        .is_ok()
    };
    if ok && ncm.lfMessageFont.lfHeight != 0 {
        // Negative Werte = Zeichenhöhe (erwünscht), positive = Zellenhöhe -> umrechnen
        let h = ncm.lfMessageFont.lfHeight;
        let base = if h < 0 { h } else { -((h as f32 * 0.85).round() as i32) };
        // Etwas luftiger für moderne Buttons/Labels, aber direkt an Windows gekoppelt
        return (base as f32 * 1.15).round() as i32;
    }
    -s(16)
}

fn make_font(height: i32, weight: i32, face: windows::core::PCWSTR) -> HFONT {
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            DEFAULT_PITCH.0 as u32,
            face,
        )
    }
}

fn with_fonts<R>(f: impl FnOnce(&Fonts) -> R) -> R {
    FONTS.with(|slot| {
        let mut g = slot.borrow_mut();
        if g.is_none() {
            let base = system_message_font_height();
            let title_h = ((base as f32) * 1.65).round() as i32;
            let small_h = ((base as f32) * 0.88).round() as i32;
            *g = Some(Fonts {
                ui: make_font(base, FW_NORMAL.0 as i32, w!("Segoe UI")),
                bold: make_font(base, FW_SEMIBOLD.0 as i32, w!("Segoe UI")),
                title: make_font(title_h, FW_SEMIBOLD.0 as i32, w!("Segoe UI")),
                small: make_font(small_h, FW_NORMAL.0 as i32, w!("Segoe UI")),
                mono: make_font(base, FW_NORMAL.0 as i32, w!("Consolas")),
            });
        }
        f(g.as_ref().unwrap())
    })
}

pub fn font_ui() -> HFONT {
    with_fonts(|f| f.ui)
}
pub fn font_bold() -> HFONT {
    with_fonts(|f| f.bold)
}
pub fn font_title() -> HFONT {
    with_fonts(|f| f.title)
}
pub fn font_small() -> HFONT {
    with_fonts(|f| f.small)
}
pub fn font_mono() -> HFONT {
    with_fonts(|f| f.mono)
}

fn ensure_brushes() {
    let p = palette();
    BRUSHES.with(|slot| {
        let mut g = slot.borrow_mut();
        if let Some(old) = g.as_ref() {
            if old.dark == p.dark {
                return;
            }
        }
        if let Some(old) = g.take() {
            unsafe {
                let _ = DeleteObject(old.bg);
                let _ = DeleteObject(old.card);
                let _ = DeleteObject(old.input);
            }
        }
        unsafe {
            *g = Some(Brushes {
                dark: p.dark,
                bg: CreateSolidBrush(COLORREF(p.bg)),
                card: CreateSolidBrush(COLORREF(p.card)),
                input: CreateSolidBrush(COLORREF(p.input_bg)),
            });
        }
    });
}

pub fn brush_bg() -> HBRUSH {
    ensure_brushes();
    BRUSHES.with(|s| s.borrow().as_ref().unwrap().bg)
}

pub fn brush_card() -> HBRUSH {
    ensure_brushes();
    BRUSHES.with(|s| s.borrow().as_ref().unwrap().card)
}

pub fn brush_input() -> HBRUSH {
    ensure_brushes();
    BRUSHES.with(|s| s.borrow().as_ref().unwrap().input)
}

pub fn apply_titlebar(hwnd: HWND) {
    let v: i32 = if is_dark() { 1 } else { 0 };
    unsafe {
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &v as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        )
        .is_err()
        {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(19),
                &v as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

pub fn refresh_window(hwnd: HWND) {
    ensure_brushes();
    apply_titlebar(hwnd);
    unsafe {
        let _ = RedrawWindow(
            hwnd,
            None,
            HRGN::default(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
}

pub fn erase_bg(hwnd: HWND, hdc: HDC) -> LRESULT {
    unsafe {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let _ = FillRect(hdc, &rc, brush_bg());
    }
    LRESULT(1)
}

pub fn draw_card(hdc: HDC, r: RECT, input: bool, radius: i32) {
    let p = palette();
    let rad = s(radius);
    unsafe {
        let fill = CreateSolidBrush(COLORREF(if input { p.input_bg } else { p.card }));
        let pen = CreatePen(PS_SOLID, 1, COLORREF(p.border));
        let ob = SelectObject(hdc, fill);
        let op = SelectObject(hdc, pen);
        let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, rad, rad);
        SelectObject(hdc, op);
        SelectObject(hdc, ob);
        let _ = DeleteObject(pen);
        let _ = DeleteObject(fill);
    }
}

pub fn fill_h_gradient(hdc: HDC, r: RECT, c1: u32, c2: u32) {
    let w = (r.right - r.left).max(1);
    let steps = w.min(48);
    unsafe {
        for i in 0..steps {
            let x0 = r.left + (i * w) / steps;
            let x1 = if i + 1 == steps { r.right } else { r.left + ((i + 1) * w) / steps };
            let t = if steps <= 1 { 0.0 } else { i as f32 / (steps - 1) as f32 };
            let col = blend(c1, c2, t);
            let br = CreateSolidBrush(COLORREF(col));
            let strip = RECT { left: x0, top: r.top, right: x1, bottom: r.bottom };
            let _ = FillRect(hdc, &strip, br);
            let _ = DeleteObject(br);
        }
    }
}

pub fn draw_text_centered(hdc: HDC, r: RECT, text: &str, color: u32, font: HFONT) {
    let mut w: Vec<u16> = text.encode_utf16().collect();
    if w.is_empty() {
        return;
    }
    let mut rc = r;
    unsafe {
        let old_f = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, COLORREF(color));
        let _ = DrawTextW(hdc, &mut w, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        SelectObject(hdc, old_f);
    }
}

pub fn draw_text_left(hdc: HDC, r: RECT, text: &str, color: u32, font: HFONT, vcenter: bool) {
    let mut w: Vec<u16> = text.encode_utf16().collect();
    if w.is_empty() {
        return;
    }
    let mut rc = r;
    let flags = if vcenter {
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS
    } else {
        DT_LEFT | DT_TOP | DT_WORDBREAK
    };
    unsafe {
        let old_f = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, COLORREF(color));
        let _ = DrawTextW(hdc, &mut w, &mut rc, flags);
        SelectObject(hdc, old_f);
    }
}

/// Zeichnet einen modernen abgerundeten Button (`BS_OWNERDRAW`).
pub fn draw_button(dis: &DRAWITEMSTRUCT, primary: bool, parent_bg: u32) {
    let p = palette();
    let hdc = dis.hDC;
    let mut rc = dis.rcItem;
    let selected = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let disabled = (dis.itemState.0 & ODS_DISABLED.0) != 0;
    let text = get_text(dis.hwndItem);

    unsafe {
        let bg_br = CreateSolidBrush(COLORREF(parent_bg));
        let _ = FillRect(hdc, &rc, bg_br);
        let _ = DeleteObject(bg_br);

        if selected {
            rc.left += 1;
            rc.top += 1;
            rc.right -= 1;
            rc.bottom -= 1;
        }
        if rc.right <= rc.left + 2 || rc.bottom <= rc.top + 2 {
            return;
        }

        if primary {
            let (c1, c2) = if disabled {
                (blend(p.accent, p.card, 0.55), blend(p.accent2, p.card, 0.55))
            } else if selected {
                (blend(p.accent, rgb(255, 255, 255), 0.12), blend(p.accent2, rgb(255, 255, 255), 0.12))
            } else {
                (p.accent, p.accent2)
            };
            let rgn = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, s(20), s(20));
            SelectClipRgn(hdc, rgn);
            fill_h_gradient(hdc, rc, c1, c2);
            SelectClipRgn(hdc, HRGN::default());
            let _ = DeleteObject(rgn);
            draw_text_centered(hdc, rc, &text, rgb(255, 255, 255), font_bold());
        } else {
            let fill_col = if selected { p.btn_hover } else { p.card };
            let border_col = if selected { p.accent } else { p.border };
            let fill = CreateSolidBrush(COLORREF(fill_col));
            let pen = CreatePen(PS_SOLID, 1, COLORREF(border_col));
            let ob = SelectObject(hdc, fill);
            let op = SelectObject(hdc, pen);
            let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, s(18), s(18));
            SelectObject(hdc, op);
            SelectObject(hdc, ob);
            let _ = DeleteObject(pen);
            let _ = DeleteObject(fill);
            let fg = if disabled { p.muted } else { p.text };
            draw_text_centered(hdc, rc, &text, fg, font_bold());
        }
    }
}

/// Zeichnet einen abgerundeten Pill-Toggle-Switch (`BS_OWNERDRAW`) mit Label rechts daneben.
pub fn draw_toggle(dis: &DRAWITEMSTRUCT, checked: bool, parent_bg: u32) {
    let p = palette();
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    let text = get_text(dis.hwndItem);

    unsafe {
        let bg_br = CreateSolidBrush(COLORREF(parent_bg));
        let _ = FillRect(hdc, &rc, bg_br);
        let _ = DeleteObject(bg_br);

        let sw = s(40);
        let sh = s(22);
        let sy = rc.top + (rc.bottom - rc.top - sh) / 2;
        let pill = RECT { left: rc.left, top: sy, right: rc.left + sw, bottom: sy + sh };

        if checked {
            let rgn = CreateRoundRectRgn(pill.left, pill.top, pill.right + 1, pill.bottom + 1, sh, sh);
            SelectClipRgn(hdc, rgn);
            fill_h_gradient(hdc, pill, p.accent, p.accent2);
            SelectClipRgn(hdc, HRGN::default());
            let _ = DeleteObject(rgn);
        } else {
            let fill = CreateSolidBrush(COLORREF(p.toggle_off));
            let pen = CreatePen(PS_SOLID, 1, COLORREF(p.border));
            let ob = SelectObject(hdc, fill);
            let op = SelectObject(hdc, pen);
            let _ = RoundRect(hdc, pill.left, pill.top, pill.right, pill.bottom, sh, sh);
            SelectObject(hdc, op);
            SelectObject(hdc, ob);
            let _ = DeleteObject(pen);
            let _ = DeleteObject(fill);
        }

        // Weißer Knopf
        let kd = s(16);
        let ky = sy + (sh - kd) / 2;
        let pad = s(3);
        let kx = if checked { pill.right - kd - pad } else { pill.left + pad };
        let knob = CreateSolidBrush(COLORREF(rgb(255, 255, 255)));
        let no_pen = CreatePen(PS_NULL, 0, COLORREF(0));
        let ob = SelectObject(hdc, knob);
        let op = SelectObject(hdc, no_pen);
        let _ = Ellipse(hdc, kx, ky, kx + kd, ky + kd);
        SelectObject(hdc, op);
        SelectObject(hdc, ob);
        let _ = DeleteObject(no_pen);
        let _ = DeleteObject(knob);

        let text_rc = RECT { left: pill.right + s(10), top: rc.top, right: rc.right, bottom: rc.bottom };
        draw_text_left(hdc, text_rc, &text, p.text, font_ui(), true);
    }
}

pub fn ctlcolor_edit(hdc: HDC) -> LRESULT {
    let p = palette();
    unsafe {
        let _ = SetTextColor(hdc, COLORREF(p.text));
        let _ = SetBkColor(hdc, COLORREF(p.input_bg));
    }
    LRESULT(brush_input().0 as isize)
}

pub fn ctlcolor_static(hdc: HDC, muted: bool, on_card: bool) -> LRESULT {
    let p = palette();
    unsafe {
        let _ = SetTextColor(hdc, COLORREF(if muted { p.muted } else { p.text }));
        let _ = SetBkColor(hdc, COLORREF(if on_card { p.card } else { p.bg }));
    }
    LRESULT((if on_card { brush_card() } else { brush_bg() }).0 as isize)
}

#[allow(dead_code)]
fn _unused(_: WPARAM, _: LPARAM) {}
