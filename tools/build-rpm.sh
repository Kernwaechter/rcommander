#!/bin/sh
# Baut aus dem Release-Binary ein RPM (target/rcommander-<version>-1.<arch>.rpm).
# Voraussetzung: `cargo build --release` ist gelaufen, rpmbuild ist installiert.
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ROOT=$(pwd)
BIN="$ROOT/target/release/rcommander"
[ -x "$BIN" ] || { echo "Erst 'cargo build --release' ausführen." >&2; exit 1; }
TOP="$ROOT/target/rpmbuild"
rm -rf "$TOP"
mkdir -p "$TOP/BUILD" "$TOP/RPMS" "$TOP/SRPMS" "$TOP/SOURCES" "$TOP/SPECS"
rpmbuild -bb "$ROOT/packaging/rcommander.spec" \
    --define "_topdir $TOP" \
    --define "_version $VERSION" \
    --define "_binary $BIN" \
    --define "_pkgdir $ROOT/packaging" >/dev/null
RPM=$(find "$TOP/RPMS" -name '*.rpm' | head -n1)
cp "$RPM" target/
echo "Fertig: target/$(basename "$RPM")"
