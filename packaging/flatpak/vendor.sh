#!/bin/sh
# Packs every crate Encore builds from (crates.io and the rustypipe fork) into
# encore-<version>-vendor.tar.xz, for the Flatpak: Flathub builds without network. The archive
# holds vendor/ and vendor-config.toml, the lines that point cargo at it.
# Usage: packaging/flatpak/vendor.sh <version> <output folder>
set -eu
version=$1
out=$(realpath "$2")
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$root"
cargo vendor --locked --versioned-dirs "$work/vendor" \
    | sed "s|^directory = .*|directory = \"vendor\"|" > "$work/vendor-config.toml"
tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner --mtime='@0' \
    -cJf "$out/encore-$version-vendor.tar.xz" vendor vendor-config.toml
echo "$out/encore-$version-vendor.tar.xz"
