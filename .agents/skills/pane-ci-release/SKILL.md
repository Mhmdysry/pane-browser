---
name: pane-ci-release
description: >-
  Runbook for verifying Pane Browser changes through GitHub Actions (archlinux:latest),
  downloading and installing the verified binary to ~/.local/bin/pane on CachyOS,
  refreshing graphify-out/, and updating docs/plans/ and HANDOFF.md. Use whenever
  finishing a Pane Browser implementation or polish task.
---

# Pane Browser CI Verification & CachyOS Release Runbook

Never run local `cargo build`, `cargo check`, `cargo clippy`, `cargo test`, `cargo fmt --all`, or `gh run watch`.

## 1. Pre-Push Local Checks

Run formatting, whitespace, and GTK4 CSS validation on touched files only:

```bash
rustfmt --edition 2021 --config skip_children=true --check <touched_rs_files>
git diff --check
grep -nE "gap:|transform:|backdrop-filter:|box-sizing:|cursor:|--[a-z]|#[0-9a-fA-F]{8}" src/ui/style.css || true
```

## 2. Commit, Push & Monitor GitHub Actions

1. Commit and push to `origin main`.
2. Confirm the workflow run started:
   ```bash
   sleep 3 && gh run list -L 2 --json databaseId,headSha,status,conclusion,url
   ```
   If no push run appears, dispatch manually: `gh workflow run build.yml --ref main`.
3. Schedule a one-shot timer (`schedule`, `DurationSeconds: 210`, `TimerCondition: "never"`) and wait without polling.
4. When notified, inspect the run status and unit test count:
   ```bash
   gh run view <run_id> --json status,conclusion,jobs,url
   gh run view <run_id> --log | grep -E "test result:|running [0-9]+ tests"
   ```
5. If any step fails, inspect errors cleanly without long `rustc` command truncation:
   ```bash
   gh run view <run_id> --log-failed | cut -c1-300 | grep -A 50 -E "Compiling pane|Checking pane" | head -n 55
   ```
   Fix, re-run Step 1, push, and repeat until `conclusion == "success"`.

## 3. Download & Install Verified CachyOS Artifact

```bash
rm -rf /tmp/pane-dist \
  && gh run download <run_id> -n pane-linux-x86_64 -D /tmp/pane-dist \
  && install -Dm755 /tmp/pane-dist/pane ~/.local/bin/pane \
  && install -Dm644 /tmp/pane-dist/app.pane.Browser.svg ~/.local/share/icons/hicolor/scalable/apps/app.pane.Browser.svg \
  && install -Dm644 /tmp/pane-dist/LICENSE ~/.local/share/licenses/pane/LICENSE \
  && install -Dm644 /tmp/pane-dist/THIRD-PARTY-NOTICES.md ~/.local/share/licenses/pane/THIRD-PARTY-NOTICES.md \
  && rm -rf /tmp/pane-dist \
  && ls -lh ~/.local/bin/pane \
  && echo "missing_libs=$(ldd ~/.local/bin/pane | grep -c 'not found' || true)"
```

Verify `missing_libs=0`.

## 4. Refresh Graphify, Docs & Handoff

1. Refresh the codebase knowledge graph (`graphify-out/`).
2. Update `docs/plans/README.md` and the relevant plan document; commit and push with `[skip ci]`.
3. Update `../HANDOFF.md`: clear `## In progress` to `None.` and prepend a concise completion entry under `## Latest notes`.
