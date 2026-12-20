use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, Label, Orientation, PasswordEntry, ScrolledWindow,
};

use crate::core::vault::{generate_password, probe_os_keyring_available, VaultState};
use crate::ui::icons::icon_image;
use crate::ui::settings_page::{pref_group, pref_row};

type RebuildSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct VaultPageCallbacks {
    pub on_open_passkeys: Rc<dyn Fn()>,
    pub on_open_sync_settings: Rc<dyn Fn()>,
}

pub fn build(vault: Rc<RefCell<VaultState>>, callbacks: VaultPageCallbacks) -> GtkBox {
    let outer = GtkBox::new(Orientation::Vertical, 0);
    outer.add_css_class("pane-settings-page");
    outer.set_hexpand(true);
    outer.set_vexpand(true);

    let scroller = ScrolledWindow::new();
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

    let column = GtkBox::new(Orientation::Vertical, 16);
    column.add_css_class("pane-settings-column");
    column.set_margin_top(24);
    column.set_margin_bottom(32);
    column.set_margin_start(28);
    column.set_margin_end(28);
    column.set_halign(Align::Center);
    column.set_width_request(620);

    let body_host = GtkBox::new(Orientation::Vertical, 16);
    let passkeys = Button::with_label("Manage passkeys on a security key…");
    passkeys.add_css_class("flat");
    passkeys.add_css_class("pane-outlined-action");
    passkeys.set_halign(Align::Start);
    let open = callbacks.on_open_passkeys;
    passkeys.connect_clicked(move |_| open());
    column.append(&passkeys);
    column.append(&body_host);
    scroller.set_child(Some(&column));
    outer.append(&scroller);

    let filter_query = Rc::new(RefCell::new(String::new()));
    let status_msg = Rc::new(RefCell::new(None::<String>));
    let rebuild: RebuildSlot = Rc::new(RefCell::new(None));

    let render: Rc<dyn Fn()> = {
        let vault = Rc::clone(&vault);
        let body_host = body_host.clone();
        let filter_query = Rc::clone(&filter_query);
        let status_msg = Rc::clone(&status_msg);
        let rebuild_ref = Rc::clone(&rebuild);
        let on_open_sync_settings = Rc::clone(&callbacks.on_open_sync_settings);

        Rc::new(move || {
            while let Some(child) = body_host.first_child() {
                body_host.remove(&child);
            }

            let (unlocked, backend_name, has_file, uses_keyring, count) = {
                let v = vault.borrow();
                (
                    v.is_unlocked(),
                    v.backend().display_name(),
                    v.has_vault_file(),
                    v.file_uses_keyring_seal(),
                    v.list_metadata(None).len(),
                )
            };

            // Page header row
            let header = GtkBox::new(Orientation::Horizontal, 12);
            let title_col = GtkBox::new(Orientation::Vertical, 4);
            title_col.set_hexpand(true);
            let title = Label::new(Some("Password Vault"));
            title.add_css_class("pane-settings-title");
            title.set_halign(Align::Start);
            let sub = Label::new(Some(&if unlocked {
                format!("{count} saved logins · Encrypted AES-256-GCM · {backend_name}")
            } else {
                format!("Locked · AES-256-GCM local vault · {backend_name}")
            }));
            sub.add_css_class("pane-settings-caption");
            sub.set_halign(Align::Start);
            title_col.append(&title);
            title_col.append(&sub);
            header.append(&title_col);

            let settings_btn = Button::with_label("Sync & Vault Settings");
            settings_btn.add_css_class("flat");
            settings_btn.add_css_class("pane-outlined-action");
            {
                let on_open = Rc::clone(&on_open_sync_settings);
                settings_btn.connect_clicked(move |_| on_open());
            }
            header.append(&settings_btn);

            if unlocked {
                let lock_btn = Button::with_label("Lock Vault");
                lock_btn.add_css_class("flat");
                lock_btn.add_css_class("pane-outlined-action");
                let vault = Rc::clone(&vault);
                let rebuild_ref = Rc::clone(&rebuild_ref);
                let status_msg = Rc::clone(&status_msg);
                lock_btn.connect_clicked(move |_| {
                    vault.borrow_mut().lock();
                    *status_msg.borrow_mut() =
                        Some("Vault locked and keys wiped from memory.".to_string());
                    if let Some(cb) = rebuild_ref.borrow().as_ref() {
                        cb();
                    }
                });
                header.append(&lock_btn);
            }
            body_host.append(&header);

            if let Some(msg) = status_msg.borrow().as_deref() {
                let banner = Label::new(Some(msg));
                banner.add_css_class("pane-settings-caption");
                banner.set_halign(Align::Start);
                banner.set_wrap(true);
                let card = GtkBox::new(Orientation::Horizontal, 8);
                card.add_css_class("pane-settings-section");
                card.append(&icon_image("pane-m3-vault-symbolic", 16));
                card.append(&banner);
                body_host.append(&card);
            }

            if !unlocked {
                let keyring_ready = probe_os_keyring_available();
                let mut rows = Vec::new();
                if keyring_ready && (!has_file || uses_keyring) {
                    let unlock_kr_btn = Button::with_label("Unlock with OS Keyring");
                    unlock_kr_btn.add_css_class("suggested-action");
                    unlock_kr_btn.add_css_class("pane-welcome-primary");
                    let vault = Rc::clone(&vault);
                    let status_msg = Rc::clone(&status_msg);
                    let rebuild_ref = Rc::clone(&rebuild_ref);
                    unlock_kr_btn.connect_clicked(move |_| {
                        let res = vault.borrow_mut().unlock_with_os_keyring();
                        match res {
                            Ok(()) => {
                                *status_msg.borrow_mut() =
                                    Some("Unlocked via OS Keyring (Secret Service).".to_string());
                            }
                            Err(err) => {
                                *status_msg.borrow_mut() = Some(err);
                            }
                        }
                        if let Some(cb) = rebuild_ref.borrow().as_ref() {
                            cb();
                        }
                    });
                    rows.push(pref_row(
                        "OS Keyring (KWallet / GNOME Keyring)",
                        Some("Seals your 256-bit vault key inside your desktop Secret Service."),
                        &unlock_kr_btn,
                    ));
                }

                let pass_box = GtkBox::new(Orientation::Horizontal, 8);
                let pass_entry = PasswordEntry::new();
                pass_entry.set_show_peek_icon(true);
                pass_entry.set_placeholder_text(Some(if has_file {
                    "Enter master passphrase…"
                } else {
                    "Create a master passphrase…"
                }));
                pass_entry.set_width_chars(24);

                let pass_btn = Button::with_label(if has_file {
                    "Unlock Vault"
                } else {
                    "Create & Unlock"
                });
                pass_btn.add_css_class("flat");
                pass_btn.add_css_class("pane-outlined-action");
                pass_box.append(&pass_entry);
                pass_box.append(&pass_btn);

                let do_pass_unlock = {
                    let vault = Rc::clone(&vault);
                    let pass_entry = pass_entry.clone();
                    let status_msg = Rc::clone(&status_msg);
                    let rebuild_ref = Rc::clone(&rebuild_ref);
                    Rc::new(move || {
                        let pw = pass_entry.text().to_string();
                        let res = vault.borrow_mut().unlock_with_passphrase(&pw);
                        pass_entry.set_text("");
                        match res {
                            Ok(()) => {
                                *status_msg.borrow_mut() = Some("Vault unlocked.".to_string());
                            }
                            Err(err) => {
                                *status_msg.borrow_mut() = Some(err);
                            }
                        }
                        if let Some(cb) = rebuild_ref.borrow().as_ref() {
                            cb();
                        }
                    })
                };
                {
                    let f = Rc::clone(&do_pass_unlock);
                    pass_btn.connect_clicked(move |_| f());
                }
                {
                    let f = Rc::clone(&do_pass_unlock);
                    pass_entry.connect_activate(move |_| f());
                }

                rows.push(pref_row(
                    "Master Passphrase",
                    Some("Derives a 256-bit AES-GCM key locally via PBKDF2-SHA256 (210k rounds)."),
                    &pass_box,
                ));
                body_host.append(&pref_group(Some("Unlock Password Vault"), rows));
                return;
            }

            // Unlocked: Add Credential form
            let origin_entry = Entry::new();
            origin_entry.set_placeholder_text(Some("https://example.com"));
            origin_entry.set_width_chars(24);

            let user_entry = Entry::new();
            user_entry.set_placeholder_text(Some("name@example.com"));
            user_entry.set_width_chars(24);

            let pw_controls = GtkBox::new(Orientation::Horizontal, 6);
            let pw_entry = PasswordEntry::new();
            pw_entry.set_show_peek_icon(true);
            pw_entry.set_placeholder_text(Some("Password"));
            pw_entry.set_width_chars(20);
            let gen_btn = Button::with_label("Generate");
            gen_btn.add_css_class("flat");
            gen_btn.add_css_class("pane-outlined-action");
            {
                let pw_entry = pw_entry.clone();
                gen_btn.connect_clicked(move |_| {
                    pw_entry.set_text(&generate_password(20));
                });
            }
            pw_controls.append(&pw_entry);
            pw_controls.append(&gen_btn);

            let note_entry = Entry::new();
            note_entry.set_placeholder_text(Some("Optional note (e.g. Work account)"));
            note_entry.set_width_chars(24);

            let save_btn = Button::with_label("Save Login");
            save_btn.add_css_class("suggested-action");
            save_btn.add_css_class("pane-welcome-primary");
            {
                let vault = Rc::clone(&vault);
                let origin_entry = origin_entry.clone();
                let user_entry = user_entry.clone();
                let pw_entry = pw_entry.clone();
                let note_entry = note_entry.clone();
                let status_msg = Rc::clone(&status_msg);
                let rebuild_ref = Rc::clone(&rebuild_ref);
                save_btn.connect_clicked(move |_| {
                    let res = vault.borrow_mut().upsert(
                        &origin_entry.text(),
                        &user_entry.text(),
                        &pw_entry.text(),
                        &note_entry.text(),
                    );
                    match res {
                        Ok(_) => {
                            origin_entry.set_text("");
                            user_entry.set_text("");
                            pw_entry.set_text("");
                            note_entry.set_text("");
                            *status_msg.borrow_mut() =
                                Some("Saved credential to encrypted vault.".to_string());
                        }
                        Err(err) => {
                            *status_msg.borrow_mut() = Some(err);
                        }
                    }
                    if let Some(cb) = rebuild_ref.borrow().as_ref() {
                        cb();
                    }
                });
            }

            body_host.append(&pref_group(
                Some("Add or Update Login"),
                vec![
                    pref_row(
                        "Site Origin",
                        Some("Scheme + host, e.g. https://github.com"),
                        &origin_entry,
                    ),
                    pref_row("Username or Email", None, &user_entry),
                    pref_row(
                        "Password",
                        Some("Generate a 20-character random password"),
                        &pw_controls,
                    ),
                    pref_row(
                        "Note",
                        Some("Optional label kept in non-secret metadata"),
                        &note_entry,
                    ),
                    pref_row(
                        "Store Credential",
                        Some("Encrypted locally with AES-256-GCM"),
                        &save_btn,
                    ),
                ],
            ));

            // Search + Entries List
            let search_entry = Entry::new();
            search_entry.add_css_class("pane-settings-search");
            search_entry
                .set_placeholder_text(Some("Search saved logins by site, username, or note…"));
            search_entry.set_text(&filter_query.borrow());
            {
                let filter_query = Rc::clone(&filter_query);
                let list_host = GtkBox::new(Orientation::Vertical, 8);

                let populate_list = {
                    let vault = Rc::clone(&vault);
                    let list_host = list_host.clone();
                    let status_msg = Rc::clone(&status_msg);
                    let rebuild_ref = Rc::clone(&rebuild_ref);
                    Rc::new(move |query: &str| {
                        while let Some(child) = list_host.first_child() {
                            list_host.remove(&child);
                        }
                        let items = vault.borrow().list_metadata(Some(query));
                        if items.is_empty() {
                            let empty = Label::new(Some(if query.trim().is_empty() {
                                "No saved logins yet. Add one above or sign in on any website."
                            } else {
                                "No saved logins match your search."
                            }));
                            empty.add_css_class("pane-settings-caption");
                            empty.set_halign(Align::Start);
                            let card = GtkBox::new(Orientation::Vertical, 4);
                            card.add_css_class("pane-settings-section");
                            card.append(&empty);
                            list_host.append(&card);
                            return;
                        }

                        let mut rows = Vec::with_capacity(items.len());
                        for meta in items {
                            let actions = GtkBox::new(Orientation::Horizontal, 6);
                            let reveal_label = Label::new(None);
                            reveal_label.add_css_class("pane-settings-caption");
                            reveal_label.set_visible(false);

                            let copy_user = Button::with_label("Copy User");
                            copy_user.add_css_class("flat");
                            copy_user.add_css_class("pane-outlined-action");
                            {
                                let user = meta.username.clone();
                                copy_user.connect_clicked(move |btn| {
                                    copy_to_clipboard(&user);
                                    flash_button_label(btn, "Copied!", "Copy User");
                                });
                            }

                            let copy_pw = Button::with_label("Copy Pass");
                            copy_pw.add_css_class("flat");
                            copy_pw.add_css_class("pane-outlined-action");
                            {
                                let vault = Rc::clone(&vault);
                                let id = meta.id;
                                copy_pw.connect_clicked(move |btn| {
                                    if let Some(entry) = vault.borrow().get_secret(id) {
                                        copy_to_clipboard(&entry.password);
                                        flash_button_label(btn, "Copied!", "Copy Pass");
                                    }
                                });
                            }

                            let reveal_btn = Button::with_label("Reveal");
                            reveal_btn.add_css_class("flat");
                            reveal_btn.add_css_class("pane-outlined-action");
                            {
                                let vault = Rc::clone(&vault);
                                let id = meta.id;
                                let reveal_label = reveal_label.clone();
                                let revealed = Rc::new(RefCell::new(false));
                                reveal_btn.connect_clicked(move |btn| {
                                    let next = !*revealed.borrow();
                                    *revealed.borrow_mut() = next;
                                    if next {
                                        if let Some(entry) = vault.borrow().get_secret(id) {
                                            reveal_label.set_text(&entry.password);
                                            reveal_label.set_visible(true);
                                            btn.set_label("Hide");
                                        }
                                    } else {
                                        reveal_label.set_text("");
                                        reveal_label.set_visible(false);
                                        btn.set_label("Reveal");
                                    }
                                });
                            }

                            let del_btn = Button::with_label("Delete");
                            del_btn.add_css_class("flat");
                            del_btn.add_css_class("pane-outlined-action");
                            del_btn.add_css_class("pane-settings-danger");
                            {
                                let vault = Rc::clone(&vault);
                                let id = meta.id;
                                let status_msg = Rc::clone(&status_msg);
                                let rebuild_ref = Rc::clone(&rebuild_ref);
                                del_btn.connect_clicked(move |_| {
                                    match vault.borrow_mut().delete(id) {
                                        Ok(true) => {
                                            *status_msg.borrow_mut() =
                                                Some("Deleted credential from vault.".to_string());
                                        }
                                        Ok(false) => {}
                                        Err(err) => {
                                            *status_msg.borrow_mut() = Some(err);
                                        }
                                    }
                                    if let Some(cb) = rebuild_ref.borrow().as_ref() {
                                        cb();
                                    }
                                });
                            }

                            actions.append(&reveal_label);
                            actions.append(&copy_user);
                            actions.append(&copy_pw);
                            actions.append(&reveal_btn);
                            actions.append(&del_btn);

                            let subtitle = if meta.note.is_empty() {
                                meta.origin.clone()
                            } else {
                                format!("{} · {}", meta.origin, meta.note)
                            };
                            rows.push(pref_row(&meta.username, Some(&subtitle), &actions));
                        }
                        list_host.append(&pref_group(Some("Saved Credentials"), rows));
                    })
                };

                populate_list(&filter_query.borrow());
                {
                    let filter_query = Rc::clone(&filter_query);
                    let populate_list = Rc::clone(&populate_list);
                    search_entry.connect_changed(move |entry| {
                        let q = entry.text().to_string();
                        *filter_query.borrow_mut() = q.clone();
                        populate_list(&q);
                    });
                }
                body_host.append(&search_entry);
                body_host.append(&list_host);
            }
        })
    };

    *rebuild.borrow_mut() = Some(Rc::clone(&render));
    render();
    outer
}

fn copy_to_clipboard(value: &str) {
    if let Some(display) = gdk::Display::default() {
        display.clipboard().set_text(value);
    }
}

fn flash_button_label(button: &Button, temp: &str, original: &'static str) {
    button.set_label(temp);
    let weak = button.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(1400), move || {
        if let Some(btn) = weak.upgrade() {
            btn.set_label(original);
        }
    });
}
