//! Vorschaufenster: zeigt den markierten Ausschnitt und den erkannten Text (markier- und kopierbar).

use crate::gfx::{draw_fit, make_bitmap};
use crate::theme::{self, s};
use crate::tray;
use crate::util::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_COPY_ALL: usize = 201;
const ID_COPY_SEL: usize = 202;
const ID_CLOSE: usize = 203;
const ID_SINGLE: usize = 204;
const ID_EDIT: usize = 205;

const PAD: i32 = 18;
const HEADER_H: i32 = 42;
const THUMB_H: i32 = 160;
const BAR_H: i32 = 56;

struct Preview {
    hwnd: isize,
    edit: isize,
    chk: isize,
    thumb: Option<(HBITMAP, i32, i32)>,
    original: String,
    single_line: bool,
    status: String,
    kids: [isize; 3],
}

thread_local! {
    static PREVIEW: RefCell<Option<Preview>> = RefCell::new(None);
    static REGISTERED: Cell<bool> = Cell::new(false);
}

fn h(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

pub fn apply_theme() {
    let hw = PREVIEW.with(|p| p.try_borrow().ok().and_then(|g| g.as_ref().map(|x| x.hwnd)));
    if let Some(hw) = hw {
        theme::refresh_window(h(hw));
    }
}

pub fn show(thumb: Option<(Vec<u8>, i32, i32)>, text: &str) {
    // Vorhandenes Vorschaufenster ersetzen
    let old = PREVIEW.with(|p| p.borrow_mut().take());
    if let Some(o) = old {
        cleanup(&o);
        unsafe {
            let _ = DestroyWindow(h(o.hwnd));
        }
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
                lpszClassName: w!("SnapGrabPreview"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            REGISTERED.with(|r| r.set(true));
        }

        let ww = s(700).min(GetSystemMetrics(SM_CXSCREEN) - 40);
        let wh = s(640).min(GetSystemMetrics(SM_CYSCREEN) - 60);
        let x = (GetSystemMetrics(SM_CXSCREEN) - ww) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - wh) / 2;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("SnapGrabPreview"),
            w!("SnapGrab – Vorschau"),
            WS_OVERLAPPEDWINDOW,
            x.max(0),
            y.max(0),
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

        let edit = child(hwnd, w!("EDIT"), "", WS_VSCROLL | STYLE_EDIT, ID_EDIT);
        set_font(edit, theme::font_mono());
        SendMessageW(edit, EM_LIMITTEXT, WPARAM(0x7FFF_FFFE), LPARAM(0));
        let copy_all = child(hwnd, w!("BUTTON"), "Alles kopieren", STYLE_OWNER, ID_COPY_ALL);
        let copy_sel = child(hwnd, w!("BUTTON"), "Auswahl kopieren", STYLE_OWNER, ID_COPY_SEL);
        let close = child(hwnd, w!("BUTTON"), "Schließen", STYLE_OWNER, ID_CLOSE);
        let chk = child(hwnd, w!("BUTTON"), "Als eine Zeile", STYLE_OWNER, ID_SINGLE);

        set_text(edit, &to_crlf(text));
        let thumb = thumb.map(|(px, tw, th)| (make_bitmap(&px, tw, th), tw, th));
        let status = if text.trim().is_empty() {
            "Kein Text erkannt".to_string()
        } else {
            String::new()
        };

        PREVIEW.with(|p| {
            *p.borrow_mut() = Some(Preview {
                hwnd: hwnd.0 as isize,
                edit: edit.0 as isize,
                chk: chk.0 as isize,
                thumb,
                original: text.to_string(),
                single_line: false,
                status,
                kids: [copy_all.0 as isize, copy_sel.0 as isize, close.0 as isize],
            });
        });
        layout(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(edit);
    }
}

fn cleanup(p: &Preview) {
    if let Some((b, _, _)) = p.thumb {
        unsafe {
            let _ = DeleteObject(b);
        }
    }
}

fn mv(hw: isize, x: i32, y: i32, w: i32, hh: i32) {
    unsafe {
        let _ = MoveWindow(h(hw), x, y, w.max(10), hh.max(10), TRUE);
    }
}

fn thumb_card_rect(cw: i32) -> RECT {
    RECT { left: s(PAD), top: s(PAD + HEADER_H), right: cw - s(PAD), bottom: s(PAD + HEADER_H + THUMB_H) }
}

fn edit_card_rect(cw: i32, ch: i32) -> RECT {
    let top = s(PAD + HEADER_H + THUMB_H + 12);
    RECT { left: s(PAD), top, right: cw - s(PAD), bottom: ch - s(BAR_H) }
}

fn layout(hwnd: HWND) {
    let info = PREVIEW.with(|p| {
        p.try_borrow().ok().and_then(|g| g.as_ref().map(|x| (x.edit, x.chk, x.kids)))
    });
    let Some((edit, chk, kids)) = info else { return };
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let (cw, ch) = (rc.right, rc.bottom);
    let ec = edit_card_rect(cw, ch);
    mv(edit, ec.left + s(14), ec.top + s(12), ec.right - ec.left - s(24), ec.bottom - ec.top - s(24));
    let y = ch - s(BAR_H) + s(10);
    let bh = s(36);
    mv(kids[0], s(PAD), y, s(134), bh);
    mv(kids[1], s(PAD + 144), y, s(146), bh);
    mv(kids[2], s(PAD + 300), y, s(100), bh);
    mv(chk, s(PAD + 414), y + s(4), s(156), s(28));
}

fn set_status(hwnd: HWND, st_txt: &str) {
    PREVIEW.with(|p| {
        if let Ok(mut g) = p.try_borrow_mut() {
            if let Some(pv) = g.as_mut() {
                pv.status = st_txt.to_string();
            }
        }
    });
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
        let st = RECT { left: s(PAD + 560), top: rc.bottom - s(BAR_H), right: rc.right - s(PAD), bottom: rc.bottom };
        let _ = InvalidateRect(hwnd, Some(&st), TRUE);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => theme::erase_bg(hwnd, HDC(wparam.0 as *mut c_void)),
        WM_CTLCOLOREDIT => theme::ctlcolor_edit(HDC(wparam.0 as *mut c_void)),
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            let p = theme::palette();
            match dis.CtlID as usize {
                ID_COPY_ALL => theme::draw_button(dis, true, p.bg),
                ID_COPY_SEL | ID_CLOSE => theme::draw_button(dis, false, p.bg),
                ID_SINGLE => {
                    let checked = PREVIEW.with(|pv| {
                        pv.try_borrow().ok().and_then(|g| g.as_ref().map(|x| x.single_line)).unwrap_or(false)
                    });
                    theme::draw_toggle(dis, checked, p.bg);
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
            (*mi).ptMinTrackSize.x = s(540);
            (*mi).ptMinTrackSize.y = s(440);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let p = theme::palette();

            let title_rc = RECT { left: s(PAD), top: s(PAD - 2), right: rc.right - s(PAD), bottom: s(PAD + HEADER_H - 4) };
            theme::draw_text_left(hdc, title_rc, "Vorschau", p.accent, theme::font_title(), true);

            let tc = thumb_card_rect(rc.right);
            theme::draw_card(hdc, tc, false, 16);
            let thumb = PREVIEW.with(|pv| pv.try_borrow().ok().and_then(|g| g.as_ref().and_then(|x| x.thumb)));
            let tp = s(10);
            let area = RECT { left: tc.left + tp, top: tc.top + tp, right: tc.right - tp, bottom: tc.bottom - tp };
            draw_fit(hdc, thumb, area, p.card, &|_| {});

            let ec = edit_card_rect(rc.right, rc.bottom);
            theme::draw_card(hdc, ec, true, 16);

            let status = PREVIEW.with(|pv| {
                pv.try_borrow().ok().and_then(|g| g.as_ref().map(|x| x.status.clone())).unwrap_or_default()
            });
            if !status.is_empty() && rc.right > s(PAD + 570) {
                let st_rc = RECT {
                    left: s(PAD + 566),
                    top: rc.bottom - s(BAR_H) + s(10),
                    right: rc.right - s(PAD),
                    bottom: rc.bottom - s(BAR_H) + s(46),
                };
                theme::draw_text_left(hdc, st_rc, &status, p.accent2, theme::font_small(), true);
            }

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let info = PREVIEW.with(|p| {
                p.try_borrow().ok().and_then(|g| g.as_ref().map(|x| (x.edit, x.chk, x.original.clone())))
            });
            let Some((edit, chk, original)) = info else { return LRESULT(0) };
            match id {
                ID_COPY_ALL => {
                    let t = get_text(h(edit));
                    if !t.is_empty() {
                        if set_clipboard(hwnd, &t) {
                            set_status(hwnd, "Alles kopiert");
                        } else {
                            set_status(hwnd, "Zwischenablage belegt");
                        }
                    } else {
                        set_status(hwnd, "Nichts zu kopieren");
                    }
                }
                ID_COPY_SEL => {
                    SendMessageW(h(edit), WM_COPY, WPARAM(0), LPARAM(0));
                    set_status(hwnd, "Auswahl kopiert");
                }
                ID_SINGLE => {
                    let checked = PREVIEW.with(|p| {
                        let mut g = p.borrow_mut();
                        if let Some(pv) = g.as_mut() {
                            pv.single_line = !pv.single_line;
                            pv.single_line
                        } else {
                            false
                        }
                    });
                    let t = if checked { single_line(&original) } else { original };
                    set_text(h(edit), &to_crlf(&t));
                    let _ = InvalidateRect(h(chk), None, TRUE);
                }
                ID_CLOSE => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let st = PREVIEW.with(|p| {
                let mut g = p.borrow_mut();
                match g.as_ref() {
                    Some(x) if x.hwnd == hwnd.0 as isize => g.take(),
                    _ => None,
                }
            });
            if let Some(s) = st {
                cleanup(&s);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
