use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_OCR_DONE: u32 = WM_APP + 2;
pub const WM_REGION_DONE: u32 = WM_APP + 3;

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
