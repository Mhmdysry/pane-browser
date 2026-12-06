# Plan 06 — UI & Ultra-Thin Icon Polish + Drag-Resizable Non-Jumping Sidebar

**Status:** Completed & Installed (`a426f14`, CI run `47655444710`)  
**Owner:** Antigravity  
**Baseline Commit:** `9affc5e`

## Problem Statement

1. **Random sidebar width jumps:** Previously [`src/ui/window.rs`](../../src/ui/window.rs) placed `sidebar` and `main_col` inside a horizontal `GtkBox` where `sidebar.set_width_request(240)` only set a *minimum* width. Inside [`SidebarView`](../../src/ui/sidebar.rs), `scroll` used `PolicyType::Never` horizontally without disabling natural width propagation, and sidebar labels did not bound `width_chars`. As tabs loaded or page titles changed, GTK4 propagated untruncated label natural widths up to the sidebar, making the panel resize erratically.
2. **Icon consistency & weight:** The bundled symbolic SVGs in [`src/ui/icons.rs`](../../src/ui/icons.rs) were drawn on a coarse `16×16` grid with `1.5px` strokes, making several glyphs (notably `settings`, `reload`, `folder`, `pin`, and `space-*`) look chunky and uneven at 16px, and tabs without favicons reused the magnifying glass (`pane-search-symbolic`).
3. **Full-surface visual polish:** The single-row HeaderBar, pill address bar, sidebar sections & dock, New Tab page, popovers, Find Bar, and surface contrast between sidebar, inset wash, and webview cards needed cohesive macOS/Safari-meets-Arc polish while staying resilient against CachyOS's `WhiteSur-Dark` GTK4 theme.

---

## Architecture & File Changes

### 1. Drag-Resizable, Non-Jumping Sidebar (`180–380px`, persisted)
- [`src/core/session.rs`](../../src/core/session.rs): Export `SIDEBAR_MIN_WIDTH` (`180`), `SIDEBAR_MAX_WIDTH` (`380`), `SIDEBAR_DEFAULT_WIDTH` (`240`), `clamp_sidebar_width`, and `sidebar_width: i32` on `SessionData` / `SessionSnapshot` (with backward-compatible `serde(default)` and clamping on load/snapshot).
- [`src/ui/window.rs`](../../src/ui/window.rs): Replace the outer horizontal `GtkBox` with `gtk4::Paned(Horizontal)` (`.pane-root-paned`), clamp divider drags to `180..=380`, debounce persistence on drag, and restore the saved width on toggle/startup.
- [`src/ui/sidebar.rs`](../../src/ui/sidebar.rs): Set `scroll.set_propagate_natural_width(false)`, `dock_scroll.set_propagate_natural_width(false)`, `Overflow::Hidden`, and `EllipsizeMode::End` + `set_width_chars(1)` across every sidebar label so page titles can never widen the sidebar.

### 2. Ultra-Thin SF-Symbols-Inspired Icon Overhaul
- [`src/ui/icons.rs`](../../src/ui/icons.rs): Bump `ICON_CACHE_VERSION` to `"m2b-v4"`; upgrade `symbolic_svg` to `viewBox="0 0 24 24"` with `stroke-width="1.5"` (~1.0px optical stroke at 16px) and explicit GTK 4.24 `xmlns:gpa` / `foreground-stroke` / `foreground-fill` attributes; redraw all 36 icons cleanly and add `lock`, `globe`, and `page`.

### 3. Single-Row Safari/macOS-Style HeaderBar & Address Bar Polish
- [`src/ui/window.rs`](../../src/ui/window.rs): Group left navigation controls (`sidebar` | `back`, `forward`, `reload`), add dynamic leading status icon in `address_entry` (`pane-lock-symbolic` + `.is-secure` for HTTPS, `pane-globe-symbolic` for HTTP, `pane-search-symbolic` for blank/search), and add `.pane-nav-active` state on `split_btn` when active tab is split.

### 4. Sidebar Density, New Tab Page, Popovers, Find Bar & Surface Contrast
- [`src/ui/sidebar.rs`](../../src/ui/sidebar.rs): Use `pane-page-symbolic` (blank) / `pane-globe-symbolic` (loaded without favicon) instead of `pane-search-symbolic`, add `.lazy` cue on unloaded restored tabs, Space accent dots in Space header & dock, indented folder rows, tinted Favorite initial badges, and polished Create Folder / Space editor popovers.
- [`src/ui/new_tab.rs`](../../src/ui/new_tab.rs): Add leading `pane-search-symbolic` icon inside pill search entry and deterministic tinted Top Sites initial badges (`.pane-tint-0..5`).
- [`src/ui/find_bar.rs`](../../src/ui/find_bar.rs): Add leading `pane-search-symbolic` inside `.pane-find-entry`, `.pane-find-count` styling, and clean horizontal bar alignment.
- [`src/ui/downloads.rs`](../../src/ui/downloads.rs): Add crisp Downloads popover heading, styled empty state, and flat pill action buttons.
- [`src/ui/style.css`](../../src/ui/style.css): 3-level surface contrast, centered 1px `.pane-root-paned > separator` hairline resize handle, `38px` HeaderBar & pill address bar, unified popovers, and `.pane-tint-0..5` badge colors scoped cleanly at `STYLE_PROVIDER_PRIORITY_USER + 1`.
