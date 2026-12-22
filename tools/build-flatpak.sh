#!/bin/sh
# Baut ein Flatpak-Bundle (target/rcommander-<version>.flatpak) aus dem Release-Binary.
# Voraussetzungen: flatpak-builder sowie Runtime und SDK org.freedesktop 25.08:
#   flatpak install flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
[ -x target/release/rcommander ] || { echo "Erst 'cargo build --release' ausführen." >&2; exit 1; }
command -v flatpak-builder >/dev/null || { echo "flatpak-builder fehlt." >&2; exit 1; }
if ! flatpak info org.freedesktop.Sdk//25.08 >/dev/null 2>&1; then
    echo "Das SDK org.freedesktop.Sdk//25.08 fehlt. Installation:" >&2
    echo "  flatpak install flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08" >&2
    exit 2
fi
rm -rf target/flatpak-build target/flatpak-repo
flatpak-builder --force-clean --disable-rofiles-fuse --repo=target/flatpak-repo target/flatpak-build packaging/flatpak/de.jurzel.rcommander.yml
flatpak build-bundle target/flatpak-repo "target/rcommander-${VERSION}.flatpak" de.jurzel.rcommander
echo "Fertig: target/rcommander-${VERSION}.flatpak"
