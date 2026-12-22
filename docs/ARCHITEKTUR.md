# Architektur von RCommander

Überblick für alle, die am Quelltext arbeiten. Die API-Dokumentation der einzelnen
Funktionen erzeugt `cargo doc --no-deps --open` (alle Module haben Kopfkommentare `//!`).

## Aufbau auf einen Blick

```
src/main.rs         Anwendung: Zustand (App), Nachrichten (Message), update(), view()
src/look.rs         Looks und Einstellungen (darstellung.conf), Konfigurationsordner
src/theme.rs        Palette (Farben/Maße) aus dem gewählten Design
src/i18n.rs         Sprache DE/EN, Übersetzen beim Anzeigen
src/i18n_en.rs      Tabelle deutscher → englischer Texte
src/fsops.rs        Ordner einlesen, sortieren, Größen/Datum formatieren
src/ops.rs          Kopieren, Verschieben, Löschen (Jobs mit Fortschritt, Pause, Abbruch)
src/archive.rs      ZIP / TAR.GZ packen und entpacken
src/convert.rs      Konvertieren über ffmpeg (Audio, Bild, Video)
src/sync.rs         Verzeichnisse vergleichen und abgleichen
src/syncprofile.rs  Ausschlussmuster, Profile je Ordnerpaar, Verlauf, Plan-Export
src/compare.rs      Einfacher Verzeichnisvergleich der beiden Panels
src/diff.rs         Zeilenweiser Dateivergleich
src/search.rs       Dateisuche (Name, Inhalt)
src/multirename.rs  Mehrfach-Umbenennen (Maske, Suchen/Ersetzen, Zähler)
src/perms.rs        chmod/chown ohne Oberfläche
src/viewer.rs       Betrachter: Text, Syntax-Farben, Markdown-Erkennung
src/drives.rs       Laufwerke, USB-Sticks, /proc/mounts-Signatur
src/netmount.rs     Netzlaufwerke über GIO/GVfs (SFTP, SMB, FTP, WebDAV)
src/netfav.rs       Gemerkte Netzverbindungen (ohne Passwort)
src/fav.rs          Favoriten
src/deps.rs         Systemvoraussetzungen, Distribution, Installationsbefehle
src/icons.rs        Eingebettete SVG-Symbole
src/about.rs        Links (Kaffee, Webseite)
crates/iced-stilwahl/   Eigenes Crate: Desktop-Stile (Breeze, Adwaita, Fluent), Widget-Styles
```

## Das Grundmuster (Elm-Architektur von iced)

1. **Zustand**: `struct App` hält beide Panels, das offene Dialogfenster (`Option<Dialog>`),
   Einstellungen, laufende Jobs usw.
2. **Nachrichten**: `enum Message` beschreibt alles, was passieren kann (Tastendruck,
   Klick, fertiger Hintergrundauftrag …).
3. **`App::update`** verarbeitet eine Nachricht, ändert den Zustand und gibt optional
   eine `Task` zurück (Arbeit im Hintergrund, deren Ergebnis wieder als `Message` kommt).
4. **`App::view`** baut aus dem Zustand die Oberfläche neu auf. Es gibt keinen
   versteckten Oberflächenzustand: Was zu sehen ist, steht im `App`.
5. **`App::subscription`** liefert dauerhafte Ereignisquellen: Tastatur, ein
   Zwei-Sekunden-Takt für Laufwerksänderungen und – solange etwas läuft – ein
   schneller Takt für Fortschrittsanzeigen.

Dialoge sind Varianten von `enum Dialog` (Kopieren, Löschen, Synchronisieren,
Konvertieren, Betrachter, Hilfe …). `dialog_content()` zeichnet den passenden
Inhalt; Tastenkürzel im Dialog behandelt `App::update` bei `Message::Key`.

## Hintergrundaufträge („Jobs“)

Kopieren, Verschieben, Löschen, Packen und Konvertieren laufen als `ops::Job` in einem
eigenen Thread (`Task::stream`):

- **Fortschritt**: `ops::Progress` (Dateien/Bytes, optional `fraction`) kommt als
  `Message::JobProgress`.
- **Abbruch und Pause** sind `AtomicBool`-Flags, die der Job zwischen Dateien prüft
  (bei ffmpeg zusätzlich über Signale `STOP`/`CONT`).
- **Warteschlange**: weitere Aufträge landen in `job_queue` und starten nacheinander.
- Die Leiste über der Statuszeile (`job_strip`) zeigt den laufenden Job mit Knöpfen.

## Synchronisieren

`sync::scan_with_counts` liest beide Bäume parallel, vergleicht Größe und Zeit (optional
Inhalt) und erzeugt einen Plan aus `Entry`-Zeilen mit einer Aktion je Zeile. Die Oberfläche
filtert nach Kategorien, `sync::plan_for_run` lässt ausgeblendete Kategorien weg, und
`ops` führt den Rest aus. Spiegeln kopiert nur Fehlendes oder Älteres, löscht optional
Überzähliges in den Papierkorb. Profile, Ausschlüsse und Verlauf stehen in
`syncprofile.rs`.

## Sprache (i18n)

Quelltexte bleiben deutsch. Beim **Anzeigen** wird übersetzt (`i18n::tr`, im Crate
`iced-stilwahl` über `set_uebersetzer`):

1. exakter Treffer in `i18n_en::EN`,
2. Muster für formatierte Texte (`{}` im Schlüssel; „12 von 40“),
3. Tastennamen (Strg → Ctrl).

Nutzerdaten (Dateinamen, Pfade, Dateiinhalte) laufen durch `tu()`, `beschreibung_roh()`
usw. und werden nie übersetzt. Fehlt ein Text in der Tabelle, bleibt er deutsch.
Neue Anzeigetexte: deutschen Text als Schlüssel samt Übersetzung in `i18n_en.rs`
eintragen (gleiche Anzahl `{}`; der Test `tabelle_hat_keine_doppelten_schluessel`
prüft das).

## Dateien und Speicherorte

Der Konfigurationsordner kommt aus `look::config_dir()`: `RCOMMANDER_CONFIG_DIR`, sonst
portabel neben dem Programm (Marker `portable` oder Ordner `config/`), sonst
`~/.config/rcommander`.

| Datei | Inhalt |
|---|---|
| `darstellung.conf` | Look, Hell/Dunkel, Akzent, Dichte, Sprache |
| `favoriten.txt` | Favoriten |
| `netzlaufwerke.txt` | gemerkte Verbindungen (ohne Passwort) |
| `sync-profile.txt` | Sync-Einstellungen je Ordnerpaar |
| `sync-verlauf.txt` | Verlauf der Sync-Läufe (im Zustandsordner) |
| `voraussetzungen-geprueft` | Marker: Erststart-Prüfung ist gelaufen |

## Externe Programme

RCommander startet sie nur bei Bedarf und prüft vorher über `deps` / `App::require`,
ob sie da sind: `ffmpeg`/`ffprobe` (Konvertieren), `gio` (Netzlaufwerke),
`udisksctl` (Auswerfen), `xdg-open` (Standardprogramm, Links), ein Terminal-Emulator.
Fehlt eines, erklärt ein Dialog, wie es sich installieren lässt.

## Tests

`cargo test` (rund 80 Tests): reine Logik ohne Oberfläche (Sync-Regeln, Archive, Rechte,
Konvertierung mit echtem ffmpeg, Übersetzung). Die Oberfläche selbst wird nicht
automatisch getestet; für Bildschirmfotos siehe unten.

## Bauen und Verteilen

| Ziel | Befehl |
|---|---|
| Entwicklung | `cargo run`, `cargo test` |
| Alle Pakete | `tools/build-release.sh` (Binary im Container mit alter glibc, siehe `how-to-use-a-conainer.md`) |
| Einzelne Pakete | `tools/build-deb.sh`, `build-rpm.sh`, `build-portable.sh`, `build-flatpak.sh` |
| USB-Version auf einen Stick | `./build_local.sh [--copy]` |
| Landing-Page | `python3 tools/gen-site.py` (Vorlage `website/page.tpl`) |
| Bildschirmfotos | `tools/make-demo-data.sh`, dann `tools/make-screenshots.sh` (Feature `screenshots`) |

## Konventionen

- Bezeichner und Kommentare sind überwiegend deutsch, so wie die Oberfläche.
- Logik gehört in die Module, die Oberfläche in `main.rs`; Module bleiben ohne iced
  testbar (Ausnahmen: `theme`, `icons`, `viewer` für Farben/Darstellung).
- Fehler an der Oberfläche sind Texte (`Result<_, String>`), damit sie direkt anzeigbar
  sind; die Anzeige übersetzt sie.
- Nichts Gefährliches ohne Vorschau oder Bestätigung: Löschen geht standardmäßig in den
  Papierkorb, Konvertieren überschreibt nie, Sync zeigt vor dem Ausführen den Plan.
