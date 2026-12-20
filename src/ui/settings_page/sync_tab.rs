use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, DropDown, Entry, FileDialog, Label, Orientation, Switch};

use crate::core::internal_url::InternalRoute;
use crate::core::local_ai::{probe_local_models, validate_local_ai_endpoint, LocalAiBackend};
use crate::core::translate::{
    probe_local_translation_engine, TranslationProvider, DEFAULT_LOCAL_OFFLINE_TRANSLATE_URL,
};

use super::{edit, pref_group, pref_row, SettingsDraft};

pub struct SyncTabCallbacks {
    pub on_change: Rc<dyn Fn(crate::core::settings::Settings)>,
    pub on_route: Rc<dyn Fn(String)>,
    pub vault_unlocked: bool,
    pub vault_backend_label: String,
    pub on_vault_unlock_keyring: Rc<dyn Fn() -> Result<(), String>>,
    pub on_vault_lock: Rc<dyn Fn()>,
    pub on_sync_now: Rc<dyn Fn() -> Result<String, String>>,
    pub on_mcp_toggle: Rc<dyn Fn(bool) -> Result<String, String>>,
    pub mcp_socket_path: String,
}

pub(super) fn build(draft: &SettingsDraft, callbacks: SyncTabCallbacks) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 18);
    let current = draft.borrow().clone();

    // 1. Password Vault Group
    let vault_controls = GtkBox::new(Orientation::Horizontal, 8);
    let vault_status = Label::new(Some(&if callbacks.vault_unlocked {
        format!("Unlocked · {}", callbacks.vault_backend_label)
    } else {
        format!("Locked · {}", callbacks.vault_backend_label)
    }));
    vault_status.add_css_class("pane-settings-caption");

    let open_vault_btn = Button::with_label("Open Password Vault");
    open_vault_btn.add_css_class("flat");
    open_vault_btn.add_css_class("pane-outlined-action");
    {
        let on_route = Rc::clone(&callbacks.on_route);
        open_vault_btn.connect_clicked(move |_| {
            on_route(InternalRoute::Vault.url().to_string());
        });
    }

    let vault_toggle_btn = Button::with_label(if callbacks.vault_unlocked {
        "Lock"
    } else {
        "Unlock Keyring"
    });
    vault_toggle_btn.add_css_class("flat");
    vault_toggle_btn.add_css_class("pane-outlined-action");
    {
        let is_unlocked = std::cell::Cell::new(callbacks.vault_unlocked);
        let on_unlock = Rc::clone(&callbacks.on_vault_unlock_keyring);
        let on_lock = Rc::clone(&callbacks.on_vault_lock);
        let vault_status = vault_status.clone();
        let backend_label = callbacks.vault_backend_label.clone();
        vault_toggle_btn.connect_clicked(move |btn| {
            if is_unlocked.get() {
                on_lock();
                is_unlocked.set(false);
                btn.set_label("Unlock Keyring");
                vault_status.set_text(&format!("Locked · {backend_label}"));
            } else {
                match on_unlock() {
                    Ok(()) => {
                        is_unlocked.set(true);
                        btn.set_label("Lock");
                        vault_status.set_text(&format!("Unlocked · {backend_label}"));
                    }
                    Err(err) => {
                        vault_status.set_text(&err);
                    }
                }
            }
        });
    }
    vault_controls.append(&vault_status);
    vault_controls.append(&vault_toggle_btn);
    vault_controls.append(&open_vault_btn);

    root.append(&pref_group(
        Some("Password Vault"),
        vec![pref_row(
            "Local Encrypted Credentials",
            Some("AES-256-GCM encrypted vault sealed with OS Keyring or Master Passphrase."),
            &vault_controls,
        )],
    ));

    // 2. Folder Sync (LWW-CRDT) Group
    let tabs = Button::with_label("Manage tab sharing");
    tabs.add_css_class("flat");
    tabs.add_css_class("pane-outlined-action");
    let open_tabs = callbacks.on_route.clone();
    tabs.connect_clicked(move |_| open_tabs(InternalRoute::Devices.url().into()));
    let sync_switch = Switch::new();
    sync_switch.set_active(current.sync.enabled);
    sync_switch.set_valign(gtk4::Align::Center);
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        sync_switch.connect_state_set(move |_, active| {
            edit(&draft, &on_change, |s| {
                s.sync.ensure_device_id();
                s.sync.enabled = active;
            });
            glib::Propagation::Proceed
        });
    }

    let folder_controls = GtkBox::new(Orientation::Horizontal, 8);
    let folder_label = Label::new(Some(
        current
            .sync
            .folder_path
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or("Not selected"),
    ));
    folder_label.add_css_class("pane-settings-caption");
    folder_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    folder_label.set_max_width_chars(28);

    let choose_folder_btn = Button::with_label("Choose Folder…");
    choose_folder_btn.add_css_class("flat");
    choose_folder_btn.add_css_class("pane-outlined-action");
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        let folder_label = folder_label.clone();
        choose_folder_btn.connect_clicked(move |btn| {
            let dialog = FileDialog::builder()
                .title("Select Folder for Peer-to-Peer CRDT Sync")
                .modal(true)
                .build();
            let window = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            let draft = Rc::clone(&draft);
            let on_change = Rc::clone(&on_change);
            let folder_label = folder_label.clone();
            dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        let path_str = path.to_string_lossy().to_string();
                        folder_label.set_text(&path_str);
                        edit(&draft, &on_change, |s| {
                            s.sync.ensure_device_id();
                            s.sync.folder_path = Some(path_str);
                        });
                    }
                }
            });
        });
    }
    folder_controls.append(&folder_label);
    folder_controls.append(&choose_folder_btn);

    let interval_seg = GtkBox::new(Orientation::Horizontal, 2);
    interval_seg.add_css_class("pane-seg");
    let mut interval_buttons = Vec::new();
    for (secs, label) in [(15_u64, "15s"), (60, "60s"), (300, "5m")] {
        let b = Button::with_label(label);
        b.add_css_class("flat");
        b.add_css_class("pane-seg-btn");
        if current.sync.interval_secs == secs {
            b.add_css_class("active");
        }
        interval_buttons.push((secs, b));
    }
    for (secs, b) in &interval_buttons {
        let secs = *secs;
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        let group = interval_buttons.clone();
        b.connect_clicked(move |_| {
            for (cand, btn) in &group {
                if *cand == secs {
                    btn.add_css_class("active");
                } else {
                    btn.remove_css_class("active");
                }
            }
            edit(&draft, &on_change, |s| s.sync.interval_secs = secs);
        });
        interval_seg.append(b);
    }

    let sync_now_controls = GtkBox::new(Orientation::Horizontal, 8);
    let sync_status_label = Label::new(Some(&match current.sync.last_sync_unix {
        Some(ts) => format!("Last sync unix {ts}"),
        None => "Idle".to_string(),
    }));
    sync_status_label.add_css_class("pane-settings-caption");
    sync_status_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    sync_status_label.set_max_width_chars(34);

    let sync_now_btn = Button::with_label("Sync Now");
    sync_now_btn.add_css_class("flat");
    sync_now_btn.add_css_class("pane-outlined-action");
    {
        let on_sync_now = Rc::clone(&callbacks.on_sync_now);
        let sync_status_label = sync_status_label.clone();
        sync_now_btn.connect_clicked(move |_| match on_sync_now() {
            Ok(summary) => sync_status_label.set_text(&summary),
            Err(err) => sync_status_label.set_text(&err),
        });
    }
    sync_now_controls.append(&sync_status_label);
    sync_now_controls.append(&sync_now_btn);

    root.append(&pref_group(
        Some("Folder Sync"),
        vec![
            pref_row("Tabs on other devices",Some("Share web addresses separately from other browser data."),&tabs),
            pref_row(
                "Enable Background Folder Sync",
                Some("Merge profiles, pins, bookmarks, hidden items and preferences."),
                &sync_switch,
            ),
            pref_row(
                "Shared Sync Folder",
                Some("Point to any Syncthing, Nextcloud, or Dropbox directory. Pane writes to pane-sync/."),
                &folder_controls,
            ),
            pref_row(
                "Sync Interval",
                Some("How often changes merge in the background while enabled."),
                &interval_seg,
            ),
            pref_row(
                "Manual Merge",
                Some("Merge changes with your shared folder now."),
                &sync_now_controls,
            ),
        ],
    ));

    // 3. Coding Agent MCP Group
    let mcp_status_label = Label::new(Some(if current.mcp.enabled {
        "Listening on local 0600 socket"
    } else {
        "Disabled (opt-in)"
    }));
    mcp_status_label.add_css_class("pane-settings-caption");

    let mcp_switch = Switch::new();
    mcp_switch.set_active(current.mcp.enabled);
    mcp_switch.set_valign(gtk4::Align::Center);
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        let on_mcp_toggle = Rc::clone(&callbacks.on_mcp_toggle);
        let mcp_status_label = mcp_status_label.clone();
        mcp_switch.connect_state_set(move |_, active| {
            edit(&draft, &on_change, |s| s.mcp.enabled = active);
            match on_mcp_toggle(active) {
                Ok(msg) => mcp_status_label.set_text(&msg),
                Err(err) => mcp_status_label.set_text(&err),
            }
            glib::Propagation::Proceed
        });
    }

    let socket_controls = GtkBox::new(Orientation::Horizontal, 8);
    let socket_label = Label::new(Some(&callbacks.mcp_socket_path));
    socket_label.add_css_class("pane-settings-caption");
    socket_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    socket_label.set_max_width_chars(30);
    let copy_cmd_btn = Button::with_label("Copy Stdio Command");
    copy_cmd_btn.add_css_class("flat");
    copy_cmd_btn.add_css_class("pane-outlined-action");
    copy_cmd_btn.connect_clicked(|btn| {
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_text("pane --mcp-stdio");
        }
        btn.set_label("Copied: pane --mcp-stdio");
        let weak = btn.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1600), move || {
            if let Some(b) = weak.upgrade() {
                b.set_label("Copy Stdio Command");
            }
        });
    });
    socket_controls.append(&mcp_status_label);
    socket_controls.append(&socket_label);
    socket_controls.append(&copy_cmd_btn);

    root.append(&pref_group(
        Some("Coding Agent MCP"),
        vec![
            pref_row(
                "Enable Local Agent Socket",
                Some("Allows MCP clients (pane --mcp-stdio) to list tabs or inspect pages after per-session consent."),
                &mcp_switch,
            ),
            pref_row(
                "Socket & Stdio Entrypoint",
                Some("Requires explicit per-session approval before read_page_text or eval_js runs."),
                &socket_controls,
            ),
        ],
    ));

    // 4. Local AI Assistant Group (Loopback Ollama / llama.cpp)
    let ai_enable_switch = Switch::new();
    ai_enable_switch.set_active(current.ai.enabled);
    ai_enable_switch.set_valign(gtk4::Align::Center);
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        ai_enable_switch.connect_state_set(move |_, active| {
            edit(&draft, &on_change, |s| s.ai.enabled = active);
            glib::Propagation::Proceed
        });
    }

    let backend_labels: Vec<&str> = LocalAiBackend::all()
        .iter()
        .map(|b| b.display_name())
        .collect();
    let backend_dd = DropDown::from_strings(&backend_labels);
    backend_dd.set_selected(
        LocalAiBackend::all()
            .iter()
            .position(|b| *b == current.ai.backend)
            .unwrap_or(0) as u32,
    );

    let ai_endpoint_entry = Entry::new();
    ai_endpoint_entry.set_width_chars(28);
    ai_endpoint_entry.set_text(&current.ai.endpoint);

    let ai_model_entry = Entry::new();
    ai_model_entry.set_width_chars(22);
    ai_model_entry.set_placeholder_text(Some("Auto (first installed) or model name"));
    ai_model_entry.set_text(&current.ai.model);

    let ai_probe_status = Label::new(Some("Loopback only (127.0.0.1 / localhost)"));
    ai_probe_status.add_css_class("pane-settings-caption");
    ai_probe_status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    ai_probe_status.set_max_width_chars(34);

    let ai_probe_btn = Button::with_label("Detect Models");
    ai_probe_btn.add_css_class("flat");
    ai_probe_btn.add_css_class("pane-outlined-action");

    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        let ai_endpoint_entry = ai_endpoint_entry.clone();
        backend_dd.connect_selected_notify(move |dd| {
            let backend = LocalAiBackend::all()
                .get(dd.selected() as usize)
                .copied()
                .unwrap_or(LocalAiBackend::Ollama);
            let def = backend.default_endpoint().to_string();
            ai_endpoint_entry.set_text(&def);
            edit(&draft, &on_change, |s| {
                s.ai.backend = backend;
                s.ai.endpoint = def;
            });
        });
    }
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        let ai_probe_status = ai_probe_status.clone();
        ai_endpoint_entry.connect_changed(move |entry| {
            match validate_local_ai_endpoint(&entry.text()) {
                Ok(clean) => {
                    ai_probe_status.set_text("Valid loopback endpoint");
                    edit(&draft, &on_change, |s| s.ai.endpoint = clean);
                }
                Err(err) => ai_probe_status.set_text(err),
            }
        });
    }
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        ai_model_entry.connect_changed(move |entry| {
            let model = entry.text().trim().to_string();
            edit(&draft, &on_change, |s| s.ai.model = model);
        });
    }
    {
        let draft = Rc::clone(draft);
        let ai_probe_status = ai_probe_status.clone();
        let ai_model_entry = ai_model_entry.clone();
        let on_change = Rc::clone(&callbacks.on_change);
        ai_probe_btn.connect_clicked(move |_| {
            let cfg = draft.borrow().ai.clone();
            match probe_local_models(&cfg) {
                Ok(models) if models.is_empty() => {
                    ai_probe_status.set_text("Connected, no models pulled yet.");
                }
                Ok(models) => {
                    if ai_model_entry.text().trim().is_empty() {
                        ai_model_entry.set_text(&models[0]);
                        let first = models[0].clone();
                        edit(&draft, &on_change, |s| s.ai.model = first);
                    }
                    ai_probe_status.set_text(&format!("Models: {}", models.join(", ")));
                }
                Err(err) => ai_probe_status.set_text(&err),
            }
        });
    }

    let probe_row = GtkBox::new(Orientation::Horizontal, 8);
    probe_row.append(&ai_probe_status);
    probe_row.append(&ai_probe_btn);

    root.append(&pref_group(
        Some("Local AI Side Panel (Ctrl+Shift+A)"),
        vec![
            pref_row(
                "Enable Local AI Side Panel",
                Some("Zero cloud calls: summarizes pages strictly through localhost Ollama or llama-server."),
                &ai_enable_switch,
            ),
            pref_row("Local Inference Backend", None, &backend_dd),
            pref_row(
                "Loopback Endpoint",
                Some("Only http://127.0.0.1 or localhost URLs are allowed."),
                &ai_endpoint_entry,
            ),
            pref_row(
                "Model Name",
                Some("Leave blank to auto-pick the first detected local model."),
                &ai_model_entry,
            ),
            pref_row(
                "Connection Test",
                Some("Probes /api/tags or /v1/models on loopback."),
                &probe_row,
            ),
        ],
    ));

    // 5. Offline Translation Sidecar Group
    let offline_tr_switch = Switch::new();
    offline_tr_switch.set_active(current.translation.provider == TranslationProvider::LocalOffline);
    offline_tr_switch.set_valign(gtk4::Align::Center);
    {
        let draft = Rc::clone(draft);
        let on_change = Rc::clone(&callbacks.on_change);
        offline_tr_switch.connect_state_set(move |_, active| {
            edit(&draft, &on_change, |s| {
                s.translation.provider = if active {
                    TranslationProvider::LocalOffline
                } else {
                    TranslationProvider::LibreTranslate
                };
                if active && s.translation.libretranslate_url.trim().is_empty() {
                    s.translation.libretranslate_url =
                        DEFAULT_LOCAL_OFFLINE_TRANSLATE_URL.to_string();
                }
            });
            glib::Propagation::Proceed
        });
    }

    let tr_test_box = GtkBox::new(Orientation::Horizontal, 8);
    let tr_status = Label::new(Some("Checks argos-translate-cli or 127.0.0.1:5000"));
    tr_status.add_css_class("pane-settings-caption");
    tr_status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    tr_status.set_max_width_chars(34);
    let tr_test_btn = Button::with_label("Test Local Engine");
    tr_test_btn.add_css_class("flat");
    tr_test_btn.add_css_class("pane-outlined-action");
    {
        let draft = Rc::clone(draft);
        let tr_status = tr_status.clone();
        tr_test_btn.connect_clicked(move |_| {
            let cfg = draft.borrow().translation.clone();
            match probe_local_translation_engine(&cfg) {
                Ok(msg) => tr_status.set_text(&msg),
                Err(err) => tr_status.set_text(&err),
            }
        });
    }
    tr_test_box.append(&tr_status);
    tr_test_box.append(&tr_test_btn);

    root.append(&pref_group(
        Some("Offline Translation Sidecar"),
        vec![
            pref_row(
                "Use Offline · Local Translation",
                Some("Translates page text via argos-translate-cli or localhost LibreTranslate."),
                &offline_tr_switch,
            ),
            pref_row(
                "Sidecar Readiness",
                Some("Verifies local CLI binary or localhost translation server."),
                &tr_test_box,
            ),
        ],
    ));

    root
}
