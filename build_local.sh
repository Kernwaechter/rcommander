#!/bin/sh
# Baut die portable USB-Variante von RCommander in einem Schritt:
#   1. cargo build --release
#   2. tools/build-portable.sh  (Ordner, .tar.gz, .zip und – falls appimagetool da ist – AppImage)
#   3. optional: den fertigen Ordner auf einen USB-Stick kopieren
#
# Aufruf:
#   ./build_local.sh                     nur bauen
#   ./build_local.sh --copy              danach auf den einzigen eingehängten USB-Stick kopieren
#   ./build_local.sh /run/media/…/STICK  danach in diesen Ordner kopieren
#
# Beim Kopieren bleibt ein vorhandener Ordner config/ auf dem Stick unangetastet,
# damit Einstellungen und Favoriten dort nicht überschrieben werden.
set -eu

cd "$(dirname "$0")"

TARGET_DIR=""
case "${1:-}" in
    "") ;;
    --copy)
        # Genau einen eingehängten Wechseldatenträger erwarten, sonst lieber nachfragen lassen.
        set -- $(ls -d /run/media/"${USER:-$(id -un)}"/*/ 2>/dev/null || true)
        if [ "$#" -eq 0 ]; then
            echo "Kein eingehängter USB-Stick unter /run/media/ gefunden." >&2
            exit 1
        elif [ "$#" -gt 1 ]; then
            echo "Mehrere Wechseldatenträger gefunden, bitte Ziel angeben:" >&2
            for d in "$@"; do echo "  $d" >&2; done
            exit 1
        fi
        TARGET_DIR="${1%/}"
        ;;
    -h|--help)
        sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
    *)
        TARGET_DIR="${1%/}"
        if [ ! -d "$TARGET_DIR" ]; then
            echo "Zielordner existiert nicht: $TARGET_DIR" >&2
            exit 1
        fi
        ;;
esac

echo "==> Baue Release …"
cargo build --release

echo "==> Erzeuge portable Version …"
tools/build-portable.sh

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
STAGE="target/RCommander-${VERSION}-portable"

if [ -n "$TARGET_DIR" ]; then
    DEST="$TARGET_DIR/RCommander"
    echo "==> Kopiere nach $DEST …"
    mkdir -p "$DEST"
    if command -v rsync >/dev/null 2>&1; then
        # FAT/exFAT kennt keine Unix-Rechte: Zeiten übernehmen, Rechte nicht; config/ wird nie angefasst.
        rsync -rt --no-perms --exclude=/config/ "$STAGE"/ "$DEST"/
    else
        for f in "$STAGE"/*; do
            [ "$(basename "$f")" = "config" ] && continue
            cp -r "$f" "$DEST"/
        done
    fi
    mkdir -p "$DEST/config"
    sync
    echo "Fertig. Auf dem Stick: $DEST"
    echo "Starten mit:  sh $DEST/RCommander.sh"
else
    echo
    echo "Fertig. Portabler Ordner: $STAGE"
    echo "Auf den Stick kopieren:   ./build_local.sh --copy"
fi
