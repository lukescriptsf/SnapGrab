use crate::config::ThemeMode;
use crate::util::{copy_wide, WM_TRAY};
use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TRAY_ID: u32 = 1;

pub const ID_REGION: usize = 1;
pub const ID_REGION_LINE: usize = 2;
pub const ID_FULLSCREEN: usize = 3;
pub const ID_WINDOW: usize = 4;
pub const ID_OPEN_CONFIG: usize = 5;
pub const ID_RELOAD: usize = 6;
pub const ID_AUTOSTART: usize = 7;
pub const ID_EXIT: usize = 8;
pub const ID_PREVIEW: usize = 9;
pub const ID_VIEWER: usize = 10;
pub const ID_SETTINGS: usize = 11;
pub const ID_THEME_SYSTEM: usize = 12;
pub const ID_THEME_LIGHT: usize = 13;
pub const ID_THEME_DARK: usize = 14;

/// Erzeugt ein 32x32-Icon (blaues Quadrat mit weißem „T“) ohne externe Ressourcen.
pub fn make_icon() -> HICON {
    const N: usize = 32;
    let mut xor = vec![0u8; N * N * 4];
    let and = vec![0u8; N * N / 8];
    for y in 0..N {
        for x in 0..N {
            let i = (y * N + x) * 4;
            let cx = x.min(N - 1 - x) as i32;
            let cy = y.min(N - 1 - y) as i32;
            let inside = !(cx < 4 && cy < 4 && (4 - cx) * (4 - cx) + (4 - cy) * (4 - cy) > 16);
            if !inside {
                continue; // transparent
            }
            let bar = (8..13).contains(&y) && (7..25).contains(&x);
            let stem = (13..26).contains(&y) && (14..18).contains(&x);
            let (b, g, r) = if bar || stem { (255, 255, 255) } else { (0xEB, 0x63, 0x42) };
            xor[i] = b;
            xor[i + 1] = g;
            xor[i + 2] = r;
            xor[i + 3] = 255;
        }
    }
    unsafe {
        CreateIcon(HINSTANCE::default(), N as i32, N as i32, 1, 32, and.as_ptr(), xor.as_ptr())
            .unwrap_or_else(|_| LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default())
    }
}

fn base(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n = NOTIFYICONDATAW::default();
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = TRAY_ID;
    n
}

pub fn add(hwnd: HWND, icon: HICON, tip: &str) {
    let mut n = base(hwnd);
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = icon;
    copy_wide(&mut n.szTip, tip);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &n);
    }
}

pub fn remove(hwnd: HWND) {
    let n = base(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &n);
    }
}

pub fn balloon(hwnd: HWND, title: &str, text: &str) {
    let mut n = base(hwnd);
    n.uFlags = NIF_INFO;
    copy_wide(&mut n.szInfoTitle, title);
    copy_wide(&mut n.szInfo, text);
    n.dwInfoFlags = NIIF_INFO;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
    }
}

pub fn show_menu(hwnd: HWND, autostart: bool, current_theme: ThemeMode) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, ID_REGION, w!("Bereich markieren && kopieren"));
        let _ = AppendMenuW(menu, MF_STRING, ID_PREVIEW, w!("Bereich markieren && Vorschau"));
        let _ = AppendMenuW(menu, MF_STRING, ID_REGION_LINE, w!("Bereich markieren (eine Zeile)"));
        let _ = AppendMenuW(menu, MF_STRING, ID_FULLSCREEN, w!("Ganzen Bildschirm scannen"));
        let _ = AppendMenuW(menu, MF_STRING, ID_WINDOW, w!("Aktives Fenster scannen"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_VIEWER, w!("Hauptfenster (Bilder/PDFs) …"));
        let _ = AppendMenuW(menu, MF_STRING, ID_SETTINGS, w!("Einstellungen …"));

        if let Ok(sub) = CreatePopupMenu() {
            let f = |m: ThemeMode| {
                if current_theme == m { MF_STRING | MF_CHECKED } else { MF_STRING }
            };
            let _ = AppendMenuW(sub, f(ThemeMode::System), ID_THEME_SYSTEM, w!("System"));
            let _ = AppendMenuW(sub, f(ThemeMode::Light), ID_THEME_LIGHT, w!("Hell"));
            let _ = AppendMenuW(sub, f(ThemeMode::Dark), ID_THEME_DARK, w!("Dunkel"));
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("Design"));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_CONFIG, w!("Konfiguration öffnen …"));
        let _ = AppendMenuW(menu, MF_STRING, ID_RELOAD, w!("Konfiguration neu laden"));
        let flags = if autostart { MF_STRING | MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, flags, ID_AUTOSTART, w!("Mit Windows starten"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Beenden"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None);
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}
