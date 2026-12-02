# Pane Browser — Implementation Plans

All architecture and milestone implementation plans are stored in this directory inside the repository so both local tooling and collaborators can reference them directly.

| Plan | Label | Status | Scope Summary |
| :--- | :--- | :--- | :--- |
| [01-initial-cross-platform-architecture.md](./01-initial-cross-platform-architecture.md) | `Plan 01 · Initial Architecture` | **Superseded** (scope deferred) | Initial full-parity cross-platform plan (Linux GTK4 + Windows WebView2, Milestones 1–4, Zorin/Debian notes prior to CachyOS pivot). |
| [02-phase1-cachyos-prototype.md](./02-phase1-cachyos-prototype.md) | `Plan 02 · Phase 1 Prototype` | **Completed & Validated** | Single-window GTK4 + WebKitGTK 6.0 prototype on CachyOS (Arch Linux CI), lazy WebViews, Shield, session restore. Validated on Google Search & YouTube (`afdccf0`). |
| [03-milestone-2a-daily-driver-essentials.md](./03-milestone-2a-daily-driver-essentials.md) | `Plan 03 · Milestone 2A` | **Implemented — Pending Manual GUI Verification** | Daily-driver essentials on Linux: CSD `HeaderBar`, configurable search engines & bangs, history & autocomplete, downloads popover, find-in-page, favicons, per-host zoom (`a065f26..cebf79f`, CI run `46862164963`). |

## Upcoming (Not Yet Planned in Detail)
- **Milestone 2B**: Search Core UX on Linux (Split View, Spaces & Pinned Tabs/Folders, Curtain/Hide Elements, Reading Mode, Dusk darkener).
- **Milestone 3**: Userscripts, Vault/Passkeys, Folder Sync, Coding Agent MCP, Local AI (`llama.cpp`), Offline Translation.
- **Milestone 4**: `pane-platform` trait extraction + Windows native shell (`WebView2`).
