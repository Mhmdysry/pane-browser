> **Label:** `Plan 04 · Milestone 2B (Visual Overhaul, Spaces & Pins, Split View)`  
> **Status:** Approved — Ready for Implementation (Copilot)  
> **Date:** 2026-12-02  
> **Target Crate:** `pane-browser` (`gtk4 = 0.11 [v4_12]`, `webkit6 = 0.6`, Rust 2021, zero new dependencies)  
> **Reference Codebase (read-only):** `../Search/Sources/Search/` (`Split.swift`, `Spaces.swift`, `Pins.swift`, `PinFolders.swift`)

# Pane Browser — Milestone 2B Implementation Plan (Detailed Spec)

## 1. Goal & Scope

Milestone 2A (Daily-Driver Essentials) is implemented, passing CI (`cebf79f`), and validated on CachyOS.

**Milestone 2B** turns Pane into a polished, cohesive Arc/Search-inspired daily-driver workspace on Linux (GTK4 + WebKitGTK 6.0) across four pillars:

1. **Arc/Search-Style Visual Overhaul**:
   - Framed, rounded web content cards (`border-radius: 10px`, `Overflow::Hidden`, `6–8px` inset stage frame) subtly tinted with the active Space's accent wash (`7%` light / `11%` dark).
   - **Bundled monochrome symbolic SVG icons** replacing every Unicode toolbar/sidebar character (`◧`, `←`, `→`, `↻`, `{ }`, `↓`, `⚙`, `↑`, `×`, `+`) — crisp on HiDPI, auto-recolored for Dark/Light themes, and immune to incomplete custom icon themes like `Mkos-Big-Sur-Night`.
   - **Custom Pane SVG app icon** (`assets/app.pane.Browser.svg`) shipped in the release artifact and wired into `pane.desktop` + `ApplicationWindow::set_icon_name`.
   - **Hover-reveal tab close buttons**, smooth CSS transitions, and tighter, cleaner HeaderBar/Sidebar rhythm.
   - **Native GTK4 New Tab Page** (0ms render, zero `WebKitWebProcess`): centered Pane mark, pill search/URL entry (honoring active `SearchEngine` + bangs), auto-populated **Top Sites** grid (deduplicated by host from `HistoryStore`), and subtle shortcut hints.
2. **Spaces (Multi-Workspace + Per-Space Cookie Isolation)**:
   - Space 1 (`Personal`, fixed UUID `00000000-0000-0000-0000-000000000001`) reuses existing `~/.local/share/pane/webkit-data` and `~/.cache/pane/webkit-cache` (**zero sign-outs on upgrade**).
   - Additional Spaces have a name, symbolic icon, 6-color accent (`None`, `Blue`, `Green`, `Orange`, `Red`, `Violet`), and **default to an isolated `webkit6::NetworkSession`** (`~/.local/share/pane/spaces/<id>/webkit-data`), with a toggle to share sign-ins with Personal.
   - Bottom Space icon dock in the sidebar, Space Create/Edit popover, per-Space last-active tab memory, and shortcuts (`Alt+1..9`, `Ctrl+Alt+Left/Right`).
3. **Pinned Tabs & Collapsible Folders (Three-Zone Sidebar)**:
   - **Zone 1 — Favorites Grid**: 2–3 column square icon cards per Space. Stores `home_url` separately from live navigation URL: clicking switches to the live tab; clicking an already-active Favorite returns it to `home_url`. Closing a pinned tab (`Ctrl+W`) unloads its `WebView` to free RAM while keeping the pin.
   - **Zone 2 — Pinned Rows & Collapsible Folders**: persistent rows and expandable folders above a divider.
   - **Zone 3 — Regular Tabs**: normal tabs below the divider + right-click context menu on every tab/pin.
4. **Split View (2–4 Resizable Panes)**:
   - Port of `Search/Sources/Search/Split.swift`: `TabSplit` holding **2 to 4 tabs** (`MAX_SPLIT_PANES = 4`), `Horizontal` or `Vertical` axis, proportional clamped `sizes` (min `0.20` for 2 panes, `0.10` for 3–4 panes), and `focused` pane tracking.
   - Rendered via nested `gtk4::Paned` containers inside `SplitStage`. Focused pane shows a `2px` Space-tinted focus ring; clicking anywhere inside an unfocused pane immediately focuses it and syncs the shared `HeaderBar`, Find bar, Zoom, and Shield controls.
   - Grouped visually as a split pill in the sidebar and persisted in `session.json` (v2).

**Explicitly Out of Scope (Deferred to Milestone 2C)**:
- Curtain (Hide Elements), Reading Mode, Dusk darkener. Do **not** add them in M2B.

---

## 2. Hard Constraints & Pitfalls to Avoid

> [!CAUTION]
> **1. NEVER run `cargo build`, `cargo check`, `cargo clippy`, or `cargo test` locally.**
> This machine has 3.6 GB RAM. Every build, test, and clippy check runs **only** in GitHub Actions (`.github/workflows/build.yml`, `archlinux:latest` container).

> [!IMPORTANT]
> **2. Follow `../HANDOFF.md` strictly.**
> - Before editing files, list them under `## In progress` in `../HANDOFF.md`.
> - Never touch files listed by the other agent.
> - After finishing each phase (or the full milestone), remove your entries from `## In progress` and prepend a short note under `## Latest notes` (commits, CI run ID, files touched, what remains).
> - Run `graphify` (`pane-browser/graphify-out/`) after structural refactors to verify zero import cycles.

> [!WARNING]
> **3. Rust Edition 2021 + GTK4 + Clippy Technical Traps (read carefully!):**
> - **Trap A — `RefCell` borrow held across `if let` in Rust 2021**:
>   `if let Some(x) = self.inner.borrow().foo() { self.mutate(); }` **PANICS** with `RefCell already borrowed`! Always bind `let x = self.inner.borrow().foo(); if let Some(x) = x { ... }`. Never hold a `Ref`/`RefMut` across any GTK signal trigger, `activate_tab`, `refresh_ui`, `persist_*`, or `WebView` call.
> - **Trap B — GTK4 widget single-parent rule (`SplitStage`)**:
>   A `webkit6::WebView` can only have ONE parent widget at a time. Calling `stack.add_named(&wv, ...)` or `box.append(&wv)` when `wv.parent().is_some()` **panics** in GTK4! Always track currently mounted widgets in `SplitStage` and explicitly detach from the old parent (`card.remove(&wv)` or `parked_stack.remove(&wv)`) before attaching to the new parent, while keeping a strong clone in `HashMap<Uuid, WebView>` so the refcount never hits zero.
> - **Trap C — GTK4 `Popover` parenting warnings**:
>   When attaching a `Popover` to a dynamically rebuilt sidebar row (`popover.set_parent(&row)`), always call `popover.unparent()` in `connect_closed` (or clear popovers before removing children from `tab_list_box`) so GTK4 never logs `Finalizing GtkBox, but it still has children left: GtkPopover`. Even cleaner: own **one** reusable context-menu `Popover` parented to `sidebar` (or `window`) and reposition it with `set_pointing_to`!
> - **Trap D — `gtk4::IconTheme::add_search_path` directory layout**:
>   GTK4 discovers unthemed SVG files directly inside a directory passed to `icon_theme.add_search_path(&dir)` when files are named `<icon-name>-symbolic.svg` right inside `dir` (no `index.theme` required). Write files to `$XDG_CACHE_HOME/pane/icons/<name>-symbolic.svg` and call `IconTheme::for_display(&display).add_search_path(&dir)` once on startup before constructing widgets.
> - **Trap E — `cargo clippy --all-targets -- -D warnings`**:
>   - Avoid functions with >7 parameters (`clippy::too_many_arguments`) — group arguments into structs (e.g. `SidebarSnapshot`, `SidebarCallbacks`, `SplitMountArgs`).
>   - Avoid complex inline closure types (`clippy::type_complexity`) — use `type` aliases or callback structs.
>   - Avoid `into_*` on `&self` (`clippy::wrong_self_convention`) — use `to_*`.
>   - Keep `Cargo.toml` dependencies unchanged (zero new crates needed!).
> - **Trap F — Zero sign-out upgrade compatibility**:
>   `PERSONAL_SPACE_ID` (`00000000-0000-0000-0000-000000000001`) MUST use `data_dir().join("webkit-data")` and `cache_dir().join("webkit-cache")`, NOT `spaces/<id>/...`. And `SessionData` v2 MUST deserialize existing v1 `session.json` files without error via `#[serde(default = ...)]`.

---

## 3. Architecture & File Map

```mermaid
flowchart TD
    subgraph CORE["src/core/ (Pure Rust — Unit-Tested in CI)"]
        SP["spaces.rs [NEW]"]
        PN["pins.rs [NEW]"]
        SPL["splits.rs [NEW]"]
        TABS["tab_model.rs [MOD]"]
        SESS["session.rs [MOD]"]
        HIST["history.rs [MOD]"]
        ADDR["address.rs / settings.rs / downloads.rs / shield_rules.rs"]
    end

    subgraph UI["src/ui/ (GTK4 + WebKitGTK 6.0)"]
        WIN["window.rs [MOD] (~650-850 LOC, coordinator)"]
        ICONS["icons.rs [NEW] (bundled symbolic SVGs)"]
        THEME["theme.rs [NEW] (dynamic Space CSS wash & focus ring)"]
        NEWTAB["new_tab.rs [NEW] (native GTK4 New Tab + Top Sites)"]
        SIDE["sidebar.rs [NEW] (Favorites, Pins/Folders, Tabs/Splits, Space dock)"]
        STAGE["split_stage.rs [NEW] (rounded cards, parked Stack, 2-4 Paned tree)"]
        WV["webview.rs [MOD] (build_session_for_space)"]
        DL["downloads.rs [MOD] (symbolic icon + attach_session)"]
        FB["find_bar.rs [MOD] (symbolic icons)"]
        CSS["style.css [MOD] (framed Arc/Search styling)"]
    end

    CORE --> UI
    ASSETS["assets/app.pane.Browser.svg [NEW]"] --> ICONS
```

---

## 4. Phased Implementation Plan

Execute in **4 clean, verifiable phases**. Push after each phase (or Phase 1, then Phase 2, then Phase 3, then Phase 4) and confirm GitHub Actions (`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`) is green before moving on.

---

### Phase 1 — Pure Core Models, V2 Session Migration & Unit Tests

**Goal**: Implement all pure-Rust state models and persistence with thorough unit tests; zero GUI breakage.

#### 1.1 [NEW] `pane-browser/src/core/spaces.rs`

Exact constants & types:
```rust
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::session::data_dir;

pub const SPACES_VERSION: u32 = 1;
pub const PERSONAL_SPACE_ID: Uuid = Uuid::from_u128(1);

pub const SPACE_ICONS: &[&str] = &[
    "home",
    "work",
    "code",
    "terminal",
    "reading",
    "music",
    "ideas",
    "globe",
    "heart",
    "shopping",
];

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SpaceAccent {
    #[default]
    None,
    Blue,
    Green,
    Orange,
    Red,
    Violet,
}
```
Methods on `SpaceAccent`:
- `pub const ALL: &'static [SpaceAccent] = &[None, Blue, Green, Orange, Red, Violet];`
- `pub fn label(self) -> &'static str` (`"None"`, `"Blue"`, `"Green"`, `"Orange"`, `"Red"`, `"Violet"`).
- `pub fn rgb(self) -> Option<(u8, u8, u8)>` (matching `Search/Sources/Search/Spaces.swift`):
  - `None` → `Option::None`
  - `Blue` → `Some((66, 133, 245))`
  - `Green` → `Some((51, 168, 115))`
  - `Orange` → `Some((245, 158, 51))`
  - `Red` → `Some((230, 84, 102))`
  - `Violet` → `Some((158, 102, 230))`
- `pub fn wash_rgba(self, dark: bool) -> String`:
  - Returns `"transparent"` for `None`; otherwise `format!("rgba({r}, {g}, {b}, {alpha:.2})")` where `alpha = if dark { 0.11 } else { 0.07 }`.
- `pub fn ring_rgba(self) -> String`:
  - Returns `"alpha(@window_fg_color, 0.32)"` for `None`; otherwise `format!("rgba({r}, {g}, {b}, 0.72)")`.
- `pub fn swatch_css(self) -> String`:
  - Returns `"alpha(@window_fg_color, 0.25)"` for `None`; otherwise `format!("rgb({r}, {g}, {b})")`.

`Space` struct:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Space {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub accent: SpaceAccent,
    #[serde(default = "default_space_icon")]
    pub icon: String,
    /// If true, reuses Personal's NetworkSession (cookies/logins).
    /// Personal always uses the primary session regardless of this flag.
    #[serde(default)]
    pub shares_sign_ins: bool,
}
```
Methods on `Space`:
- `pub fn personal() -> Self` (`id: PERSONAL_SPACE_ID`, `name: "Personal"`, `accent: SpaceAccent::None`, `icon: "home"`, `shares_sign_ins: true`).
- `pub fn is_personal(&self) -> bool { self.id == PERSONAL_SPACE_ID }`
- `pub fn icon_name(&self) -> String` — validates `self.icon` is in `SPACE_ICONS` (else `"home"` if personal, `"work"` otherwise) and returns `format!("pane-space-{key}-symbolic")`.
- `pub fn uses_isolated_session(&self) -> bool { !self.is_personal() && !self.shares_sign_ins }`

`SpaceStore` struct:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceStore {
    #[serde(default = "default_spaces_version")]
    pub version: u32,
    #[serde(default = "default_spaces")]
    spaces: Vec<Space>,
}
```
Methods on `SpaceStore`:
- `pub fn spaces_path() -> PathBuf { data_dir().join("spaces.json") }`
- `pub fn load(path: &Path) -> Self` (atomic read, guarantees `PERSONAL_SPACE_ID` is always present at index 0 if missing/corrupt).
- `pub fn save(&self, path: &Path) -> io::Result<()>` (atomic write via `.json.tmp` + `fs::rename`, same pattern as `session.rs`).
- `pub fn spaces(&self) -> &[Space]`
- `pub fn get(&self, id: Uuid) -> Option<&Space>`
- `pub fn get_mut(&mut self, id: Uuid) -> Option<&mut Space>`
- `pub fn index_of(&self, id: Uuid) -> Option<usize>`
- `pub fn id_at(&self, index: usize) -> Option<Uuid>`
- `pub fn relative_id(&self, current: Uuid, delta: isize) -> Option<Uuid>` (wrapping with `rem_euclid`)
- `pub fn create(&mut self, name: String, accent: SpaceAccent, icon: String, shares_sign_ins: bool) -> Uuid` (trims empty name to `"Space"`).
- `pub fn update(&mut self, id: Uuid, name: String, accent: SpaceAccent, icon: String, shares_sign_ins: bool) -> bool` (keeps `shares_sign_ins = true` on Personal).
- `pub fn delete(&mut self, id: Uuid) -> bool` (returns `false` if `id == PERSONAL_SPACE_ID`; otherwise removes Space and returns `true`).

**Required unit tests in `spaces.rs`**:
1. `default_always_contains_personal_and_refuses_to_delete_it`
2. `new_space_defaults_to_isolated_session_unless_shared`
3. `atomic_save_and_load_round_trip_preserves_order_and_personal_guard`
4. `relative_navigation_wraps_around`
5. `accent_wash_and_ring_rgba_formatting`

---

#### 1.2 [NEW] `pane-browser/src/core/pins.rs`

Exact types:
```rust
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::address::fallback_title;
use crate::core::session::data_dir;

pub const PINS_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinFolder {
    pub id: Uuid,
    pub space_id: Uuid,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinEntry {
    pub id: Uuid,
    pub space_id: Uuid,
    pub home_url: String,
    pub title: String,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub folder_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinStore {
    #[serde(default = "default_pins_version")]
    pub version: u32,
    #[serde(default)]
    folders: Vec<PinFolder>,
    #[serde(default)]
    pins: Vec<PinEntry>,
}
```
Methods on `PinStore`:
- `pub fn pins_path() -> PathBuf { data_dir().join("pins.json") }`
- `pub fn load(path: &Path) -> Self` & `pub fn save(&self, path: &Path) -> io::Result<()>` (atomic `.json.tmp` + rename).
- `pub fn get_pin(&self, pin_id: Uuid) -> Option<&PinEntry>`
- `pub fn favorites_for(&self, space_id: Uuid) -> Vec<&PinEntry>` (where `p.space_id == space_id && p.is_favorite`)
- `pub fn root_pinned_rows_for(&self, space_id: Uuid) -> Vec<&PinEntry>` (where `p.space_id == space_id && !p.is_favorite && p.folder_id.is_none()`)
- `pub fn folders_for(&self, space_id: Uuid) -> Vec<&PinFolder>`
- `pub fn pins_in_folder(&self, folder_id: Uuid) -> Vec<&PinEntry>` (where `!p.is_favorite && p.folder_id == Some(folder_id)`)
- `pub fn add_pin(&mut self, space_id: Uuid, home_url: String, title: String, is_favorite: bool, folder_id: Option<Uuid>) -> Uuid`
  - If `is_favorite == true`, force `folder_id = None` (favorites live in the top square grid).
  - Fallback title via `fallback_title(&home_url)` if `title.trim().is_empty()`.
- `pub fn remove_pin(&mut self, pin_id: Uuid) -> Option<PinEntry>`
- `pub fn set_favorite(&mut self, pin_id: Uuid, is_favorite: bool) -> bool` (clears `folder_id` if promoted to favorite).
- `pub fn move_pin_to_folder(&mut self, pin_id: Uuid, folder_id: Option<Uuid>) -> bool` (sets `is_favorite = false` and verifies folder belongs to same space if `Some`).
- `pub fn move_pin_to_space(&mut self, pin_id: Uuid, target_space_id: Uuid) -> bool` (clears `folder_id`).
- `pub fn create_folder(&mut self, space_id: Uuid, name: String) -> Uuid` (trims empty name to `"Folder"`).
- `pub fn rename_folder(&mut self, folder_id: Uuid, name: String) -> bool`
- `pub fn toggle_folder_collapsed(&mut self, folder_id: Uuid) -> Option<bool>`
- `pub fn delete_folder(&mut self, folder_id: Uuid) -> bool` (unnests all pins in `folder_id` by setting their `folder_id = None`, then removes folder).
- `pub fn remove_space(&mut self, space_id: Uuid)` (removes folders & pins for deleted space).

**Required unit tests in `pins.rs`**:
1. `favorite_and_row_pin_partitioning_per_space`
2. `folder_create_collapse_and_delete_unnests_pins`
3. `promoting_folder_pin_to_favorite_clears_folder`
4. `atomic_save_and_load_round_trip`

---

#### 1.3 [NEW] `pane-browser/src/core/splits.rs`

Exact port of `Search/Sources/Search/Split.swift`:
```rust
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_SPLIT_PANES: usize = 4;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SplitAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TabSplit {
    pub id: Uuid,
    pub space_id: Uuid,
    pub tabs: Vec<Uuid>,
    #[serde(default)]
    pub axis: SplitAxis,
    #[serde(default)]
    pub sizes: Vec<f64>,
    #[serde(default)]
    pub focused: Option<Uuid>,
}
```
Methods on `TabSplit`:
- `pub fn new(space_id: Uuid, tabs: Vec<Uuid>, axis: SplitAxis) -> Option<Self>` — deduplicates while preserving order, truncates to `MAX_SPLIT_PANES`, returns `None` if `< 2` tabs; initializes `sizes = Self::even_sizes(tabs.len())` and `focused = tabs.first().copied()`.
- `pub fn even_sizes(count: usize) -> Vec<f64>` (`vec![1.0 / count as f64; count]`).
- `pub fn min_share(count: usize) -> f64` (`if count <= 2 { 0.2 } else { 0.1 }`).
- `pub fn clamp_sizes(sizes: &[f64]) -> Vec<f64>`:
  - If `sizes.is_empty()` return empty; if `len == 1` return `vec![1.0]`.
  - If `len == 2`: `let a = if sizes[0].is_finite() { sizes[0].clamp(0.2, 0.8) } else { 0.5 }; return vec![a, 1.0 - a];`.
  - For 3 or 4: replace non-finite/non-positive with `1.0`, normalize to sum `1.0`, clamp each `>= 0.1` and redistribute excess from panes above `0.1` so final sum is `1.0` (exact iterative redistribution within 1e-6).
- `pub fn is_full(&self) -> bool { self.tabs.len() >= MAX_SPLIT_PANES }`
- `pub fn contains(&self, tab_id: Uuid) -> bool { self.tabs.contains(&tab_id) }`
- `pub fn partner(&self, tab_id: Uuid) -> Option<Uuid>`: next tab to the right, or previous tab if last.
- `pub fn insert_pane(&mut self, tab_id: Uuid, beside: Option<Uuid>) -> bool`: returns `false` if full or already contains `tab_id`; inserts right after `beside` (or at end), resets `sizes = Self::even_sizes(self.tabs.len())`, sets `focused = Some(tab_id)`.
- `pub fn remove_pane(&mut self, tab_id: Uuid) -> bool`: removes `tab_id` and its size share, re-normalizes remaining sizes via `clamp_sizes`, updates `focused` to partner if removed tab was focused; returns `self.tabs.len() >= 2`.
- `pub fn set_sizes(&mut self, sizes: &[f64])`: applies `clamp_sizes` when `sizes.len() == self.tabs.len()`.
- `pub fn toggle_axis(&mut self)` (`Horizontal` ↔ `Vertical`).
- `pub fn cycle_focus(&mut self, delta: isize) -> Option<Uuid>` (cycles `focused` through `self.tabs` wrapping with `rem_euclid`).

`SplitStore` struct:
```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SplitStore {
    splits: Vec<TabSplit>,
}
```
Methods on `SplitStore`:
- `pub fn from_restored(splits: Vec<TabSplit>, valid_tabs: &HashSet<Uuid>) -> Self` (prunes invalid tab IDs and drops any split with `< 2` valid tabs).
- `pub fn all(&self) -> &[TabSplit]`
- `pub fn split_for_tab(&self, tab_id: Uuid) -> Option<&TabSplit>`
- `pub fn split_for_tab_mut(&mut self, tab_id: Uuid) -> Option<&mut TabSplit>`
- `pub fn split_by_id_mut(&mut self, split_id: Uuid) -> Option<&mut TabSplit>`
- `pub fn add_or_split(&mut self, space_id: Uuid, anchor_tab: Uuid, new_tab: Uuid, axis: SplitAxis) -> Option<Uuid>`:
  - First removes `new_tab` from any existing split it belongs to (dissolving that split if `< 2` left).
  - If `anchor_tab` is already in a split in `space_id`: calls `insert_pane(new_tab, Some(anchor_tab))` (returns `None` if already at 4 panes).
  - Otherwise creates a new `TabSplit::new(space_id, vec![anchor_tab, new_tab], axis)` with `focused = Some(new_tab)`.
- `pub fn remove_tab(&mut self, tab_id: Uuid) -> Option<Uuid>`: removes `tab_id` from its split, dissolves split if `< 2` remain, returns the surviving `partner` tab ID if any.
- `pub fn remove_space(&mut self, space_id: Uuid)`

**Required unit tests in `splits.rs`**:
1. `split_supports_up_to_four_panes_and_rejects_fifth`
2. `removing_pane_renormalizes_sizes_and_dissolves_below_two`
3. `clamp_sizes_enforces_minimum_shares_and_sums_to_one`
4. `cycle_focus_and_toggle_axis_work`
5. `from_restored_prunes_missing_tabs_and_dissolves_orphans`

---

#### 1.4 [MODIFY] `pane-browser/src/core/tab_model.rs`

Keep existing constructors (`TabEntry::new_blank`, `TabEntry::new_with_url`) defaulting `space_id = PERSONAL_SPACE_ID` and `pin_id = None` so existing tests keep passing, and add:
- Fields on `TabEntry`:
  - `pub space_id: Uuid`
  - `pub pin_id: Option<Uuid>`
- New constructors:
  - `pub fn new_blank_in_space(space_id: Uuid) -> Self`
  - `pub fn new_with_url_in_space(space_id: Uuid, url: String, title: Option<String>, is_built: bool, pin_id: Option<Uuid>) -> Self`
- Fields on `TabList`:
  - `tabs: Vec<TabEntry>`
  - `active_id: Option<Uuid>`
  - `active_by_space: HashMap<Uuid, Uuid>`
- New/updated methods on `TabList`:
  - `pub fn from_restored_with_spaces(tabs: Vec<TabEntry>, active_space_id: Uuid, active_tab_id: Option<Uuid>, active_by_space: HashMap<Uuid, Uuid>) -> Self` (ensures at least one tab exists in `active_space_id` and selects saved active tab for that space). Keep `from_restored(tabs, active_id)` delegating to `PERSONAL_SPACE_ID`.
  - `pub fn active_by_space(&self) -> &HashMap<Uuid, Uuid>`
  - `pub fn tabs_in_space(&self, space_id: Uuid) -> Vec<&TabEntry>`
  - `pub fn regular_tabs_in_space(&self, space_id: Uuid) -> Vec<&TabEntry>` (where `t.pin_id.is_none()`)
  - `pub fn find_by_pin(&self, pin_id: Uuid) -> Option<&TabEntry>`
  - `pub fn ensure_active_in_space(&mut self, space_id: Uuid) -> Uuid`: switches active selection to `active_by_space[space_id]` (if valid and in `space_id`), else first tab in `space_id`, else creates a new blank tab in `space_id`.
  - `pub fn select(&mut self, id: Uuid) -> bool`: also updates `active_by_space.insert(tab.space_id, id)`.
  - `pub fn select_relative_in_space(&mut self, space_id: Uuid, delta: isize) -> Option<Uuid>` (cycles only tabs in `space_id`).
  - `pub fn select_index_in_space(&mut self, space_id: Uuid, index: usize) -> Option<Uuid>` (selects `index`-th tab in `space_id` — used by `Ctrl+1..9`).
  - `pub fn move_to_space(&mut self, tab_id: Uuid, target_space_id: Uuid) -> Option<Uuid>`: updates `tab.space_id`, clears `pin_id`, and if `tab_id` was active in the old space, selects a neighbor (or creates blank tab if old space became empty) and returns the new active ID for the old space.
  - `pub fn close_in_space(&mut self, id: Uuid) -> Option<TabEntry>`: removes `id`, selects a neighbor in the **same space** if `id` was active, and creates a blank tab in that space ONLY if that space now has zero tabs left.
  - `pub fn remove_space_tabs(&mut self, space_id: Uuid) -> Vec<Uuid>`: removes all tabs belonging to `space_id` and returns their IDs (so UI can destroy their `WebView`s).

---

#### 1.5 [MODIFY] `pane-browser/src/core/session.rs`

- Set `pub const SESSION_VERSION: u32 = 2;`.
- Update `SavedTab`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct SavedTab {
      pub id: Uuid,
      pub url: String,
      pub title: String,
      #[serde(default = "default_personal_space_id")]
      pub space_id: Uuid,
      #[serde(default)]
      pub pin_id: Option<Uuid>,
  }
  ```
- Update `SessionData`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
  pub struct SessionData {
      pub version: u32,
      pub active_tab_id: Option<Uuid>,
      #[serde(default = "default_personal_space_id")]
      pub active_space_id: Uuid,
      #[serde(default)]
      pub active_tab_by_space: HashMap<Uuid, Uuid>,
      pub tabs: Vec<SavedTab>,
      #[serde(default)]
      pub splits: Vec<TabSplit>,
      #[serde(default = "default_true")]
      pub shield_enabled: bool,
      #[serde(default)]
      pub shield_paused_hosts: Vec<String>,
      #[serde(default = "default_true")]
      pub sidebar_visible: bool,
  }
  ```
- Note `PartialEq` (not `Eq`) because `TabSplit` contains `Vec<f64>`.
- Use a struct `SessionSnapshot<'a>` (or keep `from_runtime` <= 7 args) to avoid `clippy::too_many_arguments`!
- Add unit test `v1_session_json_migrates_cleanly_to_personal_space` testing deserialization of an exact v1 JSON payload (without `active_space_id`, `active_tab_by_space`, `splits`, `space_id`, `pin_id`).

---

#### 1.6 [MODIFY] `pane-browser/src/core/history.rs`

Add:
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopSite {
    pub url: String,
    pub title: String,
    pub host: String,
    pub visit_count: u32,
}
```
And method on `HistoryStore`:
```rust
pub fn top_sites(&self, limit: usize) -> Vec<TopSite>
```
Logic:
- Group `self.entries` by `normalized_host(&entry.url)` (skip entries with no http/https host).
- For each host, accumulate `total_visits: u32`, and keep the representative entry with highest `(visit_count, last_visited)` (preferring shorter/root URLs on tie so `youtube.com` wins over a long watch URL if tied).
- Sort descending by `(total_visits, representative.last_visited, host)` and `.take(limit)`.
- Add unit test `top_sites_deduplicates_by_host_and_ranks_by_visits`.

#### 1.7 [MODIFY] `pane-browser/src/core/mod.rs`
- Add `pub mod pins;`, `pub mod spaces;`, `pub mod splits;`.

**Phase 1 CI Gate**: Commit & push Phase 1 (`feat(core): add spaces, pins, splits, v2 session, and top sites models`), verify CI green.

---

### Phase 2 — Visual Overhaul, Bundled Symbolic Icons, Pane App Icon & Native New Tab Page

**Goal**: Replace plain prototype styling and Unicode glyphs with crisp bundled monochrome SVGs, rounded framed webview canvas, Space CSS theme provider, native GTK4 New Tab page, and custom Pane desktop app icon.

#### 2.1 [NEW] `pane-browser/assets/app.pane.Browser.svg`
- Clean 128×128 original vector SVG icon for **Pane**:
  - Rounded dark-slate background (`rx="28"`, subtle vertical gradient `#1E2430` → `#12161F`, subtle `1px` top highlight).
  - Inside: a crisp asymmetric split-window graphic representing **Pane** (left narrow translucent sidebar pane + right two-column rounded pane cards in crisp `#E8F0FF` / `#6BA4FF` accent).
- Update `.github/workflows/build.yml` `Stage release artifact` step:
  ```yaml
  cp assets/app.pane.Browser.svg dist/app.pane.Browser.svg
  ```

#### 2.2 [NEW] `pane-browser/src/ui/icons.rs`
- `const ICON_CACHE_VERSION: &str = "m2b-v1";`
- Embed clean 16×16 (`viewBox="0 0 16 16"`) monochrome symbolic SVGs (`fill="none" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"` — GTK4 treats `#bebebe` / solid stroke in `*-symbolic.svg` as the symbolic recolor channel and automatically recolors it to `@window_fg_color` in Dark and Light themes!).
- Required symbolic icons (every single one named `pane-<name>-symbolic`):
  - **Chrome / Nav**: `sidebar`, `back`, `forward`, `reload`, `stop`, `plus`, `close`, `shield-on`, `shield-off`, `download`, `inspector`, `settings`, `search`, `up`, `down`
  - **Pins / Folders / Splits**: `pin`, `pin-filled`, `folder`, `folder-open`, `chevron-right`, `chevron-down`, `reset-home`, `split-h`, `split-v`, `unsplit`
  - **Spaces** (matching `SPACE_ICONS`): `space-home`, `space-work`, `space-code`, `space-terminal`, `space-reading`, `space-music`, `space-ideas`, `space-globe`, `space-heart`, `space-shopping`
- Functions:
  - `pub fn register_icon_theme()`:
    - Writes `$XDG_CACHE_HOME/pane/icons/<name>-symbolic.svg` + `$XDG_CACHE_HOME/pane/icons/.version` (skips writes if `.version` matches `ICON_CACHE_VERSION`).
    - Also writes `$XDG_CACHE_HOME/pane/icons/app.pane.Browser.svg` from `include_str!("../../assets/app.pane.Browser.svg")` so `window.set_icon_name(Some("app.pane.Browser"))` works even before desktop install!
    - Registers `&icons_dir` with `gtk4::IconTheme::for_display(&display).add_search_path(&icons_dir)`.
  - `pub fn icon_image(icon_name: &str, pixel_size: i32) -> gtk4::Image`
  - `pub fn icon_button(icon_name: &str, tooltip: &str) -> gtk4::Button` (adds `.pane-nav-btn`, sets `Image::from_icon_name` as child, sets tooltip).

#### 2.3 [NEW] `pane-browser/src/ui/theme.rs`
- `#[derive(Clone)] pub struct SpaceThemeProvider { provider: CssProvider }`
- `new()`: creates `CssProvider`, registers on `gdk::Display::default()` at `STYLE_PROVIDER_PRIORITY_APPLICATION + 1`.
- `apply(&self, accent: SpaceAccent, dark: bool)`:
  Loads dynamic CSS via `self.provider.load_from_string(&css)`:
  ```css
  @define-color pane_space_wash <accent.wash_rgba(dark)>;
  @define-color pane_space_ring <accent.ring_rgba()>;
  @define-color pane_space_swatch <accent.swatch_css()>;
  ```
- Detect dark mode via `gtk4::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme())` OR checking GTK theme name containing `"dark"`/`"night"` (since CachyOS user runs `Mkos-Big-Sur-Night`!). Write a clean helper `pub fn is_dark_theme() -> bool`:
  ```rust
  pub fn is_dark_theme() -> bool {
      let Some(settings) = gtk4::Settings::default() else {
          return true;
      };
      if settings.is_gtk_application_prefer_dark_theme() {
          return true;
      }
      settings
          .gtk_theme_name()
          .is_some_and(|name| {
              let lower = name.to_ascii_lowercase();
              lower.contains("dark") || lower.contains("night")
          })
  }
  ```

#### 2.4 [NEW] `pane-browser/src/ui/new_tab.rs`
- `pub struct NewTabConfig`:
  - `pub space_name: String`
  - `pub space_icon: String`
  - `pub engine_name: String`
  - `pub top_sites: Vec<TopSite>`
  - `pub compact: bool` (true when inside a narrow split pane)
- `pub fn build_new_tab_view(config: &NewTabConfig, on_submit: Rc<dyn Fn(String)>, on_open_url: Rc<dyn Fn(String)>) -> GtkBox`:
  - Centered `GtkBox` with `.pane-newtab` class (`hexpand`, `vexpand`, `halign: Center`, `valign: Center`).
  - Header: `icon_image("app.pane.Browser", 40)` (or `28` when compact) + `"Pane"` title + pill Space badge (`icon_image(&config.space_icon, 12)` + `space_name`).
  - Search bar (`Entry`, `.pane-newtab-search`, `width_chars: if compact { 26 } else { 46 }`, placeholder `format!("Search {} or enter website", config.engine_name)`): on `connect_activate`, calls `on_submit(entry.text().to_string())`.
  - **Top Sites Grid** (`gtk4::FlowBox`, `max_children_per_line: if compact { 2 } else { 4 }`, `selection_mode: None`, `homogeneous: true`, `row_spacing: 10`, `column_spacing: 10`):
    - Shown when `!config.top_sites.is_empty()`.
    - Each tile is a `.pane-topsite-card` `Button` showing a rounded monochrome initial badge (first uppercase ASCII letter of `site.host`) + ellipsized title/host + tooltip `site.url`. Clicking calls `on_open_url(site.url.clone())`.
  - When `!config.compact`: subtle shortcut hint footer (`Ctrl+L Address · Ctrl+T New Tab · Ctrl+Shift+D Split · Alt+1–9 Spaces`).

#### 2.5 [MODIFY] `pane-browser/src/ui/downloads.rs` & `pane-browser/src/ui/find_bar.rs`
- In `downloads.rs`:
  - Replace `button.set_label("↓")` with `button.set_icon_name("pane-download-symbolic")`.
  - Add `pub fn attach_session(&self, session: &NetworkSession)` so Phase 3 can connect every isolated Space's `NetworkSession::connect_download_started` to the same `DownloadManager`. Refactor `new(session)` to call `manager.attach_session(session)`.
- In `find_bar.rs`:
  - Replace `Button::with_label("↑")`, `"↓"`, `"×"` with `icon_button("pane-up-symbolic", ...)`, `icon_button("pane-down-symbolic", ...)`, `icon_button("pane-close-symbolic", ...)`.

#### 2.6 [MODIFY] `pane-browser/src/ui/style.css`
Upgrade CSS with clean, modern Arc/Search-inspired framing:
- `.pane-window`, `.pane-headerbar`, `.pane-sidebar`, `.pane-stage` tinted softly via `background-image: linear-gradient(@pane_space_wash, @pane_space_wash);` (layering over GTK's native `@window_bg_color` so Dark and Light themes remain 100% readable!).
- `.pane-headerbar`: `min-height: 40px; padding: 2px 6px; box-shadow: none; border-bottom: none;`
- `.pane-stage`: `padding: 0 8px 8px 0;` (or `0 8px 8px 8px` when sidebar is collapsed — toggle class `.sidebar-hidden`).
- `.pane-card`: `border-radius: 10px; border: 1px solid alpha(@window_fg_color, 0.11); background-color: @window_bg_color;`
- `.pane-card.focused`: `border: 2px solid @pane_space_ring;` (only applied when `is_split == true` so single-pane view stays ultra-clean!).
- `.pane-tab-row .pane-tab-close { opacity: 0; transition: opacity 120ms ease; }` and `.pane-tab-row:hover .pane-tab-close, .pane-tab-row.active .pane-tab-close { opacity: 0.72; }`
- `.pane-fav-tile`: square rounded card (`min-width: 56px; min-height: 48px; border-radius: 10px; background-color: alpha(@window_fg_color, 0.05);`), `.pane-fav-tile.active` highlighted with `background-color: alpha(@window_fg_color, 0.14); border: 1px solid @pane_space_ring;`.
- `.pane-section-divider`: `min-height: 1px; background-color: alpha(@window_fg_color, 0.09); margin: 6px 4px;`.
- `.pane-folder-header`: compact collapsible folder row with subtle icon + label.
- `.pane-split-group`: `border-radius: 9px; background-color: alpha(@window_fg_color, 0.04); border: 1px solid alpha(@window_fg_color, 0.08); padding: 2px; margin: 2px 0;`.
- `.pane-space-dock`: compact bottom bar in sidebar (`padding-top: 6px; border-top: 1px solid alpha(@window_fg_color, 0.08);`) with `.pane-space-btn` and `.pane-space-btn.active` pill highlight.
- `.pane-newtab-search`: `border-radius: 999px; min-height: 40px; padding: 0 16px; font-size: 14px;`.
- `.pane-topsite-card`: `border-radius: 10px; padding: 10px 8px; background-color: alpha(@window_fg_color, 0.045); border: 1px solid alpha(@window_fg_color, 0.07);` with subtle `:hover` tint.
- `.pane-paned > separator`: `min-width: 6px; min-height: 6px; background: transparent;` (giving breathing room between split cards showing the Space wash!).

**Phase 2 CI Gate**: Wire `icons::register_icon_theme()`, `SpaceThemeProvider`, `new_tab::build_new_tab_view`, and symbolic icons in `window.rs` / `downloads.rs` / `find_bar.rs`; commit & push (`feat(ui): visual overhaul, bundled symbolic icons, and native New Tab`), verify CI green.

---

### Phase 3 — Spaces (Cookie Isolation), Pinned Tabs/Folders & `sidebar.rs` Extraction

**Goal**: Extract sidebar rendering & context menus out of `window.rs` into `src/ui/sidebar.rs`, wire multi-Space `NetworkSession` isolation, and enable Favorites grid + Pinned rows + Collapsible Pin Folders.

#### 3.1 [MODIFY] `pane-browser/src/ui/webview.rs`
Add:
```rust
pub fn build_session_for_space(space_id: Uuid, is_personal: bool) -> NetworkSession {
    let (web_data, web_cache) = if is_personal {
        (data_dir().join("webkit-data"), cache_dir().join("webkit-cache"))
    } else {
        (
            data_dir().join("spaces").join(space_id.to_string()).join("webkit-data"),
            cache_dir().join("spaces").join(space_id.to_string()).join("webkit-cache"),
        )
    };
    let _ = fs::create_dir_all(&web_data);
    let _ = fs::create_dir_all(&web_cache);
    let session = NetworkSession::new(
        Some(&web_data.to_string_lossy()),
        Some(&web_cache.to_string_lossy()),
    );
    if let Some(data_manager) = session.website_data_manager() {
        data_manager.set_favicons_enabled(true);
    }
    session
}
```
Keep `build_persistent_session()` calling `build_session_for_space(PERSONAL_SPACE_ID, true)`.

#### 3.2 [NEW] `pane-browser/src/ui/sidebar.rs`
Clean snapshot-driven UI module (no direct `RefCell<WindowInner>` dependency — zero borrow-cycle risk!):
- `pub struct SidebarSnapshot`:
  - `pub spaces: Vec<Space>`
  - `pub active_space_id: Uuid`
  - `pub favorites: Vec<PinEntry>`
  - `pub folders: Vec<PinFolder>`
  - `pub folder_pins: HashMap<Uuid, Vec<PinEntry>>`
  - `pub root_pins: Vec<PinEntry>`
  - `pub regular_tabs: Vec<TabEntry>`
  - `pub pin_tabs: HashMap<Uuid, TabEntry>` (maps `pin_id` → live/lazy `TabEntry` if instantiated)
  - `pub active_tab_id: Option<Uuid>`
  - `pub splits: Vec<TabSplit>` (splits in `active_space_id`)
  - `pub favicons: HashMap<Uuid, gdk::Texture>`
  - `pub shield_enabled: bool`
- `pub struct SidebarCallbacks`:
  - `pub on_new_tab: Rc<dyn Fn()>`
  - `pub on_select_tab: Rc<dyn Fn(Uuid)>`
  - `pub on_close_tab: Rc<dyn Fn(Uuid)>`
  - `pub on_activate_pin: Rc<dyn Fn(Uuid)>`
  - `pub on_reset_pin_home: Rc<dyn Fn(Uuid)>`
  - `pub on_pin_tab: Rc<dyn Fn(Uuid, bool)>` (`(tab_id, as_favorite)`)
  - `pub on_unpin: Rc<dyn Fn(Uuid)>`
  - `pub on_move_pin_to_folder: Rc<dyn Fn(Uuid, Option<Uuid>)>`
  - `pub on_create_folder: Rc<dyn Fn(String)>`
  - `pub on_toggle_folder: Rc<dyn Fn(Uuid)>`
  - `pub on_delete_folder: Rc<dyn Fn(Uuid)>`
  - `pub on_move_tab_to_space: Rc<dyn Fn(Uuid, Uuid)>`
  - `pub on_split_with_tab: Rc<dyn Fn(Uuid)>`
  - `pub on_unsplit_tab: Rc<dyn Fn(Uuid)>`
  - `pub on_switch_space: Rc<dyn Fn(Uuid)>`
  - `pub on_create_space: Rc<dyn Fn(String, SpaceAccent, String, bool)>`
  - `pub on_update_space: Rc<dyn Fn(Uuid, String, SpaceAccent, String, bool)>`
  - `pub on_delete_space: Rc<dyn Fn(Uuid)>`
  - `pub on_toggle_global_shield: Rc<dyn Fn()>`
- `SidebarView` struct owning:
  - `root: GtkBox` (`.pane-sidebar`, width `240`)
  - `header_space_btn: Button` (opens Edit Current Space popover)
  - `scroll_content: GtkBox` (holds Zone 1 Favorites FlowBox, Zone 2 Folders & Pinned rows, Divider, Zone 3 Regular Tabs & Split Pills)
  - `space_dock: GtkBox` (bottom Space icon strip + `+` New Space popover button + compact Shield icon toggle)
  - `context_popover: Popover` (**single reusable popover** parented to `root`, rebuilt on right-click — completely eliminates GTK4 `Finalizing GtkBox` popover warnings!)
- **Favorites Grid behavior**:
  - `FlowBox` with `max_children_per_line(3)`, `min_children_per_line(2)`, `homogeneous(true)`.
  - Each tile shows `18×18` favicon (if loaded for its tab) OR clean bold initial letter, tooltip with title + `home_url`.
  - Left-click calls `on_activate_pin(pin.id)`.
  - Right-click opens `context_popover` with: *Return to Pinned URL*, *Move to Pinned List*, *Open in Split View*, *Close Tab (Free RAM)* (if built), *Unpin*.
- **Pinned Rows & Folders behavior**:
  - Small `+ Folder` action button beside a quiet `"Pinned"` micro-header (or in the folder context menu) with an inline popover entry to create a folder.
  - Clicking a folder row toggles `collapsed` (`pane-chevron-down-symbolic` / `pane-chevron-right-symbolic` + `pane-folder-open-symbolic` / `pane-folder-symbolic`).
  - Right-clicking a folder offers *Delete Folder (Keep Pins)*.
  - Right-clicking any regular tab offers: *Pin as Favorite*, *Pin to Sidebar*, *Open in Split View* (or *Unsplit* if already in split), *Move to Space → `<other spaces>`*, *Close Tab*.
- **Space Create / Edit Popover**:
  - Name `Entry`
  - 6 circular accent color swatch buttons (`SpaceAccent::ALL`)
  - 10 symbolic icon picker buttons (`SPACE_ICONS`)
  - `gtk4::CheckButton` ("Share logins with Personal") — hidden/disabled for Personal
  - Save button + Delete Space button (for non-Personal Spaces)

#### 3.3 [MODIFY] `pane-browser/src/ui/window.rs`
- Store `spaces: SpaceStore`, `pins: PinStore`, `splits: SplitStore`, `sessions: HashMap<Uuid, NetworkSession>`, `active_space_id: Uuid` in `WindowInner`.
- Helper `session_for_space(&self, space_id: Uuid) -> NetworkSession`:
  - Checks if `space.uses_isolated_session()`. If `false`, returns `sessions[&PERSONAL_SPACE_ID]`.
  - If `true`, lazily creates via `build_session_for_space(space_id, false)`, attaches `self.downloads.attach_session(&session)`, inserts into `sessions`, and returns it.
- Implement `activate_pin(pin_id)`:
  - If a tab with `pin_id` exists:
    - If already active AND `tab.url != pin.home_url`, navigate it back to `pin.home_url`!
    - Else activate it (`activate_tab(tab_id, true)`).
  - Else create `TabEntry::new_with_url_in_space(pin.space_id, pin.home_url, Some(pin.title), false, Some(pin.id))`, add to `tabs`, and `activate_tab(id, true)`.
- Implement `close_tab(id)`:
  - If `tab.pin_id.is_some()`: remove its `WebView` from `SplitStage` & `webviews` (freeing RAM!), mark `tab.is_built = false`, remove from any split, and select another tab in the same space — **do NOT delete the `PinEntry`**.
  - If regular tab: remove from `tabs` via `close_in_space(id)`, remove from `splits`, remove `WebView`, activate next tab in space.
- Add shortcuts:
  - `Alt+1`..`Alt+9` → switch to Space at index `0..8`
  - `Ctrl+Alt+Left` / `Ctrl+Alt+Right` → previous / next Space
  - `Ctrl+D` → pin/unpin active tab (to pinned list; or unpin if already pinned)
  - Update `Ctrl+1..9` and `Ctrl+Tab` / `Ctrl+Shift+Tab` to scope to `active_space_id`.

**Phase 3 CI Gate**: Commit & push (`feat: add Spaces with cookie isolation, Pinned Tabs/Folders, and sidebar module`), verify CI green.

---

### Phase 4 — Split View Stage (2–4 Resizable Panes) & Final Polish

**Goal**: Implement `SplitStage` supporting 2–4 resizable horizontal/vertical panes with Space-tinted focus rings, HeaderBar synchronization, sidebar split pill grouping, and full session persistence.

#### 4.1 [NEW] `pane-browser/src/ui/split_stage.rs`
Exact state & contract:
```rust
pub enum PaneContent {
    WebView(WebView),
    NewTab(GtkBox),
}

pub struct SplitPaneSlot {
    pub tab_id: Uuid,
    pub content: PaneContent,
    pub is_focused: bool,
}

#[derive(Clone)]
pub struct SplitStage {
    inner: Rc<RefCell<SplitStageInner>>,
}
```
Where `SplitStageInner` holds:
- `stage_box: GtkBox` (`.pane-stage`, `hexpand`, `vexpand`) — visible widget placed in `main_col`.
- `parked_stack: Stack` (invisible `set_visible(false)` or `set_size_request(0, 0)` mounted beside `stage_box` inside `main_col` so parked `WebView`s remain realized in the window hierarchy!).
- `mounted: Vec<(Uuid, GtkBox, Option<WebView>)>` — exact list of currently mounted `(tab_id, card_box, maybe_webview)` so `unmount_all()` safely detaches every mounted `WebView` back to `parked_stack` **before** rebuilding the stage!
- `cards_by_tab: HashMap<Uuid, GtkBox>` — allows `set_focused_pane(tab_id)` to toggle `.focused` CSS class in O(1) without rebuilding the `Paned` tree when clicking between already-mounted panes!

Key methods on `SplitStage`:
- `pub fn new() -> Self`
- `pub fn widget(&self) -> GtkBox` (returns an outer container holding `stage_box` + hidden `parked_stack`)
- `pub fn set_sidebar_visible(&self, visible: bool)` (toggles `.sidebar-hidden` class on `stage_box` for symmetrical inset padding)
- `pub fn register_webview(&self, tab_id: Uuid, wv: &WebView)`: if `wv.parent().is_none()`, adds to `parked_stack` with `add_named(wv, Some(&tab_id.to_string()))`.
- `pub fn remove_webview(&self, tab_id: Uuid, wv: &WebView)`: cleanly removes `wv` from whichever container (`mounted` card or `parked_stack`) currently owns it.
- `pub fn show_single(&self, tab_id: Uuid, content: PaneContent)`:
  1. `unmount_all()` (returns any mounted `WebView`s to `parked_stack`, removes children from `stage_box`).
  2. Creates one `.pane-card` `GtkBox` with `set_overflow(gtk4::Overflow::Hidden)`, appends `content` (detaching from `parked_stack` first if `WebView`), appends card to `stage_box`, records in `mounted`.
- `pub fn show_split(&self, split: &TabSplit, panes: Vec<SplitPaneSlot>, on_focus: Rc<dyn Fn(Uuid)>, on_unsplit: Rc<dyn Fn(Uuid)>, on_close: Rc<dyn Fn(Uuid)>, on_resize: Rc<dyn Fn(Uuid, Vec<f64>)>)`:
  1. `unmount_all()`.
  2. Wraps each `SplitPaneSlot` in a `.pane-card` (`set_overflow(Overflow::Hidden)`, `set_size_request(140, 100)`):
     - Adds `.focused` CSS class if `slot.is_focused`.
     - Attaches `gtk4::GestureClick` with `PropagationPhase::Capture` (`set_button(0)` for any click) calling `on_focus(tab_id)`.
     - Uses `gtk4::Overlay` inside the card: main child is the `WebView` or compact `NewTab` box; overlay child (aligned `End`/`Start`, small margin `6px`, `.pane-mini-actions`) holds two tiny translucent icon buttons (`pane-unsplit-symbolic`, `pane-close-symbolic`) visible on hover so users can unsplit or close any pane directly!
  3. Builds a right-leaning tree of `gtk4::Paned` (`Orientation::Horizontal` or `Orientation::Vertical`, `.pane-paned`, `set_shrink_start_child(true)`, `set_shrink_end_child(true)`, `set_resize_start_child(true)`, `set_resize_end_child(true)`):
     - For `N` panes with `sizes = [s_0, s_1, ..., s_{N-1}]`:
       - Paned `i` (`0..N-1`) splits `card[i]` (start) and `rest` (end) with relative fraction `f_i = s_i / (s_i + ... + s_{N-1})`.
     - Schedules `glib::idle_add_local_once` to set initial pixel positions once `stage_box` has allocated width/height.
     - Connects `paned.connect_position_notify` (guarded by an `initializing: Rc<Cell<bool>>` flag!) to compute normalized `sizes` across the `Paned` chain and notify `on_resize(split.id, sizes)`.
- `pub fn update_focus_ring(&self, focused_tab_id: Uuid)`: updates `.focused` CSS class across `cards_by_tab` in place without touching the `Paned` tree or losing scroll/focus inside WebKitGTK!

#### 4.2 [MODIFY] `pane-browser/src/ui/window.rs`
- Replace raw `stack: Stack` with `stage: SplitStage`.
- Add HeaderBar Split `MenuButton` (`pane-split-h-symbolic`, tooltip `"Split View (Ctrl+Shift+D)"`) with popover actions:
  - *Split Active Tab* (`Ctrl+Shift+D`, disabled if split already has 4 panes)
  - *Flip Horizontal / Vertical* (`Ctrl+Shift+E`, sensitive when active tab is in a split)
  - *Unsplit Active Pane* (`Ctrl+Shift+U`, sensitive when active tab is in a split)
- When `activate_tab(id, save)` runs:
  - Checks if `id` belongs to a `TabSplit` in `splits`:
    - If **yes**: updates `split.focused = Some(id)`, lazily builds `WebView`s for every non-blank tab in `split.tabs` (so all visible panes render immediately while non-active tabs/Spaces remain lazy!), and calls `stage.show_split(...)` (or if the SAME split is already mounted and only focus moved, calls `stage.update_focus_ring(id)` for instant zero-flicker focus switching!).
    - If **no**: lazily builds `WebView` for `id` (if URL non-empty) and calls `stage.show_single(id, ...)`.
- Sync `FindBar`, `address_entry`, Back/Forward/Reload, Site Shield, Zoom, and Inspector to the **focused tab** (`active_id`).
- Wire Split View shortcuts:
  - `Ctrl+Shift+D` → `split_active_with_blank()`
  - `Ctrl+Shift+E` → `toggle_active_split_axis()`
  - `Ctrl+Shift+U` → `unsplit_active_pane()`
  - `Alt+[` / `Alt+]` → cycle focus within active split (`cycle_split_focus(-1 / 1)`)

#### 4.3 [MODIFY] `pane-browser/src/ui/mod.rs` & `pane-browser/README.md`
- Export `icons`, `new_tab`, `sidebar`, `split_stage`, `theme`.
- Update `README.md` with M2B features, shortcuts, and icon installation note.

**Phase 4 CI Gate**: Commit & push (`feat: add 2-4 pane resizable Split View stage and controls`), verify CI green, download artifact, install binary + `app.pane.Browser.svg` icon, and refresh `graphify-out/`.

---

## 5. Complete Keyboard Shortcut Table (End of Milestone 2B)

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+L` | Focus & select address bar |
| `Ctrl+T` | New tab in active Space (native GTK4 New Tab) |
| `Ctrl+W` | Close active tab (unloads WebView on pinned tabs, keeps pin) |
| `Ctrl+S` | Toggle sidebar |
| `Ctrl+D` | Pin / unpin active tab |
| `Ctrl+R` / `Ctrl+Shift+R` | Reload / hard reload focused pane |
| `Ctrl+F` | Find in focused pane |
| `Ctrl+J` | Toggle Downloads popover |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset focused pane |
| `Alt+Left` / `Alt+Right` | Back / Forward in focused pane |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab in active Space |
| `Ctrl+1`..`Ctrl+9` | Jump to tab 1–9 in active Space |
| `Alt+1`..`Alt+9` | Switch to Space 1–9 |
| `Ctrl+Alt+Left` / `Ctrl+Alt+Right` | Previous / next Space |
| `Ctrl+Shift+D` | Split active tab with new pane (up to 4 panes) |
| `Ctrl+Shift+E` | Flip Split View axis (Horizontal ↔ Vertical) |
| `Ctrl+Shift+U` | Unsplit focused pane |
| `Alt+[` / `Alt+]` | Focus previous / next pane in active split |
| `F12` / `Ctrl+Shift+I` | Toggle Web Inspector on focused pane |
| `Escape` | Dismiss autocomplete / close Find bar |

---

## 6. Post-CI Installation Steps (CachyOS)

Once Phase 4 CI succeeds:
```bash
gh run download <RUN_ID> -n pane-linux-x86_64 -D /tmp/pane-m2b
install -m755 /tmp/pane-m2b/pane ~/.local/bin/pane
mkdir -p ~/.local/share/icons/hicolor/scalable/apps ~/.local/share/pane
install -m644 /tmp/pane-m2b/app.pane.Browser.svg ~/.local/share/icons/hicolor/scalable/apps/app.pane.Browser.svg
cp /tmp/pane-m2b/LICENSE /tmp/pane-m2b/THIRD-PARTY-NOTICES.md ~/.local/share/pane/
```
Update `~/.local/share/applications/pane.desktop` to include `Icon=app.pane.Browser` and run `gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor || true`.

---

## 7. Verification Plan

### Automated (GitHub Actions — `archlinux:latest`)
1. `cargo test --verbose` covering all new tests in `spaces.rs`, `pins.rs`, `splits.rs`, `tab_model.rs`, `session.rs` (v1→v2 migration), `history.rs` (`top_sites`), plus all existing M1/M2A tests.
2. `cargo clippy --all-targets -- -D warnings` — zero warnings.
3. `cargo build --release` + `ldd target/release/pane` + artifact upload containing `pane` + `app.pane.Browser.svg`.
4. Refresh `pane-browser/graphify-out/` and verify **zero import cycles** and reduced `BrowserController` centrality.

### Manual GUI Verification on CachyOS
1. **Zero Sign-Out Upgrade**: Launch over existing M2A profile → old tabs open in `Personal`, YouTube/Google stay signed in.
2. **Visual Overhaul**: Crisp bundled symbolic icons across HeaderBar/Sidebar/FindBar (zero Unicode fallbacks), rounded framed webview card, hover-reveal close buttons, custom Pane app icon in launcher, instant native New Tab with Top Sites grid.
3. **Spaces & Cookie Isolation**: Create `Work` Space (Blue accent, isolated cookies) → blue wash appears; login/cookies stay separate from `Personal`; create a shared-login Space → shares Personal's session; switching with `Alt+1..3` restores each Space's active tab.
4. **Pinned Tabs & Folders**: Pin Favorites to top grid, navigate away, click active Favorite again → returns to `home_url`; create/collapse/delete Pin Folder; `Ctrl+W` on pinned tab unloads WebView while preserving pin.
5. **Split View (2–4 Panes)**: `Ctrl+Shift+D` up to 4 panes, drag dividers, `Ctrl+Shift+E` flips horizontal/vertical, clicking panes moves `2px` focus ring and syncs HeaderBar/Find/Zoom/Shield, `Ctrl+Shift+U` unsplits, restart restores split layout & ratios cleanly.
