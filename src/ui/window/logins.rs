use super::*;
use crate::ui::webview::VAULT_WORLD;
use zeroize::{Zeroize, Zeroizing};

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum LoginEvent {
    Offer {
        origin: String,
    },
    Save {
        origin: String,
        username: String,
        password: String,
    },
}

pub(super) struct Prompt {
    tab: Uuid,
    origin: String,
    serial: Uuid,
    save: Option<(String, Zeroizing<String>)>,
}

impl BrowserController {
    pub(super) fn vault_allowed(&self) -> bool {
        let state = self.inner.borrow();
        !state.is_incognito && !state.is_webapp
    }

    fn login_target(&self) -> Option<(Uuid, String, WebView)> {
        if !self.vault_allowed() {
            return None;
        }
        let state = self.inner.borrow();
        let tab = state.tabs.active()?;
        let view = state.webviews.get(&tab.id)?;
        let origin = origin_for_url(&tab.url)?;
        if origin_for_url(view.uri()?.as_str())? != origin {
            return None;
        }
        Some((tab.id, origin, view.clone()))
    }

    pub(super) fn dismiss_login(&self) {
        self.inner.borrow_mut().login_prompt = None;
        self.vault_revealer.set_reveal_child(false);
    }

    pub(super) fn check_login_prompt(&self) {
        let stale = {
            let state = self.inner.borrow();
            state.login_prompt.as_ref().is_some_and(|p| {
                state.tabs.active().is_none_or(|t| {
                    t.id != p.tab
                        || origin_for_url(&t.url).as_deref() != Some(p.origin.as_str())
                        || (p.save.is_none() && t.is_loading)
                })
            })
        };
        if stale {
            self.dismiss_login();
        }
    }

    pub(super) fn handle_vault_capture(&self, tab_id: Uuid, raw_json: String) {
        let raw = Zeroizing::new(raw_json);
        if raw.len() > 64 * 1024 {
            return;
        }
        let Some((id, origin, _)) = self.login_target() else {
            return;
        };
        if id != tab_id {
            return;
        }
        let Ok(event) = serde_json::from_str::<LoginEvent>(&raw) else {
            return;
        };
        let vault = self.inner.borrow().vault.clone();
        let (title, action, save) = match event {
            LoginEvent::Offer { origin: claimed } => {
                if claimed != origin
                    || self
                        .inner
                        .borrow()
                        .login_prompt
                        .as_ref()
                        .is_some_and(|p| p.save.is_some())
                {
                    return;
                }
                let count = vault.borrow().matching_origins(&origin).len();
                if count == 0 {
                    return;
                }
                let action = if count == 1 {
                    "Fill saved login"
                } else {
                    "Choose login…"
                };
                (format!("Saved login available for {origin}"), action, None)
            }
            LoginEvent::Save {
                origin: claimed,
                username,
                password,
            } => {
                let secret = Zeroizing::new(password);
                let user = username.trim();
                if claimed != origin
                    || user.is_empty()
                    || user.chars().any(char::is_control)
                    || secret.is_empty()
                {
                    return;
                }
                let existing = vault
                    .borrow()
                    .matching_origins(&origin)
                    .into_iter()
                    .find(|item| item.username == user);
                if let Some(entry) = existing
                    .as_ref()
                    .and_then(|m| vault.borrow().get_secret(m.id))
                {
                    if Zeroizing::new(entry.password) == secret {
                        self.dismiss_login();
                        return;
                    }
                }
                let label = if existing.is_some() {
                    "Update login"
                } else {
                    "Save login"
                };
                (
                    format!("{label} for {user} at {origin}?"),
                    label,
                    Some((user.to_owned(), secret)),
                )
            }
        };
        self.vault_label.set_text(&title);
        self.vault_label.set_tooltip_text(Some(&title));
        self.vault_save_btn.set_label(action);
        let serial = Uuid::new_v4();
        self.inner.borrow_mut().login_prompt = Some(Prompt {
            tab: id,
            origin,
            serial,
            save,
        });
        self.vault_revealer.set_visible(true);
        self.vault_revealer.set_reveal_child(true);
        let weak = self.self_weak.clone();
        glib::timeout_add_local_once(Duration::from_secs(60), move || {
            if let Some(c) = weak.upgrade() {
                if c.inner
                    .borrow()
                    .login_prompt
                    .as_ref()
                    .is_some_and(|p| p.serial == serial)
                {
                    c.dismiss_login();
                }
            }
        });
    }

    pub(super) fn accept_login_prompt(&self) {
        let prompt = self.inner.borrow_mut().login_prompt.take();
        self.vault_revealer.set_reveal_child(false);
        let Some(p) = prompt else {
            return;
        };
        if self
            .login_target()
            .is_none_or(|(tab, origin, _)| tab != p.tab || origin != p.origin)
        {
            self.notice("The login page changed. Try again on the original site.");
            return;
        }
        let Some((user, password)) = p.save else {
            self.handle_site_info_vault_action();
            return;
        };
        let vault = self.inner.borrow().vault.clone();
        let mut state = vault.borrow_mut();
        if !state.is_unlocked() && state.file_uses_keyring_seal() && probe_os_keyring_available() {
            let _ = state.unlock_with_os_keyring();
        }
        if !state.is_unlocked() {
            drop(state);
            self.open_settings_tab("pane://vault");
            self.notice("Unlock the vault and sign in again to save this login.");
            return;
        }
        let note = state
            .matching_origins(&p.origin)
            .into_iter()
            .find(|e| e.username == user)
            .map(|e| e.note)
            .unwrap_or_default();
        let result = state.upsert(&p.origin, &user, &password, &note);
        drop(state);
        if result.is_ok() {
            self.notice("Saved to Password Vault.");
            self.refresh_chrome();
        } else {
            self.notice("Could not save this login.");
        }
    }

    pub(super) fn handle_site_info_vault_action(&self) {
        self.dismiss_login();
        let Some((tab, origin, _)) = self.login_target() else {
            self.notice("Open a secure sign-in page in a regular window first.");
            return;
        };
        let vault = self.inner.borrow().vault.clone();
        let mut state = vault.borrow_mut();
        if !state.is_unlocked() && state.file_uses_keyring_seal() && probe_os_keyring_available() {
            let _ = state.unlock_with_os_keyring();
        }
        let matches = state.matching_origins(&origin);
        drop(state);
        if matches.is_empty() {
            self.open_settings_tab("pane://vault");
            self.notice("Unlock the vault or add a matching account, then return to the page.");
            return;
        }
        if matches.len() == 1 {
            self.fill_login(tab, matches[0].id);
            return;
        }
        let body = GtkBox::new(Orientation::Vertical, 8);
        let accounts: Vec<_> = matches.iter().map(|a| a.username.as_str()).collect();
        let picker = gtk4::DropDown::from_strings(&accounts);
        label_icon_control(&picker, "Saved account");
        body.append(&picker);
        let weak = self.self_weak.clone();
        present_action_modal(
            Some(self.window.upcast_ref()),
            "Choose saved login",
            Some(&format!("Fill one login form on {origin}.")),
            &body,
            "Fill login",
            false,
            move || {
                if let (Some(ctrl), Some(entry)) =
                    (weak.upgrade(), matches.get(picker.selected() as usize))
                {
                    ctrl.fill_login(tab, entry.id);
                }
            },
        );
    }

    fn fill_login(&self, tab: Uuid, id: Uuid) {
        let Some((active, origin, view)) = self.login_target() else {
            return;
        };
        let Some(mut login) = self.inner.borrow().vault.borrow().get_secret(id) else {
            return;
        };
        if active != tab || login.origin != origin || view.is_loading() {
            login.password.zeroize();
            self.notice("Wait for the original login page to finish loading.");
            return;
        }
        let args = glib::VariantDict::new(None);
        args.insert("expected", origin.as_str());
        args.insert("account", login.username.as_str());
        args.insert("secret", login.password.as_str());
        login.password.zeroize();
        let weak = self.self_weak.clone();
        view.call_async_javascript_function(
            "return window.paneFillLogin?.(expected, account, secret) === true;",
            Some(&args.end()),
            Some(VAULT_WORLD),
            None,
            None::<&gtk4::gio::Cancellable>,
            move |result| {
                if let Some(ctrl) = weak.upgrade() {
                    if ctrl.inner.borrow().tabs.active_id() != Some(tab) {
                        return;
                    }
                    let msg = if result.is_ok_and(|v| v.to_boolean()) {
                        "Filled the login. Review it before signing in."
                    } else {
                        "Focus a visible password field on a secure login page and try again."
                    };
                    ctrl.site_info.set_status_message(msg);
                    ctrl.notice(msg);
                }
            },
        );
    }
}
