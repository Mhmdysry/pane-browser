use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation};

use crate::core::settings::Settings;

use super::{edit, SettingsDraft};

pub(super) fn build(
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
    on_clear_history: Rc<dyn Fn()>,
) -> GtkBox {
    let settings = draft.borrow().clone();
    let section = GtkBox::new(Orientation::Vertical, 8);
    section.add_css_class("pane-settings-section");
    let shield = gtk4::CheckButton::with_label("Global Shield");
    shield.set_active(shield_enabled);
    shield.connect_toggled(move |toggle| on_shield_change(toggle.is_active()));
    section.append(&shield);
    for (title, value, field) in [
        (
            "Block third-party cookies",
            settings.privacy.block_third_party_cookies,
            0_u8,
        ),
        (
            "Strip tracking parameters",
            settings.privacy.strip_tracking_params,
            1_u8,
        ),
        (
            "Send Global Privacy Control",
            settings.privacy.global_privacy_control,
            2_u8,
        ),
        ("Send Do Not Track", settings.privacy.do_not_track, 3_u8),
        ("HTTPS-only mode", settings.privacy.https_only, 4_u8),
        (
            "WebRTC protection",
            settings.privacy.webrtc_protection,
            5_u8,
        ),
        ("Clear data on exit", settings.privacy.clear_on_exit, 6_u8),
    ] {
        let toggle = gtk4::CheckButton::with_label(title);
        toggle.set_active(value);
        toggle.connect_toggled({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |toggle| {
                let active = toggle.is_active();
                edit(&draft, &on_change, |settings| match field {
                    0 => settings.privacy.block_third_party_cookies = active,
                    1 => settings.privacy.strip_tracking_params = active,
                    2 => settings.privacy.global_privacy_control = active,
                    3 => settings.privacy.do_not_track = active,
                    4 => settings.privacy.https_only = active,
                    5 => settings.privacy.webrtc_protection = active,
                    _ => settings.privacy.clear_on_exit = active,
                });
            }
        });
        section.append(&toggle);
    }
    let clear_history = gtk4::Button::with_label("Clear Browsing History…");
    clear_history.add_css_class("flat");
    clear_history.add_css_class("pane-outlined-action");
    clear_history.add_css_class("pane-settings-danger");
    clear_history.set_halign(gtk4::Align::Start);
    let status = gtk4::Label::new(None);
    status.add_css_class("pane-settings-caption");
    status.set_halign(gtk4::Align::Start);
    clear_history.connect_clicked({
        let status = status.clone();
        let on_clear_history = on_clear_history.clone();
        let confirmed = std::cell::Cell::new(false);
        move |button| {
            if confirmed.get() {
                on_clear_history();
                status.set_text("Browsing history cleared.");
                confirmed.set(false);
                button.set_label("Clear Browsing History…");
            } else {
                confirmed.set(true);
                status.set_text("Click again to permanently clear browsing history.");
                button.set_label("Confirm Clear History");
            }
        }
    });
    section.append(&clear_history);
    section.append(&status);
    section
}
