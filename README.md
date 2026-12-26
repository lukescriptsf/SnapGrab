# SnapGrab

Winziges OCR-Tool für Windows 10/11 in **Rust**: Text aus Screenshots erkennen und direkt kopieren. Eine einzelne `.exe` – **keine Installation, keine Runtime, keine Zusatz-Downloads**. Rust-Schwester von [TextGrab](../TextGrab) (C#).

## Features
- Tray-Symbol (Linksklick = Bereich markieren, Rechtsklick = Menü)
- Globale, frei konfigurierbare Shortcuts (beliebig viele)
- Aktionen: Bereich markieren · Bereich als eine Zeile · **Bereich mit Vorschaufenster** · ganzer Bildschirm (alle Monitore) · aktives Fenster
- **Hauptfenster**: Bilder und PDFs öffnen (Dialog oder Drag & Drop), Bereich mit der Maus markieren → erkannter Text erscheint rechts, kopierbar (alles/Auswahl)
- **Vorschau**: nach dem Markieren öffnet sich ein Fenster mit Ausschnitt und Text – Text markieren und gezielt kopieren
- Nutzt die eingebaute Windows-OCR (offline), kleine Ausschnitte werden automatisch vergrößert
- Autostart per Tray-Menü
- Modernes Design mit **Hell-, Dunkel- und System-Modus** (umschaltbar in den Einstellungen und im Tray-Menü)
- Release-EXE bleibt winzig (reine Win32-UI ohne schwere GUI-Bibliotheken), RAM im Leerlauf wenige MB

## Standard-Shortcuts
| Shortcut | Aktion |
|---|---|
| Strg+Umschalt+X | Bereich markieren & direkt kopieren |
| Strg+Umschalt+P | Bereich markieren & Vorschaufenster |
| Strg+Umschalt+O | Hauptfenster (Bilder/PDFs) öffnen |
| Strg+Umschalt+L | Bereich als eine Zeile |
| Strg+Umschalt+F | Ganzer Bildschirm |
| Strg+Umschalt+W | Aktives Fenster |

Markieren: Maus ziehen · Esc oder Rechtsklick = Abbruch.

## Shortcuts selbst festlegen
Tray → *Konfiguration öffnen …* (Datei `%AppData%\SnapGrab\config.txt`), bearbeiten, speichern, dann *Konfiguration neu laden*:

```
language = de
notify = true
theme = system
hotkey = Ctrl+Shift+X = region
hotkey = Ctrl+Shift+P = preview
hotkey = Ctrl+Shift+O = viewer
hotkey = Ctrl+Alt+T = region_line
hotkey = F9 = fullscreen
```
Aktionen: `region`, `region_line`, `preview`, `viewer`, `fullscreen`, `window`. Modifier: `Ctrl`, `Alt`, `Shift`, `Win`. Design (`theme`): `system`, `light` oder `dark`.

Darstellung (Hell/Dunkel/System), OCR-Sprache, Benachrichtigungen und Autostart lassen sich auch bequem im Einstellungsfenster (*Tray → Einstellungen …*) anpassen.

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
