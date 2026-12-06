# Pane Browser — Implementation Plans

All architecture and milestone implementation plans are stored in this directory inside the repository so both local tooling and collaborators can reference them directly.

| Plan | Label | Status | Scope Summary |
| :--- | :--- | :--- | :--- |
| [01-initial-cross-platform-architecture.md](./01-initial-cross-platform-architecture.md) | `Plan 01 · Initial Architecture` | **Superseded** (scope deferred) | Initial full-parity cross-platform plan (Linux GTK4 + Windows WebView2, Milestones 1–4, Zorin/Debian notes prior to CachyOS pivot). |
| [02-phase1-cachyos-prototype.md](./02-phase1-cachyos-prototype.md) | `Plan 02 · Phase 1 Prototype` | **Completed & Validated** | Single-window GTK4 + WebKitGTK 6.0 prototype on CachyOS (Arch Linux CI), lazy WebViews, Shield, session restore. Validated on Google Search & YouTube (`afdccf0`). |
| [03-milestone-2a-daily-driver-essentials.md](./03-milestone-2a-daily-driver-essentials.md) | `Plan 03 · Milestone 2A` | **Completed & Validated** | Daily-driver essentials on Linux: CSD `HeaderBar`, configurable search engines & bangs, history & autocomplete, downloads popover, find-in-page, favicons, per-host zoom (`a065f26..cebf79f`, CI run `46862164963`). |
| [04-milestone-2b-search-core-ux.md](./04-milestone-2b-search-core-ux.md) | `Plan 04 · Milestone 2B` | **Implemented — Visual Polish Complete** | Arc/Search-style visual overhaul (framed rounded canvas, Space color wash, bundled symbolic SVG icons, Pane app icon, native GTK4 New Tab + Top Sites), Spaces with isolated `NetworkSession` cookies, Favorites grid + Pinned rows & collapsible folders, and 2–4 pane resizable Split View (`f4baeff`..`3903443`). |
| [05-milestone-2b-ui-polish-fixes.md](./05-milestone-2b-ui-polish-fixes.md) | `Plan 05 · M2B UI & Split Fixes` | **Completed & Installed** (`501d099`) | Raises CSS priority above `WhiteSur-Dark` (`STYLE_PROVIDER_PRIORITY_USER + 1`), fixes 4-pane Split View compact New Tab overflow & Paned allocation, flattens button chrome, centers Top Sites, adds Space editor color swatches & 5×2 icon grid, and polishes Settings popover & icons (`501d099`, CI run `46945093525`). |
| [06-ui-icon-polish-and-resizable-sidebar.md](./06-ui-icon-polish-and-resizable-sidebar.md) | `Plan 06 · UI & Icon Polish + Resizable Sidebar` | **Completed & Installed** (`a426f14`) | Fixes random sidebar width jumps with a persisted drag-resizable `gtk4::Paned` (`180–380px`) and natural-width clamping, overhauls all symbolic icons to ultra-thin `24×24` SF-Symbols geometry (`m2b-v4` + `lock`/`globe`/`page`), and polishes HeaderBar, pill address bar, sidebar, New Tab, popovers, Find Bar, and surface contrast (`a426f14`, CI run `47655444710`). |

## Upcoming (Not Yet Planned in Detail)
- **Milestone 2C**: Page Tools on Linux (Curtain / Hide Elements, Reading Mode, Dusk smart page darkener).
- **Milestone 3**: Userscripts, Vault/Passkeys, Folder Sync, Coding Agent MCP, Local AI (`llama.cpp`), Offline Translation.
- **Milestone 4**: `pane-platform` trait extraction + Windows native shell (`WebView2`).
