#!/bin/sh
# Install the contents of the Pane Linux bundle for the current account.
set -eu
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
bin="$HOME/.local/bin"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
target="$bin/pane"
apps="$share/applications"
license="$share/licenses/pane"

case "$bin" in
    /*) ;;
    *) echo 'Pane requires an absolute home directory.' >&2; exit 1 ;;
esac
case "$bin" in
    *'"'*|*'\'*|*'$'*|*'%'*|*'`'*|*'
'*) echo 'Unsupported character in the desktop launcher path.' >&2; exit 1 ;;
esac

for name in pane pane.desktop app.pane.Browser.svg LICENSE THIRD-PARTY-NOTICES.md pane.1; do
    test -f "$src/$name" || { echo "Missing file in the Pane bundle: $name" >&2; exit 1; }
done
mkdir -p "$bin" "$apps" "$license"
stage=$(mktemp -d "$bin/.pane-install.XXXXXXXX")
trap 'rm -f "$stage/pane" "$stage/pane.desktop" "$stage/previous"; rmdir "$stage"' EXIT
install -m755 "$src/pane" "$stage/pane"
if ! ldd "$stage/pane" > "$stage/previous" || grep -q 'not found' "$stage/previous"; then
    cat "$stage/previous" >&2
    echo 'Pane needs the GTK4, WebKitGTK 6, libfido2 and SQLite runtime libraries.' >&2
    exit 1
fi
awk -v path="$target" '/^Exec=pane / { $0="Exec=\"" path "\" " substr($0,11) } { print }' \
    "$src/pane.desktop" > "$stage/pane.desktop"
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$stage/pane.desktop"
fi
install -Dm644 "$src/app.pane.Browser.svg" "$share/icons/hicolor/scalable/apps/app.pane.Browser.svg"
install -Dm644 "$src/pane.1" "$share/man/man1/pane.1"
install -m644 "$src/LICENSE" "$src/THIRD-PARTY-NOTICES.md" "$license/"
if [ -f "$target" ] && [ ! -L "$target" ] && ! cmp -s "$target" "$stage/pane"; then
    install -m755 "$target" "$stage/previous"
    mv -fT "$stage/previous" "$target.previous"
fi
mv -fT "$stage/pane" "$target"
install -m644 "$stage/pane.desktop" "$apps/pane.desktop"
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$apps" || printf '%s\n' 'Refresh the applications menu to see Pane.'
fi
printf 'Installed %s\n' "$target"
