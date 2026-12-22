#!/bin/sh
# Installiert RCommander ohne Root nur für den aktuellen Benutzer nach ~/.local.
# Aufruf im Projektordner (nach `cargo build --release`):  tools/install-user.sh
set -eu
cd "$(dirname "$0")/.."
[ -x target/release/rcommander ] || { echo "Erst 'cargo build --release' ausführen." >&2; exit 1; }
install -Dm0755 target/release/rcommander "$HOME/.local/bin/rcommander"
install -Dm0644 packaging/de.jurzel.rcommander.desktop "$HOME/.local/share/applications/de.jurzel.rcommander.desktop"
install -Dm0644 packaging/de.jurzel.rcommander.svg "$HOME/.local/share/icons/hicolor/scalable/apps/de.jurzel.rcommander.svg"
# Menü und Symbol-Cache auffrischen, soweit die Werkzeuge da sind (Fehler hier sind harmlos).
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
kbuildsycoca6 2>/dev/null || true
echo "Installiert nach ~/.local. Falls 'rcommander' nicht gefunden wird: ~/.local/bin in den PATH aufnehmen."
