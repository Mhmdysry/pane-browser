# Pane 0.2.0 — Daily browsing on Linux

## Scope

This release groups everyday workflows under **Quick Settings → Tools**. Most features are native GTK pages. The command palette and keyboard shortcut recorder share the same set of browser actions. The [user guide](../../README.md) lists the commands and setup steps.

## Implementation order

1. **Tab and history controls** — Searchable history, selectable tabs in either orientation, tab switching, command search, editable key bindings, automatic sleep, site exceptions and a Linux process monitor.
2. **Page tools** — Live video in a floating window, printing, PDF export, visible and full-page PNG capture, offline text articles and a preview panel that can be saved per site and profile.
3. **Import and sharing** — Local Chromium and Firefox profile readers, preview before merge and a separate, optional per-device snapshot in a shared folder.
4. **Credentials** — Main-frame login suggestions, account choice, exact-origin checks and FIDO2 security-key management.
5. **Linux delivery** — Desktop URL handling, a per-user installer, an Arch package and a verified stable release channel.

## Design notes

The tab list owns order, selection and profile identity. A duplicate starts as a lazy copy of the URL. Regular tabs can move together within a profile. Pin ordering stays independent. Sleeping preserves WebKit session state in memory when available and detaches the Find controller before removing a view. The content check skips edited forms, playing media and active captures. Pin, split and keep-awake rules take precedence over the timer. Arbitrary application state can be lost when a site reloads.

The task manager samples the Linux process tree, including WebKit children. The first sample reports resident memory. The next sample computes CPU time over the interval. The tab list reports lifecycle state separately because several views can share one process.

The preview panel uses the profile’s network session and checks site rules. The floating video window hosts the current WebView. It requires a main-frame video and an unsplit tab. Returning to the tab restores the player controls and page layout. The offline reader stores only text, without scripts or linked resources.

Migration reads selected bookmark and history files. It refuses a source with pending SQLite writes. Imports preserve existing bookmarks by URL and merge visit counts and dates by maximum. The history store retains 10,000 recent addresses. Open-tab sharing uses one versioned file per local identity in the shared folder. It does not enable general folder sync. Stop sharing before moving that folder.

Autofill uses an isolated WebKit script world and passes values as typed arguments. The browser checks the active tab and origin again before filling. It requires a visible current-password field on a secure page and skips cross-origin form actions. Login prompts expire. The [libfido2 credential manager](https://developers.yubico.com/libfido2/Manuals/fido_credman_rp_new.html) reads discoverable accounts on supported keys. Removal requires a separate confirmation and PIN. Device registration and cloud-provider passkeys remain with their respective providers.

## Build and distribution

The Arch job runs tests, strict Clippy, a locked release build and package checks. It validates the desktop entry and compares the per-user installation with the release binary using a temporary home directory containing a space. It uploads the binary, package, installer, launcher, icon, manual, lockfile and checksums as one artifact.

Only a matching version tag in the upstream repository can run the publication job. That job attests the release artifacts and publishes them together. Branch pushes and manual branch builds cannot publish. The per-user updater requires GitHub CLI verification against the expected repository, workflow and tag before replacing a binary. It never invokes sudo. Update consent, device identity and tab-sharing consent stay local to the installation.

## Verification

[Arch Linux run 50625734974](https://github.com/Mhmdysry/pane-browser/actions/runs/50625734974) passed 121 tests, strict Clippy, the release build and package checks for `7fdc983`. The binary inside both packages matched the downloaded executable. The installed executable matched that artifact, the Linux launcher passed validation, and no linked libraries were missing.

The automated suite covers tab ordering, filtering, shortcut mapping, import fixtures, duplicate merges, two-device sharing, supported origins, PIN input validation, offline storage, process parsing, external URLs, release ordering and rejection of incomplete or unverified updates.

Desktop interaction, real printers, physical security-key operations and end-to-end installation of a later signed release need separate verification. No user data, device PINs or personal profiles are required for CI.
