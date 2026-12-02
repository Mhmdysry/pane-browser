> **Label:** `Plan 05 · Milestone 2B Visual, Theme Priority & Split Layout Fixes`  
> **Status:** Implemented (`501d099`, CI run `46945093525`) — Pending Manual CachyOS GUI Verification  
> **Date:** 2026-12-02  
> **Base Commit:** `3903443`  
> **Repo Copy Target (on approval):** `pane-browser/docs/plans/05-milestone-2b-ui-polish-fixes.md`

# Pane Browser — Milestone 2B UI Polish & Split Layout Fix Plan

## Goal Description

Visual inspection of all 6 CachyOS screenshots of Milestone 2B (`3903443`) confirmed that bundled symbolic icons, the Pane app icon, the single CSD `HeaderBar`, and rounded Google webviews work — while exposing **two root causes** responsible for every remaining visual and layout defect:

1. **Root Cause A — GTK4 CSS Priority Collision with `~/.config/gtk-4.0/gtk.css` (`WhiteSur-Dark`)**:
   - On CachyOS, `WhiteSur-Dark` installs a 283 KB stylesheet at `~/.config/gtk-4.0/gtk.css`, which GTK4 loads at `STYLE_PROVIDER_PRIORITY_USER` (**800**).
   - [`SpaceThemeProvider::new()`](file:///home/m/Documents/search%20browser/pane-browser/src/ui/theme.rs#L11-L21) registers Pane's stylesheet at `STYLE_PROVIDER_PRIORITY_APPLICATION + 1` (**601**).
   - Because `800 > 601`, `WhiteSur-Dark`'s `button` and `entry` rules completely override Pane's `.pane-*` rules — turning all 6 colorful circular Space accent swatches into identical gray squares, rendering chunky gray boxes inside every sidebar tab row and Top Site card, squaring off the New Tab pill search bar, and hiding `.selected` borders.
2. **Root Cause B — Unbounded Compact New Tab Width & Nested `Paned` Initialization in 4-Pane Split View**:
   - `.pane-newtab-content { min-width: 300px; }` + `.pane-newtab { padding: 24px; }` + `Entry::set_width_chars(26)` + `FlowBox::set_min_children_per_line(2)` force each New Tab pane to **~348px minimum width** (`4 × 348 + 240 = 1,632px > 1,280px` window), pushing Pane 1 off the left edge under the sidebar.
   - In [`split_stage.rs`](file:///home/m/Documents/search%20browser/pane-browser/src/ui/split_stage.rs#L311-L330), `idle_add_local_once` reads `axis_extent(paned, axis)` on nested inner `Paned` widgets *before* the outer `Paned`'s `set_position` has reallocated them, producing uneven/crushed divider positions on 3–4 pane splits.

This plan fixes both root causes and polishes every rough detail seen in the screenshots (sidebar section headers, Settings popover, Space editor swatches/icons, and Split mini-action icons) in one focused, CI-verified pass.

---

## User Review Required

> [!IMPORTANT]
> **Scoped `STYLE_PROVIDER_PRIORITY_USER + 1` Strategy**:
> [`theme.rs`](file:///home/m/Documents/search%20browser/pane-browser/src/ui/theme.rs) will raise `SpaceThemeProvider` from `STYLE_PROVIDER_PRIORITY_APPLICATION + 1` (601) to `STYLE_PROVIDER_PRIORITY_USER + 1` (801), **strictly scoped to `.pane-*` classes** (never targeting bare `button`, `entry`, `window`, or `popover` globally). This preserves CachyOS's `WhiteSur-Dark` window controls, `@window_bg_color` / `@window_fg_color` tokens, scrollbars, and popovers while ensuring Pane's custom UI chrome renders identically to design.

> [!NOTE]
> **Workflow & Safety Constraints Preserved**:
> - Zero local `cargo build` / `cargo test` / `cargo clippy` runs (3.6 GB RAM — GitHub Actions `archlinux:latest` only).
> - Graphify report checked (`pane-browser/graphify-out/GRAPH_REPORT.md` — 0 import cycles; changes touch only `src/ui/` leaf modules with no new cross-module dependencies).
> - `../HANDOFF.md` will be updated before and after edits (`In progress` → `Latest notes`), and this plan will be archived at `pane-browser/docs/plans/05-milestone-2b-ui-polish-fixes.md` on approval.

---

## Proposed Changes

### 1. Theme Priority & Native Flat Chrome (`theme.rs`, `style.css`)

#### [MODIFY] [theme.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/theme.rs)
- Change provider priority in `SpaceThemeProvider::new()` from `gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1` to `gtk4::STYLE_PROVIDER_PRIORITY_USER + 1`.

#### [MODIFY] [style.css](file:///home/m/Documents/search%20browser/pane-browser/src/ui/style.css)
- **Strip theme button gradients cleanly** on all Pane chrome buttons using element-qualified `.pane-*` selectors (`background-image: none; box-shadow: none;`):
  - `button.pane-nav-btn`, `button.pane-space-header`, `button.pane-tab-select`, `button.pane-tab-close`, `button.pane-folder-header`, `button.pane-space-btn`, `button.pane-context-action`, `button.pane-split-menu-action`, `button.pane-settings-action`, `menubutton.pane-nav-btn > button`.
- **Clean Arc/Search floating-card framing**:
  - Remove heavy `.pane-sidebar` `border-right` (`border-right: none;`) so the rounded `.pane-card` inset border provides the crisp visual separation.
  - Give `.pane-card` subtle surface contrast (`background-color: shade(@window_bg_color, 0.94);` / subtle elevation on `.pane-newtab`) so the New Tab card visually floats above the sidebar/frame even when `SpaceAccent::None` is active.
- **Unified sidebar tab pills**:
  - `.pane-tab-row` and `.pane-pin-row`: single sleek rounded container (`border-radius: 8px; padding: 1px 4px;`) with transparent inner `button.pane-tab-select` and `button.pane-tab-close` — eliminating the "gray box inside gray box" double border and the 26px right gap on inactive tabs.
- **Space Editor circular swatches & 2-row icon picker**:
  - Qualify `button.pane-accent-swatch` (`min-width: 24px; min-height: 24px; padding: 0; border-radius: 999px; background-image: none; box-shadow: none;`) and each `.accent-{none,blue,green,orange,red,violet}` color rule so all 6 colors render as crisp circles.
  - Unmistakable selection rings:
    - `button.pane-accent-swatch.selected { border: 2px solid @window_fg_color; box-shadow: 0 0 0 2px alpha(@window_fg_color, 0.35); }`
    - `button.pane-space-icon-choice { min-width: 34px; min-height: 30px; border-radius: 7px; border: 1px solid transparent; background-image: none; background-color: transparent; }`
    - `button.pane-space-icon-choice:hover { background-color: alpha(@window_fg_color, 0.08); }`
    - `button.pane-space-icon-choice.selected { background-color: alpha(@window_fg_color, 0.16); border-color: alpha(@window_fg_color, 0.48); }`
- **New Tab pill search bar, compact split variant & centered Top Sites**:
  - Remove `min-width: 300px;` from `.pane-newtab-content`.
  - Add `.pane-newtab.compact { padding: 12px; }` and `.pane-newtab.compact .pane-newtab-title { font-size: 20px; }`.
  - Style `entry.pane-newtab-search` with `border-radius: 999px; min-height: 42px; padding: 0 18px; background-image: none; background-color: alpha(@window_fg_color, 0.07); border: 1px solid alpha(@window_fg_color, 0.12); box-shadow: none;` and focused border `@pane_space_ring`.
  - Style `entry.pane-address` cleanly (`border-radius: 8px; background-image: none; background-color: alpha(@window_fg_color, 0.065); border: 1px solid alpha(@window_fg_color, 0.08); box-shadow: none;`).
  - Style `button.pane-topsite-card` with subtle translucent surface (`background-image: none; background-color: alpha(@window_fg_color, 0.055); border: 1px solid alpha(@window_fg_color, 0.08); border-radius: 10px;`).
- **Settings popover polish**:
  - `.pane-zoom-group` pill row (`background-color: alpha(@window_fg_color, 0.05); border: 1px solid alpha(@window_fg_color, 0.09); border-radius: 8px; padding: 2px 4px;`).
  - `button.pane-settings-action` full-width left-aligned flat row with clean hover state; `.pane-settings-danger` subtle muted red hover for Clear Browsing History.

---

### 2. Fix 4-Pane Split View Overflow & Allocation (`new_tab.rs`, `split_stage.rs`)

#### [MODIFY] [new_tab.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/new_tab.rs)
- Set `root.set_overflow(gtk4::Overflow::Hidden);` so compact New Tab panes can never exceed their card width.
- In `compact: true` mode:
  - Add CSS class `"compact"` to `root`.
  - Set `search.set_width_chars(8)` and `search.set_max_width_chars(28)` (with `hexpand(true)`), allowing smooth shrinking down to ~120px in a 4-pane split.
  - Set `sites.set_min_children_per_line(1)` and `sites.set_max_children_per_line(2)`.
  - Hide the Space badge pill when `compact` is `true` (the sidebar & focus ring already show the Space) so the title row stays compact and never clips.
- In `compact: false` mode:
  - Set `content.set_size_request(440, -1)`, `search.set_width_chars(28)`, `search.set_max_width_chars(48)`.
  - Set `sites.set_halign(Align::Center)` so Top Sites center cleanly under the pill search bar.
- Add `"flat"` CSS class to each Top Site `tile` button.

#### [MODIFY] [split_stage.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/split_stage.rs)
- Add `stage_box.set_overflow(gtk4::Overflow::Hidden);` in `SplitStage::new()` so split cards can never clip under the sidebar.
- Lower card minimum width request from `140` to `120` (`card.set_size_request(120, 100)`) so 4 panes (`4 × 120 = 480px`) always fit comfortably inside any normal window alongside the 240px sidebar.
- Fix `idle_add_local_once` initial divider calculation:
  - Measure `total_extent = axis_extent(&paneds_for_init[0], axis)` once (subtracting `6 * paneds_for_init.len() as i32` for separator gaps).
  - Set each `paned[i].set_position((available as f64 * split_sizes[i]).round() as i32)` directly from `available` (since in a right-leaning `Paned` tree, `paned[i]`'s `start_child` IS `card[i]`), eliminating nested-allocation lag when opening 3- or 4-pane splits!
- Update `sizes_from_paneds` to compute normalized fractions consistently from `paneds[0]`'s total extent (`available = (axis_extent(&paneds[0], axis) - 6 * paneds.len() as i32).max(1) as f64`), clamped via `TabSplit::clamp_sizes`.
- Add `"flat"` CSS class to `unsplit` and `close` mini-action buttons.

---

### 3. Icons Upgrade (`icons.rs`)

#### [MODIFY] [icons.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/icons.rs)
- Bump `ICON_CACHE_VERSION` from `"m2b-v2"` to `"m2b-v3"`.
- Add `"minus"` (`pane-minus-symbolic`): `<path d="M3 8h10"/>`.
- Replace `"unsplit"` (`pane-unsplit-symbolic`, currently a box with a checkmark) with a clear pop-out / expand-to-single-pane icon:
  `<path d="M9 2h5v5"/><path d="M14 2 8.5 7.5"/><path d="M13 9.5V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h3.5"/>`.
- Add `button.add_css_class("flat");` inside `icon_button(...)`.

---

### 4. Sidebar, Downloads & Settings Popover Polish (`sidebar.rs`, `window.rs`, `downloads.rs`)

#### [MODIFY] [sidebar.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/sidebar.rs)
- In `section_label(text)`: call `label.set_hexpand(true)` so the `+` buttons in `Pinned` and `Tabs` right-align cleanly (`PINNED        +`, `TABS          +`).
- Add `"flat"` CSS class to `header_space_btn`, `favorite_tile`, `pin_row` button/close, `folder_section` header, `tab_row` button/close, `context_popover` action buttons, and Space editor swatch/icon buttons.
- In `show_space_editor`:
  - Left-align `"Accent"` and `"Icon"` labels using `section_label("Accent")` and `section_label("Icon")` (uppercase/quiet, `Align::Start`).
  - Replace the cramped 10-column horizontal `icon_picker` `GtkBox` with a 2-row `FlowBox` (`min_children_per_line(5)`, `max_children_per_line(5)`, `homogeneous(true)`, `row_spacing(4)`, `column_spacing(4)`, `SelectionMode::None`).
  - Put `Save` (right-aligned) and `Delete Space` (left-aligned, when non-Personal) cleanly in an action footer row.
- In `show_context`: left-align each action button's label (`label.set_halign(Align::Start)`).

#### [MODIFY] [window.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/window.rs)
- Replace Zoom Out icon `"pane-down-symbolic"` with `"pane-minus-symbolic"`.
- Add `"flat"` CSS class to `settings_btn`, `split_btn`, `zoom_reset_btn`, `settings_shield_btn`, `clear_history_btn`, `split_new_btn`, `split_axis_btn`, `split_unsplit_btn`.
- Polish Settings popover layout:
  - Use quiet `.pane-section-label` headers (`"SEARCH ENGINE"`, `"PAGE ZOOM"`).
  - Wrap zoom controls in `.pane-zoom-group`.
  - Add a subtle `.pane-section-divider` before the action rows.
  - Store `settings_shield_btn` on `BrowserController` so `refresh_chrome()` dynamically updates its label to `"Shield: On"` / `"Shield: Off"` with left-aligned row text (`Align::Start`), alongside `"Clear Browsing History"` (`.pane-settings-danger`).
  - Left-align labels inside `split_new_btn`, `split_axis_btn`, `split_unsplit_btn`.

#### [MODIFY] [downloads.rs](file:///home/m/Documents/search%20browser/pane-browser/src/ui/downloads.rs)
- Add `button.add_css_class("flat");` to the Downloads `MenuButton`.

---

## Verification Plan

### Automated Verification (GitHub Actions — `archlinux:latest` container)
1. `cargo test --verbose`:
   - Existing unit tests + `icons::tests::generated_symbolic_icons_have_explicit_gtk_shape_attributes` (validating new `minus` and updated `unsplit` SVGs).
2. `cargo clippy --all-targets -- -D warnings` — zero warnings.
3. `cargo build --release` + `pane-linux-x86_64` artifact upload.
4. Refresh `pane-browser/graphify-out/` and verify zero import cycles.

### Manual GUI Verification on CachyOS (After Installing Updated Artifact)
1. **4-Pane Split View**: Press `Ctrl+Shift+D` 3 times → all 4 `New Tab` panes fit side-by-side cleanly inside the stage with equal widths and zero clipping under the sidebar; top-right overlay icon shows clear pop-out arrow instead of a checkbox.
2. **Sidebar & Flat Chrome**: Confirm zero chunky gray boxes around sidebar tabs, `Personal`, `+`, footer icons, or inactive tab `×` gaps; `Pinned` and `Tabs` have right-aligned `+` buttons; active tab is a single smooth pill.
3. **New Tab Page**: Confirm rounded pill search bar, centered subtle translucent Top Sites cards, and clean visual contrast between the floating card and sidebar.
4. **Space Editor Popover**: Open `Personal` editor → confirm all 6 circular accent colors (None/Blue/Green/Orange/Red/Violet) are clearly visible with a crisp white selection ring, and 10 icons sit in a clean 5×2 grid with visible `.selected` highlight and left-aligned labels.
5. **Settings Popover**: Open `⚙` → confirm `−` minus icon for Zoom Out, grouped pill zoom row, divider, and clean left-aligned `Shield: On/Off` and `Clear Browsing History` rows.
