# Plan 09 — Safari-Calibrated Profiles, Redesigned Settings, Curtain Element Hider & Stealth Eclipse Icon

**Status:** Completed & Installed (`958e430`, [CI run 49770196086](https://github.com/Mhmdysry/pane-browser/actions/runs/49770196086))

## Summary

Delivered Safari-inspired profile atmosphere, cleaner navigation ergonomics, Milestone 2C (**Curtain**), CSS switch optimization, and Pane's new stealth **Adaptive Eclipse** app icon:

1. **Collapsed Top-Banner Bar Elimination + Single HeaderBar Shield**
   - Moved `.pane-popup-notice` off `gtk4::Revealer` containers onto inner child rows and set `revealer.set_visible(false)` whenever collapsed across [`popup_revealer`](../../src/ui/window.rs), [`TranslationBar`](../../src/ui/translation_bar.rs), and [`FindBar`](../../src/ui/find_bar.rs), eliminating the dark strip artifact above tabs in tinted profiles.
   - Removed the duplicate bottom-right sidebar `shield_btn` from [`SidebarView`](../../src/ui/sidebar.rs), keeping Global Shield unified in HeaderBar + Quick Settings / `pane://shield`.
2. **Safari-Calibrated Profile Coloring, Switcher Popovers & Radial Animation**
   - Expanded [`SpaceAccent`](../../src/core/spaces.rs) to 12 Safari hues + `None`, added [`ProfileTintStrength`](../../src/core/spaces.rs) (`Off`, `Subtle`, `Balanced`, `Rich`), custom `#RRGGBB` hex override, and optional per-profile Start Page wallpaper.
   - Added [`ProfileThemeOverride`](../../src/core/theme_model.rs) and `resolve_palette_for_profile` blending calibrated hues across `window_bg`, `sidebar_bg`, `card_bg`, and `@pane_newtab_tint` while keeping Dark/Light WCAG contrast and `PureOled` intact.
   - Made both the New Tab profile pill ([`src/ui/new_tab.rs`](../../src/ui/new_tab.rs)) and sidebar profile header ([`src/ui/sidebar.rs`](../../src/ui/sidebar.rs)) clickable profile switchers, and added [`ProfileRippleOverlay`](../../src/ui/profile_ripple.rs) (`260ms` 60fps Cairo radial wave from the clicked widget center).
3. **Safari-Style `pane://settings` Redesign**
   - Replaced the left navigation rail inside Settings with a centered Safari-style top icon tab bar ([`src/ui/settings_page/mod.rs`](../../src/ui/settings_page/mod.rs)) across **General**, **Appearance**, **Profiles** ([`profiles_tab.rs`](../../src/ui/settings_page/profiles_tab.rs)), **Layout**, **Search**, **Privacy** ([`privacy_tab.rs`](../../src/ui/settings_page/privacy_tab.rs)), **Websites** ([`websites_tab.rs`](../../src/ui/settings_page/websites_tab.rs)), and **Advanced**, formatted with compact `.pane-pref-group` / `.pane-pref-row` cards.
   - Added [`InternalRoute::SettingsProfiles`](../../src/core/internal_url.rs), [`SettingsSearch`](../../src/core/internal_url.rs), and [`SettingsWebsites`](../../src/core/internal_url.rs).
4. **Milestone 2C — Curtain Interactive Element Hider**
   - Added [`CurtainStore`](../../src/core/curtain.rs) (`curtain_rules.json` with URL + bare-hostname normalization and CSS injection safety validation), [`CurtainManager`](../../src/ui/curtain.rs) (`webkit6::UserStyleSheet` injection), `build_curtain_picker_js` floating pill (`Undo`, `Reset Site`, `Done`), `Ctrl+Shift+H` / Site Info / Quick Settings entry points, and per-host selector management in Settings → Websites.
5. **Adaptive Stealth Eclipse Icon & CSS Split Optimization**
   - Updated [`assets/app.pane.Browser.svg`](../../assets/app.pane.Browser.svg) to **Adaptive E2 · Eclipse + Solar Prominence** on a transparent canvas and bumped bundled symbolic cache (`"m2b-v8"` in [`src/ui/icons.rs`](../../src/ui/icons.rs)).
   - Split [`SpaceThemeProvider`](../../src/ui/theme.rs) into static `_base_provider` (`27,894` bytes parsed once) + `token_provider` reloading only `@define-color` tokens on switches, and replaced static accent dot CSS rules with Cairo `DrawingArea` [`color_dot`](../../src/ui/theme.rs).
