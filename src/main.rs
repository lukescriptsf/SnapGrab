#![windows_subsystem = "windows"]

mod capture;
mod config;
mod docs;
mod gfx;
mod job;
mod ocr;
mod overlay;
mod preview;
mod settings;
mod theme;
mod tray;
mod util;
mod viewer;

use config::{Action, ThemeMode};
use job::Target;
use std::cell::Cell;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use util::{set_clipboard, WM_OCR_DONE, WM_REGION_DONE, WM_RELOAD_CFG, WM_TRAY};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
use windows::Win32::UI::WindowsAndMessaging::*;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MOD_NOREPEAT: u32 = 0x4000;

thread_local! {
    static BUSY: Cell<bool> = Cell::new(false);
    static MAIN: Cell<isize> = Cell::new(0);
    static HOTKEY_COUNT: Cell<usize> = Cell::new(0);
    static ICON: Cell<isize> = Cell::new(0);
    static TASKBAR_CREATED: Cell<u32> = Cell::new(0);
}

fn main_hwnd() -> HWND {
    HWND(MAIN.with(|m| m.get()) as *mut c_void)
}

fn main() {
    unsafe {
        let _mutex = CreateMutexW(None, TRUE, w!("SnapGrab.SingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // WinRT (Bild-/PDF-Dekoder) benötigt initialisiertes COM auf diesem Thread
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let hinst: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(main_proc),
            hInstance: hinst,
            lpszClassName: w!("SnapGrabMain"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        TASKBAR_CREATED.with(|t| t.set(RegisterWindowMessageW(w!("TaskbarCreated"))));

        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("SnapGrabMain"),
            w!("SnapGrab"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            HWND::default(),
            HMENU::default(),
            hinst,
            None,
        ) else {
            return;
        };
        MAIN.with(|m| m.set(hwnd.0 as isize));

        let icon = tray::make_icon();
        ICON.with(|i| i.set(icon.0 as isize));
        tray::add(hwnd, icon, "SnapGrab");
        reload_config(hwnd, false);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        tray::remove(hwnd);
    }
}

/// (Re-)lädt die Konfiguration und registriert die Shortcuts neu.
fn reload_config(hwnd: HWND, announce: bool) {
    let (cfg, mut problems) = config::load();
    unsafe {
        for id in 1..=HOTKEY_COUNT.with(|c| c.get()) {
            let _ = UnregisterHotKey(hwnd, id as i32);
        }
        for (i, hk) in cfg.hotkeys.iter().enumerate() {
            let ok = RegisterHotKey(hwnd, (i + 1) as i32, HOT_KEY_MODIFIERS(hk.mods | MOD_NOREPEAT), hk.vk).is_ok();
            if !ok {
                problems.push(format!("Shortcut '{}' ist bereits belegt", hk.label));
            }
        }
    }
    HOTKEY_COUNT.with(|c| c.set(cfg.hotkeys.len()));
    let n = cfg.hotkeys.len();
    let mode = cfg.theme;
    config::set_current(cfg);
    apply_theme_all(mode);

    if !problems.is_empty() {
        tray::balloon(hwnd, "SnapGrab – Konfiguration", &problems.join("\n"));
    } else if announce {
        tray::balloon(hwnd, "SnapGrab", &format!("Konfiguration geladen ({n} Shortcuts)."));
    }
}

fn notify(title: &str, text: &str) {
    tray::balloon(main_hwnd(), title, text);
}

fn fail(text: &str) {
    BUSY.with(|b| b.set(false));
    notify("SnapGrab – Fehler", text);
}

fn start_ocr(px: Vec<u8>, w: i32, h: i32, single_line: bool, target: Target) {
    let hwnd = MAIN.with(|m| m.get());
    job::spawn(hwnd, config::language(), px, w, h, single_line, target);
}

/// Startet eine Aktion: Screenshot machen und je nach Aktion Bereich wählen lassen oder direkt OCR starten.
fn trigger(action: Action, delay_ms: u64) {
    if action == Action::Viewer {
        viewer::open(main_hwnd());
        return;
    }
    if BUSY.with(|b| b.replace(true)) {
        return;
    }
    if delay_ms > 0 {
        std::thread::sleep(Duration::from_millis(delay_ms));
    }
    let Some(shot) = capture::capture_screen() else {
        return fail("Screenshot fehlgeschlagen.");
    };
    match action {
        Action::FullScreen => start_ocr(shot.px, shot.w, shot.h, false, Target::Clipboard),
        Action::Window => match capture::active_window_rect(&shot) {
            Some(r) => {
                let (px, w, h) = capture::crop(&shot, r);
                start_ocr(px, w, h, false, Target::Clipboard);
            }
            None => fail("Kein aktives Fenster gefunden."),
        },
        _ => {
            if !overlay::show(shot, action, main_hwnd()) {
                fail("Auswahl-Overlay konnte nicht geöffnet werden.");
            }
        }
    }
}

pub fn apply_theme_all(mode: ThemeMode) {
    theme::set_mode(mode);
    viewer::apply_theme();
    preview::apply_theme();
    settings::apply_theme();
}

fn set_theme_and_save(mode: ThemeMode) {
    config::update_value("theme", mode.as_str());
    config::set_theme_mode(mode);
    apply_theme_all(mode);
}

pub fn autostart_enabled() -> bool {
    Command::new("reg")
        .args(["query", RUN_KEY, "/v", "SnapGrab"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn set_autostart(enable: bool) {
    let _ = if !enable {
        Command::new("reg")
            .args(["delete", RUN_KEY, "/v", "SnapGrab", "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    } else {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        Command::new("reg")
            .args(["add", RUN_KEY, "/v", "SnapGrab", "/t", "REG_SZ", "/d", &format!("\"{exe}\""), "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    };
}

fn toggle_autostart() {
    set_autostart(!autostart_enabled());
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            if let Some(a) = config::hotkey_action(wparam.0.saturating_sub(1)) {
                trigger(a, 0);
            }
            LRESULT(0)
        }
        WM_TRAY => {
            match (lparam.0 & 0xFFFF) as u32 {
                WM_LBUTTONUP => trigger(Action::Region, 0),
                WM_RBUTTONUP => tray::show_menu(hwnd, autostart_enabled(), config::theme_mode()),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                tray::ID_REGION => trigger(Action::Region, 200),
                tray::ID_PREVIEW => trigger(Action::RegionPreview, 200),
                tray::ID_REGION_LINE => trigger(Action::RegionLine, 200),
                tray::ID_FULLSCREEN => trigger(Action::FullScreen, 200),
                tray::ID_WINDOW => trigger(Action::Window, 200),
                tray::ID_VIEWER => trigger(Action::Viewer, 0),
                tray::ID_SETTINGS => settings::open(hwnd),
                tray::ID_THEME_SYSTEM => set_theme_and_save(ThemeMode::System),
                tray::ID_THEME_LIGHT => set_theme_and_save(ThemeMode::Light),
                tray::ID_THEME_DARK => set_theme_and_save(ThemeMode::Dark),
                tray::ID_OPEN_CONFIG => {
                    let _ = config::load(); // legt Datei bei Bedarf an
                    let _ = Command::new("notepad").arg(config::config_path()).spawn();
                }
                tray::ID_RELOAD => reload_config(hwnd, true),
                tray::ID_AUTOSTART => toggle_autostart(),
                tray::ID_EXIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_REGION_DONE => {
            if lparam.0 == 0 {
                BUSY.with(|b| b.set(false)); // abgebrochen
            } else {
                let r = Box::from_raw(lparam.0 as *mut overlay::RegionResult);
                let (single, target) = match r.action {
                    Action::RegionLine => (true, Target::Clipboard),
                    Action::RegionPreview => (false, Target::Preview),
                    _ => (false, Target::Clipboard),
                };
                start_ocr(r.px, r.w, r.h, single, target);
            }
            LRESULT(0)
        }
        WM_OCR_DONE => {
            let reply = *Box::from_raw(lparam.0 as *mut job::Reply);
            match reply.target {
                Target::Viewer => match reply.result {
                    Ok(t) => viewer::on_result(t),
                    Err(e) => viewer::on_error(&e),
                },
                Target::Preview => {
                    BUSY.with(|b| b.set(false));
                    match reply.result {
                        Ok(t) => preview::show(reply.thumb, &t),
                        Err(e) => notify("SnapGrab – Fehler", &e),
                    }
                }
                Target::Clipboard => {
                    BUSY.with(|b| b.set(false));
                    match reply.result {
                        Ok(text) if text.trim().is_empty() => notify("SnapGrab", "Kein Text erkannt."),
                        Ok(text) => {
                            if set_clipboard(hwnd, &text) {
                                if config::notify_enabled() {
                                    let preview: String = text.chars().take(150).collect();
                                    notify("Text kopiert", &preview);
                                }
                            } else {
                                notify("SnapGrab – Fehler", "Zwischenablage nicht verfügbar.");
                            }
                        }
                        Err(e) => notify("SnapGrab – Fehler", &e),
                    }
                }
            }
            LRESULT(0)
        }
        WM_RELOAD_CFG => {
            reload_config(hwnd, true);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            if msg == TASKBAR_CREATED.with(|t| t.get()) && msg != 0 {
                let icon = HICON(ICON.with(|i| i.get()) as *mut c_void);
                tray::add(hwnd, icon, "SnapGrab");
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}
