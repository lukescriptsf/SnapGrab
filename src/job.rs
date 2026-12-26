//! OCR-Aufträge laufen in einem Hintergrund-Thread; das Ergebnis kommt per WM_OCR_DONE ans Hauptfenster.

use crate::util::WM_OCR_DONE;
use crate::{capture, ocr, util};
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// Ergebnis direkt in die Zwischenablage
    Clipboard,
    /// Ergebnis im Vorschaufenster anzeigen
    Preview,
    /// Ergebnis im Hauptfenster (Viewer) anzeigen
    Viewer,
}

pub struct Reply {
    pub result: Result<String, String>,
    pub target: Target,
    /// Ausschnitt (BGRA, Breite, Höhe) – nur für die Vorschau
    pub thumb: Option<(Vec<u8>, i32, i32)>,
}

pub fn spawn(hwnd: isize, lang: String, px: Vec<u8>, w: i32, h: i32, single_line: bool, target: Target) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let thumb = if target == Target::Preview { Some((px.clone(), w, h)) } else { None };
        let (px, w, h) = if h < 120 && w * 2 <= 8000 {
            capture::upscale2x(&px, w, h)
        } else {
            (px, w, h)
        };
        let result = ocr::recognize(&px, w, h, &lang).map(|t| if single_line { util::single_line(&t) } else { t });
        let ptr = Box::into_raw(Box::new(Reply { result, target, thumb }));
        unsafe {
            let _ = PostMessageW(HWND(hwnd as *mut c_void), WM_OCR_DONE, WPARAM(0), LPARAM(ptr as isize));
        }
    });
}
