# Pane on Linux · Safari-inspired interface

## Browser window

The native GTK header centers the address field and keeps the desktop’s window controls. The idle field shows the host, any nonstandard port and the scheme for plain HTTP. Focusing the field reveals the full URL. An edit stays in place during page updates. At widths below 1056 logical pixels, enabled Shield, inspector and split controls move to Quick Settings.

Fresh installations use top tabs. A saved preference takes priority, and older settings without a tab preference retain sidebar tabs. Choose **Settings → Layout → Tab position** or press `Ctrl+Shift+S`. Switching to sidebar tabs reveals the sidebar if it is hidden. With top tabs, the sidebar offers profiles, favorites, pins and library links. `Ctrl+S` toggles its visibility.

## Start Page and native tools

The Start Page combines profile favorites and custom shortcuts. Frequently visited sites omit hosts already shown in Favorites. Pane uses locally available icons from the profile’s WebKit session, with an initial as a fallback. A profile wallpaper takes precedence over the shared wallpaper. Without an image, GTK draws a background using the profile’s theme colors.

Settings puts search, the library menu and category buttons above the content. The existing Settings tab stays open as sections change. A shared GTK container limits line length in wide windows and adapts to available width. The setup preview, library pages, downloads, find, translation and site controls follow the same spacing and focus conventions.

## Delivery

The implementation is on `codex/pane-safari-ui` in `bc4d2af` and `506d28e`. The [Arch Linux build for 506d28e](https://github.com/Mhmdysry/pane-browser/actions/runs/50641370915) passed 123 tests, strict Clippy, release compilation, dynamic linking and packaging. The installed executable matches the artifact checksum.

The first build was inspected on a private virtual display at 1024×768, 1366×768 and 1920×1080. Those checks informed the second pass on labels, swatches, duplicate sites and layout controls. Final desktop testing is reserved for the user.
