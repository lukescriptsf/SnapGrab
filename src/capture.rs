use std::ffi::c_void;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Screenshot des gesamten virtuellen Desktops (alle Monitore), BGRA, Zeile für Zeile von oben.
pub struct Shot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

pub fn capture_screen() -> Option<Shot> {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if w <= 0 || h <= 0 {
            return None;
        }

        let screen = GetDC(HWND::default());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);

        let blt = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT).is_ok();

        let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            ..Default::default()
        };
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            h as u32,
            Some(px.as_mut_ptr() as *mut c_void),
            &mut bi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        ReleaseDC(HWND::default(), screen);

        if !blt || lines == 0 {
            return None;
        }
        for c in px.chunks_exact_mut(4) {
            c[3] = 255; // GDI liefert Alpha = 0
        }
        Some(Shot { x, y, w, h, px })
    }
}

/// Rechteck des aktiven Fensters relativ zum Screenshot: (x, y, w, h)
pub fn active_window_rect(shot: &Shot) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;
        let l = (r.left - shot.x).max(0);
        let t = (r.top - shot.y).max(0);
        let rr = (r.right - shot.x).min(shot.w);
        let b = (r.bottom - shot.y).min(shot.h);
        if rr - l > 0 && b - t > 0 {
            Some((l, t, rr - l, b - t))
        } else {
            None
        }
    }
}

/// Schneidet einen Bereich (x, y, w, h) aus dem Screenshot.
pub fn crop(shot: &Shot, rect: (i32, i32, i32, i32)) -> (Vec<u8>, i32, i32) {
    crop_px(&shot.px, shot.w, rect)
}

/// Schneidet einen Bereich (x, y, w, h) aus einem BGRA-Puffer der Breite `src_w`.
pub fn crop_px(px: &[u8], src_w: i32, rect: (i32, i32, i32, i32)) -> (Vec<u8>, i32, i32) {
    let (rx, ry, rw, rh) = rect;
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for row in ry..ry + rh {
        let start = ((row * src_w + rx) * 4) as usize;
        out.extend_from_slice(&px[start..start + (rw * 4) as usize]);
    }
    (out, rw, rh)
}

/// Verdoppelt ein BGRA-Bild (Pixelwiederholung) – verbessert OCR bei kleinen Ausschnitten.
pub fn upscale2x(px: &[u8], w: i32, h: i32) -> (Vec<u8>, i32, i32) {
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0u8; w * 2 * h * 2 * 4];
    for y in 0..h {
        for x in 0..w {
            let s = (y * w + x) * 4;
            for dy in 0..2 {
                for dx in 0..2 {
                    let d = ((y * 2 + dy) * w * 2 + (x * 2 + dx)) * 4;
                    out[d..d + 4].copy_from_slice(&px[s..s + 4]);
                }
            }
        }
    }
    (out, (w * 2) as i32, (h * 2) as i32)
}
