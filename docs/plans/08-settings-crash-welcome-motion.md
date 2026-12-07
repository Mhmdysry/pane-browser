# Plan 08 — Settings Crash Fix, Welcome Wizard Redesign & Unified Motion System

**Status:** Completed & Installed (`672e9a4`, [CI run 47782476396](https://github.com/Mhmdysry/pane-browser/actions/runs/47782476396))

## Summary

Resolved the **Open Full Settings** `SIGSEGV` crash and refined Plan 07 Phase 1 ergonomics across five areas:

1. **`FindBar` / `WebKitFindController` SIGSEGV Fix + Dedicated Settings Tab**
   - Guarded `FindBar` ([`src/ui/find_bar.rs`](../../src/ui/find_bar.rs)) with `glib::WeakRef<WebView>` + `detach_webview(&WebView)` so `search_finish()` is never called after a `WebView` begins disposal.
   - Added [`BrowserController::detach_and_remove_webview`](../../src/ui/window.rs) and routed all five `webviews.remove(...)` paths through it.
   - Added [`BrowserController::open_settings_tab`](../../src/ui/window.rs) so **Open Full Settings** and `Ctrl+,` open a dedicated `pane://settings/appearance` tab (or focus an existing Settings tab in the active Space) instead of replacing the current webpage.
2. **Adaptive Welcome Wizard Redesign**
   - Replaced the permanent 50/50 split with an adaptive layout ([`src/ui/welcome/mod.rs`](../../src/ui/welcome/mod.rs), [`steps.rs`](../../src/ui/welcome/steps.rs), [`preview.rs`](../../src/ui/welcome/preview.rs)): compact topbar, spacious centered reading shell with 2-column grids on Steps 1, 5, and 7, and a larger live browser preview revealed via `gtk4::Revealer` (`220ms`) **only** on Steps 2 (*Look & Feel*) and 3 (*Layout & Workspace*).
3. **One-Sentence Search Engine Pros & Cons**
   - Added [`SearchEngine::summary`](../../src/core/settings.rs) returning natural one-sentence explanations for Google, DuckDuckGo, Kagi, Brave, Ecosia, and Custom.
   - Displayed as selectable rich cards in Welcome Step 4 and a live updating caption beneath the dropdown in `pane://settings` (Search).
4. **Instant Default Browser "Not now" Skip**
   - Wired Step 6's **Not now** button directly to `on_advance()`, advancing immediately to Step 7 (*You're All Set*) and recording skipped status in Step 7's summary.
5. **Unified "Calm-Snappy" Motion System**
   - Centralized [`STRUCTURAL_MS`](../../src/ui/motion.rs) (`220ms`) across Welcome step `Stack` (sequential `SlideLeftRight`, dot-jump `Crossfade`), preview `Revealer`, `window_stack`, `FindBar`, and a persistent [`SettingsPageHandle`](../../src/ui/settings_page/mod.rs) (`220ms` in-place `Crossfade` across `pane://settings/*` sections).
   - Unified all CSS micro-interaction, dot, swatch, and surface transitions in [`src/ui/style.css`](../../src/ui/style.css) to `180ms ease-out`.
