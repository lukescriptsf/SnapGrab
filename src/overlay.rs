//! Vollbild-Overlay zum Markieren eines Bereichs. Läuft in der Hauptschleife (nicht modal)
//! und meldet das Ergebnis per WM_REGION_DONE an das Hauptfenster.

use crate::capture::{crop, Shot};
use crate::config::Action;
use crate::util::WM_REGION_DONE;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Ergebnis einer Auswahl (per Box-Pointer an das Hauptfenster geschickt).
pub struct RegionResult {
    pub px: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub action: Action,
}

struct Overlay {
    shot: Shot,
    orig: HBITMAP,
    dim: HBITMAP,
    start: (i32, i32),
    cur: (i32, i32),
    dragging: bool,
    action: Action,
    main: isize,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = RefCell::new(None);
    static REGISTERED: Cell<bool> = Cell::new(false);
}

fn sel_rect(o: &Overlay) -> Option<RECT> {
    if !o.dragging {
        return None;
    }
    Some(RECT {
        left: o.start.0.min(o.cur.0),
        top: o.start.1.min(o.cur.1),
        right: o.start.0.max(o.cur.0),
        bottom: o.start.1.max(o.cur.1),
    })
}

fn union(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

pub fn show(shot: Shot, action: Action, main: HWND) -> bool {
    unsafe {
        let (x, y, w, h) = (shot.x, shot.y, shot.w, shot.h);
        let orig = CreateBitmap(w, h, 1, 32, Some(shot.px.as_ptr() as *const c_void));
        let mut dimmed = shot.px.clone();
        for c in dimmed.chunks_exact_mut(4) {
            c[0] = (c[0] as u32 * 45 / 100) as u8;
            c[1] = (c[1] as u32 * 45 / 100) as u8;
            c[2] = (c[2] as u32 * 45 / 100) as u8;
        }
        let dim = CreateBitmap(w, h, 1, 32, Some(dimmed.as_ptr() as *const c_void));
        drop(dimmed);
        if orig.is_invalid() || dim.is_invalid() {
            return false;
        }

        OVERLAY.with(|o| {
            *o.borrow_mut() = Some(Overlay {
                shot,
                orig,
                dim,
                start: (0, 0),
                cur: (0, 0),
                dragging: false,
                action,
                main: main.0 as isize,
            });
        });

        let hinst: HINSTANCE = match GetModuleHandleW(None) {
            Ok(m) => m.into(),
            Err(_) => return false,
        };
        if !REGISTERED.with(|r| r.get()) {
            let cursor = LoadCursorW(HINSTANCE::default(), IDC_CROSS).unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                hCursor: cursor,
                lpszClassName: w!("SnapGrabOverlay"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            REGISTERED.with(|r| r.set(true));
        }

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("SnapGrabOverlay"),
            w!(""),
            WS_POPUP,
            x,
            y,
            w,
            h,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        );
        match hwnd {
            Ok(hwnd) => {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(hwnd);
                true
            }
            Err(_) => {
                cleanup(OVERLAY.with(|o| o.borrow_mut().take()));
                false
            }
        }
    }
}

fn cleanup(o: Option<Overlay>) {
    if let Some(o) = o {
        unsafe {
            let _ = DeleteObject(o.orig);
            let _ = DeleteObject(o.dim);
        }
    }
}

/// Beendet das Overlay und schickt das Ergebnis (oder 0 bei Abbruch) an das Hauptfenster.
fn finish(hwnd: HWND, commit: bool) {
    let taken = OVERLAY.with(|o| o.borrow_mut().take());
    let Some(ov) = taken else {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    };
    let main = HWND(ov.main as *mut c_void);
    let mut payload: isize = 0;
    if commit {
        let (l, t) = (ov.start.0.min(ov.cur.0), ov.start.1.min(ov.cur.1));
        let (r, b) = (ov.start.0.max(ov.cur.0), ov.start.1.max(ov.cur.1));
        let (l, t) = (l.max(0), t.max(0));
        let (r, b) = (r.min(ov.shot.w), b.min(ov.shot.h));
        if r - l >= 5 && b - t >= 5 {
            let (px, w, h) = crop(&ov.shot, (l, t, r - l, b - t));
            let res = Box::new(RegionResult { px, w, h, action: ov.action });
            payload = Box::into_raw(res) as isize;
        }
    }
    cleanup(Some(ov));
    unsafe {
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
        let _ = PostMessageW(main, WM_REGION_DONE, WPARAM(0), LPARAM(payload));
    }
}

fn xy(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam.0 & 0xFFFF) as u16 as i16 as i32,
        ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            OVERLAY.with(|o| {
                let Ok(guard) = o.try_borrow() else { return };
                let Some(ov) = guard.as_ref() else { return };
                let rc = ps.rcPaint;
                let mem = CreateCompatibleDC(hdc);
                let old = SelectObject(mem, ov.dim);
                let _ = BitBlt(hdc, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, mem, rc.left, rc.top, SRCCOPY);
                if let Some(sel) = sel_rect(ov) {
                    let l = sel.left.max(rc.left);
                    let t = sel.top.max(rc.top);
                    let r = sel.right.min(rc.right);
                    let b = sel.bottom.min(rc.bottom);
                    if r > l && b > t {
                        SelectObject(mem, ov.orig);
                        let _ = BitBlt(hdc, l, t, r - l, b - t, mem, l, t, SRCCOPY);
                    }
                    let brush = CreateSolidBrush(COLORREF(0x00FF_BF00)); // DeepSkyBlue (BGR)
                    FrameRect(hdc, &sel, brush);
                    let inner = RECT { left: sel.left + 1, top: sel.top + 1, right: sel.right - 1, bottom: sel.bottom - 1 };
                    FrameRect(hdc, &inner, brush);
                    let _ = DeleteObject(brush);
                }
                SelectObject(mem, old);
                let _ = DeleteDC(mem);
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let p = xy(lparam);
            OVERLAY.with(|o| {
                if let Ok(mut g) = o.try_borrow_mut() {
                    if let Some(ov) = g.as_mut() {
                        ov.start = p;
                        ov.cur = p;
                        ov.dragging = true;
                    }
                }
            });
            SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let p = xy(lparam);
            let mut dirty: Option<RECT> = None;
            OVERLAY.with(|o| {
                if let Ok(mut g) = o.try_borrow_mut() {
                    if let Some(ov) = g.as_mut() {
                        if ov.dragging {
                            let old = sel_rect(ov);
                            ov.cur = p;
                            let new = sel_rect(ov);
                            dirty = match (old, new) {
                                (Some(a), Some(b)) => Some(union(a, b)),
                                (None, b) => b,
                                (a, None) => a,
                            };
                        }
                    }
                }
            });
            if let Some(mut r) = dirty {
                r.left -= 4;
                r.top -= 4;
                r.right += 4;
                r.bottom += 4;
                let _ = InvalidateRect(hwnd, Some(&r), FALSE);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let p = xy(lparam);
            OVERLAY.with(|o| {
                if let Ok(mut g) = o.try_borrow_mut() {
                    if let Some(ov) = g.as_mut() {
                        ov.cur = p;
                    }
                }
            });
            finish(hwnd, true);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            finish(hwnd, false);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                finish(hwnd, false);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
