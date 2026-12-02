> **Label:** `Plan 02 · Phase 1 Prototype (CachyOS / WebKitGTK)`  
> **Status:** Completed & Validated on CachyOS (final prototype startup fix: `afdccf0`)  
> **Date:** 2026-11-29

# Pane Browser — Implementation Plan (CachyOS / Arch Prototype First)

## Goal Description

Build **Pane Browser** (`./pane-browser/`, binary `pane`), a lightweight, minimal web browser porting concepts and logic from [driceroland/Search](https://github.com/driceroland/Search) (kept untouched in `./Search/` as a reference) to Linux using native **GTK4 + WebKitGTK 6.0** in Rust.

**WebKitGTK compatibility is the primary technical risk** (video playback & DRM/codecs on YouTube, heavy web apps like Google Docs, authentication/cookie persistence, scroll feel, and real-world ad blocking). Therefore, we validate a focused **Prototype (Phase 1)** on real sites first before introducing multi-platform abstractions (`pane-platform`), a Windows (`WebView2`) shell, or Milestones 2–4.

---

## Key Decisions & Constraints

> [!IMPORTANT]
> **Prototype-Only Phase 1 Scope**:
> - One window (`gtk4::ApplicationWindow`)
> - Collapsible vertical sidebar tabs (new tab, close tab, switch tab, loading indicator)
> - Unified address bar (URL vs. search query classification, back/forward/reload, `Ctrl+L` / `Ctrl+T` / `Ctrl+W` / `Ctrl+S` / `Ctrl+R` / `F12` Web Inspector)
> - **Lazy WebViews**: restored tabs remain lightweight metadata until clicked — zero `WebKitWebView` processes allocated for unvisited tabs
> - **Shield ad blocker** via `webkit6::UserContentFilterStore` (porting Search's [Shield.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/Shield.swift) & [YouTubeAds.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/YouTubeAds.swift) content-blocker JSON rules, SHA-256 content-addressed identifier caching, and per-site pause toggle)
> - **Session restore**: atomic JSON save/load of open tabs and active tab selection in `$XDG_DATA_HOME/pane/session.json`
>
> **Explicitly Deferred Until Prototype Validation**: `pane-platform` traits, Windows (`pane-windows` / `WebView2`), Split View, Hide Elements (`Curtain`), Dusk, Reading Mode, Userscripts, Vault/Passkeys, Folder Sync, Coding Agent MCP, Local AI (`llama.cpp`), and Offline Translation.

> [!IMPORTANT]
> **Target OS & Remote-Only Builds (3.6 GB Local RAM)**:
> - **Target OS**: **CachyOS (Arch Linux)** — native `gtk4` and `webkitgtk-6.0` shared libraries.
> - **No local Cargo builds/tests**: Because this development machine has 3.6 GB RAM, `cargo build` / `cargo test` must **never** be executed locally.
> - **GitHub Actions CI**: All compilation, `cargo test`, `cargo clippy`, and release builds run in GitHub Actions inside an `archlinux:latest` container (matching CachyOS libraries), uploading the compiled `pane` binary as a workflow artifact downloadable via `gh run download`.

> [!NOTE]
> **Licensing & Branding**:
> - **Pane** is licensed under the **MIT License** (`LICENSE`).
> - [driceroland/Search](https://github.com/driceroland/Search) is MIT-licensed (`Copyright (c) 2026 Office Commun`), permitting porting its logic and rules. `THIRD-PARTY-NOTICES.md` includes Office Commun's full MIT notice.
> - We use the **Pane** name (`pane-browser`, binary `pane`) and never reuse Search's name or icon.

---

## Architecture Overview (Prototype)

```mermaid
flowchart TD
    subgraph Repo["pane-browser (Public GitHub Repo)"]
        CORE["src/core/\n(address.rs, session.rs, shield_rules.rs, tab_model.rs)\nPure Rust, unit-tested in CI"]
        UI["src/ui/\n(app.rs, window.rs, sidebar.rs, webview.rs, shield.rs, style.css)\nGTK4 + WebKitGTK 6.0"]
        CI[".github/workflows/build.yml\narchlinux:latest container\ncargo test + release build + artifact upload"]
    end

    CORE --> UI
    UI --> WK["WebKitGTK 6.0\n(WebView, NetworkSession,\nUserContentManager, UserContentFilterStore)"]
    UI --> GTK["GTK4\n(ApplicationWindow, Paned/Box,\nEntry, ListBox/Box, Stack)"]
    CI --> ART["Artifact: pane-linux-x86_64\n(download via gh run download)"]
```

- **`src/core/`** keeps all non-GUI logic pure and cleanly separable (URL/search resolution, tab list state machine, session JSON atomic persistence, Shield content-blocker JSON compilation + SHA-256 rule versioning) so `cargo test` verifies it headlessly in CI and future growth (if WebKitGTK passes real-site testing) can cleanly split into a workspace later.
- **`graphify`** is run on `pane-browser/` as modules are added to track dependencies and keep boundaries clean.

---

## Proposed Changes (Prototype — Phase 1)

### Repository & Licensing Files
- #### [NEW] `pane-browser/LICENSE` — MIT license for Pane Browser.
- #### [NEW] `pane-browser/THIRD-PARTY-NOTICES.md` — Full MIT license attribution for Office Commun's `Search` (`Copyright (c) 2026 Office Commun`) whose Shield rules, lazy tab lifecycle, and session architecture inspired/ported parts of Pane.
- #### [NEW] `pane-browser/README.md` — Project overview, CachyOS/Arch runtime requirements (`pacman -S gtk4 webkitgtk-6.0`), keyboard shortcuts, and how to download CI artifacts with `gh run download`.
- #### [NEW] `pane-browser/.gitignore` — Ignores `/target`, `graphify-out/`, editor files.

### Crate & Build Configuration
- #### [NEW] `pane-browser/Cargo.toml`
  - Single binary crate `pane` (edition 2021) with:
    - `gtk4 = "0.11"` (matching `webkit6 = "0.6"`)
    - `webkit6 = "0.6"` (WebKitGTK 6.0 bindings: `WebView`, `NetworkSession`, `Settings`, `UserContentManager`, `UserContentFilterStore`, `UserContentFilter`, `LoadEvent`, `WebInspector`)
    - `serde = { version = "1", features = ["derive"] }` & `serde_json = "1"`
    - `sha2 = "0.10"` (deterministic content-filter identifier hashing, matching `Shield.swift`)
    - `url = "2"` (URL parsing, host extraction, search query encoding)
    - `dirs = "6"` (XDG data/cache directories: `~/.local/share/pane`, `~/.cache/pane`)
    - `uuid = { version = "1", features = ["v4", "serde"] }` (stable tab IDs for `gtk4::Stack` & session restore)

### Pure Core Modules (`pane-browser/src/core/`)
- #### [NEW] `pane-browser/src/core/mod.rs` — Module exports.
- #### [NEW] `pane-browser/src/core/address.rs` — Port of Search's one-field address resolver:
  - Distinguishes URLs (explicit schemes, `localhost`, IPs, domain-like hostnames with valid TLDs) vs. search queries (default DuckDuckGo, configurable).
  - Extracts normalized host (lowercased, `www.` stripped) for per-site Shield pausing.
  - Display formatting (clean host/path display).
- #### [NEW] `pane-browser/src/core/tab_model.rs` — Lazy tab model:
  - `TabEntry { id: Uuid, url: String, title: String, is_built: bool, is_loading: bool }`
  - `TabList` operations: add, select, close (preserving sensible neighbor selection), update metadata, find by ID.
- #### [NEW] `pane-browser/src/core/session.rs` — Atomic session persistence:
  - `SessionData { version: u32, active_tab_id: Option<Uuid>, tabs: Vec<SavedTab>, shield_enabled: bool, shield_paused_hosts: Vec<String>, sidebar_visible: bool }`
  - Atomic write via temp file + rename in `$XDG_DATA_HOME/pane/session.json`.
- #### [NEW] `pane-browser/src/core/shield_rules.rs` — Port of Search's [Shield.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/Shield.swift) & [YouTubeAds.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/YouTubeAds.swift):
  - Generates canonical sorted WebKit Content Blocker JSON covering:
    - Third-party ad/tracker network block rules (`Shield.unwanted`)
    - Generic cosmetic ad-slot hiding rules (`Shield.slots`)
    - Per-site cosmetic rules (`Shield.slotsBySite` + Reddit promoted post selectors)
    - YouTube ad reporting/ad-break block rules + `ad_status.js` `ignore-previous-rules` rule (`YouTubeAds.rules`)
  - Computes deterministic `pane-shield-<sha256>` identifier so `WebKitUserContentFilterStore` caches compiled bytecode across launches.

### GTK4 + WebKitGTK 6.0 Shell (`pane-browser/src/ui/`)
- #### [NEW] `pane-browser/src/main.rs` — Entry point initializing `gtk4::Application` (`app.pane.Browser`).
- #### [NEW] `pane-browser/src/ui/mod.rs` — Module exports.
- #### [NEW] `pane-browser/src/ui/style.css` — Minimal, quiet CSS styling (clean vertical sidebar, subtle active tab highlight, sleek address bar, thin loading progress bar, dark/light aware via GTK theme variables).
- #### [NEW] `pane-browser/src/ui/shield.rs` — `ShieldManager` wrapping `webkit6::UserContentFilterStore`:
  - Loads cached compiled filter by `pane-shield-<sha256>` from `$XDG_CACHE_HOME/pane/content-filters`, or compiles & saves asynchronously on first run.
  - Queues `UserContentManager` instances of early tabs until ready (mirroring `Shield.protect` / `waiting`), and supports global toggle + per-host pause (`tune(ucm, host)`).
- #### [NEW] `pane-browser/src/ui/webview.rs` — Lazy `webkit6::WebView` factory:
  - Persistent `webkit6::NetworkSession::new(data_dir, cache_dir)` so cookies/logins survive restarts across YouTube, Google Docs, etc.
  - Enables modern web features (`enable_developer_extras`, `enable_media_stream`, `enable_webrtc`, `enable_smooth_scrolling`, hardware acceleration).
  - Wires signals (`notify::title`, `notify::uri`, `load-changed`, `notify::estimated-load-progress`, `create` for `target="_blank"` opening a new tab, `decide-policy` for per-host Shield tuning before navigation commits).
- #### [NEW] `pane-browser/src/ui/window.rs` — Single-window browser controller:
  - Left vertical sidebar (width ~220px, collapsible with `Ctrl+S`): New Tab button, scrollable tab list (each row shows title/host, lazy dot indicator if unbuilt, close `×` button), Shield status/toggle button at the foot.
  - Top minimal chrome strip above the page: Back, Forward, Reload/Stop, unified Address Bar (`gtk4::Entry`), Shield per-site toggle badge, Inspector button.
  - Content stage: `gtk4::Stack` holding a lightweight placeholder for blank/new tabs and lazily constructed `webkit6::WebView`s keyed by `tab.id.to_string()`.
  - Keyboard shortcuts (`EventControllerKey` on window):
    - `Ctrl+L` focus & select address bar
    - `Ctrl+T` new tab & focus address bar
    - `Ctrl+W` close active tab (creates fresh tab or quits cleanly)
    - `Ctrl+S` toggle sidebar visibility
    - `Ctrl+R` / `Ctrl+Shift+R` reload / reload bypassing cache
    - `Alt+Left` / `Alt+Right` back / forward
    - `Ctrl+Tab` / `Ctrl+Shift+Tab` next / previous tab
    - `Ctrl+1`..`Ctrl+9` jump to tab
    - `F12` / `Ctrl+Shift+I` toggle WebKit Web Inspector
  - Saves session on tab open/close/navigate/switch and on window close (`close-request`).

### GitHub Actions CI (`archlinux:latest`)
- #### [NEW] `pane-browser/.github/workflows/build.yml`
  - Runs on `push` (to `main`), `pull_request`, and `workflow_dispatch`.
  - Uses `container: archlinux:latest`.
  - Installs Arch packages: `pacman -Syu --noconfirm base-devel rust pkgconf gtk4 webkitgtk-6.0`.
  - Runs:
    1. `cargo test --locked` (or `cargo test`)
    2. `cargo clippy --all-targets -- -D warnings`
    3. `cargo build --release`
    4. Uploads `target/release/pane` (plus `LICENSE`, `THIRD-PARTY-NOTICES.md`, `README.md`) as artifact `pane-linux-x86_64`.

---

## Deferred Roadmap (Post-Prototype Validation)

Only after validating the prototype on CachyOS against real sites (YouTube, Google Docs, daily browsing):
- **Milestone 2**: Split View (2–4 panes), Hide Elements (`Curtain`), Reading Mode, Dusk darkener, Site CSS/JS Boosts & `.user.js` Userscripts, PiP, Link Peek, OS Keyring Vault (`libsecret`/KWallet), WebAuthn Passkeys, Site Side Panel, Spaces/Profiles, Pin Folders & Live RSS Folders, browser importers.
- **Milestone 3**: Folder Sync (wire-compatible with Search's `SyncMerge.swift`), Coding Agent Control & Bench MCP (`pane-mcp`), Local AI `llama.cpp` helper, Offline Page Translation (Bergamot).
- **Milestone 4**: `pane-platform` trait extraction + Windows native shell (`pane-windows` on Win32 + `WebView2`).

---

## Verification Plan

### Automated Tests (GitHub Actions — `archlinux:latest` container)
- `cargo test` verifying:
  - `address.rs`: URL vs. search query classification, scheme normalization, `www.` stripping, percent-encoding.
  - `tab_model.rs`: lazy default state, tab insertion/switching/closing neighbor selection.
  - `session.rs`: atomic write/read round-trip, corrupt/missing file recovery, preserving lazy restored state.
  - `shield_rules.rs`: valid JSON rule structure, deterministic SHA-256 hash stability, presence of tracker/cosmetic/YouTube rules.
- `cargo clippy --all-targets -- -D warnings`
- `cargo build --release` linking cleanly against Arch's `gtk4` + `webkitgtk-6.0`.

### Manual Validation on CachyOS (After Downloading Artifact via `gh run download`)
1. Download artifact with `gh run download` and run `./pane`.
2. **Real-site WebKitGTK test**:
   - **YouTube**: video playback, audio, fullscreen, scrubbing, ad blocking via Shield.
   - **Google Docs**: sign-in persistence across restart, typing latency, scrolling, canvas rendering.
   - **Usual sites**: logins, cookie persistence, `target="_blank"` links opening new tabs, Web Inspector (`F12`).
3. **Lazy WebView & Session Restore check**:
   - Open 5+ tabs, close Pane, relaunch Pane — verify all tabs appear in sidebar, only the active tab spawns a `WebKitWebProcess`, and clicking an unvisited tab loads it on demand.
4. **Shield toggle check**:
   - Verify ads/trackers blocked by default, pause Shield on a single host, verify it reloads unblocked on that host only.
