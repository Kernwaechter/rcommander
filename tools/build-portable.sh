#!/bin/sh
# Baut eine portable USB-Stick-Version von RCommander (ohne Installation):
#   1. Fertiger Ordner:  target/RCommander-<version>-portable/  (direkt auf den USB-Stick kopieren)
#   2. ZIP-Archiv:       target/RCommander-<version>-linux-<arch>-portable.zip
#   3. TAR.GZ-Archiv:    target/RCommander-<version>-linux-<arch>-portable.tar.gz
#   4. AppImage:         target/RCommander-<version>-<arch>.AppImage (falls `appimagetool` installiert ist)
#
# Aufruf im Projektordner (nach `cargo build --release`):
#   tools/build-portable.sh
set -eu

cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ARCH=$(uname -m)
BIN="target/release/rcommander"

if [ ! -x "$BIN" ]; then
    echo "Release-Binary fehlt – bitte erst 'cargo build --release' ausführen." >&2
    exit 1
fi

PORTABLE_NAME="RCommander-${VERSION}-portable"
STAGE="target/${PORTABLE_NAME}"
rm -rf "$STAGE"
mkdir -p "$STAGE/config"

# Gestripptes Release-Binary (keine externen Bibliotheks-Abhängigkeiten außer glibc/libm/libgcc_s).
install -m 0755 "$BIN" "$STAGE/rcommander"
strip --strip-unneeded "$STAGE/rcommander" 2>/dev/null || true

# Programmsymbol und Marker-Datei: sorgt dafür, dass Einstellungen & Favoriten im Ordner `config/` bleiben.
install -m 0644 packaging/de.jurzel.rcommander.svg "$STAGE/icon.svg"
install -m 0644 LICENSE "$STAGE/LICENSE"
cat > "$STAGE/portable" <<'EOF'
Solange diese Datei (oder der Ordner config/) neben dem Binary liegt,
speichert RCommander Einstellungen und Favoriten portabel in ./config/
statt im Heimverzeichnis des Gastrechners.
EOF

# Starter-Skript: funktioniert auch auf FAT32/exFAT-USB-Sticks und bei noexec-Mounts.
cat > "$STAGE/RCommander.sh" <<'EOF'
#!/bin/sh
# Portabler Starter für RCommander (direkt vom USB-Stick, ohne Installation).
# Optionen:
#   ./RCommander.sh [ordner-links] [ordner-rechts]
#   ./RCommander.sh --software [ordner-links] [ordner-rechts]   (Software-Renderer ohne GPU)
set -eu

DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BIN="$DIR/rcommander"
export RCOMMANDER_PORTABLE=1
export RCOMMANDER_CONFIG_DIR="$DIR/config"

if [ "${1:-}" = "--software" ]; then
    export ICED_BACKEND=tiny-skia
    shift
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "Hinweis: RCommander benötigt eine Wayland-Sitzung (WAYLAND_DISPLAY ist nicht gesetzt)." >&2
fi

# Direkt starten, wenn das Medium Ausführung erlaubt; sonst über den System-Linker (für FAT32/exFAT/noexec).
if [ -x "$BIN" ] && "$BIN" --version >/dev/null 2>&1; then
    exec "$BIN" "$@"
fi
for LD in /lib64/ld-linux-x86-64.so.2 /lib/x86_64-linux-gnu/ld-linux-x86-64.so.2 /lib/ld-linux-x86-64.so.2 /lib/ld-linux-aarch64.so.1; do
    if [ -x "$LD" ]; then
        exec "$LD" "$BIN" "$@"
    fi
done
exec "$BIN" "$@"
EOF
chmod 0755 "$STAGE/RCommander.sh"

# Kurzanleitung direkt für den USB-Stick.
cat > "$STAGE/LIESMICH.txt" <<EOF
RCommander ${VERSION} – Portable USB-Version (Linux / Wayland)
==============================================================

Starten ohne Installation:
  - Auf Linux-Dateisystemen (ext4/btrfs/…):  ./rcommander  oder  ./RCommander.sh
  - Auf FAT32-/exFAT-USB-Sticks (noexec):    sh ./RCommander.sh
  - Ohne GPU / bei Grafikproblemen:          sh ./RCommander.sh --software

Portabler Modus:
  Durch die Datei 'portable' und den Ordner 'config/' werden deine
  Einstellungen (Look, Farben, Dichte) und Favoriten direkt auf dem
  USB-Stick unter ./config/ gespeichert – auf dem Gastrechner bleibt
  nichts zurück.

Wichtige Tastenkürzel:
  F1          Hilfe / alle Tastenkürzel
  Alt+F1 / F2 Laufwerke wählen (lokal, USB, Netz)
  Alt+S       Verzeichnisse synchronisieren (FreeFileSync-Ansicht)
  Strg+D      Darstellung (NC-Style, Breeze, Adwaita, Fluent)
  F3 / F4     Betrachter / Editor
  F5 / F6     Kopieren / Verschieben (inkl. „Nur ältere überschreiben“)
  F7 / F8     Neuer Ordner / Löschen (Papierkorb)
EOF

# Archive für einfaches Mitnehmen / Verteilen erstellen.
TAR_OUT="target/RCommander-${VERSION}-linux-${ARCH}-portable.tar.gz"
ZIP_OUT="target/RCommander-${VERSION}-linux-${ARCH}-portable.zip"
rm -f "$TAR_OUT" "$ZIP_OUT"
tar -C target -czf "$TAR_OUT" "$PORTABLE_NAME"
if command -v zip >/dev/null 2>&1; then
    (cd target && zip -qr "$(basename "$ZIP_OUT")" "$PORTABLE_NAME")
fi

echo "Portabler Ordner: $STAGE"
echo "TAR.GZ-Archiv:    $TAR_OUT"
[ -f "$ZIP_OUT" ] && echo "ZIP-Archiv:       $ZIP_OUT"

# Optionales AppImage bauen, wenn `appimagetool` verfügbar ist.
APPIMAGETOOL=$(command -v appimagetool 2>/dev/null || true)
if [ -z "$APPIMAGETOOL" ] && [ -x "$HOME/.local/bin/appimagetool" ]; then
    APPIMAGETOOL="$HOME/.local/bin/appimagetool"
fi
if [ -n "$APPIMAGETOOL" ]; then
    APPDIR="target/RCommander.AppDir"
    APPIMAGE_OUT="target/RCommander-${VERSION}-${ARCH}.AppImage"
    rm -rf "$APPDIR" "$APPIMAGE_OUT"
    mkdir -p "$APPDIR/usr/bin"
    install -m 0755 "$STAGE/rcommander" "$APPDIR/usr/bin/rcommander"
    install -m 0644 packaging/de.jurzel.rcommander.desktop "$APPDIR/de.jurzel.rcommander.desktop"
    install -m 0644 packaging/de.jurzel.rcommander.svg "$APPDIR/de.jurzel.rcommander.svg"
    ln -sf de.jurzel.rcommander.svg "$APPDIR/.DirIcon"
    cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec "$HERE/usr/bin/rcommander" "$@"
EOF
    chmod 0755 "$APPDIR/AppRun"
    if ARCH="$ARCH" "$APPIMAGETOOL" --appimage-extract-and-run "$APPDIR" "$APPIMAGE_OUT" >/dev/null 2>&1 \
        || ARCH="$ARCH" "$APPIMAGETOOL" "$APPDIR" "$APPIMAGE_OUT" >/dev/null 2>&1; then
        echo "AppImage:         $APPIMAGE_OUT"
    else
        echo "Hinweis: AppImage konnte in dieser Umgebung nicht erstellt werden (portabler Ordner + Archive sind fertig)." >&2
    fi
    rm -rf "$APPDIR"
fi
