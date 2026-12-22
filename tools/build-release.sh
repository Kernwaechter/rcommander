#!/bin/sh
# Baut alle Pakete und legt sie in dist/ ab (und kopiert sie nach website/downloads/):
#   deb, rpm, AppImage, USB-Version (portable .tar.gz/.zip), Quelltext-Archiv,
#   PKGBUILD für den AUR sowie – wenn das SDK installiert ist – ein Flatpak-Bundle.
# Aufruf im Projektordner:  tools/build-release.sh
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ARCH=$(uname -m)

echo "==> Binary (Container mit alter glibc)"
if command -v podman >/dev/null 2>&1; then
    tools/build-binary-container.sh
else
    echo "    WARNUNG: podman fehlt – Binary wird auf diesem Rechner gebaut und läuft nur auf Systemen mit gleich neuer glibc." >&2
    cargo build --release
fi

echo "==> deb";      tools/build-deb.sh
echo "==> rpm";      tools/build-rpm.sh
echo "==> portable + AppImage"; tools/build-portable.sh

DIST=dist
rm -rf "$DIST"
mkdir -p "$DIST/aur"

echo "==> Quelltext-Archiv"
SRC="rcommander-${VERSION}-src.tar.gz"
tar --transform "s,^,rcommander-${VERSION}/," -czf "$DIST/$SRC" \
    --exclude='packaging/*.deb' --exclude='packaging/*.rpm' --exclude='packaging/*.AppImage' \
    --exclude='packaging/*-install' --exclude='target' --exclude='crates/*/target' \
    Cargo.toml Cargo.lock README.md LICENSE src crates packaging tools build_local.sh

echo "==> PKGBUILD"
SHA=$(sha256sum "$DIST/$SRC" | cut -d' ' -f1)
sed -e "s/@VERSION@/${VERSION}/" -e "s/@SHA256@/${SHA}/" packaging/aur/PKGBUILD.in > "$DIST/aur/PKGBUILD"

echo "==> Flatpak"
if tools/build-flatpak.sh; then
    cp "target/rcommander-${VERSION}.flatpak" "$DIST/"
else
    echo "    (Flatpak übersprungen – SDK fehlt, Hinweis oben)"
fi

cp "target/rcommander_${VERSION}_"*.deb "$DIST/"
cp "target/rcommander-${VERSION}-1."*.rpm "$DIST/"
cp "target/RCommander-${VERSION}-${ARCH}.AppImage" "$DIST/rcommander-${VERSION}-${ARCH}.AppImage" 2>/dev/null || echo "    (AppImage fehlt)"
cp "target/RCommander-${VERSION}-linux-${ARCH}-portable.tar.gz" "$DIST/rcommander-${VERSION}-${ARCH}-usb-portable.tar.gz"
cp "target/RCommander-${VERSION}-linux-${ARCH}-portable.zip" "$DIST/rcommander-${VERSION}-${ARCH}-usb-portable.zip" 2>/dev/null || true

(cd "$DIST" && sha256sum *.deb *.rpm *.tar.gz *.zip *.AppImage *.flatpak 2>/dev/null > SHA256SUMS || true)

echo "==> Landing-Page"
python3 tools/gen-site.py
COFFEE=$(sed -n 's/^pub const COFFEE_URL: &str = "\(.*\)";/\1/p' src/about.rs)
sed -e "s|@VERSION@|${VERSION}|g" -e "s|@COFFEE@|${COFFEE}|g" website/index.template.html > website/index.html
mkdir -p website/downloads
find website/downloads -type f ! -name '.gitkeep' -delete
cp "$DIST"/*.* website/downloads/ 2>/dev/null || true
cp "$DIST/SHA256SUMS" website/downloads/
echo "Version ${VERSION}:"; ls -lh "$DIST"
