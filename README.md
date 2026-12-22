# RCommander

Moderner Zwei-Panel-Dateimanager in Rust mit **iced 0.14**, nur **Wayland** (kein X11), GPL-3.0-or-later.
Optik und Aufbau am SpeedCommander orientiert: Menü- und Werkzeugleiste, je Panel Ortsleiste, Tabs,
Adresszeile mit Brotkrumen, dichte Liste (Name, Erw., Größe, Datum, Attr), Statuszeile je Panel,
Kommandozeile, Funktionstastenleiste, Statusleiste. Hell und dunkel (Strg+T).

## Bedienung
Pfeile/Pos1/Ende/Bild · Enter öffnet · Rücktaste oder Alt+Hoch eine Ebene hoch · Tab wechselt das Panel ·
Alt+F1 / Alt+F2 Laufwerk links / rechts (lokale Platten, USB-Datenträger, Netzlaufwerke) ·
Leertaste/Einfg markiert · Strg+A alles · Esc Markierung aufheben · Strg+L Pfad tippen ·
Strg+H Versteckte · Alt+O Ordner ins andere Panel · Strg+T Hell/Dunkel.

## Stand
Design, Navigation und Dateioperationen fertig:
F3 Anzeigen (xdg-open) · F5 Kopieren · F6 Verschieben · F7 Neuer Ordner · F8 Löschen (Papierkorb nach
Freedesktop-Standard oder endgültig) · F2/Umschalt+F6 Umbenennen. Mit Rückfrage, Konfliktabfrage
(alles überschreiben / nichts überschreiben / nur ältere Dateien überschreiben), Fortschrittsbalken und Abbruch. Ordner lassen sich nicht in sich selbst kopieren.
Noch ohne Funktion: F4 Bearbeiten, Menüs, Tabs, Kommandozeile, Suche.

Start mit Ordnern: `rcommander [links] [rechts]`.

## Bauen und testen
    cargo run --release
    tools/test.sh bild.png Down space Tab     # Headless unter Sway, Screenshot per grim


## Darstellung (Meilenstein 3)

Der Look ist wählbar über das Palette-Symbol in der Werkzeugleiste oder `Strg+D`:
Klassisch (NC-Style), Breeze (KDE Plasma), Adwaita (GNOME), Fluent (Windows 11),
dazu Hell/Dunkel/System, Akzentfarbe und Zeilendichte. Die Wahl gilt sofort und wird in
`~/.config/rcommander/darstellung.conf` gespeichert. Grundlage ist der Crate
`crates/iced-stilwahl` (Farben, Metriken, Widget-Stile und Dialog-Knopfreihenfolge je Look).

## Befehlszeile und F4 (Meilenstein 4)

Jede druckbare Taste (ohne Strg/Alt) startet die Befehlszeile unten; Enter führt den Befehl per
`sh -c` im Ordner des aktiven Panels aus und zeigt die Ausgabe in einem Dialog, Escape verwirft.
F4 öffnet die aktuelle Datei im ersten gefundenen Editor (kate, kwrite, gnome-text-editor,
gedit, mousepad, sonst xdg-open).

## Tabs (Meilenstein 5)

Jedes Panel hat eigene Tabs (Ordner, Cursor und Sortierung je Tab). `Strg+T` neuer Tab als Kopie
des aktuellen, `Strg+W` schließen, `Strg+Tab` nächster Tab, oder per Maus (Plus, Kreuz am aktiven Tab).
Hell/Dunkel umschalten jetzt über `Strg+Shift+T` bzw. den Darstellungsdialog (`Strg+D`).

## Suche (Meilenstein 6)

`Alt+F7` oder die Lupe in der Werkzeugleiste: Namensmuster (`*`, `?`, ohne Joker „enthält“, Groß-/Kleinschreibung
egal) und optional ein Text im Dateiinhalt (Binärdateien und Dateien über 20 MiB werden übersprungen).
Die Suche läuft rekursiv im Hintergrund, folgt keinen Ordner-Symlinks und stoppt bei 2000 Treffern.
Ein Klick auf einen Treffer springt im aktiven Panel zur Datei.

## Mehrfach-Umbenennen (Meilenstein 7)

Mehrere Dateien markieren (Leertaste) und `F2`/`Shift+F6`, oder `Strg+M` für die aktuelle Auswahl.
Maske mit `[N]` (Name), `[E]` (Endung mit Punkt) und `[C]` (Zähler, Startwert und Stellen einstellbar),
dazu Suchen/Ersetzen und klein/GROSS. Die Vorschau (alt → neu) aktualisiert sich live; Konflikte
(doppelte oder bereits vorhandene Namen) erscheinen rot und sperren den Knopf. Umbenannt wird in zwei
Phasen, daher gehen auch Vertauschungen (a↔b).

## Menüs und Hilfe (Meilenstein 8)

Alle sieben Menüs der Menüleiste sind belegt (Datei, Bearbeiten, Markieren, Befehle, Ansicht,
Einstellungen, Hilfe). Mausklick klappt sie auf, Klick daneben oder jede Taste schließt sie;
`F10` öffnet das erste Menü, `F1` die Tastenkürzel-Übersicht. Neu: Pfad/Name in die
Zwischenablage kopieren, Markierung umkehren.

## Betrachter (Meilenstein 9)

`F3` auf einer Datei öffnet den internen Betrachter: Text (UTF-8, Tabs aufgelöst), Bilder (png, jpg, gif,
bmp, webp), SVG und für alles Binäre ein Hex-Dump. Gelesen wird nur der Anfang (Text 512 KiB, Hex 64 KiB).
Text und Hex erscheinen in festen 31-Zeilen-Fenstern; scrollen per Mausrad, Pfeil hoch/runter,
Bild hoch/runter, Pos1/Ende. Esc oder Enter schließt, „Extern öffnen“ startet das Standardprogramm,
„Bearbeiten (F4)“ den Editor. Enter in der Dateiliste öffnet weiterhin extern.

## Favoriten und Verlauf (Meilenstein 10)

**Verlauf** je Panel (100 Einträge, wie im Browser: ein neuer Ordner nach einem Zurück verwirft das „Vor“):
`Alt+←` zurück, `Alt+→` vor, `Alt+↓` Verlaufsliste; dazu Pfeil-Knöpfe und Uhr-Symbol in der Werkzeugleiste.
Ein Tab-Wechsel zählt als Besuch.

**Favoriten** (`Strg+B` verwalten, `Strg+Shift+B` aktuellen Ordner hinzufügen, Menü „Favoriten“): erscheinen
als Stern-Chips in der Orte-Leiste beider Panels und werden in `~/.config/rcommander/favoriten.txt`
(ein Pfad pro Zeile, `#` = Kommentar) gespeichert – von Hand editierbar.

## Papierkorb, Vergleich, Cursor (Meilenstein 11)

**Papierkorb** (`Strg+Shift+Entf` oder Menü Befehle): zeigt den Freedesktop-Papierkorb (neueste zuerst, mit
ursprünglichem Ordner und Löschzeit). Klick wählt aus (Taste `A` alle), „Wiederherstellen“ (Enter) legt die Dateien
an den alten Ort zurück, „Endgültig löschen“ entfernt die Auswahl, „Papierkorb leeren“ verlangt einen zweiten Klick.

**Verzeichnisse vergleichen** (`Strg+K`, Menü Markieren): markiert in beiden Panels, was nur auf einer Seite existiert,
bei Dateien die jeweils neuere Version (bei gleicher Zeit und anderer Größe beide). Ordner gelten als gleich, wenn
sie auf beiden Seiten existieren. Danach wirken F5/F6/F8 auf die Markierung.

**Verzeichnisse synchronisieren** (`Alt+S`, Werkzeugleiste oder Menü Befehle): vergleicht beide Panels rekursiv
inklusive aller Unterverzeichnisse und zeigt eine übersichtliche Vorschau. Unterstützt bidirektionales Angleichen
(beide Seiten erhalten identische Inhalte inkl. leerer Unterordner) sowie Spiegelung Links → Rechts und Rechts → Links
(optional mit Papierkorb-Löschung überzähliger Ziele). Einzelne Einträge lassen sich vor dem Start per Klick auf den
Richtungspfeil umschalten.

Beim Spiegeln wird nur kopiert, was auf dem Ziel fehlt oder dort älter ist; neuere Ziel-Dateien bleiben unberührt.
Was nur auf dem Ziel liegt, kommt (Option) in den Papierkorb. Weitere Funktionen des Dialogs:

- **Ausschließen:** Fertig-Muster per Klick (Rust `target/` – nur neben einer `Cargo.toml` –, `node_modules/`, `.git/`)
  und freie Muster (`*.tmp, build/, /dist, src/gen`). Ausgeschlossenes wird weder gelesen noch kopiert noch gelöscht.
- **Gründlich:** vergleicht auch bei gleicher Größe und Zeit den Inhalt (findet stille Beschädigungen).
- **Kategorie-Chips:** nur eingeschaltete Kategorien werden angezeigt *und* synchronisiert; „Beim Start:“ zeigt genau,
  was passiert (Dateien/Ordner, Richtung, Papierkorb).
- **Bestätigung** vor dem Start bei Löschungen oder mehr als 500 Änderungen.
- **Merken:** Modus, Löschoption, Ausschlüsse usw. werden pro Ordnerpaar in `~/.config/rcommander/sync-profile.txt` gespeichert.
- **Plan speichern** schreibt den Plan als Text nach `~/.local/state/rcommander/`; **Verlauf** zeigt die letzten Läufe.

**Betrachter (F3):** Quelltext erscheint farbig, sobald die Sprache bekannt ist (Rust, Python, C/C++, JavaScript, Shell,
TOML, YAML, JSON, HTML/CSS, Markdown u. v. m. – erkannt an Endung oder Dateiname wie `Makefile`); die Farben passen sich
dem Look an und werden bei schwachem Kontrast korrigiert. Gefärbt werden die ersten 6000 Zeilen. Bei Markdown-Dateien (`.md`)
zeigt der Betrachter zuerst die formatierte Darstellung (Überschriften, Listen, Tabellen, Code-Blöcke, Links); mit den
Knöpfen „Formatiert“ / „Quelltext“ oder der Taste `M` bzw. `Tab` schaltest du um. Links öffnen nur für http(s) und mailto.

**Konvertieren** (`Alt+F6` oder Datei → „Konvertieren …“): wandelt die markierten Dateien mit `ffmpeg` um – Audio
(MP3, FLAC, M4A/AAC, OGG, Opus, WAV), Bilder (JPG, PNG, WebP) und Video (MP4/H.264, WebM/VP9, MKV umpacken, nur Ton als
MP3). Drei Qualitätsstufen (die höchste ist „kaum Verlust“, z. B. MP3 VBR V0), Tags und Titelbild bleiben erhalten.
Das Ergebnis liegt neben dem Original oder in einem frei wählbaren Ordner; das Original wird behalten oder nach
erfolgreicher Umwandlung in den Papierkorb verschoben (bei Fehlern nie). Vorhandene Zieldateien werden nie überschrieben.
Der Dialog warnt, wenn eine verlustbehaftete Quelle (z. B. AAC) erneut verlustbehaftet kodiert wird. Die Aufträge laufen
in der Warteschlange mit Prozentanzeige, Pause und Abbrechen. Voraussetzung: `ffmpeg` (und für den Hinweis `ffprobe`).

**Kopieren/Verschieben/Löschen** laufen im Fortschrittsdialog mit **Pause**, **Abbrechen** und **Im Hintergrund**.
Weitere Operationen während eines Laufs kommen in eine Warteschlange; eine Leiste über der Statusleiste zeigt Stand,
Pause/Abbrechen und die Zahl der wartenden Aufträge.

**Ortsleiste:** zeigt eingehängte USB-Sticks (mit Auswerfen-Knopf) und gemerkte Netzlaufwerke (Klick verbindet).
Neu eingesteckte oder abgezogene Laufwerke werden automatisch erkannt.

**Zurück/Vor** setzt den Cursor auf den Ordner, aus dem man kam.

## Meilenstein 12: Rechte und Netzlaufwerke

**Rechte ändern** (`Alt+Enter` oder Datei → „Rechte ändern …“): 3×3-Raster für Lesen/Schreiben/Ausführen
(Besitzer, Gruppe, Andere), dazu SetUID, SetGID und Sticky, oben live die Oktalzahl und die
`rwxr-xr-x`-Schreibweise. Besitzer und Gruppe als Name oder Nummer. Bei Ordnern optional rekursiv.
Geändert wird nur, was du anfasst – bei mehreren markierten Dateien mit unterschiedlichen Rechten
werden die also nicht ungewollt vereinheitlicht. Besitzerwechsel geht systembedingt nur als root.

**Netzwerk-Laufwerke** (`Strg+N`, Globus in der Werkzeugleiste, Befehle → „Netzwerk-Laufwerke …“):
SFTP, FTP, SMB und WebDAV. Statt eines eigenen Protokoll-Stacks nutzt der Commander GIO/GVfs
(`gio mount`); die Freigaben erscheinen als normale Ordner unter `/run/user/<uid>/gvfs/`, also
funktioniert alles andere im Programm (Kopieren, Suchen, Viewer …) ohne Sonderfälle. Rückfragen
von `gio` (Passwort, Domäne, SSH-Host-Key) beantwortet der Dialog selbst; nach 40 s wird abgebrochen.
Im Dialog stehen auch bereits verbundene Laufwerke (GVfs, NFS, CIFS, SSHFS, rclone) zum Anspringen
und – bei GVfs – zum Trennen.

Voraussetzung unter Fedora: `sudo dnf install gvfs gvfs-smb gvfs-fuse gvfs-nfs`.
Passwörter werden nicht gespeichert.

## Meilenstein 13: Archive, Datei-Vergleich, Paket

**Archive:** `Alt+F5` packt die Auswahl (oder den Cursor) als ZIP oder TAR.GZ in den Ordner des
anderen Panels; Name und Format im Dialog wählbar. `Alt+F9` entpackt das Archiv unter dem Cursor
(ZIP, TAR.GZ, TGZ, TAR) in einen **neuen Unterordner** des anderen Panels – vorhandene Dateien
bleiben unangetastet, bei Namensgleichheit gibt es `name (2)`. Vorhandene Archive werden beim Packen
nie überschrieben, Einträge mit `..` im Pfad (Zip-Slip) werden beim Entpacken ignoriert.

**Datei-Vergleich:** `Strg+Shift+K` vergleicht zwei markierte Dateien im aktiven Panel, sonst die
Cursor-Dateien links und rechts. Zwei Spalten mit Zeilennummern, Änderungen gelb, neue Zeilen grün,
entfernte rot. `N`/`P` springen zum nächsten/vorigen Unterschied. Nur Text bis 2 MiB.

**Release und Paket für Debian/KDE:**

    cargo build --release
    MAINTAINER="Name <mail@domain>" tools/build-deb.sh   # → target/rcommander_1.0.0_amd64.deb
    sudo apt install ./target/rcommander_1.0.0_amd64.deb
    tools/install-user.sh                                 # alternativ: ohne Root nach ~/.local
    tools/build-portable.sh                               # portabler USB-Stick-Ordner, .zip, .tar.gz (+ AppImage)

**Portabler USB-Stick-Modus:** Liegt neben dem Programm eine Datei `portable` oder ein Ordner `config/` (wie von
`tools/build-portable.sh` erzeugt), speichert RCommander Darstellung und Favoriten direkt im Ordner `config/` auf dem
USB-Stick statt in `~/.config/rcommander/`. Über `sh ./RCommander.sh` startet er auch auf FAT32/exFAT-Sticks mit
`noexec`-Mount (und mit `--software` ohne GPU). Bei einem AppImage genügt ein Ordner `<Name>.AppImage.config` oder eine
Datei `portable` neben dem AppImage.

Das Paket enthält Programm, `.desktop`-Eintrag (Kategorie Dateimanager, öffnet Ordner), Symbol
und Lizenzhinweis. `StartupWMClass` entspricht der Wayland-App-ID, damit Plasma Symbol und
Fenster zusammenführt. Empfohlen werden gvfs, gvfs-backends und gvfs-fuse für die Netzlaufwerke.

## Release, Landing-Page und Bildschirmfotos

- `tools/build-release.sh` – baut deb, rpm, AppImage, USB-Version, Quelltext-Archiv, PKGBUILD (und Flatpak, wenn das SDK da ist) nach `dist/` und `website/downloads/`.
- `website/` – Landing-Page (DE/EN). `website/page.tpl` ist die Vorlage, `python3 tools/gen-site.py` erzeugt daraus `index.template.html`; `build-release.sh` setzt Version und Kaffee-Link ein (`src/about.rs`).
- `tools/make-screenshots.sh` – fotografiert die App mit Demo-Daten (verschachteltes KWin, Cargo-Feature `screenshots`) nach `website/img/`. Die Demo-Daten erzeugt `tools/make-demo-data.sh` (nach `/tmp/rc-demo`).
