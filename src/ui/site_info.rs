use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Popover};

use crate::ui::icons::icon_image;

#[derive(Clone)]
pub struct SiteInfoPopover {
    pub popover: Popover,
    host: Label,
    connection: Label,
    permissions: Label,
    shield: Button,
    clear: Button,
    status: Label,
}

impl SiteInfoPopover {
    pub fn new(
        entry: &gtk4::Entry,
        on_toggle_shield: impl Fn() + 'static,
        on_clear_site_data: impl Fn() + 'static,
    ) -> Self {
        let content = GtkBox::new(Orientation::Vertical, 8);
        content.add_css_class("pane-site-info");
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.set_size_request(280, -1);

        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.append(&icon_image("pane-globe-symbolic", 18));
        let host = Label::new(Some("No website"));
        host.set_halign(Align::Start);
        host.set_hexpand(true);
        host.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        host.add_css_class("pane-site-info-host");
        header.append(&host);

        let connection = Label::new(Some("Connection details appear for websites."));
        connection.add_css_class("pane-settings-caption");
        connection.set_halign(Align::Start);
        connection.set_wrap(true);

        let permissions = Label::new(Some("Site permissions: standard defaults"));
        permissions.add_css_class("pane-settings-caption");
        permissions.set_halign(Align::Start);
        permissions.set_wrap(true);

        let shield = Button::with_label("Pause Shield on this site");
        shield.add_css_class("flat");
        shield.add_css_class("pane-settings-action");
        shield.connect_clicked(move |_| on_toggle_shield());

        let clear = Button::with_label("Clear Cookies & Site Data for This Site");
        clear.add_css_class("flat");
        clear.add_css_class("pane-settings-action");
        clear.connect_clicked(move |_| on_clear_site_data());

        let status = Label::new(None);
        status.add_css_class("pane-settings-caption");
        status.set_halign(Align::Start);
        status.set_wrap(true);
        status.set_visible(false);

        content.append(&header);
        content.append(&connection);
        content.append(&permissions);
        content.append(&shield);
        content.append(&clear);
        content.append(&status);

        let popover = Popover::new();
        popover.add_css_class("pane-site-info-popover");
        popover.set_child(Some(&content));
        popover.set_parent(entry);
        Self {
            popover,
            host,
            connection,
            permissions,
            shield,
            clear,
            status,
        }
    }

    pub fn update(
        &self,
        host: Option<&str>,
        is_https: bool,
        shield_active: bool,
        http_bypassed: bool,
    ) {
        self.status.set_visible(false);
        self.status.set_text("");
        let Some(host) = host else {
            self.host.set_text("No website");
            self.connection
                .set_text("Connection details appear for websites.");
            self.permissions
                .set_text("Site permissions: standard defaults");
            self.shield.set_sensitive(false);
            self.clear.set_sensitive(false);
            return;
        };
        self.host.set_text(host);
        self.connection.set_text(if is_https {
            "HTTPS connection · traffic is encrypted in transit."
        } else {
            "HTTP connection · traffic is not encrypted."
        });
        self.permissions.set_text(if http_bypassed {
            "Temporary grant: HTTP allowed for this session"
        } else {
            "Site permissions: standard defaults"
        });
        self.shield.set_label(if shield_active {
            "Pause Shield on this site"
        } else {
            "Resume Shield on this site"
        });
        self.shield.set_sensitive(true);
        self.clear.set_sensitive(true);
    }

    pub fn set_cleared(&self, host: &str) {
        self.status
            .set_text(&format!("Cleared cookies & site data for {host}."));
        self.status.set_visible(true);
    }

    pub fn show(&self) {
        self.popover.popup();
    }
}
