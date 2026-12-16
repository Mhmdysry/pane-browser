# Plan 10 — UI Polish, Searchable Settings Redesign & Milestone 3 Suite

**Status:** Completed & Installed (`1a5ff9d` · `a15bdb2` · `0c2c3fd`, [CI run 49789201846](https://github.com/Mhmdysry/pane-browser/actions/runs/49789201846))

## Summary

Combined UI refinements, redesigned Settings navigation with instant search, and the complete **Milestone 3** feature suite across three CI-verified phases (zero new Cargo dependencies):

1. **Phase A — UI Polish, KDE App Icon Refresh & Searchable Settings (`1a5ff9d`, CI run `49781606127`, 92 tests)**
   - Same-profile clicks skip reload animations and trigger a gentle active-profile icon pulse (`pulse_active_profile_icon`); profile radial waves follow profile hue (`tint_strength`).
   - Centered Downloads & Media Capture HeaderBar overlay badges using non-targeting overlay badges.
   - Reorganized Quick Settings into a compact 2-column Material 3 Expressive tile grid (`~410px`, bounded scroller) with 16 expressive bundled symbols (`m2b-v9` in [`src/ui/icons.rs`](../../src/ui/icons.rs)).
   - Fixed 4-pane Split View compact Start Page horizontal overflow ([`src/ui/new_tab.rs`](../../src/ui/new_tab.rs), [`src/ui/split_stage.rs`](../../src/ui/split_stage.rs)).
   - Replaced dual switcher border strokes with a single stroke on `menubutton.pane-space-badge > button` and added an inline `gtk4::Revealer` sidebar profile drawer ([`src/ui/sidebar.rs`](../../src/ui/sidebar.rs)).
   - Updated Dark `NoTint` palette to `#171717` / `#1a1a1a` / `#1f1f1f` (`#f2f2f2` fg) in [`src/core/theme_model.rs`](../../src/core/theme_model.rs).
   - Redesigned `pane://settings` into a left navigation rail + `Ctrl+K` live `filter_settings_index` search + 720px reading column ([`src/ui/settings_page/mod.rs`](../../src/ui/settings_page/mod.rs)).
   - Installed `scalable`, `128x128`, and `256x256` Adaptive Eclipse app icons + rebuilt KDE `kbuildsycoca6` / GTK icon caches.

2. **Phase B — Password Vault, CRDT Folder Sync & Coding Agent MCP (`e3b71a6..a15bdb2`, CI run `49787473807`, 99 tests)**
   - **Password Vault (`pane://vault`):** [`src/core/vault.rs`](../../src/core/vault.rs) + [`src/ui/vault_page.rs`](../../src/ui/vault_page.rs) storing AES-256-GCM encrypted credentials (`vault.panevault`, `0600`), automatic OS Keyring sealing (`secret-tool` / Secret Service) with PBKDF2-HMAC-SHA256 (`210_000` rounds) Master Passphrase fallback, non-secret metadata indexing, password generator, form-submit capture (`paneVault`), and Site Info autofill ([`src/ui/site_info.rs`](../../src/ui/site_info.rs), [`src/ui/webview.rs`](../../src/ui/webview.rs)).
   - **Peer-to-Peer Folder Sync (CRDT):** [`src/core/sync.rs`](../../src/core/sync.rs) implementing deterministic LWW-CRDT (`format: 1`, `SyncEntry { v, t, d }`, 365-day tombstone pruning, `wholeKinds` >80%-drop guard) syncing Spaces, Pins, Pin Folders, Bookmarks, Curtain rules, and Preferences via user-selected Syncthing/Nextcloud folders.
   - **Coding Agent MCP:** [`src/core/mcp_bridge.rs`](../../src/core/mcp_bridge.rs) + `--mcp-stdio` mode in [`src/main.rs`](../../src/main.rs) exposing `list_tabs`, `get_active_tab`, `open_url`, `read_page_text`, and `eval_js` over a local `0600` `$XDG_RUNTIME_DIR/pane/agent.sock` gated by per-session approval modals and HeaderBar `.pane-agent-pill`.
   - **Sync & AI Settings Tab (`pane://settings/sync`):** [`src/ui/settings_page/sync_tab.rs`](../../src/ui/settings_page/sync_tab.rs).

3. **Phase C — Local AI Side Panel & Offline Translation Sidecar (`0c2c3fd`, CI run `49789201846`, 103 tests)**
   - **Local AI Side Panel (`Ctrl+Shift+A`):** [`src/core/local_ai.rs`](../../src/core/local_ai.rs) + [`src/ui/ai_panel.rs`](../../src/ui/ai_panel.rs) enforcing strict loopback-only URL validation (`127.0.0.1` / `localhost` / `::1`) for streaming Ollama (`/api/chat`) and `llama-server` (`/v1/chat/completions`), model auto-detection, **Summarize Current Page**, and multi-turn page Q&A.
   - **Offline Translation Sidecar:** [`TranslationProvider::LocalOffline`](../../src/core/translate.rs) supporting `argos-translate-cli` and local `http://127.0.0.1:5000` LibreTranslate sidecars, **"Offline · Local"** badge in [`TranslationBar`](../../src/ui/translation_bar.rs), and readiness probe in Settings → **Sync & AI**.
