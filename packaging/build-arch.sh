#!/usr/bin/env bash
# Runs in the disposable Arch CI container after the tests, lint and release build.
set -euo pipefail
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' Cargo.toml | head -1)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ $(target/release/pane --version) == "Pane $version" ]]
if [[ $GITHUB_REF == refs/tags/* ]]; then
    [[ $GITHUB_REF == "refs/tags/v$version" ]]
fi
mkdir -p dist
install -m755 target/release/pane dist/pane
install -m755 packaging/install.sh dist/install.sh
cp packaging/{pane.desktop,pane.1} assets/app.pane.Browser.svg LICENSE THIRD-PARTY-NOTICES.md README.md Cargo.lock dist/
desktop-file-validate dist/pane.desktop
tmp=$(mktemp -d)
cp -r dist "$tmp/pane-linux-x86_64"
tar -C "$tmp" -czf dist/pane-linux-x86_64.tar.gz pane-linux-x86_64
sha=$(sha256sum dist/pane-linux-x86_64.tar.gz | cut -d' ' -f1)
sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/$sha/g" packaging/PKGBUILD.in > dist/PKGBUILD
cp dist/{PKGBUILD,pane-linux-x86_64.tar.gz} "$tmp/"
# makepkg refuses to run as root. The workspace and the release credentials
# remain outside the packaging directory.
chown -R nobody "$tmp"
(
    cd "$tmp"
    runuser -u nobody -- env HOME="$tmp" makepkg --nodeps --noconfirm --clean
)
cp "$tmp"/pane-browser-*.pkg.tar.zst dist/
pacman -Qip dist/*.pkg.tar.zst
bsdtar -tf dist/*.pkg.tar.zst | grep -Fx 'usr/bin/pane'
mkdir -p "$tmp/demo profile"
HOME="$tmp/demo profile" XDG_DATA_HOME="$tmp/demo profile/.local/share" sh dist/install.sh
cmp target/release/pane "$tmp/demo profile/.local/bin/pane"
desktop-file-validate "$tmp/demo profile/.local/share/applications/pane.desktop"
(cd dist && sha256sum pane pane-linux-x86_64.tar.gz *.pkg.tar.zst > SHA256SUMS)
