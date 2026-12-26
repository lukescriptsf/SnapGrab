use std::cell::RefCell;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Region,
    RegionLine,
    RegionPreview,
    Viewer,
    FullScreen,
    Window,
}

#[derive(Clone, Debug)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
    pub action: Action,
    pub label: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Light => "Hell",
            ThemeMode::Dark => "Dunkel",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub language: String,
    pub notify: bool,
    pub theme: ThemeMode,
    pub hotkeys: Vec<Hotkey>,
}

pub const DEFAULT_CONFIG: &str = "\
# SnapGrab Konfiguration
# Nach dem Speichern im Tray-Menü auf \"Konfiguration neu laden\" klicken.
#
# OCR-Sprache als BCP-47-Tag (z. B. de, en-US). Leer = Windows-Profilsprachen.
language =
# Benachrichtigung nach dem Kopieren anzeigen (true/false)
notify = true
# Design: system, light oder dark
theme = system

# Shortcuts: hotkey = <Kombination> = <Aktion>
# Modifier: Ctrl, Alt, Shift, Win   Tasten: A-Z, 0-9, F1-F24, Space, Enter, Tab, Esc, Print
# Aktionen:
#   region      Bereich markieren und Text kopieren
#   region_line Bereich markieren und Text als eine Zeile kopieren
#   preview     Bereich markieren und Text in einem Vorschaufenster anzeigen
#   viewer      Hauptfenster zum Öffnen von Bildern/PDFs anzeigen
#   fullscreen  Gesamten Bildschirm scannen
#   window      Aktives Fenster scannen
hotkey = Ctrl+Shift+X = region
hotkey = Ctrl+Shift+P = preview
hotkey = Ctrl+Shift+O = viewer
hotkey = Ctrl+Shift+L = region_line
hotkey = Ctrl+Shift+F = fullscreen
hotkey = Ctrl+Shift+W = window
";

pub fn config_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("SnapGrab")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.txt")
}

/// Lädt die Konfiguration (legt sie bei Bedarf an). Zweiter Rückgabewert: Warnungen.
pub fn load() -> (Config, Vec<String>) {
    let path = config_path();
    if !path.exists() {
        let _ = std::fs::create_dir_all(config_dir());
        let _ = std::fs::write(&path, DEFAULT_CONFIG);
    }
    let mut text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_CONFIG.to_string());
    // Migration: ältere Konfigurationen um die neuen Aktionen ergänzen
    if !text.contains("preview") {
        text.push_str(
            "\n# Hinzugefügt in Version 0.2\nhotkey = Ctrl+Shift+P = preview\nhotkey = Ctrl+Shift+O = viewer\n",
        );
        let _ = std::fs::write(&path, &text);
    }
    parse(&text)
}

thread_local! {
    static CURRENT: RefCell<Option<Config>> = RefCell::new(None);
}

pub fn set_current(c: Config) {
    CURRENT.with(|x| *x.borrow_mut() = Some(c));
}

pub fn language() -> String {
    CURRENT.with(|x| x.borrow().as_ref().map(|c| c.language.clone()).unwrap_or_default())
}

pub fn notify_enabled() -> bool {
    CURRENT.with(|x| x.borrow().as_ref().map(|c| c.notify).unwrap_or(true))
}

pub fn theme_mode() -> ThemeMode {
    CURRENT.with(|x| x.borrow().as_ref().map(|c| c.theme).unwrap_or(ThemeMode::System))
}

pub fn set_theme_mode(m: ThemeMode) {
    CURRENT.with(|x| {
        if let Some(c) = x.borrow_mut().as_mut() {
            c.theme = m;
        }
    });
}

pub fn current_config() -> Config {
    CURRENT
        .with(|x| x.borrow().clone())
        .unwrap_or_else(|| parse("").0)
}

pub fn hotkey_action(idx: usize) -> Option<Action> {
    CURRENT.with(|x| x.borrow().as_ref().and_then(|c| c.hotkeys.get(idx).map(|h| h.action)))
}

/// Aktualisiert einen einzelnen Schlüssel in `config.txt`, ohne Kommentare oder Hotkeys zu überschreiben.
pub fn update_value(key: &str, value: &str) {
    let path = config_path();
    if !path.exists() {
        let _ = std::fs::create_dir_all(config_dir());
        let _ = std::fs::write(&path, DEFAULT_CONFIG);
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_CONFIG.to_string());
    let key_lower = key.to_ascii_lowercase();
    let new_line = format!("{key} = {value}");
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let mut replaced = false;
    for line in &mut lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            if k.trim().to_ascii_lowercase() == key_lower {
                *line = new_line.clone();
                replaced = true;
                break;
            }
        }
    }
    if !replaced {
        // Nach den einleitenden Kommentaren einfügen
        let insert_at = lines
            .iter()
            .position(|l| {
                let t = l.trim();
                !t.is_empty() && !t.starts_with('#')
            })
            .unwrap_or(lines.len());
        lines.insert(insert_at, new_line);
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let _ = std::fs::write(&path, out);
}

pub fn parse(text: &str) -> (Config, Vec<String>) {
    let mut cfg = Config {
        language: String::new(),
        notify: true,
        theme: ThemeMode::System,
        hotkeys: Vec::new(),
    };
    let mut warnings = Vec::new();

    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            warnings.push(format!("Zeile {}: ungültig", n + 1));
            continue;
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        match key.as_str() {
            "language" => cfg.language = value.to_string(),
            "notify" => cfg.notify = !matches!(value.to_ascii_lowercase().as_str(), "false" | "0" | "no" | "nein"),
            "theme" => match value.to_ascii_lowercase().as_str() {
                "light" | "hell" => cfg.theme = ThemeMode::Light,
                "dark" | "dunkel" => cfg.theme = ThemeMode::Dark,
                "system" | "" => cfg.theme = ThemeMode::System,
                other => warnings.push(format!("Zeile {}: unbekanntes Design '{}'", n + 1, other)),
            },
            "hotkey" => {
                let Some((combo, act)) = value.rsplit_once('=') else {
                    warnings.push(format!("Zeile {}: Aktion fehlt", n + 1));
                    continue;
                };
                let action = match act.trim().to_ascii_lowercase().as_str() {
                    "region" => Action::Region,
                    "region_line" => Action::RegionLine,
                    "preview" => Action::RegionPreview,
                    "viewer" => Action::Viewer,
                    "fullscreen" => Action::FullScreen,
                    "window" => Action::Window,
                    other => {
                        warnings.push(format!("Zeile {}: unbekannte Aktion '{}'", n + 1, other));
                        continue;
                    }
                };
                match parse_combo(combo) {
                    Some((mods, vk)) => cfg.hotkeys.push(Hotkey {
                        mods,
                        vk,
                        action,
                        label: combo.trim().to_string(),
                    }),
                    None => warnings.push(format!("Zeile {}: ungültiger Shortcut '{}'", n + 1, combo.trim())),
                }
            }
            _ => warnings.push(format!("Zeile {}: unbekannter Schlüssel '{}'", n + 1, key)),
        }
    }
    (cfg, warnings)
}

/// "Ctrl+Shift+X" -> (Modifier-Flags, Virtual-Key-Code)
fn parse_combo(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0u32;
    let mut vk = None;
    for part in s.split('+') {
        let p = part.trim().to_ascii_lowercase();
        match p.as_str() {
            "ctrl" | "strg" | "control" => mods |= 0x2,
            "alt" => mods |= 0x1,
            "shift" | "umschalt" => mods |= 0x4,
            "win" | "windows" => mods |= 0x8,
            "space" | "leertaste" => vk = Some(0x20),
            "enter" | "return" => vk = Some(0x0D),
            "tab" => vk = Some(0x09),
            "esc" | "escape" => vk = Some(0x1B),
            "print" | "printscreen" | "druck" => vk = Some(0x2C),
            _ => {
                if let Some(num) = p.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                    if (1..=24).contains(&num) {
                        vk = Some(0x70 + num - 1);
                        continue;
                    }
                }
                let mut chars = p.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_alphanumeric() => vk = Some(c.to_ascii_uppercase() as u32),
                    _ => return None,
                }
            }
        }
    }
    let vk = vk?;
    // Ohne Modifier nur F-Tasten erlauben
    if mods == 0 && !(0x70..=0x87).contains(&vk) {
        return None;
    }
    Some((mods, vk))
}
