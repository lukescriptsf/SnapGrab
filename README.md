# SnapGrab

Winziges OCR-Tool für Windows 10/11 in **Rust**: Text aus Screenshots erkennen und direkt kopieren. Eine einzelne `.exe` – **keine Installation, keine Runtime, keine Zusatz-Downloads**. Rust-Schwester von [TextGrab](../TextGrab) (C#).

## Features
- Tray-Symbol (Linksklick = Bereich markieren, Rechtsklick = Menü)
- Globale, frei konfigurierbare Shortcuts (beliebig viele)
- Aktionen: Bereich markieren · Bereich als eine Zeile · ganzer Bildschirm (alle Monitore) · aktives Fenster
- Nutzt die eingebaute Windows-OCR (offline), kleine Ausschnitte werden automatisch vergrößert
- Autostart per Tray-Menü
- Release-EXE ca. 300–600 KB, RAM im Leerlauf wenige MB

## Standard-Shortcuts
| Shortcut | Aktion |
|---|---|
| Strg+Umschalt+X | Bereich markieren & kopieren |
| Strg+Umschalt+L | Bereich als eine Zeile |
| Strg+Umschalt+F | Ganzer Bildschirm |
| Strg+Umschalt+W | Aktives Fenster |

Markieren: Maus ziehen · Esc oder Rechtsklick = Abbruch.

## Shortcuts selbst festlegen
Tray → *Konfiguration öffnen …* (Datei `%AppData%\SnapGrab\config.txt`), bearbeiten, speichern, dann *Konfiguration neu laden*:

```
language = de
notify = true
hotkey = Ctrl+Shift+X = region
hotkey = Ctrl+Alt+T = region_line
hotkey = F9 = fullscreen
```
Aktionen: `region`, `region_line`, `fullscreen`, `window`. Modifier: `Ctrl`, `Alt`, `Shift`, `Win`.

> Eine grafische Einstellungsoberfläche gibt es bewusst (noch) nicht, um die EXE klein zu halten.

## Bauen
Voraussetzung: [Rust](https://rustup.rs) unter Windows (MSVC-Toolchain).
```powershell
cargo build --release
# -> target\release\snapgrab.exe
```
Die GitHub-Action baut die EXE automatisch (Artifact `SnapGrab-win-x64`).

## OCR-Sprachen
Es werden die in Windows installierten Sprachen genutzt (Einstellungen → Zeit & Sprache → Sprache → Sprachpaket mit „Texterkennung“).

## Lizenz
MIT
