#!/bin/sh
# Erzeugt die Bildschirmfotos für die Landing-Page (website/img/*.png) mit Demo-Daten:
# startet ein verschachteltes KWin (virtuell, ohne dein echtes Fenster zu berühren),
# darin RCommander mit dem Feature "screenshots", das nacheinander mehrere Ansichten fotografiert.
# Voraussetzungen: kwin_wayland, ImageMagick (convert), ffmpeg.
set -eu
cd "$(dirname "$0")/.."
OUT=website/img
DEMO=${DEMO:-/tmp/rc-demo}
[ -d "$DEMO/home/Projekte" ] || { echo "Demo-Daten fehlen in $DEMO ." >&2; exit 1; }
mkdir -p "$OUT"
cargo build --features screenshots --target-dir target/shots

SOCK=wayland-shots
kwin_wayland --virtual --width 1500 --height 940 --socket "$SOCK" --no-lockscreen --no-global-shortcuts >/dev/null 2>&1 &
KWIN=$!
trap 'kill $KWIN 2>/dev/null || true' EXIT
sleep 4

cp target/shots/debug/rcommander "$DEMO/rcommander-shots"
run() { # name look modus sprache
    [ -z "${ONLY:-}" ] || [ "$ONLY" = "$1" ] || return 0
    CFG=$(mktemp -d)
    touch "$CFG/voraussetzungen-geprueft"
    printf 'look=%s\nmodus=%s\nakzent=auto\ndichte=normal\nsprache=%s\n' "$2" "$3" "$4" > "$CFG/darstellung.conf"
    # Eigener Mount-Namespace: /home und /run/media sind dort leer bzw. gehören der Demo ("anna"),
    # damit weder echter Benutzername noch echte USB-Sticks auf den Bildern landen.
    WAYLAND_DISPLAY=$SOCK ICED_BACKEND=tiny-skia RCOMMANDER_CONFIG_DIR="$CFG" RCOMMANDER_SHOTS="$OUT" \
    RCOMMANDER_SHOTS_PREFIX="$1-" DEMO="$DEMO" \
    unshare -rm sh -c '
        mount -t tmpfs none /run/media 2>/dev/null
        mount -t tmpfs none /home && mkdir /home/anna && cp -a "$DEMO/home/." /home/anna/
        export HOME=/home/anna XDG_CONFIG_HOME=/home/anna/.config RCOMMANDER_DEMO=/home/anna
        exec "$DEMO/rcommander-shots" /home/anna/Projekte/wetterstation /home/anna/Backup/wetterstation' >/dev/null 2>&1 || true
    rm -rf "$CFG"
}
run dunkel breeze dunkel de
run hell adwaita hell de
run en-dunkel breeze dunkel en
run en-hell adwaita hell en
ls -l "$OUT"
