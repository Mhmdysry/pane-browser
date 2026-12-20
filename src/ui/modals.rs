use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, EventControllerKey, Label, Orientation, PasswordEntry};

/// Shows a clean GTK4 modal window wrapping `body` with Cancel and Confirm actions,
/// avoiding deprecated `gtk4::Dialog`.
pub fn present_action_modal(
    parent: Option<&gtk4::Window>,
    title: &str,
    description: Option<&str>,
    body: &GtkBox,
    confirm_label: &str,
    danger: bool,
    on_confirm: impl FnOnce() + 'static,
) -> gtk4::Window {
    let modal = gtk4::Window::builder()
        .title(title)
        .modal(true)
        .resizable(false)
        .default_width(400)
        .build();
    modal.add_css_class("pane-modal-window");
    if let Some(parent) = parent {
        modal.set_transient_for(Some(parent));
    }

    let root = GtkBox::new(Orientation::Vertical, 12);
    root.add_css_class("pane-modal");
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(16);
    root.set_margin_end(16);

    let heading = Label::new(Some(title));
    heading.add_css_class("pane-modal-heading");
    heading.set_wrap(true);
    heading.set_halign(Align::Start);
    root.append(&heading);

    if let Some(text) = description {
        let caption = Label::new(Some(text));
        caption.add_css_class("pane-settings-caption");
        caption.set_halign(Align::Start);
        caption.set_wrap(true);
        root.append(&caption);
    }

    root.append(body);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_halign(Align::End);
    actions.set_margin_top(8);
    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("flat");
    cancel.add_css_class("pane-outlined-action");
    let confirm = Button::with_label(confirm_label);
    if danger {
        confirm.add_css_class("flat");
        confirm.add_css_class("pane-outlined-action");
        confirm.add_css_class("pane-settings-danger");
    } else {
        confirm.add_css_class("suggested-action");
        confirm.add_css_class("pane-welcome-primary");
    }
    actions.append(&cancel);
    actions.append(&confirm);
    root.append(&actions);
    modal.set_child(Some(&root));

    type ActionSlot = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

    let confirm_slot: ActionSlot = Rc::new(RefCell::new(Some(Box::new(on_confirm))));

    {
        let modal = modal.clone();
        cancel.connect_clicked(move |_| modal.close());
    }
    {
        let modal = modal.clone();
        let confirm_slot = confirm_slot.clone();
        confirm.connect_clicked(move |_| {
            let callback = { confirm_slot.borrow_mut().take() };
            if let Some(callback) = callback {
                callback();
            }
            modal.close();
        });
    }

    let key_controller = EventControllerKey::new();
    key_controller.connect_key_pressed({
        let modal = modal.clone();
        move |_, key, _, _| {
            if key == gdk::Key::Escape {
                modal.close();
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        }
    });
    modal.add_controller(key_controller);
    modal.present();
    modal
}

/// Prompts the user for a backup passphrase using a non-deprecated GTK4 modal window.
pub fn prompt_passphrase(
    parent: Option<&gtk4::Window>,
    title: &str,
    confirm_label: &str,
    on_submit: impl FnOnce(String) + 'static,
) {
    let body = GtkBox::new(Orientation::Vertical, 8);
    let entry = PasswordEntry::new();
    entry.set_placeholder_text(Some("Backup passphrase"));
    entry.set_show_peek_icon(true);
    entry.update_property(&[gtk4::accessible::Property::Label("Backup passphrase")]);
    body.append(&entry);

    let on_submit = Rc::new(RefCell::new(Some(Box::new(on_submit))));
    let modal = present_action_modal(
        parent,
        title,
        Some("Enter the passphrase used to encrypt this .panebackup archive."),
        &body,
        confirm_label,
        false,
        {
            let entry = entry.clone();
            let on_submit = on_submit.clone();
            move || {
                let cb = { on_submit.borrow_mut().take() };
                if let Some(cb) = cb {
                    cb(entry.text().to_string());
                }
            }
        },
    );
    entry.connect_activate({
        let modal = modal.clone();
        let on_submit = on_submit.clone();
        move |entry| {
            let cb = { on_submit.borrow_mut().take() };
            if let Some(cb) = cb {
                cb(entry.text().to_string());
            }
            modal.close();
        }
    });
    entry.grab_focus();
}
