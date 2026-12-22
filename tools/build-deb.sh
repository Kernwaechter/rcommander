#!/bin/sh
# Baut aus dem Release-Binary ein Debian-Paket (rcommander_<version>_<arch>.deb).
# Aufruf im Projektordner:  MAINTAINER="Name <mail@domain>" tools/build-deb.sh
# Voraussetzung: `cargo build --release` ist gelaufen, dpkg-deb ist installiert.
set -eu

cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ARCH=$(dpkg --print-architecture 2>/dev/null || echo amd64)
BIN=target/release/rcommander
[ -x "$BIN" ] || { echo "Erst 'cargo build --release' ausführen." >&2; exit 1; }

# Frisches Staging-Verzeichnis (feste Unterordner unter target/, keine Variablen-Löschung).
STAGE=target/deb-stage
rm -rf target/deb-stage
mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications" "$STAGE/usr/share/metainfo" \
         "$STAGE/usr/share/icons/hicolor/scalable/apps" "$STAGE/usr/share/doc/rcommander"

install -m 0755 "$BIN" "$STAGE/usr/bin/rcommander"
strip --strip-unneeded "$STAGE/usr/bin/rcommander" 2>/dev/null || true
install -m 0644 packaging/de.jurzel.rcommander.desktop "$STAGE/usr/share/applications/"
install -m 0644 packaging/de.jurzel.rcommander.metainfo.xml "$STAGE/usr/share/metainfo/"
install -m 0644 packaging/de.jurzel.rcommander.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/"
install -m 0644 README.md "$STAGE/usr/share/doc/rcommander/README.md"
install -m 0644 LICENSE "$STAGE/usr/share/doc/rcommander/LICENSE"

cat > "$STAGE/usr/share/doc/rcommander/copyright" <<COPY
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: RCommander
Source: https://rust-werkstatt.de

Files: *
Copyright: 2026 Volker Dähn / JURZEL
License: GPL-3+
 Dieses Programm ist freie Software: Sie können es unter den Bedingungen der
 GNU General Public License, Version 3 oder (nach Ihrer Wahl) jeder späteren
 Version, weitergeben und/oder ändern.
 .
 Den vollständigen Lizenztext finden Sie unter /usr/share/common-licenses/GPL-3.
COPY

# Installierte Größe in KiB für das Control-File.
MAINTAINER="${MAINTAINER:-Volker Dähn <bitte-anpassen@example.invalid>}"
SIZE=$(du -sk "$STAGE/usr" | cut -f1)

cat > "$STAGE/DEBIAN/control" <<CTRL
Package: rcommander
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Installed-Size: $SIZE
Maintainer: $MAINTAINER
Depends: libc6 (>= 2.34), libwayland-client0, libxkbcommon0
Recommends: libvulkan1 | libegl1, xdg-utils, gvfs, gvfs-backends, gvfs-fuse
Suggests: kate | kwrite | gedit
Homepage: https://rust-werkstatt.de
Description: Modern two-pane file manager for Wayland
 RCommander is a fast two-pane file manager written in Rust (iced), in the
 tradition of the classic commanders. English and German interface.
 .
 Tabs, search, multi-rename, trash, folder comparison and synchronisation,
 file diff, converter (ffmpeg), viewer with syntax highlighting, ZIP/TAR.GZ,
 permissions and SFTP/FTP/SMB/WebDAV drives via GVfs. Wayland only.
CTRL

find "$STAGE" -type d -exec chmod 0755 {} +
OUT="target/rcommander_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
echo "Fertig: $OUT"
