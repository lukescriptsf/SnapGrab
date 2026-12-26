use crate::theme;
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::HFONT;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_OCR_DONE: u32 = WM_APP + 2;
pub const WM_REGION_DONE: u32 = WM_APP + 3;
pub const WM_RELOAD_CFG: u32 = WM_APP + 4;

/// UTF-16 mit abschließender Null.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Kopiert `s` nullterminiert in einen festen UTF-16-Puffer (abgeschnitten, falls zu lang).
pub fn copy_wide(dst: &mut [u16], s: &str) {
    for d in dst.iter_mut() {
        *d = 0;
    }
    let n = dst.len().saturating_sub(1);
    for (i, c) in s.encode_utf16().take(n).enumerate() {
        dst[i] = c;
    }
}

/// Zeilenumbrüche für Windows-Edit-Controls (\r\n).
pub fn to_crlf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Alle Zeilen zu einer Zeile zusammenfassen.
pub fn single_line(s: &str) -> String {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn get_text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h);
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; n as usize + 1];
        let c = GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..c.max(0) as usize])
    }
}

pub fn set_text(h: HWND, s: &str) {
    let w = wide(s);
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
    }
}

pub fn set_font(h: HWND, f: HFONT) {
    unsafe {
        SendMessageW(h, WM_SETFONT, WPARAM(f.0 as usize), LPARAM(1));
    }
}

/// Erzeugt ein Kind-Fenster (Button, Edit, Static …) mit moderner UI-Schrift.
pub fn child(parent: HWND, class: PCWSTR, text: &str, style: WINDOW_STYLE, id: usize) -> HWND {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
        let t = wide(text);
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            PCWSTR(t.as_ptr()),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            parent,
            HMENU(id as *mut c_void),
            hinst,
            None,
        )
        .unwrap_or_default();
        set_font(h, theme::font_ui());
        h
    }
}

pub fn set_clipboard(hwnd: HWND, text: &str) -> bool {
    unsafe {
        let w = wide(text);
        let bytes = w.len() * 2;
        if OpenClipboard(hwnd).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = (|| -> windows::core::Result<()> {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                return Err(windows::core::Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            let _ = GlobalUnlock(h);
            // 13 = CF_UNICODETEXT
            SetClipboardData(13, HANDLE(h.0))?;
            Ok(())
        })()
        .is_ok();
        let _ = CloseClipboard();
        ok
    }
}

pub const STYLE_OWNER: WINDOW_STYLE = WINDOW_STYLE(BS_OWNERDRAW as u32);
pub const STYLE_EDIT: WINDOW_STYLE = WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32);
pub const STYLE_EDIT_SINGLE: WINDOW_STYLE = WINDOW_STYLE(ES_AUTOHSCROLL as u32);
