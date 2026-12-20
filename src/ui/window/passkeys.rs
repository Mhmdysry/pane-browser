use super::*;
use crate::core::passkeys::{self, Account, Key, Pin};
use gtk4::{gio, PasswordEntry};

fn take_pin(entry: &PasswordEntry) -> Pin {
    let mut pin = Pin::new(Vec::with_capacity(64));
    pin.extend_from_slice(entry.text().as_bytes());
    entry.set_text("");
    pin
}

fn clear_list(list: &GtkBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

impl BrowserController {
    pub(super) fn passkeys_page(&self) -> GtkBox {
        let (root,body)=Self::tools_page("Passkeys",
            "Review discoverable passkeys on a connected FIDO2 security key. This requires a key that supports PIN-based credential management. Your device keeps the private keys. Accounts stored by other password managers stay in those apps.");
        if self.inner.borrow().is_incognito || self.inner.borrow().is_webapp {
            body.append(&Self::caption("Use a regular window to manage passkeys."));
            return root;
        }
        let status = Self::caption("Plug in a security key, then search for devices.");
        let list = GtkBox::new(Orientation::Vertical, 8);
        let device_list = GtkBox::new(Orientation::Vertical, 8);
        let controls = Self::tool_row(
            "Security keys",
            "Pane asks for your key’s PIN each time. It does not store your PIN.",
        );
        let scan = Button::with_label("Find security keys");
        scan.add_css_class("flat");
        scan.add_css_class("pane-outlined-action");
        controls.append(&scan);
        body.append(&controls);
        body.append(&status);
        body.append(&device_list);
        body.append(&list);
        let weak = self.self_weak.clone();
        scan.connect_clicked(move |button| {
            clear_list(&device_list);
            clear_list(&list);
            status.set_text("Looking for security keys…");
            button.set_sensitive(false);
            let (weak, button, status, device_list, list) = (
                weak.clone(),
                button.clone(),
                status.clone(),
                device_list.clone(),
                list.clone(),
            );
            glib::spawn_future_local(async move {
                let found = gio::spawn_blocking(passkeys::discover).await;
                button.set_sensitive(true);
                let Some(ctrl) = weak.upgrade() else {
                    return;
                };
                match found {
                    Ok(Ok(keys)) if keys.is_empty() => status
                        .set_text("No security keys found. Check the connection and USB access."),
                    Ok(Ok(keys)) => {
                        status.set_text("Choose a key to view its passkeys.");
                        for key in keys {
                            let row = Self::tool_row(&key.name, "");
                            let list = list.clone();
                            let status = status.clone();
                            let scan = button.downgrade();
                            let devices = device_list.downgrade();
                            row.append(&ctrl.tool_button("View passkeys…", move |c| {
                                if let (Some(devices), Some(scan)) =
                                    (devices.upgrade(), scan.upgrade())
                                {
                                    c.manage_key(
                                        key.clone(),
                                        None,
                                        &status,
                                        &list,
                                        &devices,
                                        &scan,
                                    );
                                }
                            }));
                            device_list.append(&row);
                        }
                    }
                    Ok(Err(e)) => status.set_text(&e),
                    Err(_) => status.set_text("Could not search for security keys."),
                }
            });
        });
        root
    }

    fn manage_key(
        &self,
        key: Key,
        account: Option<Account>,
        status: &Label,
        list: &GtkBox,
        devices: &GtkBox,
        scan: &Button,
    ) {
        let content = GtkBox::new(Orientation::Vertical, 8);
        let pin = PasswordEntry::new();
        pin.set_placeholder_text(Some("Security key PIN"));
        label_icon_control(&pin, "Security key PIN");
        content.append(&pin);
        let (heading, description, confirm) = if let Some(a) = &account {
            ("Delete this passkey?",format!("Remove the passkey for {} at {} from {}? This cannot be undone. Make sure you can still sign in another way.",a.user,a.site,key.name),"Delete passkey")
        } else {
            (
                "View passkeys",
                format!(
                    "Enter the PIN for {}. Too many incorrect attempts can block your key.",
                    key.name
                ),
                "View passkeys",
            )
        };
        let (weak, status, list, devices, scan) = (
            self.self_weak.clone(),
            status.clone(),
            list.clone(),
            devices.clone(),
            scan.clone(),
        );
        let field = pin.clone();
        let win = present_action_modal(
            Some(self.window.upcast_ref()),
            heading,
            Some(&description),
            &content,
            confirm,
            account.is_some(),
            move || {
                let value = take_pin(&field);
                let deleting = account.is_some();
                clear_list(&list);
                devices.set_sensitive(false);
                scan.set_sensitive(false);
                status.set_text("Waiting for the security key…");
                glib::spawn_future_local(async move {
                    let selected = key.clone();
                    let result = gio::spawn_blocking(move || {
                        if let Some(item) = account {
                            passkeys::delete(&selected, &item, value).map(|_| vec![])
                        } else {
                            passkeys::list(&selected, value)
                        }
                    })
                    .await;
                    devices.set_sensitive(true);
                    scan.set_sensitive(true);
                    let Some(ctrl) = weak.upgrade() else {
                        return;
                    };
                    match result {
                        Ok(Ok(_)) if deleting => status
                            .set_text("Passkey deleted. View passkeys again to refresh the list."),
                        Ok(Ok(items)) => {
                            status.set_text(&format!("{} passkeys on {}", items.len(), key.name));
                            for item in items {
                                let row = Self::tool_row(&item.site, &item.user);
                                let key = key.clone();
                                let (status, devices, scan, weak_list) = (
                                    status.clone(),
                                    devices.clone(),
                                    scan.downgrade(),
                                    list.downgrade(),
                                );
                                let delete = ctrl.tool_button("Delete…", move |c| {
                                    if let (Some(list), Some(scan)) =
                                        (weak_list.upgrade(), scan.upgrade())
                                    {
                                        c.manage_key(
                                            key.clone(),
                                            Some(item.clone()),
                                            &status,
                                            &list,
                                            &devices,
                                            &scan,
                                        );
                                    }
                                });
                                delete.add_css_class("pane-settings-danger");
                                row.append(&delete);
                                list.append(&row);
                            }
                        }
                        Ok(Err(e)) => status.set_text(&e),
                        Err(_) => status.set_text("The security key request failed."),
                    }
                });
            },
        );
        win.connect_hide(move |_| pin.set_text(""));
    }
}
