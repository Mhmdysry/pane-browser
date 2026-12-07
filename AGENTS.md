# Pane Browser — Engineering Rules & Invariants

## 1. Build, Format & CI Guardrails (CachyOS 3.6 GB RAM)
- **NEVER run `cargo build`, `cargo check`, `cargo clippy`, or `cargo test` locally.** All Rust compilation, tests, Clippy (`-- -D warnings`), and release builds MUST run in GitHub Actions (`archlinux:latest` via `.github/workflows/build.yml`).
- **NEVER run `gh run watch`.** Wait for CI with a one-shot timer (`schedule`) and inspect results via `gh run view <id>`.
- **NEVER run `cargo fmt --all`.** Untouched `src/ui/shield.rs` has pre-existing formatting differences. Format and check ONLY touched `.rs` files:
  ```bash
  rustfmt --edition 2021 --config skip_children=true --check <touched_rs_files>
  ```
- Keep `git diff --check` clean before every commit.

## 2. WebKitGTK 6.0 & GTK4 Safety Invariants
- **WebKitGTK `FindController` lifecycle (prevents `SIGSEGV`):** Never drop or unmount a `webkit6::WebView` while `FindBar` holds its `FindController` (calling `webkit_find_controller_search_finish` on a disposed WebView segfaults).
  - Route every `WebView` removal through `BrowserController::detach_and_remove_webview(tab_id, webview)` (which calls `self.find_bar.detach_webview(&webview)` before `self.stage.remove_webview(...)`).
  - Guard all `FindController` calls in `src/ui/find_bar.rs` with `glib::WeakRef<WebView>`.
- **GTK4 `FlowBox` visibility trap:** Never call `.set_visible(false)` on an inner `Button` before inserting it into a `FlowBox`. Keep the inner widget visible and toggle visibility ONLY on the `FlowBoxChild` (`flowbox.child_at_index(i)`).
- **GTK4 CSS & `WhiteSur-Dark` resilience:**
  - Keep all app CSS inside `SpaceThemeProvider` at `STYLE_PROVIDER_PRIORITY_USER + 1`, `.pane-*` scoped, with `background-image: none; box-shadow: none;` and `"flat"` on custom buttons.
  - Always use explicit semantic tokens (`@pane_fg`, `@pane_fg_muted`, `@pane_hover_bg`, `@pane_active_bg`, `@pane_window_bg`, `@pane_sidebar_bg`, `@pane_card_bg`, `@pane_card_border`, `@pane_accent`, `@pane_accent_soft`, `@pane_accent_fg`, `@pane_space_wash`, `@pane_space_ring`) so Light, Dark, and Pure OLED maintain WCAG AA contrast under CachyOS `WhiteSur-Dark`.
  - **Valid GTK4 CSS only:** NEVER use `gap`, `transform`, `backdrop-filter`, `box-sizing`, `cursor`, `--var`, or 8-digit `#RRGGBBAA` hex colors (use `rgba(...)`).
- **GTK 4.24 Symbolic SVGs (`src/ui/icons.rs`):**
  - Use `viewBox="0 0 24 24"`, `xmlns:gpa`, explicit `foreground-stroke` and `fill="none"` per shape.
  - Bump `ICON_CACHE_VERSION` whenever bundled SVGs are added or modified.
- **Clippy cleanliness:** Alias nested callback slots (`Rc<RefCell<Option<Rc<dyn Fn...>>>>`) via `type` definitions (e.g., `RebuildSlot`, `StepSlot`) to satisfy `-D clippy::type_complexity`.

## 3. UX & Motion Contract
- **Unified Calm-Snappy motion:**
  - Use `crate::ui::motion::STRUCTURAL_MS` (`220ms`) for all `gtk4::Stack` and `gtk4::Revealer` transitions (Welcome steps, preview reveal, `window_stack`, `FindBar`, and in-place `pane://settings` section crossfades).
  - Use `180ms ease-out` for CSS micro-interactions and surface/theme transitions in `src/ui/style.css`.
- **Internal pages (`pane://`):**
  - Opening `pane://settings` (or pressing `Ctrl+,`) MUST open a new tab or focus an existing `pane://settings*` tab in the active Space — never overwrite the user's current webpage.
  - Reuse `SettingsPageHandle::select_route` for smooth in-place crossfades between settings sections instead of tearing down and rebuilding the page.
- **UI craft:** Use a 4px spacing scale, comfortable centered reading widths, natural concise copy, and explicit empty/loading/error/success states.

## 4. Clean-Room MIT, Graphify & Multi-Agent Handoff
- **Graphify-first codebase analysis:** Whenever `graphify-out/graph.json` exists, always query the knowledge graph (`graphify` skill) first to locate modules, symbols, and call relationships before broad `grep`/`rg` or full-file reads, to minimize token usage. Refresh `graphify-out/` after architectural/feature milestones.
- **Clean-room MIT:** Pane Browser is MIT licensed. Never copy GPL code, text, or third-party branding/assets. Preserve `LICENSE` and `THIRD-PARTY-NOTICES.md`.
- **Handoff lock (`../HANDOFF.md`):**
  - Read `../HANDOFF.md` before starting any task.
  - Register planned edit files under `## In progress` before editing; never edit files listed by another agent.
  - When finished, clear `## In progress` to `None.` and prepend a concise completion note under `## Latest notes` (commits, passing Actions run URL, exact test count, files touched, remaining work).
