#!/bin/sh
# Baut das Release-Binary in einem Ubuntu-22.04-Container (alte glibc → läuft auf allen
# gängigen Distributionen) und legt es nach target/release/rcommander.
# Voraussetzung: podman.
set -eu
cd "$(dirname "$0")/.."
command -v podman >/dev/null || { echo "podman fehlt (sudo apt install podman)." >&2; exit 1; }
IMAGE=rcommander-build:22.04
podman build -q -t "$IMAGE" -f packaging/container/Containerfile packaging/container >/dev/null
mkdir -p target/container target/release
# Cargo-Cache bleibt in Volumes, damit der zweite Lauf schnell ist.
podman run --rm -v "$PWD":/src:Z -v rc-cargo-registry:/opt/cargo/registry -e CARGO_TARGET_DIR=/src/target/container \
    "$IMAGE" cargo build --release
cp target/container/release/rcommander target/release/rcommander
MAXV=$(objdump -T target/release/rcommander | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)
echo "Binary gebaut, höchste benötigte glibc: $MAXV"
