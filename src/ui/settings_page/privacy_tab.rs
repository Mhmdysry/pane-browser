use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, CheckButton, Label, Orientation, Switch};

use crate::core::privacy::ClearBrowsingDataOptions;
use crate::core::settings::Settings;
use crate::ui::modals::present_action_modal;

use super::{edit, pref_group, pref_row, SettingsDraft};

pub(super) fn build(
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
    on_clear_data: Rc<dyn Fn(ClearBrowsingDataOptions)>,
) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    let settings = draft.borrow().clone();

    let shield_switch = Switch::new();
    shield_switch.set_valign(Align::Center);
    shield_switch.set_active(shield_enabled);
    shield_switch.connect_active_notify(move |sw| on_shield_change(sw.is_active()));

    let mut protection_rows = vec![pref_row(
        "Global Shield",
        Some("Block trackers, ad domains, and known malicious hosts across websites."),
        &shield_switch,
    )];

    for (title, subtitle, value, field) in [
        (
            "Block Third-Party Cookies",
            Some("Prevent cross-site trackers from storing persistent cookies."),
            settings.privacy.block_third_party_cookies,
            0_u8,
        ),
        (
            "Strip Tracking Parameters",
            Some("Remove utm_*, fbclid, and click IDs from navigated URLs."),
            settings.privacy.strip_tracking_params,
            1_u8,
        ),
        (
            "Send Global Privacy Control",
            Some("Signal websites not to sell or share browsing data."),
            settings.privacy.global_privacy_control,
            2_u8,
        ),
        (
            "Send Do Not Track",
            None,
            settings.privacy.do_not_track,
            3_u8,
        ),
        (
            "HTTPS-Only Mode",
            Some("Upgrade links to HTTPS and warn before insecure HTTP pages load."),
            settings.privacy.https_only,
            4_u8,
        ),
        (
            "WebRTC IP Protection",
            Some("Limit local IP leakage over real-time media connections."),
            settings.privacy.webrtc_protection,
            5_u8,
        ),
        (
            "Clear Browsing Data on Exit",
            None,
            settings.privacy.clear_on_exit,
            6_u8,
        ),
    ] {
        let toggle = Switch::new();
        toggle.set_valign(Align::Center);
        toggle.set_active(value);
        toggle.connect_active_notify({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |sw| {
                let active = sw.is_active();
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
        protection_rows.push(pref_row(title, subtitle, &toggle));
    }
    root.append(&pref_group(
        Some("Tracking & Connection Privacy"),
        protection_rows,
    ));

    let clear_history = Button::with_label("Delete Browsing Data…");
    clear_history.add_css_class("flat");
    clear_history.add_css_class("pane-outlined-action");
    clear_history.add_css_class("pane-settings-danger");

    let status = Label::new(None);
    status.add_css_class("pane-settings-caption");
    status.set_halign(Align::Start);

    clear_history.connect_clicked({
        let status = status.clone();
        let on_clear_data = on_clear_data.clone();
        move |button| {
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            let body = GtkBox::new(Orientation::Vertical, 6);
            let options = [
                ("Browsing history", true),
                ("Cookies and site data", true),
                ("Cached files", true),
                ("Download history", false),
            ]
            .into_iter()
            .map(|(title, active)| {
                let toggle = CheckButton::with_label(title);
                toggle.set_active(active);
                body.append(&toggle);
                toggle
            })
            .collect::<Vec<_>>();
            let status = status.clone();
            let on_clear_data = on_clear_data.clone();
            present_action_modal(
                parent.as_ref(),
                "Delete Browsing Data",
                Some("Choose which browsing data to erase across all Profiles."),
                &body,
                "Delete Selected",
                true,
                move || {
                    on_clear_data(ClearBrowsingDataOptions {
                        history: options[0].is_active(),
                        cookies_and_site_data: options[1].is_active(),
                        cache: options[2].is_active(),
                        downloads: options[3].is_active(),
                    });
                    status.set_text("Selected browsing data was cleared.");
                },
            );
        }
    });

    root.append(&pref_group(
        Some("Browsing Data"),
        vec![pref_row(
            "Clear History, Cookies & Cache",
            Some("Erase stored history and website storage across profiles."),
            &clear_history,
        )],
    ));
    root.append(&status);
    root
}
