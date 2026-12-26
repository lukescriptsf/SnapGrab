//! Hauptfenster: Bilder/PDFs öffnen (auch per Drag & Drop), Bereich mit der Maus markieren,
//! erkannten Text rechts anzeigen und kopieren.

use crate::capture::crop_px;
use crate::config;
use crate::docs::{self, Pdf, Pixels};
use crate::gfx::{draw_fit, fit, make_bitmap};
use crate::job::{self, Target};
use crate::settings;
use crate::theme::{self, s};
use crate::tray;
use crate::util::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_OPEN: usize = 101;
const ID_WHOLE: usize = 102;
const ID_PREV: usize = 103;
const ID_NEXT: usize = 104;
const ID_COPY_ALL: usize = 105;
const ID_COPY_SEL: usize = 106;
const ID_CLEAR: usize = 107;
const ID_SINGLE: usize = 108;
const ID_APPEND: usize = 109;
const ID_EDIT: usize = 110;
const ID_PAGE: usize = 111;
const ID_SETTINGS: usize = 112;

const PAD: i32 = 18;
const HEADER_H: i32 = 54;
const RIGHT_W: i32 = 460;
const STATUS_H: i32 = 28;
const BAR_H: i32 = 86;

struct Image {
    px: Vec<u8>,
    w: i32,
    h: i32,
    hbm: HBITMAP,
}

#[derive(Clone, Copy)]
struct Kids {
    open: isize,
    whole: isize,
    prev: isize,
    next: isize,
    page: isize,
    settings: isize,
    edit: isize,
    copy_all: isize,
    copy_sel: isize,
    clear: isize,
    single: isize,
    append: isize,
}

struct Viewer {
    hwnd: isize,
    main: isize,
    kids: Kids,
    img: Option<Image>,
    pdf: Option<Pdf>,
    page: usize,
    start: (i32, i32),
    cur: (i32, i32),
    dragging: bool,
    sel: Option<RECT>,
    single_line: bool,
    append_mode: bool,
    status: String,
}

thread_local! {
    static VIEWER: RefCell<Option<Viewer>> = RefCell::new(None);
    static REGISTERED: Cell<bool> = Cell::new(false);
}

fn h(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

fn with<R>(f: impl FnOnce(&mut Viewer) -> R) -> Option<R> {
    VIEWER.with(|v| v.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn mv(hw: isize, x: i32, y: i32, w: i32, hh: i32) {
    unsafe {
        let _ = MoveWindow(h(hw), x, y, w.max(10), hh.max(10), TRUE);
    }
}

fn set_status(hwnd: HWND, s_txt: &str) {
    with(|v| v.status = s_txt.to_string());
    let rc = client(hwnd);
    let st = RECT { left: s(PAD), top: rc.bottom - s(STATUS_H + 4), right: rc.right - s(PAD), bottom: rc.bottom };
    unsafe {
        let _ = InvalidateRect(hwnd, Some(&st), TRUE);
    }
}

fn set_win_title(s: &str) {
    if let Some(hw) = with(|v| v.hwnd) {
        set_text(h(hw), s);
    }
}

pub fn apply_theme() {
    let hw = with(|v| v.hwnd);
    if let Some(hw) = hw {
        theme::refresh_window(h(hw));
    }
}

pub fn open(main: HWND) {
    if let Some(hw) = with(|v| v.hwnd) {
        unsafe {
            let _ = ShowWindow(h(hw), SW_RESTORE);
            let _ = SetForegroundWindow(h(hw));
        }
        return;
    }
    unsafe {
        let hinst: HINSTANCE = match GetModuleHandleW(None) {
            Ok(m) => m.into(),
            Err(_) => return,
        };
        if !REGISTERED.with(|r| r.get()) {
            let ico = tray::make_icon();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                hIcon: ico,
                hIconSm: ico,
                hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH::default(),
                lpszClassName: w!("SnapGrabViewer"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            REGISTERED.with(|r| r.set(true));
        }
        let ww = s(1220).min(GetSystemMetrics(SM_CXSCREEN) - 40);
        let wh = s(760).min(GetSystemMetrics(SM_CYSCREEN) - 60);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            w!("SnapGrabViewer"),
            w!("SnapGrab"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            ww,
            wh,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        ) else {
            return;
        };

        theme::apply_titlebar(hwnd);

        let open = child(hwnd, w!("BUTTON"), "Öffnen", STYLE_OWNER, ID_OPEN);
        let whole = child(hwnd, w!("BUTTON"), "Ganzes Bild erkennen", STYLE_OWNER, ID_WHOLE);
        let prev = child(hwnd, w!("BUTTON"), "◀", STYLE_OWNER, ID_PREV);
        let next = child(hwnd, w!("BUTTON"), "▶", STYLE_OWNER, ID_NEXT);
        let page = child(hwnd, w!("STATIC"), "", WINDOW_STYLE(0x0200), ID_PAGE); // SS_CENTERIMAGE
        let settings_btn = child(hwnd, w!("BUTTON"), "Einstellungen", STYLE_OWNER, ID_SETTINGS);
        let edit = child(hwnd, w!("EDIT"), "", WS_VSCROLL | STYLE_EDIT, ID_EDIT);
        set_font(edit, theme::font_mono());
        SendMessageW(edit, EM_LIMITTEXT, WPARAM(0x7FFF_FFFE), LPARAM(0));
        let copy_all = child(hwnd, w!("BUTTON"), "Alles kopieren", STYLE_OWNER, ID_COPY_ALL);
        let copy_sel = child(hwnd, w!("BUTTON"), "Auswahl kopieren", STYLE_OWNER, ID_COPY_SEL);
        let clear = child(hwnd, w!("BUTTON"), "Leeren", STYLE_OWNER, ID_CLEAR);
        let single = child(hwnd, w!("BUTTON"), "Als eine Zeile", STYLE_OWNER, ID_SINGLE);
        let append = child(hwnd, w!("BUTTON"), "Anhängen", STYLE_OWNER, ID_APPEND);
        let _ = EnableWindow(prev, FALSE);
        let _ = EnableWindow(next, FALSE);

        let k = |x: HWND| x.0 as isize;
        VIEWER.with(|v| {
            *v.borrow_mut() = Some(Viewer {
                hwnd: k(hwnd),
                main: main.0 as isize,
                kids: Kids {
                    open: k(open),
                    whole: k(whole),
                    prev: k(prev),
                    next: k(next),
                    page: k(page),
                    settings: k(settings_btn),
                    edit: k(edit),
                    copy_all: k(copy_all),
                    copy_sel: k(copy_sel),
                    clear: k(clear),
                    single: k(single),
                    append: k(append),
                },
                img: None,
                pdf: None,
                page: 0,
                start: (0, 0),
                cur: (0, 0),
                dragging: false,
                sel: None,
                single_line: false,
                append_mode: false,
                status: "Bereit – Bild oder PDF öffnen oder hierher ziehen".to_string(),
            });
        });
        layout(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

fn client(hwnd: HWND) -> RECT {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    rc
}

fn pic_card_rect(hwnd: HWND) -> RECT {
    let rc = client(hwnd);
    RECT {
        left: s(PAD),
        top: s(PAD + HEADER_H),
        right: (rc.right - s(PAD + RIGHT_W + 14)).max(s(PAD + 200)),
        bottom: (rc.bottom - s(STATUS_H + 10)).max(s(PAD + HEADER_H + 100)),
    }
}

fn image_rect(hwnd: HWND) -> RECT {
    let c = pic_card_rect(hwnd);
    let pad = s(8);
    RECT { left: c.left + pad, top: c.top + pad, right: c.right - pad, bottom: c.bottom - pad }
}

fn edit_card_rect(hwnd: HWND) -> RECT {
    let rc = client(hwnd);
    RECT {
        left: rc.right - s(PAD + RIGHT_W),
        top: s(PAD + HEADER_H),
        right: rc.right - s(PAD),
        bottom: (rc.bottom - s(STATUS_H + BAR_H + 8)).max(s(PAD + HEADER_H + 80)),
    }
}

fn layout(hwnd: HWND) {
    let Some(k) = with(|v| v.kids) else { return };
    let rc = client(hwnd);
    let cw = rc.right;
    let hy = s(PAD + 6);
    let hx = s(PAD + 156);
    let bh = s(36);
    mv(k.open, hx, hy, s(108), bh);
    mv(k.whole, hx + s(118), hy, s(192), bh);
    mv(k.prev, hx + s(320), hy, s(38), bh);
    mv(k.next, hx + s(364), hy, s(38), bh);
    mv(k.page, hx + s(412), hy, s(130), bh);
    mv(k.settings, cw - s(PAD + 138), hy, s(138), bh);

    let ec = edit_card_rect(hwnd);
    mv(k.edit, ec.left + s(14), ec.top + s(12), ec.right - ec.left - s(24), ec.bottom - ec.top - s(24));
    let rx = ec.left;
    let y1 = ec.bottom + s(12);
    mv(k.single, rx, y1, s(156), s(26));
    mv(k.append, rx + s(168), y1, s(130), s(26));
    let y2 = y1 + s(34);
    mv(k.copy_all, rx, y2, s(140), bh);
    mv(k.copy_sel, rx + s(150), y2, s(154), bh);
    mv(k.clear, rx + s(314), y2, s(92), bh);
}

fn invalidate_image(hwnd: HWND) {
    let r = image_rect(hwnd);
    unsafe {
        let _ = InvalidateRect(hwnd, Some(&r), FALSE);
    }
}

// ---------- Laden ----------

fn set_image(hwnd: HWND, p: Pixels) {
    let hbm = make_bitmap(&p.px, p.w, p.h);
    let old = with(|v| {
        let old = v.img.take();
        v.img = Some(Image { px: p.px, w: p.w, h: p.h, hbm });
        v.sel = None;
        old
    })
    .flatten();
    if let Some(o) = old {
        unsafe {
            let _ = DeleteObject(o.hbm);
        }
    }
    invalidate_image(hwnd);
}

fn update_pager() {
    let Some((k, pages, page)) = with(|v| (v.kids, v.pdf.as_ref().map(|p| p.pages()).unwrap_or(0), v.page)) else {
        return;
    };
    unsafe {
        let _ = EnableWindow(h(k.prev), if pages > 1 && page > 0 { TRUE } else { FALSE });
        let _ = EnableWindow(h(k.next), if pages > 1 && page + 1 < pages { TRUE } else { FALSE });
        let _ = InvalidateRect(h(k.prev), None, TRUE);
        let _ = InvalidateRect(h(k.next), None, TRUE);
    }
    set_text(h(k.page), &if pages > 0 { format!("Seite {} / {}", page + 1, pages) } else { String::new() });
}

fn load_path(hwnd: HWND, path: &str) {
    let lower = path.to_lowercase();
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).to_string();
    set_status(hwnd, &format!("Lade {name} …"));
    let res = if lower.ends_with(".pdf") {
        match Pdf::open(path) {
            Ok(p) => {
                let r = p.render(0);
                with(|v| {
                    v.pdf = Some(p);
                    v.page = 0;
                });
                r
            }
            Err(e) => Err(e),
        }
    } else {
        with(|v| v.pdf = None);
        docs::load_image(path)
    };
    match res {
        Ok(px) => {
            set_image(hwnd, px);
            update_pager();
            set_win_title(&format!("SnapGrab – {name}"));
            set_status(hwnd, &format!("{name} geladen – Bereich mit der Maus markieren"));
        }
        Err(e) => set_status(hwnd, &format!("Fehler: {e}")),
    }
}

fn show_page(hwnd: HWND, delta: i32) {
    let res = with(|v| {
        let pages = v.pdf.as_ref().map(|p| p.pages()).unwrap_or(0) as i32;
        let np = v.page as i32 + delta;
        if np < 0 || np >= pages {
            return None;
        }
        v.page = np as usize;
        v.pdf.as_ref().map(|p| p.render(np as usize))
    })
    .flatten();
    match res {
        Some(Ok(px)) => {
            set_image(hwnd, px);
            update_pager();
        }
        Some(Err(e)) => set_status(hwnd, &format!("Fehler: {e}")),
        None => {}
    }
}

fn open_dialog(hwnd: HWND) {
    let mut file = [0u16; 1024];
    let filter = wide("Bilder und PDFs\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.tif;*.tiff;*.pdf\0Alle Dateien\0*.*\0");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER,
        ..Default::default()
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let len = file.iter().position(|&c| c == 0).unwrap_or(0);
            let path = String::from_utf16_lossy(&file[..len]);
            load_path(hwnd, &path);
        }
    }
}

// ---------- OCR ----------

fn start_ocr(hwnd: HWND, px: Vec<u8>, w: i32, hh: i32) {
    let Some((main, single)) = with(|v| (v.main, v.single_line)) else { return };
    set_status(hwnd, "Erkenne Text …");
    job::spawn(main, config::language(), px, w, hh, single, Target::Viewer);
}

/// Ergebnis eines OCR-Auftrags (vom Hauptfenster weitergeleitet).
pub fn on_result(text: String) {
    let Some((hw, k, append)) = with(|v| (v.hwnd, v.kids, v.append_mode)) else { return };
    if text.trim().is_empty() {
        set_status(h(hw), "Kein Text erkannt");
        return;
    }
    let mut new = text;
    if append {
        let old = get_text(h(k.edit));
        if !old.is_empty() {
            new = format!("{}\r\n{}", old, new);
        }
    }
    set_text(h(k.edit), &to_crlf(&new));
    set_status(h(hw), "Text erkannt – im Ergebnisfeld markieren oder kopieren");
}

pub fn on_error(e: &str) {
    if let Some(hw) = with(|v| v.hwnd) {
        set_status(h(hw), &format!("Fehler: {e}"));
    }
}

fn recognize_whole(hwnd: HWND) {
    let data = with(|v| v.img.as_ref().map(|i| (i.px.clone(), i.w, i.h))).flatten();
    match data {
        Some((px, w, hh)) => start_ocr(hwnd, px, w, hh),
        None => set_status(hwnd, "Zuerst ein Bild oder PDF öffnen"),
    }
}

fn finish_selection(hwnd: HWND) {
    let r = image_rect(hwnd);
    let data = with(|v| {
        v.dragging = false;
        let sel = v.sel?;
        let img = v.img.as_ref()?;
        let (aw, ah) = (r.right - r.left, r.bottom - r.top);
        let (ox, oy, dw, dh, s) = fit(img.w, img.h, aw, ah);
        let (l, t) = (sel.left - r.left - ox, sel.top - r.top - oy);
        let (rr, b) = (sel.right - r.left - ox, sel.bottom - r.top - oy);
        let x0 = ((l.clamp(0, dw) as f64) / s).round() as i32;
        let y0 = ((t.clamp(0, dh) as f64) / s).round() as i32;
        let x1 = ((rr.clamp(0, dw) as f64) / s).round() as i32;
        let y1 = ((b.clamp(0, dh) as f64) / s).round() as i32;
        let x0 = x0.clamp(0, img.w - 1);
        let y0 = y0.clamp(0, img.h - 1);
        let x1 = x1.clamp(x0 + 1, img.w);
        let y1 = y1.clamp(y0 + 1, img.h);
        if x1 - x0 < 3 || y1 - y0 < 3 {
            return None;
        }
        Some(crop_px(&img.px, img.w, (x0, y0, x1 - x0, y1 - y0)))
    })
    .flatten();
    if let Some((px, w, hh)) = data {
        start_ocr(hwnd, px, w, hh);
    }
}

// ---------- Fenster-Prozedur ----------

fn xy(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam.0 & 0xFFFF) as u16 as i16 as i32,
        ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => theme::erase_bg(hwnd, HDC(wparam.0 as *mut c_void)),
        WM_CTLCOLOREDIT => theme::ctlcolor_edit(HDC(wparam.0 as *mut c_void)),
        WM_CTLCOLORSTATIC => theme::ctlcolor_static(HDC(wparam.0 as *mut c_void), true, false),
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            let p = theme::palette();
            match dis.CtlID as usize {
                ID_OPEN | ID_COPY_ALL => theme::draw_button(dis, true, p.bg),
                ID_WHOLE | ID_PREV | ID_NEXT | ID_SETTINGS | ID_COPY_SEL | ID_CLEAR => {
                    theme::draw_button(dis, false, p.bg)
                }
                ID_SINGLE => {
                    let on = with(|v| v.single_line).unwrap_or(false);
                    theme::draw_toggle(dis, on, p.bg);
                }
                ID_APPEND => {
                    let on = with(|v| v.append_mode).unwrap_or(false);
                    theme::draw_toggle(dis, on, p.bg);
                }
                _ => {}
            }
            LRESULT(1)
        }
        WM_SIZE => {
            layout(hwnd);
            let _ = InvalidateRect(hwnd, None, TRUE);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mi = lparam.0 as *mut MINMAXINFO;
            (*mi).ptMinTrackSize.x = s(960);
            (*mi).ptMinTrackSize.y = s(520);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rc = client(hwnd);
            let p = theme::palette();

            // Kopf-Titel
            let title_rc = RECT { left: s(PAD), top: s(PAD), right: s(PAD + 150), bottom: s(PAD + 48) };
            theme::draw_text_left(hdc, title_rc, "SnapGrab", p.accent, theme::font_title(), true);

            // Karten
            let pc = pic_card_rect(hwnd);
            theme::draw_card(hdc, pc, true, 16);
            let ec = edit_card_rect(hwnd);
            theme::draw_card(hdc, ec, true, 16);

            // Bild + Auswahlrahmen
            let r = image_rect(hwnd);
            let (bmp, sel) = VIEWER
                .with(|v| {
                    v.try_borrow().ok().map(|g| {
                        let b = g.as_ref().and_then(|x| x.img.as_ref().map(|i| (i.hbm, i.w, i.h)));
                        let s = g.as_ref().and_then(|x| x.sel);
                        (b, s)
                    })
                })
                .unwrap_or((None, None));
            draw_fit(hdc, bmp, r, p.input_bg, &|mem| {
                if let Some(s) = sel {
                    let rel = RECT {
                        left: s.left - r.left,
                        top: s.top - r.top,
                        right: s.right - r.left,
                        bottom: s.bottom - r.top,
                    };
                    let brush = CreateSolidBrush(COLORREF(p.accent2));
                    FrameRect(mem, &rel, brush);
                    let inner = RECT { left: rel.left + 1, top: rel.top + 1, right: rel.right - 1, bottom: rel.bottom - 1 };
                    FrameRect(mem, &inner, brush);
                    let _ = DeleteObject(brush);
                }
            });
            if bmp.is_none() {
                let ph = RECT { left: r.left + s(28), top: r.top + s(28), right: r.right - s(28), bottom: r.top + s(110) };
                theme::draw_text_left(
                    hdc,
                    ph,
                    "Bild oder PDF hierher ziehen\noder oben „Öffnen“ wählen",
                    p.muted,
                    theme::font_ui(),
                    false,
                );
            }

            // Statuszeile
            let status = with(|v| v.status.clone()).unwrap_or_default();
            let st_rc = RECT { left: s(PAD), top: rc.bottom - s(STATUS_H + 4), right: rc.right - s(PAD), bottom: rc.bottom - s(4) };
            theme::draw_text_left(hdc, st_rc, &status, p.muted, theme::font_small(), true);

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy(lparam);
            let r = image_rect(hwnd);
            let inside = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            let ok = with(|v| {
                if inside && v.img.is_some() {
                    v.start = (x, y);
                    v.cur = (x, y);
                    v.dragging = true;
                    v.sel = None;
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if ok {
                SetCapture(hwnd);
                invalidate_image(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lparam);
            let r = image_rect(hwnd);
            let changed = with(|v| {
                if !v.dragging {
                    return false;
                }
                v.cur = (x, y);
                let (cx, cy) = (x.clamp(r.left, r.right - 1), y.clamp(r.top, r.bottom - 1));
                let (sx, sy) = v.start;
                v.sel = Some(RECT {
                    left: sx.min(cx),
                    top: sy.min(cy),
                    right: sx.max(cx),
                    bottom: sy.max(cy),
                });
                true
            })
            .unwrap_or(false);
            if changed {
                invalidate_image(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let was = with(|v| v.dragging).unwrap_or(false);
            if was {
                let _ = ReleaseCapture();
                finish_selection(hwnd);
                invalidate_image(hwnd);
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut c_void);
            let mut buf = [0u16; 1024];
            let n = DragQueryFileW(hdrop, 0, Some(&mut buf));
            DragFinish(hdrop);
            if n > 0 {
                let path = String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]);
                load_path(hwnd, &path);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let kids = with(|v| v.kids);
            match id {
                ID_OPEN => open_dialog(hwnd),
                ID_WHOLE => recognize_whole(hwnd),
                ID_PREV => show_page(hwnd, -1),
                ID_NEXT => show_page(hwnd, 1),
                ID_SETTINGS => {
                    if let Some(m) = with(|v| v.main) {
                        settings::open(h(m));
                    }
                }
                ID_COPY_ALL => {
                    if let Some(k) = kids {
                        let t = get_text(h(k.edit));
                        if !t.is_empty() && set_clipboard(hwnd, &t) {
                            set_status(hwnd, "Alles kopiert");
                        } else if t.is_empty() {
                            set_status(hwnd, "Nichts zu kopieren");
                        }
                    }
                }
                ID_COPY_SEL => {
                    if let Some(k) = kids {
                        SendMessageW(h(k.edit), WM_COPY, WPARAM(0), LPARAM(0));
                        set_status(hwnd, "Auswahl kopiert");
                    }
                }
                ID_CLEAR => {
                    if let Some(k) = kids {
                        set_text(h(k.edit), "");
                        set_status(hwnd, "Geleert");
                    }
                }
                ID_SINGLE => {
                    with(|v| v.single_line = !v.single_line);
                    if let Some(k) = kids {
                        let _ = InvalidateRect(h(k.single), None, TRUE);
                    }
                }
                ID_APPEND => {
                    with(|v| v.append_mode = !v.append_mode);
                    if let Some(k) = kids {
                        let _ = InvalidateRect(h(k.append), None, TRUE);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let st = VIEWER.with(|v| v.borrow_mut().take());
            if let Some(Viewer { img: Some(i), .. }) = st {
                let _ = DeleteObject(i.hbm);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
