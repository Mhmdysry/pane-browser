> **Label:** `Plan 01 · Initial Cross-Platform Architecture`  
> **Status:** Superseded by Plan 02 (scope narrowed to CachyOS prototype first; Windows & M2–M4 deferred)  
> **Date:** 2026-11-29

# Pane Browser — Linux & Windows Cross-Platform Implementation Plan

## Goal Description

Build **Pane Browser** (`./pane-browser/`, keeping the cloned [Search](file:///home/m/Documents/search%20browser/Search) repository untouched as a read-only reference), a fast, minimal, ~15 MB cross-platform web browser for **Linux** and **Windows** inspired by [driceroland/Search](https://github.com/driceroland/Search).

Based on our `graphify` analysis of `Search/Sources` (**207,130 LOC** of Swift across 391 files, heavily coupled to `SwiftUI`, `AppKit`, `WebKit`, `CloudKit`, `AuthenticationServices`, `Translation`, and `NSEvent`/`NSWindow`), a direct code port is impossible. Instead, we will build a clean-room Rust workspace with:

1. **OS-native WebViews**: `webkitgtk-6.0` (GTK4) on Linux and `WebView2` on Windows — preserving Search's tiny footprint, instant cold start, and low idle RAM (~35–50 MB at rest).
2. **Batteries Included + Userscripts**: Native ad blocking (`Shield`), Hide Elements (`Curtain`), Reading Mode, smart page darkener (`Dusk`), Site CSS/JS Boosts, `.user.js` Userscripts, OS-keychain Password Manager, WebAuthn Passkeys, and Site Side Panel — intentionally omitting a Chrome Web Store MV3 runtime.
3. **Shared Rust Core + Thin Native OS Shells**: All state, tab/space/profile logic, persistence, ad-block rules, userscript matching, Folder Sync, and MCP protocol live in platform-agnostic Rust crates, driving thin native UI shells (`pane-linux` first, then `pane-windows` on the exact same trait boundary).
4. **Full Feature Parity Across 4 Milestones**:
   - **Milestone 1**: Core Daily-Driver Browser (Linux GTK4 + `webkit6`)
   - **Milestone 2**: Search's Signature Power Features (Split View, Curtain, Reader, Dusk, Boosts/Userscripts, PiP, Peek, Vault/Passwords/Passkeys, Side Panel, Pin/Live Folders, Importers)
   - **Milestone 3**: Specialized Subsystems (Folder Sync wire-compatible with macOS Search, Coding Agent Control & Bench MCP, Local AI `llama.cpp` engine, Offline Translation via Bergamot)
   - **Milestone 4**: Windows Native Shell (`pane-windows` on Win32 + `WebView2`) & Cross-Platform Packaging/CI

---

## User Review Required

> [!IMPORTANT]
> **Trademark & Naming**: Per [Search/README.md](file:///home/m/Documents/search%20browser/Search/README.md#L144), `"Search"` and its icon belong to Office Commun. This plan uses **`pane-browser`** (binary `pane`, crates `pane-*`) as a working name in `/home/m/Documents/search browser/pane-browser/`. Let me know if you prefer a different project/binary name before Milestone 1 starts.

> [!IMPORTANT]
> **5 Strictly Apple-Only Features Replaced or Omitted**:
> - **Apple Passwords app pairing** → Replaced by native OS Keyring (`libsecret`/KWallet on Linux, Windows Credential Manager/DPAPI on Windows) + CSV/browser password import.
> - **iCloud CloudKit Sync (`CKSyncEngine`)** → Replaced by **Folder Sync** (`SyncMerge` LWW-CRDT JSON files in a user-chosen Syncthing/Dropbox/OneDrive/Nextcloud folder, wire-compatible with macOS Search's `Sync.swift`).
> - **Apple Handoff** → Omitted in V1 (can later integrate with KDE Connect / Folder Sync "other devices" open-tab lists).
> - **Safari `.appex` Extensions & Chrome Web Store** → Replaced by Batteries Included features + `.user.js` Userscripts + Site CSS/JS Boosts.
> - **AppleScript (`Search.sdef`)** → Replaced by local Unix socket / named pipe IPC (`pane-bench` + `pane-mcp`).

> [!WARNING]
> **Linux System Dependencies Required to Build Milestone 1**:
> Building `pane-linux` requires Rust (`cargo`/`rustc` ≥ 1.82) plus native GTK4 & WebKitGTK 6.0 dev headers (`libgtk-4-dev`, `libadwaita-1-dev` [optional], `libwebkitgtk-6.0-dev`, `libsecret-1-dev`, `pkg-config`, `cmake`, `clang`/`g++` for Milestone 3 `llama.cpp` & Bergamot). On Milestone 1 start, we will verify which packages are already present on this machine before installing anything.

---

## Architecture Overview

```mermaid
flowchart TD
    subgraph Core["Shared Platform-Agnostic Rust Core"]
        PC["pane-core\n(BrowserState, Tabs, Spaces, Profiles,\nSplitTree, Bookmarks, History, Session,\nShield rules, Curtain, Userscripts, SyncMerge)"]
        PP["pane-platform\n(WebEngine, WebViewHandle, VaultStore,\nIpcTransport, Notifier, HotKey traits)"]
        PS["pane-scripts\n(Embedded JS/CSS: Curtain, Dusk, Reader,\nForms/Autofill, Peek, PiP, PageOutline)"]
        PM["pane-mcp\n(search-mcp & bench-mcp stdio servers\nover local socket/pipe)"]
    end

    subgraph Linux["Linux Native Shell (Milestones 1-3)"]
        PL["pane-linux\n(GTK4 Window, Sidebar/TopBar, Overlay,\nCommandBar, SplitPaned, PiP Window)"]
        WK["WebKitGTK 6.0\n(WebKitWebView, WebKitNetworkSession,\nWebKitUserContentFilterStore, Inspector)"]
        LS["Linux OS Services\n(libsecret/KWallet, XDG Portals,\nAF_UNIX sockets, Landlock/seccomp)"]
    end

    subgraph Windows["Windows Native Shell (Milestone 4)"]
        PW["pane-windows\n(Win32 / DirectComposition or WinUI3\nWindow, Sidebar, SplitView, PiP)"]
        WV2["WebView2\n(ICoreWebView2, CoreWebView2Environment,\nWebResourceRequested + adblock-rust)"]
        WS["Windows OS Services\n(Credential Manager / DPAPI,\nwebauthn.dll / Windows Hello, Named Pipes)"]
    end

    subgraph Sidecars["Optional Local Sidecars (Milestone 3)"]
        AI["pane-ai-engine\n(C++ llama.cpp JSON-lines worker,\nVulkan / CUDA / CPU, sandboxed)"]
        TR["pane-translate\n(Bergamot / Marian NMT local worker,\nzero network calls)"]
    end

    PC --> PP
    PC --> PS
    PL --> PC
    PL --> PP
    PL --> WK
    PL --> LS
    PW --> PC
    PW --> PP
    PW --> WV2
    PW --> WS
    PM <-->|"JSON-RPC over Unix Socket / Pipe"| PC
    PC <-->|"stdin/stdout JSON-lines + fd 3"| AI
    PC <-->|"IPC / in-process FFI"| TR
```

### Core Design Principles (Matching Search's DNA)
1. **Lazy WebView Construction**: Every `Tab` starts as pure Rust metadata (`url`, `title`, `favicon`, `scroll_y`, `sleep_state`). No `WebKitWebView` or `ICoreWebView2` is allocated until the tab is selected — keeping 200+ restored tabs near ~40 MB RAM and instant launch.
2. **Process-Isolated Profiles & Spaces**: Each `Profile` (and any "signed-out" `Space`) maps to its own `WebKitNetworkSession` (Linux) or `CoreWebView2Environment` + `UserDataFolder` (Windows); private tabs use ephemeral in-memory sessions.
3. **Zero-Cost At-Rest Idle**: No background polling timers, no Chromium helper fleet, no telemetry, no account walls.
4. **Isolated Script Worlds**: All injected browser scripts (`Curtain`, `Dusk`, `Reader`, `Forms`, `PageOutline`, `AgentControl`) run in a dedicated `WebKitScriptWorld` (Linux) / isolated execution context (Windows), never polluting page globals or leaking secrets to page JS.

---

## Proposed Changes

All new code lives in `/home/m/Documents/search browser/pane-browser/` as a Cargo workspace.

### Workspace Structure

#### [NEW] `pane-browser/Cargo.toml`
Workspace manifest defining:
- `crates/pane-core` — Pure Rust domain model, persistence, fuzzy matching, ad-block rule compiler, userscript parser, `SyncMerge` CRDT, agent consent state machine, browser importers.
- `crates/pane-platform` — OS abstraction traits (`WebEngine`, `WebView`, `Keychain`, `Translator`, `AiRunner`, `IpcSocket`).
- `crates/pane-scripts` — Versioned JS/CSS assets embedded via `include_str!`, tested with Node/Vitest or headless WebKit.
- `crates/pane-linux` — GTK4 + `webkit6` native Linux browser binary (`pane`).
- `crates/pane-windows` — Win32 + `WebView2` native Windows browser binary (`pane.exe`, compiled under `#[cfg(windows)]` / Milestone 4).
- `crates/pane-mcp` — Standalone `pane-mcp` & `pane-bench` CLI/MCP stdio binaries talking to the running browser over `agent.sock` / `bench.sock`.
- `engine/` — Portable C++17 `pane-ai-engine` (`llama.cpp` JSON-lines worker adapted from [search-ai-engine.cpp](file:///home/m/Documents/search%20browser/Search/Engine/search-ai-engine.cpp)).

---

### Milestone 1: Daily-Driver Core (Shared Core + Linux GTK4 / WebKitGTK 6.0)

#### 1.1 `pane-platform` — Platform Trait Boundary
##### [NEW] `pane-browser/crates/pane-platform/src/lib.rs`
Defines the strict OS boundary so `pane-core` never imports GTK, WebKit, or Win32:
```rust
pub trait WebViewHandle: Send + Sync {
    fn navigate(&self, url: &str);
    fn reload(&self, bypass_cache: bool);
    fn go_back(&self);
    fn go_forward(&self);
    fn stop(&self);
    fn set_zoom(&self, level: f64);
    fn set_muted(&self, muted: bool);
    fn find_in_page(&self, query: &str, forward: bool, case_sensitive: bool);
    fn clear_find(&self);
    fn eval_isolated(&self, world: &str, js: &str, cb: Box<dyn FnOnce(Result<String, String>) + Send>);
    fn add_user_stylesheet(&self, id: &str, css: &str, at_start: bool);
    fn remove_user_stylesheet(&self, id: &str);
    fn set_content_filter_enabled(&self, enabled: bool);
    fn open_inspector(&self);
    fn capture_png(&self, cb: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>);
    fn suspend_and_destroy(&self); // Used when sleeping a tab
}

pub trait VaultBackend: Send + Sync {
    fn list_metadata(&self, host: Option<&str>) -> Result<Vec<KeptLogin>, VaultError>;
    fn read_secret(&self, host: &str, user: &str) -> Result<String, VaultError>;
    fn save(&self, login: &Login) -> Result<(), VaultError>;
    fn delete(&self, host: &str, user: &str) -> Result<(), VaultError>;
}
```

#### 1.2 `pane-core` — Domain State & Persistence
##### [NEW] `pane-browser/crates/pane-core/src/`
One file per concern, mirroring Search's clean module layout:
- `state.rs` — `BrowserState`, `WindowState`, `Tab` (lazy `TabLifecycle::{Unbuilt, Live, Sleeping}`), `PinDef`, `TabGroup`, `Space` (with `isolated_session: bool`, colour/gradient, icon), `Profile`.
- `session.rs` — Atomic JSON session persistence (`~/.local/share/pane/` on Linux, `%LOCALAPPDATA%\Pane\` on Windows), debounced writes, crash-loop guard, undo-close stack (`Ctrl+Shift+T`).
- `omnibox.rs` — Unified URL vs. search query classifier, custom search engines + site keyword shortcuts (`yt cats`), typo-tolerant fuzzy scoring across open tabs, bookmarks, history, and browser commands (`AddressCommands`).
- `history.rs` & `bookmarks.rs` — Fast SQLite (FTS5) or compact JSON stores with instant prefix/substring search, nested bookmark folders, and per-space history isolation option.
- `prefs.rs` — Typed preferences with defaults matching Search's minimal-first philosophy (vertical sidebar on by default, ad blocker on, no telemetry).
- `shield.rs` — Built-in tracker/ad domain & filter list compiler emitting:
  - WebKit JSON content-blocker format (for Linux `WebKitUserContentFilterStore` — zero runtime JS cost!).
  - Adblock-rust / EasyList filter set (for Windows `WebView2` `WebResourceRequested` + custom EasyList subscriptions on both OSes).
  - Per-host pause/resume (`shield.paused`).
- `sleep.rs` — Idle tab sleep scheduler (configurable inactivity timeout + memory-budget LRU sleeper), respecting `keep_awake` sites, active audio/media, and active WebRTC/calls.
- `downloads.rs` — Download lifecycle state machine (progress, pause/resume/cancel, stall detection, drag-out path).

#### 1.3 `pane-linux` — Native GTK4 + WebKitGTK 6.0 Shell
##### [NEW] `pane-browser/crates/pane-linux/src/`
- `app.rs` & `window.rs` — `gtk4::Application` + headerless/minimal `gtk4::ApplicationWindow`, custom window drag area on empty tab strip, light/dark/system CSS theme tokens (`design.rs` mirroring `Design.swift`), optional Space wash tinting.
- `sidebar.rs` & `topbar.rs` — Windowed/virtualized vertical tab column (`GtkListView` / recycled rows so 400+ tabs scroll at 120 Hz without frame drops, directly avoiding the SwiftUI `ForEach` bottleneck documented in [PERF-NOTES.md](file:///home/m/Documents/search%20browser/Search/PERF-NOTES.md)), collapsible with `Ctrl+S` (and hover-reveal over `GtkOverlay`), plus top-bar layout toggle (`Ctrl+Shift+S`), icons-only mode, pinned grid/rows, and Space switcher footer.
- `command_bar.rs` — Floating `GtkOverlay` / `GtkPopover` Command Bar (`Ctrl+L` edit address, `Ctrl+T` new tab, `Ctrl+K` tab switcher) with keyboard-first navigation (`↑`/`↓`/`Enter`/`Shift+Enter`/`Esc`).
- `webview.rs` — `webkit6::WebView` host with:
  - Lazy creation on tab activation (`TabLifecycle::Unbuilt → Live`).
  - Per-profile / per-isolated-space `webkit6::NetworkSession` and ephemeral session for Private tabs.
  - `WebKitUserContentFilterStore` compiling `Shield` JSON rules asynchronously at startup with 1s readiness gate on first load (mirroring `Shield.whenReady`).
  - Native `WebKitWebInspector` docked/undocked DevTools (`F12` / `Ctrl+Shift+I`).
  - Custom context menus (Open in New Tab, Open in Private Tab, Open in Split View, Copy Clean Link, Inspect Element).
- `downloads_ui.rs`, `find_bar.rs`, `settings_page.rs`, `internal_pages.rs` — Native GTK panels + `pane://settings`, `pane://history`, `pane://bookmarks`, `pane://passwords` views.
- `shortcuts.rs` — Configurable keybindings mapped cleanly to Linux/Windows conventions (`Ctrl` replacing macOS `⌘`, `Alt` replacing `⌥`, `Ctrl+Tab` MRU switcher).

---

### Milestone 2: Search's Signature Power Features (Linux First, Core Shared)

#### 2.1 Split View (2–4 Panes)
##### [NEW] `pane-core/src/split.rs`, `pane-linux/src/split_view.rs`
- Recursive or flat `SplitGroup` (up to 4 panes with persisted width ratios per Space, active pane focus outline, `Alt+Ctrl+N` split current page, `Alt`-click link into split, drag tab onto page edge to split, pinned split pairs).
- Rendered via nested `gtk4::Paned` containers with smooth divider resizing and per-pane floating mini-controls.

#### 2.2 Hide Elements (`Curtain`), Reading Mode, Dusk, Boosts & Userscripts
##### [NEW] `pane-core/src/curtain.rs`, `pane-core/src/dusk.rs`, `pane-core/src/userscripts.rs`, `pane-scripts/js/*.js`
- **Curtain (`Ctrl+Shift+H`)**: Interactive DOM hover-outline & click picker in isolated script world, generating guarded CSS selectors (`Veil { selector, label, print, family, shape }` with FNV-1a fingerprint guard matching [Curtain.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/Curtain.swift)), plus optional move/resize mode and "What's hidden here" drawer (`Ctrl+Shift+U`).
- **Reading Mode (`Ctrl+Shift+R`)**: Embedded Readability extractor rendered in a clean, customizable serif/sans/mono reader view (light/sepia/dark).
- **Dusk (`Ctrl+Shift+D`)**: Port of [Dusk.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/Dusk.swift) luminance sampling + dark-twin CSS rule synthesis (preserving images/SVGs, leaving already-dark pages and Google Docs alone, per-site override).
- **Site CSS/JS Boosts & `.user.js` Userscripts**:
  - Full `==UserScript==` metadata block parser (`@match`, `@include`, `@exclude`, `@run-at`, `@grant`, `@require`) in `pane-core/src/userscripts.rs`.
  - Injected via `WebKitUserContentManager` (Linux) / `AddScriptToExecuteOnDocumentCreated` (Windows) with a safe `GM_*` bridge (`GM_getValue`/`GM_setValue`, `GM_addStyle`, `GM_xmlhttpRequest` via Rust backend).

#### 2.3 Picture-in-Picture, Link Peek, Site Side Panel & Capture
##### [NEW] `pane-linux/src/pip.rs`, `pane-linux/src/peek.rs`, `pane-linux/src/side_panel.rs`, `pane-linux/src/capture.rs`
- **PiP (`Ctrl+Shift+P`)**: Floating always-on-top borderless GTK4 window hosting the reparented video / mini-player (including Google Meet auto-float on tab switch, with return-to-tab button).
- **Link Peek (`Shift`-click)**: Modal overlay card (`GtkOverlay` / child `WebKitWebView`) with "Expand to Tab" and `Esc` dismiss.
- **Site Side Panel**: Persistent per-space side webview beside the main stage (for Claude, ChatGPT, docs, notes — sharing the space's session/cookies).
- **Pin Folders & Live RSS/Atom Folders**: Collapsible folders in the pinned strip + background feed poller (`pane-core/src/live_folders.rs`).
- **Capture**: Element/region/full-page screenshot tool copying to clipboard or saving to Downloads.

#### 2.4 Passwords (`Vault`), WebAuthn Passkeys & Browser Importers
##### [NEW] `pane-linux/src/vault_linux.rs`, `pane-core/src/forms.rs`, `pane-core/src/import/*.rs`
- **Vault**: Linux `oo7` / `libsecret` (GNOME Keyring & KWallet Secret Service D-Bus API) storing credentials tagged `pane-browser`, reading metadata without secrets until autofill/copy (matching [Vault.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/Vault.swift)).
- **Form Autofill**: Isolated-world login/OTP/contact field detector + anchored `GtkPopover` credential picker under the focused input (strictly HTTPS-only or matching clear-HTTP flag, main-frame origin verified, never exposed to page JS).
- **Passkeys / WebAuthn**: Native FIDO2/CTAP2 via `authenticator-rs` / `libfido2` bridged to `navigator.credentials` (and WebKitGTK's WebAuthn support where available), with origin strictly derived from the WebView's security origin.
- **Browser Importers (`pane-core/src/import/`)**: One-click import of bookmarks, history, spaces/pins, and logins (CSV/SQLite) from **Chrome, Chromium, Brave, Edge, Firefox, Zen, Arc, Vivaldi**.

---

### Milestone 3: Specialized Subsystems

#### 3.1 Folder Sync (Wire-Compatible with macOS Search)
##### [NEW] `pane-core/src/sync_merge.rs`, `pane-core/src/sync_folder.rs`
- Exact Rust port of [SyncMerge.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/SyncMerge.swift):
  - `SyncFile { format: 1, device, name, scope, written, items }` and `SyncEntry { v, t, d }` with identical tie-breaking (`t` > `d` > tombstone > lexicographical `v`), 365-day tombstone TTL, and `wholeKinds` safety guard against accidental empty-file wipes.
  - Watched via `notify` crate + 30s fallback pass + window-focus pass.
  - Works seamlessly over **Syncthing, Dropbox, Nextcloud, OneDrive, or iCloud Drive** — meaning a user can even sync spaces, pins, pin folders, bookmarks, and settings between **Linux, Windows, and macOS Search**!

#### 3.2 Coding Agent Control & Bench MCP
##### [NEW] `pane-core/src/agent_control.rs`, `pane-linux/src/ipc_socket.rs`, `crates/pane-mcp/src/main.rs`
- Port of [AgentControl.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/AgentControl.swift):
  - Opt-in Developer setting listening on `0600` Unix domain socket (`$XDG_RUNTIME_DIR/pane/agent.sock` on Linux, AF_UNIX/named pipe on Windows) with peer UID verification (`SO_PEERCRED` / `GetNamedPipeClientProcessId`).
  - Interactive per-connection consent banner (`Allow` / `Don't Allow` / `Always allow` pinned by executable path + SHA-256 hash), persistent `Stop` pill, 5-minute idle timeout, and strict sandbox rules (agent-owned tabs only, optional read-only view of user tabs, never private tabs, password/card/OTP fields redacted from DOM text and blacked out in screenshots, `http`/`https` only).
  - `pane-mcp` (stdio MCP server for Claude Code / Codex / Antigravity) and `pane-bench` (CLI + isolated headless test harness) speaking the same socket protocol.

#### 3.3 Local AI Engine ("On This Device")
##### [NEW] `pane-browser/engine/pane-ai-engine.cpp`, `pane-browser/engine/CMakeLists.txt`, `pane-core/src/ai_engine.rs`
- Cross-platform port of [search-ai-engine.cpp](file:///home/m/Documents/search%20browser/Search/Engine/search-ai-engine.cpp) against pinned `llama.cpp`:
  - Identical JSON-lines stdin/stdout protocol (`ready`, `piece`, `done`, `stop`, `error`) and Qwen3 ChatML prompt-injection-safe tokenization.
  - GPU acceleration via **Vulkan** (Linux AMD/Intel/NVIDIA & Windows AMD/Intel/NVIDIA) with automatic **CPU (AVX2/NEON)** fallback.
  - Process sandboxing: Linux `Landlock` + `seccomp-bpf` (zero network, read-only open model fd 3) and Windows `Job Object` + restricted token / AppContainer.
  - On-demand download with SHA-256 verification and 5-minute idle teardown so idle browser RAM stays unaffected.

#### 3.4 Offline Page Translation
##### [NEW] `pane-core/src/translate.rs`, `pane-scripts/js/translate.js`
- Uses **Bergamot / Marian NMT** (Mozilla's open-source offline translation engine used in Firefox Translations) via Rust FFI (`bergamot-translator`) + `whatlang` language detection, with on-demand language model downloads cached locally.
- Reuses Search's DOM-preserving text-node/attribute replacement design from [Translate.swift](file:///home/m/Documents/search%20browser/Search/Sources/Search/Translate.swift) (inline `[1]`, `[2]` span markers, viewport-first batching, `MutationObserver` for dynamic content, instant "Show Original", zero network traffic during translation).

---

### Milestone 4: Windows Native Shell (`pane-windows`) & Cross-Platform CI

#### 4.1 `pane-windows` — Win32 + WebView2 Shell
##### [NEW] `pane-browser/crates/pane-windows/src/`
Implements `pane-platform` traits for Windows 10/11:
- `window.rs` & `ui.rs` — Native Win32 / Direct2D (or WinUI 3 via `windows-rs`) borderless Mica/Acrylic window with custom titlebar drag, vertical/top tab bar, Split View divider panes, and floating layered popup windows (`WS_EX_TOPMOST` / owned popups) for Command Bar, Link Peek, and PiP (cleanly avoiding WebView2 airspace issues!).
- `webview2.rs` — `ICoreWebView2Controller` + `CoreWebView2Environment` per profile/isolated space (plus `IsInPrivateModeEnabled` for Private tabs), `AddScriptToExecuteOnDocumentCreated` for Curtain/Dusk/Userscripts/Forms, native Chromium DevTools (`OpenDevToolsWindow`), and `WebResourceRequested` wired to `adblock-rust` for Shield.
- `vault_windows.rs` — Windows Credential Manager (`CredReadW`/`CredWriteW`) + DPAPI / Windows Hello (`UserConsentVerifier`) before password reveal/autofill.
- `ipc_windows.rs` — Named pipes / Windows `AF_UNIX` sockets with owner-only DACL for `pane-mcp` and `pane-bench`.

#### 4.2 Packaging & CI
##### [NEW] `pane-browser/.github/workflows/ci.yml`
- Linux matrix: `cargo test --workspace`, GTK4/`webkit6` build, `.AppImage` / `.deb` / Flatpak manifest.
- Windows matrix: `cargo test -p pane-core`, `pane-windows` build, MSIX / NSIS installer bundling the tiny WebView2 bootstrapper (~15 MB total).

---

## Verification Plan

### Automated Tests
1. **Rust Core Unit & Property Tests** (runs on Linux & Windows with zero GUI needed):
   ```bash
   cargo test --workspace
   ```
   Covers: `Omnibox` URL/search/fuzzy ranking, `SplitTree` layout math, `Session` serialization & crash-loop protection, `Shield` WebKit JSON + EasyList rule compilation, `Curtain` selector & FNV-1a guard generation, `Userscripts` header parsing & `@match` globbing, `SyncMerge` CRDT commutativity/idempotency/tombstone tests (mirroring `SyncTests.swift`), `AgentConsent` security state machine (mirroring `AgentControlTests.swift`), and browser importer fixtures.
2. **Injected JS Script Tests**:
   Node-based DOM harness verifying `Curtain`, `Dusk`, `Reader`, `Forms` (reusing Search's public HTML fixtures in [Tests/FieldFixtures/](file:///home/m/Documents/search%20browser/Search/Tests/FieldFixtures)), and `Translate` inline-marker round-trips.
3. **Headless End-to-End Integration Suite (`pane-bench`)**:
   Using `xvfb-run` on Linux CI + `pane-bench` / `pane-mcp` against local HTTP test servers (just like Search's `Tests/*.py`), verifying:
   - Lazy tab restore (process count == 1 at idle with 50 restored tabs; RSS/PSS memory budget check).
   - Ad blocker blocking third-party tracker requests before network send.
   - Space & Private tab cookie isolation.
   - Split View pane creation, resizing, focus routing, and restart persistence.
   - Hide Elements persistence across reloads.
   - Agent Control consent rejection, password field redaction, and `Stop` termination.
   - Local AI engine JSON-lines streaming + prompt-injection escaping + sandbox denial of file/network access.

### Manual Verification
- Cold launch speed & idle RAM check (`smem` / `/proc/<pid>/smaps_rollup` PSS) on a blank tab and with 100+ restored tabs.
- Visual polish on Wayland & X11 (HiDPI scaling, light/dark system theme switching, smooth sidebar collapse/hover-reveal, Split View drag-to-edge, PiP floating across workspaces).
- Real-world site matrix: YouTube (ad blocking + PiP + keyboard shortcuts), Google Docs/Sheets (scrolling + Dusk exclusion), GitHub (Userscripts + Passkeys), Gmail/banking sign-ins (Vault autofill popover).
- Cross-OS Folder Sync round-trip: edit spaces/pins/bookmarks on Linux `pane` ↔ Syncthing folder ↔ macOS `Search` (and later Windows `pane`).
