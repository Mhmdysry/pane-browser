# Pane Browser

A small, fast, quiet Linux web browser prototype built with Rust, **GTK4**, and **WebKitGTK 6.0**, porting core ideas and Shield ad-blocking rules from [driceroland/Search](https://github.com/driceroland/Search) to **CachyOS / Arch Linux**.

> **Status: Milestone 2A** — daily-driver essentials for the Linux prototype; Windows (`WebView2`) and multi-platform features remain planned.

## Prototype Features

- **Single quiet window** with a collapsible vertical sidebar (`Ctrl+S`) and unified address bar (`Ctrl+L`).
- **Lazy WebViews**: restored tabs stay as lightweight metadata until clicked — zero `WebKitWebProcess` overhead for unvisited tabs.
- **Built-in Shield ad blocker**: WebKit-native `WebKitUserContentFilterStore` compiled rule list (third-party trackers, cosmetic ad slots, Reddit promoted posts, and YouTube ad-reporting paths) with per-site pause/resume.
- **Persistent sessions & cookies**: open tabs and active tab restore atomically from `$XDG_DATA_HOME/pane/session.json`, with a persistent `WebKitNetworkSession`.
- **Built-in Web Inspector**: press `F12` or `Ctrl+Shift+I` to inspect any active page.
- **Unified GTK header bar** with Settings, Downloads, and per-site Shield controls.
- **Configurable search engines** (Google, DuckDuckGo, Kagi, Brave, or a custom template) and `!g`, `!ddg`, `!yt`, `!kagi`, and `!brave` bangs.
- **History autocomplete** backed by capped atomic JSON history, conflict-safe downloads, and find-in-page.
- **Per-host page zoom** and tab favicons.

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+L` | Focus & select address bar |
| `Ctrl+T` | New tab |
| `Ctrl+W` | Close current tab |
| `Ctrl+S` | Toggle sidebar |
| `Ctrl+F` | Find in page |
| `Enter` / `Shift+Enter` | Next / previous find match |
| `Ctrl+J` | Toggle downloads |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+R` / `Ctrl+Shift+R` | Reload / hard reload |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+1`–`Ctrl+9` | Jump to tab 1–9 |
| `F12` / `Ctrl+Shift+I` | Open WebKit Web Inspector |

## Running on CachyOS / Arch Linux

Install runtime libraries (if not already present):

```bash
sudo pacman -S --needed gtk4 webkitgtk-6.0
```

Download the latest CI-built binary from GitHub Actions:

```bash
gh run download --name pane-linux-x86_64
chmod +x pane
./pane
```

## Building from Source (Arch / CachyOS)

```bash
sudo pacman -S --needed base-devel rust pkgconf gtk4 webkitgtk-6.0
cargo build --release
./target/release/pane
```

## License

MIT — see [LICENSE](LICENSE) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
