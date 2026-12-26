//! Kleine GDI-Helfer zum Zeichnen von Bildern (skaliert, zentriert).

use std::ffi::c_void;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;

/// Passt ein Bild (iw x ih) in einen Bereich (aw x ah) ein. Rückgabe: (x, y, w, h, scale).
pub fn fit(iw: i32, ih: i32, aw: i32, ah: i32) -> (i32, i32, i32, i32, f64) {
    if iw <= 0 || ih <= 0 || aw <= 0 || ah <= 0 {
        return (0, 0, 0, 0, 1.0);
    }
    let s = (aw as f64 / iw as f64).min(ah as f64 / ih as f64);
    let dw = ((iw as f64 * s) as i32).max(1);
    let dh = ((ih as f64 * s) as i32).max(1);
    ((aw - dw) / 2, (ah - dh) / 2, dw, dh, s)
}

pub fn make_bitmap(px: &[u8], w: i32, h: i32) -> HBITMAP {
    unsafe { CreateBitmap(w, h, 1, 32, Some(px.as_ptr() as *const c_void)) }
}

/// Zeichnet `bmp` (HBITMAP, Breite, Höhe) eingepasst in `area`, doppelgepuffert.
/// `extra` darf zusätzlich in den Puffer zeichnen (Koordinaten relativ zu `area`).
pub fn draw_fit(hdc: HDC, bmp: Option<(HBITMAP, i32, i32)>, area: RECT, bg: u32, extra: &dyn Fn(HDC)) {
    unsafe {
        let aw = area.right - area.left;
        let ah = area.bottom - area.top;
        if aw <= 0 || ah <= 0 {
            return;
        }
        let mem = CreateCompatibleDC(hdc);
        let buf = CreateCompatibleBitmap(hdc, aw, ah);
        let old = SelectObject(mem, buf);

        let brush = CreateSolidBrush(COLORREF(bg));
        FillRect(mem, &RECT { left: 0, top: 0, right: aw, bottom: ah }, brush);
        let _ = DeleteObject(brush);

        if let Some((hbm, iw, ih)) = bmp {
            let (x, y, dw, dh, _) = fit(iw, ih, aw, ah);
            let src = CreateCompatibleDC(hdc);
            let o2 = SelectObject(src, hbm);
            SetStretchBltMode(mem, HALFTONE);
            let _ = SetBrushOrgEx(mem, 0, 0, None);
            let _ = StretchBlt(mem, x, y, dw, dh, src, 0, 0, iw, ih, SRCCOPY);
            SelectObject(src, o2);
            let _ = DeleteDC(src);
        }
        extra(mem);

        let _ = BitBlt(hdc, area.left, area.top, aw, ah, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(buf);
        let _ = DeleteDC(mem);
    }
}
