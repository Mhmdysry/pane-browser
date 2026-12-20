use super::*;
use crate::core::updates;

impl BrowserController {
    pub(super) fn automatic_update_if_due(&self) {
        let due = {
            let state = self.inner.borrow();
            let prefs = &state.update_preferences;
            !state.update_busy
                && !state.is_incognito
                && !state.is_webapp
                && prefs.automatic
                && current_unix_time().saturating_sub(prefs.last_check) >= 86_400
        };
        if due && updates::install_support().is_ok() {
            self.run_update(true, None);
        }
    }

    fn run_update(&self, install: bool, indicator: Option<Label>) {
        {
            let mut state = self.inner.borrow_mut();
            if state.is_incognito || state.is_webapp {
                return;
            }
            if state.update_busy {
                drop(state);
                self.notice("An update check is already running.");
                return;
            }
            state.update_busy = true;
            state.update_preferences.last_check = current_unix_time();
        }
        if let Some(label) = &indicator {
            label.set_text("Checking GitHub Releases…");
        }
        let weak = self.self_weak.clone();
        glib::spawn_future_local(async move {
            let outcome = gtk4::gio::spawn_blocking(move || updates::check(install)).await;
            let Some(ctrl) = weak.upgrade() else {
                return;
            };
            let message = match outcome {
                Ok(Ok(text)) | Ok(Err(text)) => text,
                Err(_) => "Could not complete the update check.".into(),
            };
            let saved = {
                let mut state = ctrl.inner.borrow_mut();
                state.update_busy = false;
                state.update_preferences.status = message.clone();
                state.update_preferences.save()
            };
            if let Some(label) = indicator {
                label.set_text(&message);
            }
            if message.starts_with("Installed Pane") {
                ctrl.notice(&message);
            }
            if saved.is_err() {
                ctrl.notice("Could not save the update status.");
            }
        });
    }

    pub(super) fn updates_page(&self) -> GtkBox {
        let (root, body) = Self::tools_page(
            "About Pane",
            &format!("Pane {} for Linux · GTK4 and WebKitGTK", updates::VERSION),
        );
        if self.inner.borrow().is_incognito || self.inner.borrow().is_webapp {
            body.append(&Self::caption("Manage updates in a regular window."));
            return root;
        }
        let prefs = self.inner.borrow().update_preferences.clone();
        let support = updates::install_support();
        let automatic = gtk4::Switch::new();
        automatic.set_valign(Align::Center);
        automatic.set_active(prefs.automatic);
        automatic.set_sensitive(support.is_ok() || prefs.automatic);
        let row = Self::tool_row(
            "Automatic updates",
            "Check once a day and install verified stable versions on this computer.",
        );
        row.append(&automatic);
        body.append(&row);
        let detail=Label::new(Some(match &support {
            Ok(_)=>"Sign in to GitHub CLI to verify each release. Updates replace ~/.local/bin/pane and keep pane.previous for rollback. Restart Pane when you’re ready.",
            Err(message)=>message,
        }));
        detail.set_wrap(true);
        detail.set_xalign(0.);
        body.append(&detail);
        let status = Label::new(Some(if self.inner.borrow().update_busy {
            "Checking GitHub Releases…"
        } else if prefs.status.is_empty() {
            "No checks yet."
        } else {
            &prefs.status
        }));
        status.add_css_class("pane-settings-caption");
        status.set_wrap(true);
        status.set_xalign(0.);
        body.append(&status);
        let weak = self.self_weak.clone();
        automatic.connect_state_set(move |_, enabled| {
            let Some(c) = weak.upgrade() else {
                return glib::Propagation::Stop;
            };
            let mut prefs = c.inner.borrow().update_preferences.clone();
            prefs.automatic = enabled;
            if prefs.save().is_err() {
                c.notice("Could not save automatic update preferences.");
                return glib::Propagation::Stop;
            }
            c.inner.borrow_mut().update_preferences = prefs;
            glib::Propagation::Proceed
        });
        let buttons = GtkBox::new(Orientation::Horizontal, 8);
        let label = status.clone();
        buttons.append(&self.tool_button("Check for updates", move |c| {
            c.run_update(false, Some(label.clone()))
        }));
        if support.is_ok() {
            buttons.append(&self.tool_button("Check and install", move |c| {
                c.run_update(true, Some(status.clone()))
            }));
        }
        buttons.append(&self.tool_button("Release notes", |c| {
            c.open_url_in_new_tab("https://github.com/Mhmdysry/pane-browser/releases".into())
        }));
        body.append(&buttons);
        root
    }
}
