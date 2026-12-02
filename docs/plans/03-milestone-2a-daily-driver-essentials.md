> **Label:** `Plan 03 · Milestone 2A (Daily-Driver Essentials)`  
> **Status:** Implemented (`a065f26..cebf79f`, CI run `46862164963`) — Pending Manual CachyOS GUI Verification  
> **Date:** 2026-12-02

# Pane Browser — Milestone 2A Implementation Plan (Daily-Driver Essentials)

## Goal Description

Phase 1 (the single-window GTK4 + WebKitGTK 6.0 prototype) is now validated and running cleanly on CachyOS (Google Search, YouTube playback, Shield content blocking, lazy WebViews, and session restore).

**Milestone 2** is split into two focused, testable Linux increments before extracting `pane-platform` and starting Windows:
- **Milestone 2A (This Plan — Daily-Driver Essentials)**:
  1. **Unified GTK4 `HeaderBar` (CSD)** — merges the top toolbar into the window titlebar to remove the double top bar and maximize vertical page space.
  2. **Configurable Search Engine + Bangs** — Google by default, quick switcher (Google / DuckDuckGo / Kagi / Brave / Custom URL) in a compact Settings popover, plus `!g`, `!ddg`, `!yt`, `!kagi`, `!brave` keyword bangs.
  3. **History + Address-Bar Autocomplete** — atomic JSON history (`history.json`, capped at 10,000 entries, zero new C dependencies) with frecency-ranked autocomplete popover under the address bar (including matching open tabs).
  4. **Downloads Manager** — auto-save to `~/Downloads` with conflict-safe filenames (`file (1).ext`) and a HeaderBar Downloads popover showing progress, cancel, open file, and show-in-folder (`xdg-open`).
  5. **Find-in-Page (`Ctrl+F`)** — inline revealable find bar (`webkit6::FindController`) with match counter, next/previous (`Enter` / `Shift+Enter`), and `Escape` to close.
  6. **Tab Favicons** — enables WebKitGTK's favicon database (`website_data_manager().set_favicons_enabled(true)`) and displays each tab's `gdk::Texture` favicon in the sidebar (falling back to the status dot for blank/lazy tabs).
  7. **Page Zoom (`Ctrl++`, `Ctrl+-`, `Ctrl+0`)** — smooth zoom steps (50%–300%) persisted per normalized host in `settings.json`.
- **Milestone 2B (Next, Deferred Until 2A Validated)**: Split View (2–4 panes), Spaces & Pinned Tabs/Folders, Curtain (Hide Elements), Reading Mode, Dusk darkener.
- **Milestone 3**: Userscripts, Vault/Passkeys, Folder Sync, Coding Agent MCP, Local AI (`llama.cpp`), Offline Translation.
- **Milestone 4**: `pane-platform` trait extraction + Windows native shell (`WebView2`).

---

## User Review Required

> [!IMPORTANT]
> **Key Constraints Preserved**:
> - **Remote-only builds**: Never run `cargo build` or `cargo test` locally (3.6 GB RAM). All builds/tests run in GitHub Actions (`archlinux:latest` container) and install via the `pane-linux-x86_64` artifact.
> - **Zero new C dependencies**: History and settings use atomic JSON (`history.json`, `settings.json`) matching `session.json` — keeping Cargo cache hits fast (~2–3 min CI builds) and staying trivially compatible with future Folder Sync.
> - **Single crate for now**: `src/core/` remains pure, headless Rust (unit-tested in CI) so splitting into a workspace for `pane-platform` in Milestone 4 stays clean.

---

## Architecture Overview (Milestone 2A)

```mermaid
flowchart TD
    subgraph CORE["src/core/ (Pure Rust, Unit-Tested in CI)"]
        ADDR["address.rs\nresolve_input_with_engine + bangs"]
        SETT["settings.rs [NEW]\nSearchEngine, zoom_levels, atomic JSON"]
        HIST["history.rs [NEW]\nHistoryStore, frecency ranking, atomic JSON"]
        DL_CORE["downloads.rs [NEW]\nconflict-safe path naming, status model"]
        SESS["session.rs\nSessionData (tabs, shield, sidebar)"]
        TABS["tab_model.rs\nTabEntry, TabList"]
        SHLD_R["shield_rules.rs\nWebKit JSON rules + SHA-256"]
    end

    subgraph UI["src/ui/ (GTK4 + WebKitGTK 6.0)"]
        WIN["window.rs\nHeaderBar, Settings/Downloads/Autocomplete popovers,\nFindBar, Zoom, Shortcuts"]
        WV["webview.rs\nNetworkSession + favicons enabled,\ndownload-started, FindController, favicon notify"]
        DL_UI["downloads.rs [NEW]\nDownloadManager + popover rows"]
        FIND["find_bar.rs [NEW]\nRevealer find bar wired to FindController"]
        SHLD["shield.rs\nShieldManager"]
        CSS["style.css\nHeaderBar, Popover, FindBar, Favicon styles"]
    end

    CORE --> UI
```

---

## Proposed Changes

### Pure Core Modules (`pane-browser/src/core/`)

#### [NEW] [settings.rs](file:///home/m/Documents/search%20browser/pane-browser/src/core/settings.rs)
- `SearchEngine` enum (`Google` [default], `DuckDuckGo`, `Kagi`, `Brave`, `Custom(String)`) with `template_url()`, `display_name()`, and `all_presets()`.
- `Settings { version: u32, search_engine: SearchEngine, custom_search_template: String, zoom_levels: HashMap<String, f64> }`.
- `settings_path()` (`~/.local/share/pane/settings.json`), `load_settings`, atomic `save_settings`.
- Zoom helpers: `zoom_for_host(&self, host: &str) -> f64`, `set_zoom_for_host(&mut self, host: &str, level: f64)` (clamped to `[0.5, 3.0]`, removes entry when reset to `1.0`).

#### [MODIFY] [address.rs](file:///home/m/Documents/search%20browser/pane-browser/src/core/address.rs)
- Add `resolve_input_with_engine(raw: &str, engine: &SearchEngine) -> Option<String>` (keep `resolve_input` delegating to `SearchEngine::Google` for backwards compatibility).
- Support leading keyword bangs before falling back to the active engine:
  - `!g <query>` → Google
  - `!ddg <query>` → DuckDuckGo
  - `!yt <query>` → YouTube search (`https://www.youtube.com/results?search_query=%s`)
  - `!kagi <query>` → Kagi
  - `!brave <query>` → Brave Search
- Unit tests for bangs, custom templates, URLs vs. queries.

#### [NEW] [history.rs](file:///home/m/Documents/search%20browser/pane-browser/src/core/history.rs)
- `HistoryEntry { url: String, title: String, visit_count: u32, last_visited: u64 }`.
- `HistoryStore` backed by atomic JSON at `~/.local/share/pane/history.json`, capped at `10_000` most-recent entries.
- `record_visit(url, title, now_unix)`: ignores empty/`about:`/`file:` URLs, increments `visit_count`, updates `title` and `last_visited`.
- `suggest(query, open_tabs, limit) -> Vec<Suggestion>`:
  - Case-insensitive substring/prefix matching on `url` and `title`.
  - Ranks open tabs and frecency-scored history (`visit_count` + recency boost + prefix match bonus).
  - Returns `Suggestion { kind: SuggestionKind::OpenTab(Uuid) | SuggestionKind::History, url, title }`.
- `clear()` to wipe history from Settings popover.

#### [NEW] [downloads.rs](file:///home/m/Documents/search%20browser/pane-browser/src/core/downloads.rs)
- `default_download_dir()` using `dirs::download_dir()` falling back to `~/Downloads`.
- `unique_destination_path(dir: &Path, suggested_filename: &str) -> PathBuf`: sanitizes path separators (`/` / `..`), splits stem + extension, and appends ` (1)`, ` (2)`, etc. if the file already exists.
- `DownloadState` enum (`InProgress { progress: f64, received_bytes: u64 }`, `Finished`, `Failed(String)`, `Cancelled`).
- Unit tests for filename sanitization and collision numbering.

#### [MODIFY] [mod.rs](file:///home/m/Documents/search%20browser/pane-browser/src/core/mod.rs)
- Export `downloads`, `history`, `settings`.

---

### GTK4 + WebKitGTK 6.0 Shell (`pane-browser/src/ui/`)

#### [MODIFY] [webview.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/webview.rs)
- In `build_persistent_session()`: enable WebKitGTK's favicon database via `session.website_data_manager().map(|dm| dm.set_favicons_enabled(true))`.
- Extend `WebViewCallbacks` with `on_favicon_changed: Rc<dyn Fn(Uuid, Option<gdk::Texture>)>`.
- Wire `webview.connect_favicon_notify(...)` to forward `wv.favicon()` to the controller.
- Accept `initial_zoom: f64` in `build_webview` and apply `webview.set_zoom_level(initial_zoom)` when `!= 1.0`.

#### [NEW] [downloads.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/downloads.rs)
- `DownloadManager` (`Rc<RefCell<...>>`) connected once to `NetworkSession::connect_download_started`.
- On `decide-destination`: resolves `unique_destination_path(&default_download_dir(), suggested)` and calls `download.set_destination(&dest_str)` (local path string for WebKitGTK 6.0), returning `true`.
- Tracks active and completed downloads; updates a `gtk4::Popover` attached to the HeaderBar Downloads button (`↓` with subtle active indicator).
- Each row shows filename, progress bar / status, Cancel button (while active), and Open File / Show Folder buttons (`gio::AppInfo::launch_default_for_uri` / `xdg-open`) once finished.

#### [NEW] [find_bar.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/find_bar.rs)
- `FindBar` widget wrapped in a `gtk4::Revealer` positioned between the progress bar and `Stack`.
- Contains search `Entry`, match-count `Label` (e.g. `3 matches` / `Not found`), Previous (`↑`), Next (`↓`), and Close (`×`) buttons.
- Wires directly to the active `WebView`'s `FindController` (`search`, `search_next`, `search_previous`, `search_finish`, `connect_found_text`, `connect_failed_to_find_text`).
- `Enter` = next match, `Shift+Enter` = previous match, `Escape` = hide bar and clear highlights.

#### [MODIFY] [window.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/window.rs)
- **Single `HeaderBar` (CSD)**:
  - Replace the separate `topbar` box with `gtk4::HeaderBar` set via `window.set_titlebar(Some(&header_bar))` with `set_show_title_buttons(true)`.
  - Left (`pack_start`): Sidebar toggle (`◧`), Back (`←`), Forward (`→`), Reload (`↻`).
  - Center (`set_title_widget`): Expanding unified `address_entry` (with `max_width_chars` / `hexpand` so it fills cleanly).
  - Right (`pack_end`): Settings popover button (`⚙`), Inspector (`{ }`), Downloads popover button (`↓`), Site Shield toggle (`Shield On`).
- **Address-bar Autocomplete Popover**:
  - `gtk4::Popover` (`set_autohide(false)`, `set_has_arrow(false)`) anchored to `address_entry`.
  - Updates on `connect_changed` via `history.suggest(...)`; supports `Down`/`Up` selection, `Enter` to activate selected suggestion (or switch to matching open tab), `Escape` to dismiss.
- **Settings Popover (`⚙`)**:
  - Search engine dropdown (`Google`, `DuckDuckGo`, `Kagi`, `Brave`, `Custom`) + conditional custom template entry (`https://.../?q=%s`).
  - Current zoom indicator (`100%`) with `-` / `Reset` / `+` buttons.
  - Global Shield toggle + Clear History button.
- **Favicons in Sidebar**:
  - Cache `HashMap<Uuid, gdk::Texture>` in `WindowInner`.
  - Render `16×16` `gtk4::Image::from_paintable` in each tab row when available (keeping the `◌`/`○`/`●` dot when loading, lazy, or no favicon yet).
- **New Keyboard Shortcuts**:
  - `Ctrl+F` → open & focus `FindBar`
  - `Ctrl++` / `Ctrl+=` → zoom in (+10%)
  - `Ctrl+-` → zoom out (-10%)
  - `Ctrl+0` → reset zoom (100%)
  - `Ctrl+J` → toggle Downloads popover
  - `Escape` → dismiss autocomplete or close `FindBar`

#### [MODIFY] [style.css](file:///home/m/Documents/search%20browser/pane-browser/src/ui/style.css)
- Style the unified `HeaderBar`, compact `FindBar`, autocomplete suggestion rows (active highlight, title + muted URL, open-tab badge), Downloads popover rows, and `16×16` tab favicons.

#### [MODIFY] [mod.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/mod.rs)
- Export `downloads`, `find_bar`.

---

## Verification Plan

### Automated Tests (GitHub Actions — `archlinux:latest` container)
1. `cargo test --verbose`:
   - `settings.rs`: default Google engine, JSON round-trip, per-host zoom clamping & reset.
   - `address.rs`: default Google search, custom engine template, `!g` / `!ddg` / `!yt` / `!kagi` / `!brave` bangs.
   - `history.rs`: visit recording, deduplication, 10k cap eviction, frecency ranking, open-tab suggestions.
   - `downloads.rs`: filename sanitization, conflict-safe ` (1)` / ` (2)` numbering.
   - Existing `session.rs`, `tab_model.rs`, `shield_rules.rs` tests continue passing.
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo build --release` + `ldd target/release/pane` + artifact upload `pane-linux-x86_64`.
4. Run `graphify` on `pane-browser/src` after implementation to verify clean module boundaries and zero circular dependencies.

### Manual Verification on CachyOS
1. Install updated `pane-linux-x86_64` to `~/.local/bin/pane` and launch.
2. **HeaderBar**: Confirm only a single top bar is shown (window controls + nav + address bar + Shield/Downloads/Settings) with no redundant titlebar.
3. **Search Engine & Bangs**: Type a plain query → searches Google; type `!yt rust` → searches YouTube; open `⚙` and switch to DuckDuckGo → persists across restart.
4. **History & Autocomplete**: Visit 3–4 sites, focus `Ctrl+L`, type partial title/URL → ranked dropdown appears, arrow keys + Enter navigate or switch to an open tab.
5. **Downloads**: Download a file (e.g. a PDF or GitHub release asset) → saves to `~/Downloads`, progress shows in `↓` popover, downloading same file again creates `name (1).ext`, Open / Show in Folder works.
6. **Find-in-Page**: Press `Ctrl+F` on a long page, type a word, cycle matches with `Enter`/`Shift+Enter`, press `Escape` to dismiss and clear highlights.
7. **Favicons & Zoom**: Verify site favicons appear in sidebar tabs; press `Ctrl++` / `Ctrl+-` / `Ctrl+0` and verify zoom persists for that host across restart.
