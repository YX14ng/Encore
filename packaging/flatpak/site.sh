#!/bin/sh
# Writes the files that sit next to Encore's Flatpak repository on GitHub Pages: encore.flatpakref
# (installs Encore and adds the repository, so `flatpak update` keeps it up to date),
# encore.flatpakrepo (adds the repository alone) and a short index.html. Both carry the
# repository's public key, packaging/flatpak/encore-flatpak.gpg, that signs everything in it.
# Usage: packaging/flatpak/site.sh <site folder> <site URL>
set -eu
site=$1
url=${2%/}
here=$(cd "$(dirname "$0")" && pwd)
key=$(base64 -w0 "$here/encore-flatpak.gpg")
mkdir -p "$site"

cat > "$site/encore.flatpakref" <<REF
[Flatpak Ref]
Name=io.github.yx14ng.Encore
Branch=stable
Title=Encore
Url=$url/repo/
SuggestRemoteName=encore
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
Homepage=https://github.com/YX14ng/Encore
GPGKey=$key
REF

cat > "$site/encore.flatpakrepo" <<REPO
[Flatpak Repo]
Title=Encore
Url=$url/repo/
Homepage=https://github.com/YX14ng/Encore
Comment=Desktop player for YouTube Music, with synced lyrics
DefaultBranch=stable
GPGKey=$key
REPO

cat > "$site/index.html" <<HTML
<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8"><title>Encore Flatpak repository</title></head>
<body>
<h1>Encore Flatpak repository</h1>
<p>Install Encore, and keep it up to date with your software center or <code>flatpak update</code>:</p>
<pre>flatpak install --user $url/encore.flatpakref</pre>
<p>Encore runs on the GNOME runtime, which comes from Flathub.</p>
<p><a href="https://github.com/YX14ng/Encore">Encore on GitHub</a></p>
</body>
</html>
HTML
