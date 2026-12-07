#!/bin/sh
# Prints the Flatpak manifest for a published release: the tag's commit and the SHA-256 of the
# release's vendored crates (encore-<version>-vendor.tar.xz) in place of the placeholders. This is
# the manifest the Flatpak repository on GitHub Pages is built from (.github/workflows/flatpak.yml).
# Usage: packaging/flatpak/for-release.sh <version> > io.github.yx14ng.Encore.yml
set -eu
version=$1
here=$(cd "$(dirname "$0")" && pwd)
repo=https://github.com/YX14ng/Encore
commit=$(git ls-remote "$repo.git" "refs/tags/v$version^{}" | cut -f1)
[ -n "$commit" ] || commit=$(git ls-remote "$repo.git" "refs/tags/v$version" | cut -f1)
[ -n "$commit" ] || { echo "no tag v$version on $repo" >&2; exit 1; }
vendor=$(curl -fsSL "$repo/releases/download/v$version/encore-$version-vendor.tar.xz" | sha256sum | cut -d' ' -f1)
sed -e "s/@VERSION@/$version/g" -e "s/@COMMIT@/$commit/" -e "s/@VENDOR_SHA256@/$vendor/" \
    "$here/io.github.yx14ng.Encore.yml"
