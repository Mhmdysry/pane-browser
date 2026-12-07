# Plan 07 — Desktop Feature Suite & First-Run Welcome Wizard (4-Phase Roadmap)

**Status:** Phase 2 Completed & Installed (`651e8dc`, CI run `47800417118`) — Ready for Phase 3  
**Baseline Commit:** `282a773`  
**Execution Model:** 4 CI-verified phases (`archlinux:latest` GitHub Actions; **never** run local `cargo build/test/clippy`). Phase 1 (`f64e1d5`, `5286aea`, `11ceae6`) and Phase 2 (Copilot draft, audited & completed by Antigravity in `f473df9..651e8dc`).

> **Clean-Room MIT Licensing Boundary:** `jhaiian/ClintBrowser` is licensed under **GPL-3.0** and its name, logo, and assets are proprietary. **Pane Browser is MIT.** Every module, algorithm, string, stylesheet, and SVG icon in Plan 07 MUST be designed and written **100% clean-room** in Rust + GTK4 using Pane's own design language, with zero copied GPL code or Clint branding/text.

---

## Goal & Architectural Vision

Bring the highest-impact desktop browsing capabilities into **Pane** smoothly and idiomatically on Linux (GTK4 + WebKitGTK 6.0) without bloating chrome or idle RAM:

1. **Native GTK4 Internal Page Hub (`pane://`):** Keep the HeaderBar compact (`Quick Settings` popover for rapid toggles) and host all rich managers natively inside Pane's rounded `.pane-card` stage:
   - `pane://settings` (`pane://settings/appearance`, `pane://settings/layout`, `pane://settings/privacy`, `pane://settings/backup`)
   - `pane://shield` — Filter Lists, Manual Rules, Website Blocker Categories & Custom Blocked Domains (Phase 2)
   - `pane://bookmarks` — Folder Tree, Search, Netscape HTML Import/Export (Phase 3)
   - `pane://downloads` — Multi-Part Download Queue, Segment Progress Bars, Speed Limiter, Library (Phase 4)
   - `pane://scripts` — Userscript Library, URL Installer, Built-in GTK4 Code Editor (Phase 4)
2. **First-Run & Upgrade Welcome Wizard:** A calm, animated 7-step full-window onboarding experience shown once on fresh install or upgrade (`onboarding_completed_version < 1`), and re-runnable anytime from `pane://settings`.
3. **Composable Theme Hierarchy:** Global Theme owns **Mode** (`System`/`Light`/`Dark`), **Surface Intensity** (`No Tint`/`Soft Tint`/`Strong Tint`/`Pure OLED`), and **Default Accent** (50 presets or a Custom Theme). Per-Space accents (`SpaceAccent`) inherit the global theme when `None`, or override **only** the accent wash & focus ring while preserving your global mode and OLED/surface intensity.
4. **Lean Rust + Linux-Native Stack:**
   - Phase 1 adds **zero** new `Cargo.toml` dependencies.
   - Phase 2 adds lightweight pure-Rust crates (`ureq`, `zip`, `aes-gcm`, `pbkdf2`, `rand`).
   - Phase 4 reuses `ureq` for parallel HTTP Range downloads and auto-detects system `ffmpeg` on `PATH` for HLS/DASH stream remuxing (with direct stream fallback).

---

## Frontend UI Engineering Design Contract

Every new GTK4 screen and component in Plan 07 MUST adhere to:

- **Visual Restraint & Pane Design Language:** Use semantic theme tokens (`@pane_window_bg`, `@pane_sidebar_bg`, `@pane_card_bg`, `@pane_card_border`, `@pane_accent`, `@pane_accent_soft`, `@pane_accent_fg`, `@pane_space_wash`, `@pane_space_ring`). No arbitrary purple gradients, no heavy layered shadows, no stock card walls.
- **4px Spacing Scale:** Use strictly `4, 8, 12, 16, 20, 24, 32` px spacing/margins/padding.
- **Typography Hierarchy:** Page title (`22–26px`, weight `650`), section headers (`11px` uppercase tracked `.pane-section-label` or `14px` semibold), body (`13px`), helper captions (`11.5px`, `opacity: 0.65`).
- **WhiteSur-Dark Resilience & Valid GTK4 CSS:** All CSS stays inside `SpaceThemeProvider` at `STYLE_PROVIDER_PRIORITY_USER + 1`, strictly `.pane-*` scoped, with explicit `background-image: none; box-shadow: none;` and GTK `"flat"` on custom buttons. Use **only valid GTK4 CSS** (NEVER `gap`, `transform`, `backdrop-filter`, `box-sizing`, `cursor`, or `--var`).
- **Component Modularity:** Decompose UI into focused submodules (`< 250–350` lines each): `src/ui/welcome/`, `src/ui/settings_page/`, etc.
- **Required States:** Every list/manager/wizard screen MUST have explicit **empty**, **loading/progress**, **error/validation**, and **success/confirmation** states.
- **WCAG 2.1 AA Accessibility & Keyboard Navigation:**
  - Full `Tab`/`Shift+Tab` traversal, `Enter`/`Space` activation, `Escape` closes popovers/dialogs/wizard, `Alt+Left`/`Alt+Right` steps through Welcome Wizard, `Ctrl+,` opens/focuses `pane://settings`.
  - Accessible labels/tooltips on all icon-only buttons (`set_tooltip_text` + `update_property(&[gtk4::accessible::Property::Label(...)])`).
  - Never rely solely on color to convey state (pair color swatches, active states, and badges with check icons or text labels).
  - Responsive cleanly at full desktop (`1280px+`) and narrow split panes (`<= 520px`).

---

## Phase 1 Specification (Implementation-Ready)

### 1.1 Core Data Models & Backward-Compatible Settings v2

#### `src/core/theme_model.rs` [NEW]
- `ThemeMode`: `#[default] System`, `Light`, `Dark` (`#[serde(rename_all = "snake_case")]`).
- `SurfaceIntensity`: `NoTint`, `#[default] SoftTint`, `StrongTint`, `PureOled` (`#[serde(rename_all = "snake_case")]`).
- `AccentPreset`: `{ pub id: &'static str, pub name: &'static str, pub description: &'static str, pub rgb: (u8, u8, u8), pub curated: bool }`.
  - Static `ACCENT_PRESETS: &[AccentPreset]` with **exactly 50 unique presets** spanning neutrals, blues/cyans, greens, purples/violets, reds/pinks, and ambers/oranges, with **exactly 16** marked `curated: true`.
  - Helper `pub fn accent_by_id(id: &str) -> &'static AccentPreset` (falls back to `"blue"`).
- `CustomTheme`: `{ pub id: Uuid, pub name: String, pub accent_hex: String, pub bg_hex: String, pub surface_hex: String, pub is_dark: bool }` + `pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)>` (accepts `#RRGGBB` or `RRGGBB`).
- `ThemeSettings`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
  pub struct ThemeSettings {
      #[serde(default)]
      pub mode: ThemeMode,
      #[serde(default = "default_accent_id")]
      pub accent_id: String,
      #[serde(default)]
      pub surface_intensity: SurfaceIntensity,
      #[serde(default)]
      pub active_custom_theme_id: Option<Uuid>,
      #[serde(default)]
      pub custom_themes: Vec<CustomTheme>,
  }
  ```
- `ResolvedPalette` & `pub fn resolve_palette(theme: &ThemeSettings, space_accent: SpaceAccent, system_is_dark: bool) -> ResolvedPalette`:
  - Resolves concrete CSS color strings: `is_dark`, `window_bg`, `sidebar_bg`, `card_bg`, `card_border`, `space_wash`, `accent`, `accent_ring`, `accent_soft`, `accent_fg` (contrast-checked `#111111` vs `#ffffff` via relative luminance), `space_swatch`.
  - **Composition rule:** If `space_accent != SpaceAccent::None`, override ONLY the accent RGB (`space_wash`, `accent`, `accent_ring`, `accent_soft`, `accent_fg`, `space_swatch`) from `space_accent.rgb()` while strictly preserving `is_dark`, `window_bg`, `sidebar_bg`, `card_bg`, and `SurfaceIntensity` (including `PureOled` `#000000` / `#ffffff`) from `ThemeSettings`.
- Unit tests: 50 unique IDs, 16 curated presets, hex parsing valid/invalid cases, OLED pure black/white surfaces, WCAG contrast `accent_fg`, and Space accent override preserving `PureOled` dark mode.

#### `src/core/internal_url.rs` [NEW]
- `InternalRoute`: `Settings`, `SettingsAppearance`, `SettingsLayout`, `SettingsPrivacy`, `SettingsBackup`, `Shield`, `Bookmarks`, `Downloads`, `Scripts`.
- `InternalRoute::parse(url: &str) -> Option<Self>` (case-insensitive, trims whitespace and trailing `/`).
- `InternalRoute::url(self) -> &'static str`, `title(self) -> &'static str`, `icon_name(self) -> &'static str`, `settings_section(self) -> Option<&'static str>`.
- Update `src/core/address.rs`: allow `"pane"` scheme in `resolve_input_with_engine` (when `InternalRoute::parse(trimmed).is_some()`), return `route.title()` in `fallback_title`, add `!e` bang for `SearchEngine::Ecosia`, and add unit tests.

#### `src/core/settings.rs` [MODIFY]
Extend `Settings` with `#[serde(default)]` on every new field so existing v1 `settings.json` files deserialize losslessly:
- `pub const CURRENT_ONBOARDING_VERSION: u32 = 1;`
- Add `SearchEngine::Ecosia` (`https://www.ecosia.org/search?q=%s`, `display_name() = "Ecosia"`, `all_presets() -> [Self; 5]`).
- `SidebarSide`: `#[default] Left`, `Right`.
- `NewTabLayout`: `#[default] Balanced`, `Minimal`, `Focused`.
- `CustomTile { pub id: Uuid, pub title: String, pub url: String }`.
- `NewTabSettings { layout, show_top_sites (true), show_hints (true), wallpaper_path: Option<String>, wallpaper_dim: f64 (0.35, clamped 0.0..=0.85), custom_tiles: Vec<CustomTile> }`.
- `ToolbarItem`: `SidebarToggle`, `Back`, `Forward`, `Reload`, `Shield`, `Downloads`, `Inspector`, `Split`, `Settings`.
- `ToolbarSettings { pub visible_items: Vec<ToolbarItem>, pub compact_header: bool }` with `is_visible(&self, item: ToolbarItem) -> bool` (always `true` for `ToolbarItem::Settings`), `move_item(&mut self, item: ToolbarItem, delta: isize)`, `set_visible(&mut self, item: ToolbarItem, visible: bool)` (no-op for `Settings`).
- `PrivacySettings { block_third_party_cookies: bool (true), strip_tracking_params: bool (true), global_privacy_control: bool (true), do_not_track: bool (true), https_only: bool (true), webrtc_protection: bool (true), clear_on_exit: bool (false) }`.
- Add fields on `Settings`: `onboarding_completed_version: u32`, `theme: ThemeSettings`, `sidebar_side: SidebarSide`, `new_tab: NewTabSettings`, `toolbar: ToolbarSettings`, `privacy: PrivacySettings`.
- Export/import helpers `export_settings_json(&self) -> Result<String, serde_json::Error>` and `import_settings_json(json: &str) -> Result<Settings, serde_json::Error>`.
- Unit tests: legacy v1 `settings.json` migration, `ToolbarSettings` Settings-always-visible invariant + reorder, `NewTabSettings` dim clamping, and JSON export/import round-trip.

---

### 1.2 Icons (`m2b-v5`), Theme Provider & CSS

#### `src/ui/icons.rs` [MODIFY]
- Bump `ICON_CACHE_VERSION` to `"m2b-v5"`.
- Add 14 new `24×24` ultra-thin (`stroke-width="1.5"`) GPA-compliant symbolic icons: `palette`, `layout`, `sun`, `moon`, `monitor`, `check`, `sparkles`, `image`, `restore`, `sliders`, `edit`, `trash`, `arrow-right`, `arrow-left`, `external-link`.
- Keep `icons::tests::generated_symbolic_icons_have_explicit_gtk_shape_attributes` green for all symbols.

#### `src/ui/theme.rs` [MODIFY]
- Upgrade `SpaceThemeProvider::apply(&self, theme: &ThemeSettings, space_accent: SpaceAccent)` to resolve `ResolvedPalette`, update `gtk4::Settings::default().set_gtk_application_prefer_dark_theme(palette.is_dark)`, and emit semantic `@define-color` tokens (`@pane_window_bg`, `@pane_sidebar_bg`, `@pane_card_bg`, `@pane_card_border`, `@pane_space_wash`, `@pane_space_ring`, `@pane_space_swatch`, `@pane_accent`, `@pane_accent_soft`, `@pane_accent_fg`) at `STYLE_PROVIDER_PRIORITY_USER + 1`.

#### `src/ui/style.css` [MODIFY]
- Apply the new semantic tokens cleanly across `.pane-window`, `.pane-headerbar`, `.pane-sidebar`, `.pane-stage`, `.pane-card`, and accent controls.
- Style `.pane-welcome-*`, `.pane-internal-*`, `.pane-settings-*`, `.pane-theme-preview-*`, and `.pane-newtab-wallpaper` / custom tiles using strict 4px spacing and valid GTK4 CSS only.

---

### 1.3 Seven-Step First-Run Welcome Wizard

#### `src/ui/welcome/{mod.rs, preview.rs, steps.rs}` [NEW]
- Full-window staged onboarding hosted in an outer `gtk4::Stack` (`Crossfade` transition) at the window root, shown automatically when `settings.onboarding_completed_version < CURRENT_ONBOARDING_VERSION` and re-runnable anytime from `pane://settings` or Quick Settings.
- Two-column responsive layout (left: interactive live hero/miniature browser preview; right: scrollable choices + step header).
- Animated `gtk4::Stack` (`SlideLeftRight`, 260ms) across **7 steps**:
  1. **Welcome to Pane** — Pane mark hero, concise 4-pillar overview, inline `"Import Settings Backup…"` button (loads JSON backup immediately via `gtk4::FileDialog` with inline success/error banner).
  2. **Look & Feel** — `System` / `Light` / `Dark` cards + 16 curated circular accent chips with `"Show all 50 accents"` toggle + `No Tint` / `Soft Tint` / `Strong Tint` / `Pure OLED` selector — updates both the live miniature preview AND the real window immediately.
  3. **Layout & Workspace** — Sidebar side (`Left` / `Right`) with live miniature preview, New Tab style (`Balanced` / `Minimal` / `Focused`), and Compact HeaderBar toggle.
  4. **Search Engine** — DuckDuckGo, Brave, Kagi, Ecosia, Google, or Custom (`%s` template with inline validation error state).
  5. **Privacy & Security** — Toggle cards for Global Shield, Block 3rd-Party Cookies, Strip Tracking Params, HTTPS-Only, GPC/DNT, WebRTC Guard, and Clear on Exit.
  6. **Default Browser (Linux XDG)** — Queries `xdg-settings get default-web-browser`; offers `"Set Pane as Default"` (`xdg-settings set default-web-browser pane.desktop`) with live status pill (`Default browser set` / error message) and `"Not now"`.
  7. **Ready** — Summary badges of chosen settings + `"Start Browsing"` CTA persisting `onboarding_completed_version = 1` and crossfading into the browser.
- Keyboard navigation: `Alt+Left`/`Alt+Right` steps, `Enter` advances/finishes, `Escape` skips (marking onboarding complete or closing if re-opened from Settings).

---

### 1.4 `pane://` Internal Page Hub, Settings Page, Custom New Tab & Window Integration

#### `src/ui/split_stage.rs` [MODIFY]
- Add `PaneContent::Internal(GtkBox)` (or generalized non-WebView page map) so `pane://*` pages mount, clip inside `.pane-card`, focus, split cleanly in 2–4 pane Split View, and detach cleanly without leaks.

#### `src/ui/settings_page/{mod.rs, appearance.rs, layout_tab.rs, privacy_tab.rs}` [NEW]
- Native GTK4 `pane://settings` hub with a `200px` left navigation rail (`Appearance`, `Layout & New Tab`, `Search`, `Privacy & Security`, `Backup & Reset`, `About Pane` + links to upcoming `pane://shield`, `pane://bookmarks`, `pane://downloads`, `pane://scripts` placeholder pages).
- **Appearance:** Mode, Surface Intensity, 16/50 Accent Grid, and **Custom Theme Editor** (create/edit/delete/apply custom hex themes with live swatch preview and validation errors).
- **Layout & New Tab:** Sidebar `Left`/`Right` swap, New Tab layout/toggles, Wallpaper `gtk4::FileDialog` + dimming slider + Clear Wallpaper, Custom Shortcut Tile CRUD (Title + URL), and Toolbar item visibility + Up/Down reorder + Reset.
- **Search:** All 5 presets + Custom `%s` template.
- **Privacy & Security:** All `PrivacySettings` toggles + Shield toggle + Clear Browsing History with confirmation status.
- **Backup & Reset:** Export Settings JSON, Import Settings JSON, `"Run Welcome Setup Again"`.

#### `src/ui/new_tab.rs` [MODIFY]
- Add optional Wallpaper background (`gtk4::Overlay` + `gtk4::Picture` with `ContentFit::Cover` + dim scrim) when `wallpaper_path` exists on disk (gracefully ignoring missing files).
- Render user's `custom_tiles` grid + compact `+ Add Shortcut` popover right on New Tab + per-tile remove/context action.
- Honor `NewTabLayout` (`Balanced`, `Minimal`, `Focused`), `show_top_sites`, `show_hints`, and compact Split View sizing.

#### `src/ui/window.rs` & `src/ui/webview.rs` [MODIFY]
- Host `window_stack: Stack` switching cleanly between `"welcome"` and `"browser"` (hiding browser HeaderBar controls when `"welcome"` is active, or showing minimal titlebar).
- Compact Quick Settings popover in HeaderBar: Zoom controls, Global Shield toggle, Quick Mode pill (`System`/`Light`/`Dark`), `"Open Full Settings"` (`Ctrl+,` → `pane://settings`), `"Run Welcome Setup"`.
- Live Sidebar Left ↔ Right placement on `root_paned` (preserving `180..=380` clamping from either edge and debounced persistence).
- Apply `ToolbarSettings` visibility/order on HeaderBar controls.
- Route `pane://*` URLs to `InternalRoute` pages in `activate_tab` / `navigate_active` / `refresh_chrome` (with route icon in `address_entry` and `Ctrl+,` shortcut).
- Apply native WebKit privacy flags already available on `WebView` / `NetworkSession`: `cookie_manager.set_accept_policy(CookieAcceptPolicy::NoThirdParty)` when `block_third_party_cookies` is enabled, and `settings.set_enable_webrtc(!privacy.webrtc_protection)`.
- Remember Rust 2021 `RefCell` drop safety: NEVER hold a `RefCell` borrow across `if let` or GTK signal emission!

---

## Phases 2–4 Summary Roadmap

- **Phase 2 (Privacy, Security, Site Info, Enhanced Shield, Website Blocker & Encrypted Backup):** `ureq`, `zip`, `aes-gcm`, `pbkdf2`, `rand`; Incognito mode (`NetworkSession::new_ephemeral()`); clickable address-bar Site Info popover (TLS, permissions, cookies); tracking-param stripping, HTTPS-Only interstitial, GPC/DNT, Popup Blocker bar, Delete Browsing Data & Clear on Exit; `pane://shield` subscribable filter lists + manual rules + category Website Blocker + native Blocked Page; `.panebackup` AES-256-GCM zip export/import wired to both `pane://settings` and Welcome Step 1.
- **Phase 3 (Page Tools, Bookmarks, Recently Closed & Frameless Web Apps):** Reader Mode (`Ctrl+Alt+R`), Dusk forced dark web theme, opt-in In-Page Translation bar (LibreTranslate / Google / custom URL), `pane://bookmarks` + Netscape HTML import/export, Recently Closed Tabs (`Ctrl+Shift+T`), Frameless `.desktop` Web App Shortcuts (`--app=<url>`).
- **Phase 4 (Multi-Part Download Manager, Media Capture & Userscripts):** `pane://downloads` parallel HTTP Range worker engine with segment progress bar, pause/resume/retry, auto-stall recovery, speed limiter, custom save folders; Media Capture sniffer (MP4/HLS/DASH/subtitles) + auto-detected `ffmpeg` remuxer + sidebar tab audio indicator/mute; `pane://scripts` Tampermonkey-compatible userscript engine (`@match`/`@grant`/`GM.*` bridge) with built-in GTK4 code editor and auto-update.

---

## Verification Plan

1. **Pre-push local checks (ZERO local `cargo` builds/tests/clippy):**
   - `rustfmt --check <all touched .rs files>` (do NOT touch untouched `src/ui/shield.rs`)
   - `git -C pane-browser diff --check`
2. **GitHub Actions CI (`archlinux:latest`):**
   - `cargo test --verbose` (all existing 47 tests + new `theme_model`, `internal_url`, `settings`, `address`, `icons` tests)
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo build --release` + `ldd target/release/pane`
3. **Post-CI:** Download & install `pane-linux-x86_64` to `~/.local/bin/pane`, verify `ldd` has 0 missing libraries, refresh `pane-browser/graphify-out/` (confirm 0 import cycles), and update `HANDOFF.md`.
