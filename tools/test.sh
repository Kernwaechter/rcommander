#!/bin/bash
# Headless-Test: Sway (Wayland) + RCommander mit Software-Renderer, Screenshot per grim.
# Aufruf: tools/test.sh <ausgabe.png> [wtype-Tasten...]
OUT=${1:-/tmp/ic.png}; shift
D=$(mktemp -d /tmp/ictest.XXXXXX); chmod 700 $D
echo 'output HEADLESS-1 resolution 1400x860
default_border none' > $D/sway.conf
export XDG_RUNTIME_DIR=$D
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c $D/sway.conf > $D/sway.log 2>&1 &
SW=$!
sleep 3
export WAYLAND_DISPLAY=$(ls $D | grep -m1 '^wayland-[0-9]*$')
unset DISPLAY
HOME=/home/claude/th LANG=de_DE.UTF-8 ICED_BACKEND=tiny-skia WINIT_UNIX_BACKEND=wayland \
  ${IC_BIN:-./target/debug/rcommander} $IC_ARGS > $D/app.log 2>&1 &
APP=$!
sleep 5
for k in "$@"; do
  case "$k" in
    text:*) wtype -s 900 "${k#text:}" ;;
    cs+*) wtype -s 900 -M ctrl -M shift -k "${k#cs+}" -m shift -m ctrl ;;
    ctrl+*) wtype -s 900 -M ctrl -k "${k#ctrl+}" -m ctrl ;;
    alt+*) wtype -s 900 -M alt -k "${k#alt+}" -m alt ;;
    *) wtype -s 900 -k "$k" ;;
  esac
done
sleep 2
grim $OUT
kill $APP $SW 2>/dev/null
grep -v "^$" $D/app.log | head -5
