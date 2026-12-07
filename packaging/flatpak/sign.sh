#!/bin/sh
# Signs a Flatpak repository built by flatpak-builder with the key of
# packaging/flatpak/encore-flatpak.gpg: every app and runtime commit, then the summary and the
# AppStream data, so `flatpak` refuses anything that did not come from Encore's releases.
# The private key must already be in the GnuPG home given; a different key fails here.
# Usage: packaging/flatpak/sign.sh <repo> <GnuPG home>
set -eu
repo=$1
home=$2
here=$(cd "$(dirname "$0")" && pwd)
key=$(gpg --homedir "$home" --with-colons --import-options show-only --import "$here/encore-flatpak.gpg" |
    awk -F: '/^fpr/ { print $10; exit }')
gpg --homedir "$home" --list-secret-keys "$key" > /dev/null 2>&1 ||
    { echo "the private key of $key is not in $home" >&2; exit 1; }
for ref in $(ostree refs --repo="$repo"); do
    case $ref in
        app/* | runtime/*) ostree gpg-sign --repo="$repo" --gpg-homedir="$home" "$ref" "$key" ;;
    esac
done
flatpak build-update-repo --gpg-sign="$key" --gpg-homedir="$home" --title=Encore \
    --default-branch=stable --generate-static-deltas --prune "$repo"
