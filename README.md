# Pane Browser

Pane is a GTK4 and WebKitGTK browser for x86-64 Arch Linux and CachyOS. Organize a session into profiles, pin frequent destinations, work in two to four split panes, and keep tabs in a sidebar or above the page. Pane uses ideas and Shield rules from [Search](https://github.com/driceroland/Search). Features include a customizable new tab, local AI and translation integrations, media capture, downloads, user scripts, encrypted backup and per-site privacy controls.

## Start here

New installations start with tabs above the page. Existing profiles keep their saved layout. Change **Settings → Layout → Tab position** or press `Ctrl+Shift+S` to switch between top and sidebar tabs. Press `Ctrl+S` to hide or show the sidebar.

On the Start Page, use **Add shortcut** to save a link, the profile button to switch profiles, and **Customize Start Page** in the lower corner to change the layout or wallpaper. Frequently visited sites exclude addresses already shown in Favorites.

Press `Ctrl+L` to see and select the full address. Outside the address field, Pane shows the host and any nonstandard port, keeping `http://` visible for plain HTTP. In narrow windows, look in **Quick Settings** for Shield, the inspector and split view.

Open **Quick Settings → Tools** or enter `pane://tools`. Use `Ctrl+K` to find an open tab across profiles. `Ctrl+Shift+P` searches browser commands. Type a few words, use the arrow keys, and press Enter. Escape dismisses the list.

| Page | What you can do |
| --- | --- |
| `pane://tools` | Move tabs to the top, set the sleep interval, and keep selected domains awake. |
| `pane://shortcuts` | Find a command, record a combination, clear it or restore its default. |
| `pane://history` | Search titles and addresses, filter by age or frequency, and remove one address. The list retains the latest visit and count per address. |
| `pane://tasks` | See resident memory and CPU by Linux process, plus live, sleeping and unloaded tabs. Switch, sleep, wake or close tabs. |
| `pane://reading` | Read saved text offline, return to a live page, or remove an article. |
| `pane://import` | Preview and merge bookmarks, folders and recent visits from another browser. |
| `pane://devices` | Set up independent, opt-in sharing of open tabs through a folder synced between computers. |
| `pane://vault` | Unlock the local password vault and manage logins. |
| `pane://passkeys` | List or delete discoverable credentials on a connected, PIN-protected FIDO2 security key with credential management support. |
| `pane://updates` | Check for newer stable releases and configure automatic updates. |

Drag a regular tab onto another to reorder it. Ctrl-click toggles individual tabs. Shift-click selects a range. Use the context menu on a selection to duplicate, sleep or close the group. Escape clears the selection. Tabs that have been inactive for 30 minutes are eligible for sleep by default. Pane checks for playback, capture and form edits before releasing the view. Some sites hold unsaved state outside forms. Add those domains to **Keep awake**.

Alt-click a link or choose **Preview link** from its menu. Choose **Pin for this site** to associate the panel with the current site and profile. Use **Open in tab** to take the preview into a normal tab. Picture in Picture uses the main page’s video in a resizable floating window. Return it to the original tab with **Return to tab**.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` / `Ctrl+Shift+P` | Switch tabs / open the command palette |
| `Ctrl+H` / `Shift+Escape` | History / task manager |
| `Ctrl+Shift+S` | Toggle top and sidebar tabs |
| `Ctrl+Alt+D` | Duplicate a tab or selection |
| `Ctrl+P` / `Ctrl+Alt+P` | Print / save as PDF |
| `Ctrl+Shift+Y` / `Ctrl+Alt+Y` | Visible PNG / full-page PNG, up to 40 megapixels for full pages |
| `Ctrl+Alt+S` / `Ctrl+Alt+V` | Site panel / Picture in Picture |
| `Ctrl+Alt+B` / `Ctrl+Shift+O` | Save the current article / reading list |
| `Ctrl+Shift+F` | Fill a saved login in a visible form |
| `Ctrl+,` / `Ctrl+F` | Settings / find on the web page or search settings |
| `Ctrl+Shift+T` / `Ctrl+Shift+N` | Reopen a closed tab / new private window |
| `Ctrl+B` / `Ctrl+Shift+B` | Toggle a bookmark / open bookmarks |
| `Ctrl+L` | Focus & select address bar |
| `Ctrl+T` | New tab |
| `Ctrl+W` | Close current tab |
| `Ctrl+S` | Toggle sidebar |
| `Enter` / `Shift+Enter` | Next / previous find match |
| `Ctrl+J` | Toggle downloads |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+R` / `Ctrl+Shift+R` | Reload / hard reload |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+1`–`Ctrl+9` | Jump to tab 1–9 |
| `Alt+1`–`Alt+9` | Switch Space 1–9 |
| `Ctrl+Alt+Left` / `Ctrl+Alt+Right` | Previous / next Space |
| `Ctrl+D` | Pin or unpin active tab |
| `Ctrl+Shift+D` | Split active tab with a new pane (up to 4) |
| `Ctrl+Shift+E` | Flip Split View axis |
| `Ctrl+Shift+U` | Unsplit active pane |
| `Alt+[` / `Alt+]` | Focus previous / next pane |
| `F12` / `Ctrl+Shift+I` | Open WebKit Web Inspector |

## Data and privacy

- Close the source browser before importing. Pane detects Chrome, Brave, Chromium, Firefox, Edge, Vivaldi and several compatible profiles. You can choose a profile folder manually. Bookmarks are selected initially. History is optional. The importer reads supported web addresses only, preserves folder structure and merges duplicate visits. Cookies, encrypted passwords and active sessions stay in the original browser. HTML bookmark files are handled by `pane://bookmarks`.
- Open-tab sharing uses a folder synchronized by a service you choose, such as Syncthing or Nextcloud. Enable it on both computers and use **Sync now** to refresh the list. Once a minute Pane writes a device name and up to 200 distinct web addresses from regular profiles. Paths are readable by anyone with access to the folder. Page titles, query strings, fragments, embedded credentials, file URLs and private windows are excluded. A link that depends on its query may open a less specific page. **Stop sharing** removes this device’s snapshot when the folder is available. Other devices ignore snapshots older than a week.
- Saved articles contain plain text. They are independent of history. Open the reading list to remove them.
- On a secure sign-in page, unlock the vault, focus the login field and select the saved account. Pane only fills after your action. The page must match the saved scheme, host and port. Passwords are never submitted by the fill command. Passkeys in cloud accounts or in another password manager remain under that provider’s control.

## Install on Arch Linux or CachyOS

The `pane-linux-x86_64` Actions artifact includes an Arch package, a user installer and the application binary. Choose one installation method. A regular launch accepts HTTP and HTTPS addresses and local HTML files. `pane --incognito` opens a private window and `pane --app=https://example.org` opens a site-specific window.

**Arch package**  From the unpacked artifact, install with `sudo pacman -U ./pane-browser-*.pkg.tar.zst`. Use the package manager for upgrades.

**Per-user install**  Install the `gtk4`, `webkitgtk-6.0`, `libfido2` and `sqlite` runtime packages. From the unpacked artifact, run `sh install.sh`. This installs `$HOME/.local/bin/pane`, a desktop launcher, the icon, licenses and a manual page. The installer leaves your default browser unchanged. If you replace an existing binary, the installer keeps a rollback copy named `pane.previous` next to it.

**Updates**  Per-user installs can opt into daily checks in `pane://updates`. Install `github-cli` and sign in with `gh auth login` for release verification. Updates require a newer stable tag and [GitHub build provenance](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) from this repository’s release workflow. A branch build does not publish a release. Restart Pane after an update.

## Build and release

The [Arch Linux workflow](.github/workflows/build.yml) uses the checked-in Cargo lockfile. It runs unit tests and strict Clippy, builds the release binary, validates the desktop launcher, creates an Arch package and checks a per-user installation. See [the feature guide](docs/plans/11-daily-browsing.md) for implementation details and test coverage.

## License

MIT — see [LICENSE](LICENSE) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
