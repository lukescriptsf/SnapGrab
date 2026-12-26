//! Modernes Einstellungsfenster (Design, OCR-Sprache, Benachrichtigungen, Autostart, Shortcuts).

use crate::config::{self, Action, ThemeMode};
use crate::theme::{self, s};
use crate::tray;
use crate::util::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::process::Command;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_THEME_SYS: usize = 301;
const ID_THEME_LIGHT: usize = 302;
const ID_THEME_DARK: usize = 303;
const ID_LANG_EDIT: usize = 304;
const ID_NOTIFY: usize = 305;
const ID_AUTOSTART: usize = 306;
const ID_OPEN_CFG: usize = 307;
const ID_RELOAD: usize = 308;
const ID_SAVE: usize = 309;
const ID_CANCEL: usize = 310;
const ID_HOTKEYS_EDIT: usize = 311;

const PAD: i32 = 20;
const HEADER_H: i32 = 44;
const CARD1_H: i32 = 216;
const BAR_H: i32 = 58;

#[derive(Clone, Copy)]
struct Kids {
    t_sys: isize,
    t_light: isize,
    t_dark: isize,
    lang: isize,
    notify: isize,
    autostart: isize,
    hotkeys: isize,
    open_cfg: isize,
    reload: isize,
    save: isize,
    cancel: isize,
}

struct SettingsWin {
    hwnd: isize,
    main: isize,
    kids: Kids,
    original_mode: ThemeMode,
    selected_mode: ThemeMode,
    notify: bool,
    autostart: bool,
    saved: bool,
}

thread_local! {
    static WIN: RefCell<Option<SettingsWin>> = RefCell::new(None);
    static REGISTERED: Cell<bool> = Cell::new(false);
}

fn h(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

fn mv(hw: isize, x: i32, y: i32, w: i32, hh: i32) {
    unsafe {
        let _ = MoveWindow(h(hw), x, y, w.max(10), hh.max(10), TRUE);
    }
}

fn action_name(a: Action) -> &'static str {
    match a {
        Action::Region => "Bereich markieren & kopieren",
        Action::RegionLine => "Bereich als eine Zeile kopieren",
        Action::RegionPreview => "Bereich markieren & Vorschau",
        Action::Viewer => "Hauptfenster öffnen (Bilder/PDFs)",
        Action::FullScreen => "Gesamten Bildschirm scannen",
        Action::Window => "Aktives Fenster scannen",
    }
}

fn hotkeys_text() -> String {
    let cfg = config::current_config();
    if cfg.hotkeys.is_empty() {
        return "Keine Shortcuts konfiguriert.".to_string();
    }
    cfg.hotkeys
        .iter()
        .map(|hk| format!("{:<22} {}", hk.label, action_name(hk.action)))
        .collect::<Vec<_>>()
        .join("\r\n")
}

pub fn apply_theme() {
    let hw = WIN.with(|w| w.try_borrow().ok().and_then(|g| g.as_ref().map(|x| x.hwnd)));
    if let Some(hw) = hw {
        theme::refresh_window(h(hw));
    }
}

pub fn open(main: HWND) {
    if let Some(hw) = WIN.with(|w| w.try_borrow().ok().and_then(|g| g.as_ref().map(|x| x.hwnd))) {
        unsafe {
            let _ = ShowWindow(h(hw), SW_RESTORE);
            let _ = SetForegroundWindow(h(hw));
        }
        return;
    }

    let cfg = config::current_config();
    let autostart = crate::autostart_enabled();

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
                lpszClassName: w!("SnapGrabSettings"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            REGISTERED.with(|r| r.set(true));
        }

        let ww = s(660).min(GetSystemMetrics(SM_CXSCREEN) - 40);
        let wh = s(610).min(GetSystemMetrics(SM_CYSCREEN) - 60);
        let x = (GetSystemMetrics(SM_CXSCREEN) - ww) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - wh) / 2;
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("SnapGrabSettings"),
            w!("SnapGrab – Einstellungen"),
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

        let t_sys = child(hwnd, w!("BUTTON"), "System", STYLE_OWNER, ID_THEME_SYS);
        let t_light = child(hwnd, w!("BUTTON"), "Hell", STYLE_OWNER, ID_THEME_LIGHT);
        let t_dark = child(hwnd, w!("BUTTON"), "Dunkel", STYLE_OWNER, ID_THEME_DARK);
        let lang = child(hwnd, w!("EDIT"), &cfg.language, STYLE_EDIT_SINGLE, ID_LANG_EDIT);
        let notify = child(
            hwnd,
            w!("BUTTON"),
            "Benachrichtigung nach dem Kopieren anzeigen",
            STYLE_OWNER,
            ID_NOTIFY,
        );
        let auto = child(hwnd, w!("BUTTON"), "Mit Windows starten", STYLE_OWNER, ID_AUTOSTART);
        let hotkeys = child(
            hwnd,
            w!("EDIT"),
            &hotkeys_text(),
            WS_VSCROLL | STYLE_EDIT | WINDOW_STYLE(ES_READONLY as u32),
            ID_HOTKEYS_EDIT,
        );
        set_font(hotkeys, theme::font_mono());
        let open_cfg = child(hwnd, w!("BUTTON"), "Konfigurationsdatei öffnen …", STYLE_OWNER, ID_OPEN_CFG);
        let reload = child(hwnd, w!("BUTTON"), "Neu laden", STYLE_OWNER, ID_RELOAD);
        let save = child(hwnd, w!("BUTTON"), "Speichern", STYLE_OWNER, ID_SAVE);
        let cancel = child(hwnd, w!("BUTTON"), "Abbrechen", STYLE_OWNER, ID_CANCEL);

        let k = |x: HWND| x.0 as isize;
        WIN.with(|w| {
            *w.borrow_mut() = Some(SettingsWin {
                hwnd: k(hwnd),
                main: main.0 as isize,
                kids: Kids {
                    t_sys: k(t_sys),
                    t_light: k(t_light),
                    t_dark: k(t_dark),
                    lang: k(lang),
                    notify: k(notify),
                    autostart: k(auto),
                    hotkeys: k(hotkeys),
                    open_cfg: k(open_cfg),
                    reload: k(reload),
                    save: k(save),
                    cancel: k(cancel),
                },
                original_mode: cfg.theme,
                selected_mode: cfg.theme,
                notify: cfg.notify,
                autostart,
                saved: false,
            });
        });

        layout(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

fn client(hwnd: HWND) -> RECT {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    rc
}

fn card1_rect(cw: i32) -> RECT {
    RECT { left: s(PAD), top: s(PAD + HEADER_H), right: cw - s(PAD), bottom: s(PAD + HEADER_H + CARD1_H) }
}

fn card2_rect(cw: i32, ch: i32) -> RECT {
    RECT { left: s(PAD), top: s(PAD + HEADER_H + CARD1_H + 14), right: cw - s(PAD), bottom: ch - s(BAR_H + 6) }
}

fn lang_box_rect(c1: RECT) -> RECT {
    RECT { left: c1.left + s(20), top: c1.top + s(104), right: c1.left + s(280), bottom: c1.top + s(136) }
}

fn layout(hwnd: HWND) {
    let Some(k) = WIN.with(|w| w.try_borrow().ok().and_then(|g| g.as_ref().map(|x| x.kids))) else {
        return;
    };
    let rc = client(hwnd);
    let (cw, ch) = (rc.right, rc.bottom);
    let c1 = card1_rect(cw);
    let ty = c1.top + s(42);
    mv(k.t_sys, c1.left + s(20), ty, s(96), s(34));
    mv(k.t_light, c1.left + s(124), ty, s(96), s(34));
    mv(k.t_dark, c1.left + s(228), ty, s(96), s(34));
    let lb = lang_box_rect(c1);
    mv(k.lang, lb.left + s(10), lb.top + s(6), lb.right - lb.left - s(20), s(22));
    mv(k.notify, c1.left + s(20), c1.top + s(148), (c1.right - c1.left - s(40)).max(s(200)), s(26));
    mv(k.autostart, c1.left + s(20), c1.top + s(178), (c1.right - c1.left - s(40)).max(s(200)), s(26));

    let c2 = card2_rect(cw, ch);
    let hk = RECT { left: c2.left + s(14), top: c2.top + s(38), right: c2.right - s(14), bottom: c2.bottom - s(54) };
    mv(k.hotkeys, hk.left + s(10), hk.top + s(8), (hk.right - hk.left - s(20)).max(s(140)), (hk.bottom - hk.top - s(16)).max(s(40)));
    let by2 = c2.bottom - s(46);
    mv(k.open_cfg, c2.left + s(20), by2, s(224), s(34));
    mv(k.reload, c2.left + s(254), by2, s(108), s(34));

    let by = ch - s(BAR_H) + s(10);
    mv(k.save, cw - s(PAD + 118), by, s(118), s(36));
    mv(k.cancel, cw - s(PAD + 246), by, s(118), s(36));
}

fn select_theme(mode: ThemeMode) {
    WIN.with(|w| {
        if let Ok(mut g) = w.try_borrow_mut() {
            if let Some(s) = g.as_mut() {
                s.selected_mode = mode;
            }
        }
    });
    crate::apply_theme_all(mode);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => theme::erase_bg(hwnd, HDC(wparam.0 as *mut c_void)),
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => theme::ctlcolor_edit(HDC(wparam.0 as *mut c_void)),
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            let p = theme::palette();
            let (sel, notify, auto) = WIN
                .with(|w| {
                    w.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|x| (x.selected_mode, x.notify, x.autostart)))
                })
                .unwrap_or((ThemeMode::System, true, false));
            match dis.CtlID as usize {
                ID_THEME_SYS => theme::draw_button(dis, sel == ThemeMode::System, p.card),
                ID_THEME_LIGHT => theme::draw_button(dis, sel == ThemeMode::Light, p.card),
                ID_THEME_DARK => theme::draw_button(dis, sel == ThemeMode::Dark, p.card),
                ID_NOTIFY => theme::draw_toggle(dis, notify, p.card),
                ID_AUTOSTART => theme::draw_toggle(dis, auto, p.card),
                ID_OPEN_CFG | ID_RELOAD => theme::draw_button(dis, false, p.card),
                ID_SAVE => theme::draw_button(dis, true, p.bg),
                ID_CANCEL => theme::draw_button(dis, false, p.bg),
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
            (*mi).ptMinTrackSize.x = s(560);
            (*mi).ptMinTrackSize.y = s(540);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rc = client(hwnd);
            let p = theme::palette();

            let title_rc = RECT { left: s(PAD), top: s(PAD - 2), right: rc.right - s(PAD), bottom: s(PAD + HEADER_H - 4) };
            theme::draw_text_left(hdc, title_rc, "Einstellungen", p.accent, theme::font_title(), true);

            let c1 = card1_rect(rc.right);
            theme::draw_card(hdc, c1, false, 16);
            theme::draw_text_left(
                hdc,
                RECT { left: c1.left + s(20), top: c1.top + s(14), right: c1.right - s(20), bottom: c1.top + s(36) },
                "Design",
                p.muted,
                theme::font_bold(),
                true,
            );
            theme::draw_text_left(
                hdc,
                RECT { left: c1.left + s(20), top: c1.top + s(82), right: c1.right - s(20), bottom: c1.top + s(102) },
                "OCR-Sprache (z. B. de, en-US, leer = Windows-Standard)",
                p.muted,
                theme::font_small(),
                true,
            );
            theme::draw_card(hdc, lang_box_rect(c1), true, 10);

            let c2 = card2_rect(rc.right, rc.bottom);
            theme::draw_card(hdc, c2, false, 16);
            theme::draw_text_left(
                hdc,
                RECT { left: c2.left + s(20), top: c2.top + s(14), right: c2.right - s(20), bottom: c2.top + s(36) },
                "Aktive Shortcuts (in config.txt anpassbar)",
                p.muted,
                theme::font_bold(),
                true,
            );
            let hk = RECT { left: c2.left + s(14), top: c2.top + s(38), right: c2.right - s(14), bottom: c2.bottom - s(54) };
            theme::draw_card(hdc, hk, true, 12);

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                ID_THEME_SYS => select_theme(ThemeMode::System),
                ID_THEME_LIGHT => select_theme(ThemeMode::Light),
                ID_THEME_DARK => select_theme(ThemeMode::Dark),
                ID_NOTIFY => {
                    let kw = WIN.with(|w| {
                        let mut g = w.borrow_mut();
                        if let Some(s) = g.as_mut() {
                            s.notify = !s.notify;
                            Some(s.kids.notify)
                        } else {
                            None
                        }
                    });
                    if let Some(k) = kw {
                        let _ = InvalidateRect(h(k), None, TRUE);
                    }
                }
                ID_AUTOSTART => {
                    let kw = WIN.with(|w| {
                        let mut g = w.borrow_mut();
                        if let Some(s) = g.as_mut() {
                            s.autostart = !s.autostart;
                            Some(s.kids.autostart)
                        } else {
                            None
                        }
                    });
                    if let Some(k) = kw {
                        let _ = InvalidateRect(h(k), None, TRUE);
                    }
                }
                ID_OPEN_CFG => {
                    let _ = config::load();
                    let _ = Command::new("notepad").arg(config::config_path()).spawn();
                }
                ID_RELOAD => {
                    let info = WIN.with(|w| w.try_borrow().ok().and_then(|g| g.as_ref().map(|x| (x.main, x.kids))));
                    if let Some((main, k)) = info {
                        let _ = SendMessageW(h(main), WM_RELOAD_CFG, WPARAM(0), LPARAM(0));
                        set_text(h(k.hotkeys), &hotkeys_text());
                        set_text(h(k.lang), &config::language());
                        let cfg = config::current_config();
                        WIN.with(|w| {
                            if let Ok(mut g) = w.try_borrow_mut() {
                                if let Some(s) = g.as_mut() {
                                    s.notify = cfg.notify;
                                    s.selected_mode = cfg.theme;
                                }
                            }
                        });
                        crate::apply_theme_all(cfg.theme);
                    }
                }
                ID_SAVE => {
                    let info = WIN.with(|w| {
                        let mut g = w.borrow_mut();
                        if let Some(s) = g.as_mut() {
                            s.saved = true;
                            Some((s.main, s.kids.lang, s.selected_mode, s.notify, s.autostart))
                        } else {
                            None
                        }
                    });
                    if let Some((main, lang_hw, mode, notify, auto)) = info {
                        let lang = get_text(h(lang_hw)).trim().to_string();
                        config::update_value("theme", mode.as_str());
                        config::update_value("language", &lang);
                        config::update_value("notify", if notify { "true" } else { "false" });
                        if crate::autostart_enabled() != auto {
                            crate::set_autostart(auto);
                        }
                        let _ = PostMessageW(h(main), WM_RELOAD_CFG, WPARAM(0), LPARAM(0));
                        let _ = DestroyWindow(hwnd);
                    }
                }
                ID_CANCEL => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let st = WIN.with(|w| {
                let mut g = w.borrow_mut();
                match g.as_ref() {
                    Some(x) if x.hwnd == hwnd.0 as isize => g.take(),
                    _ => None,
                }
            });
            if let Some(s) = st {
                if !s.saved && s.selected_mode != s.original_mode {
                    crate::apply_theme_all(s.original_mode);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
