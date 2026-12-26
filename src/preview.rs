//! Vorschaufenster: zeigt den markierten Ausschnitt und den erkannten Text (markier- und kopierbar).

use crate::gfx::{draw_fit, make_bitmap};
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
const THUMB_H: i32 = 150;

struct Preview {
    hwnd: isize,
    edit: isize,
    chk: isize,
    thumb: Option<(HBITMAP, i32, i32)>,
    original: String,
    kids: [isize; 3],
}

thread_local! {
    static PREVIEW: RefCell<Option<Preview>> = RefCell::new(None);
    static REGISTERED: Cell<bool> = Cell::new(false);
}

fn h(v: isize) -> HWND {
    HWND(v as *mut c_void)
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
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut c_void),
                lpszClassName: w!("SnapGrabPreview"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            REGISTERED.with(|r| r.set(true));
        }

        let x = (GetSystemMetrics(SM_CXSCREEN) - 680) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - 600) / 2;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("SnapGrabPreview"),
            w!("SnapGrab – Vorschau"),
            WS_OVERLAPPEDWINDOW,
            x.max(0),
            y.max(0),
            680,
            600,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        ) else {
            return;
        };

        let edit = child(
            hwnd,
            w!("EDIT"),
            "",
            WS_VSCROLL | WS_BORDER | STYLE_EDIT,
            ID_EDIT,
        );
        SendMessageW(edit, EM_LIMITTEXT, WPARAM(0x7FFF_FFFE), LPARAM(0));
        let copy_all = child(hwnd, w!("BUTTON"), "Alles kopieren", STYLE_PUSH, ID_COPY_ALL);
        let copy_sel = child(hwnd, w!("BUTTON"), "Auswahl kopieren", STYLE_PUSH, ID_COPY_SEL);
        let close = child(hwnd, w!("BUTTON"), "Schließen", STYLE_PUSH, ID_CLOSE);
        let chk = child(hwnd, w!("BUTTON"), "Als eine Zeile", STYLE_CHECK, ID_SINGLE);

        set_text(edit, &to_crlf(text));
        let thumb = thumb.map(|(px, tw, th)| (make_bitmap(&px, tw, th), tw, th));

        PREVIEW.with(|p| {
            *p.borrow_mut() = Some(Preview {
                hwnd: hwnd.0 as isize,
                edit: edit.0 as isize,
                chk: chk.0 as isize,
                thumb,
                original: text.to_string(),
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
        let _ = MoveWindow(h(hw), x, y, w, hh, TRUE);
    }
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
    mv(edit, 8, THUMB_H + 16, cw - 16, ch - THUMB_H - 16 - 52);
    let y = ch - 42;
    mv(kids[0], 8, y, 110, 30);
    mv(kids[1], 124, y, 130, 30);
    mv(kids[2], 260, y, 90, 30);
    mv(chk, 362, y + 5, 130, 20);
}

fn is_checked(chk: isize) -> bool {
    unsafe { SendMessageW(h(chk), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1 }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            layout(hwnd);
            let _ = InvalidateRect(hwnd, None, FALSE);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mi = lparam.0 as *mut MINMAXINFO;
            (*mi).ptMinTrackSize.x = 480;
            (*mi).ptMinTrackSize.y = 400;
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let thumb = PREVIEW.with(|p| p.try_borrow().ok().and_then(|g| g.as_ref().and_then(|x| x.thumb)));
            let area = RECT { left: 8, top: 8, right: rc.right - 8, bottom: 8 + THUMB_H };
            draw_fit(hdc, thumb, area, 0x00EB_EBEB, &|_| {});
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
                        set_clipboard(hwnd, &t);
                    }
                }
                ID_COPY_SEL => {
                    SendMessageW(h(edit), WM_COPY, WPARAM(0), LPARAM(0));
                }
                ID_SINGLE => {
                    let t = if is_checked(chk) { single_line(&original) } else { original };
                    set_text(h(edit), &to_crlf(&t));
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
