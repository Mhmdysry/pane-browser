use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Popover};

use crate::ui::icons::icon_image;

pub struct SiteInfoCallbacks {
    pub on_toggle_shield: Rc<dyn Fn()>,
    pub on_clear_site_data: Rc<dyn Fn()>,
    pub on_toggle_bookmark: Rc<dyn Fn()>,
    pub on_toggle_dusk_site: Rc<dyn Fn()>,
    pub on_start_curtain: Rc<dyn Fn()>,
    pub on_reset_curtain: Rc<dyn Fn()>,
    pub on_create_webapp: Rc<dyn Fn()>,
    pub on_open_media: Rc<dyn Fn()>,
    pub on_vault_action: Rc<dyn Fn()>,
}

pub struct SiteInfoState<'a> {
    pub host: Option<&'a str>,
    pub is_https: bool,
    pub shield_active: bool,
    pub http_bypassed: bool,
    pub is_bookmarked: bool,
    pub dusk_global_on: bool,
    pub dusk_excluded: bool,
    pub curtain_count: usize,
    pub media_count: usize,
    pub vault_matches: usize,
    pub vault_unlocked: bool,
}

#[derive(Clone)]
pub struct SiteInfoPopover {
    pub popover: Popover,
    host: Label,
    connection: Label,
    permissions: Label,
    shield: Button,
    bookmark: Button,
    dusk_site: Button,
    curtain_pick: Button,
    curtain_reset: Button,
    webapp: Button,
    media: Button,
    vault: Button,
    clear: Button,
    status: Label,
}

impl SiteInfoPopover {
    pub fn new(entry: &gtk4::Entry, callbacks: SiteInfoCallbacks) -> Self {
        let content = GtkBox::new(Orientation::Vertical, 8);
        content.add_css_class("pane-site-info");
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.set_size_request(312, -1);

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
        {
            let cb = callbacks.on_toggle_shield;
            shield.connect_clicked(move |_| cb());
        }

        let bookmark = Button::with_label("Bookmark This Page (Ctrl+B)");
        bookmark.add_css_class("flat");
        bookmark.add_css_class("pane-settings-action");
        {
            let cb = callbacks.on_toggle_bookmark;
            bookmark.connect_clicked(move |_| cb());
        }

        let dusk_site = Button::with_label("Pause Dusk on this site");
        dusk_site.add_css_class("flat");
        dusk_site.add_css_class("pane-settings-action");
        dusk_site.set_visible(false);
        {
            let cb = callbacks.on_toggle_dusk_site;
            dusk_site.connect_clicked(move |_| cb());
        }

        let curtain_pick = Button::with_label("Hide Distracting Items… (Ctrl+Shift+H)");
        curtain_pick.add_css_class("flat");
        curtain_pick.add_css_class("pane-settings-action");
        {
            let cb = callbacks.on_start_curtain;
            let pop = content.clone();
            curtain_pick.connect_clicked(move |_| {
                if let Some(p) = pop
                    .ancestor(Popover::static_type())
                    .and_downcast::<Popover>()
                {
                    p.popdown();
                }
                cb();
            });
        }

        let curtain_reset = Button::with_label("Show Hidden Items");
        curtain_reset.add_css_class("flat");
        curtain_reset.add_css_class("pane-settings-action");
        curtain_reset.set_visible(false);
        {
            let cb = callbacks.on_reset_curtain;
            curtain_reset.connect_clicked(move |_| cb());
        }

        let webapp = Button::with_label("Install as Web App Shortcut…");
        webapp.add_css_class("flat");
        webapp.add_css_class("pane-settings-action");
        {
            let cb = callbacks.on_create_webapp;
            let pop = content.clone();
            webapp.connect_clicked(move |_| {
                if let Some(p) = pop
                    .ancestor(Popover::static_type())
                    .and_downcast::<Popover>()
                {
                    p.popdown();
                }
                cb();
            });
        }

        let media = Button::with_label("Captured Media…");
        media.add_css_class("flat");
        media.add_css_class("pane-settings-action");
        {
            let cb = callbacks.on_open_media;
            let pop = content.clone();
            media.connect_clicked(move |_| {
                if let Some(p) = pop
                    .ancestor(Popover::static_type())
                    .and_downcast::<Popover>()
                {
                    p.popdown();
                }
                cb();
            });
        }

        let vault = Button::with_label("Password Vault…");
        vault.add_css_class("flat");
        vault.add_css_class("pane-settings-action");
        {
            let cb = callbacks.on_vault_action;
            let pop = content.clone();
            vault.connect_clicked(move |_| {
                if let Some(p) = pop
                    .ancestor(Popover::static_type())
                    .and_downcast::<Popover>()
                {
                    p.popdown();
                }
                cb();
            });
        }

        let clear = Button::with_label("Clear Cookies & Site Data for This Site");
        clear.add_css_class("flat");
        clear.add_css_class("pane-settings-action");
        {
            let cb = callbacks.on_clear_site_data;
            clear.connect_clicked(move |_| cb());
        }

        let status = Label::new(None);
        status.add_css_class("pane-settings-caption");
        status.set_halign(Align::Start);
        status.set_wrap(true);
        status.set_visible(false);

        content.append(&header);
        content.append(&connection);
        content.append(&permissions);
        content.append(&gtk4::Separator::new(Orientation::Horizontal));
        content.append(&shield);
        content.append(&bookmark);
        content.append(&dusk_site);
        content.append(&curtain_pick);
        content.append(&curtain_reset);
        content.append(&webapp);
        content.append(&media);
        content.append(&vault);
        content.append(&gtk4::Separator::new(Orientation::Horizontal));
        clear.add_css_class("pane-settings-danger");
        content.append(&clear);
        content.append(&status);

        let popover = Popover::new();
        popover.add_css_class("pane-site-info-popover");
        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(460)
            .child(&content)
            .build();
        popover.set_child(Some(&scroll));
        popover.set_parent(entry);
        Self {
            popover,
            host,
            connection,
            permissions,
            shield,
            bookmark,
            dusk_site,
            curtain_pick,
            curtain_reset,
            webapp,
            media,
            vault,
            clear,
            status,
        }
    }

    pub fn update(&self, state: SiteInfoState<'_>) {
        self.status.set_visible(false);
        self.status.set_text("");
        let Some(host) = state.host else {
            self.host.set_text("No website");
            self.connection
                .set_text("Connection details appear for websites.");
            self.permissions
                .set_text("Site permissions: standard defaults");
            self.shield.set_sensitive(false);
            self.bookmark.set_sensitive(false);
            self.dusk_site.set_visible(false);
            self.curtain_pick.set_sensitive(false);
            self.curtain_reset.set_visible(false);
            self.webapp.set_sensitive(false);
            self.media.set_sensitive(false);
            self.media.set_label("Captured Media…");
            self.vault.set_label("Open Password Vault…");
            self.vault.set_sensitive(true);
            self.clear.set_sensitive(false);
            return;
        };
        self.host.set_text(host);
        self.connection.set_text(if state.is_https {
            "HTTPS connection · traffic is encrypted in transit."
        } else {
            "HTTP connection · traffic is not encrypted."
        });
        self.permissions.set_text(if state.http_bypassed {
            "Temporary grant: HTTP allowed for this session"
        } else {
            "Site permissions: standard defaults"
        });
        self.shield.set_label(if state.shield_active {
            "Pause Shield on this site"
        } else {
            "Resume Shield on this site"
        });
        self.bookmark.set_label(if state.is_bookmarked {
            "Remove Bookmark (Ctrl+B)"
        } else {
            "Bookmark This Page (Ctrl+B)"
        });
        self.dusk_site.set_visible(state.dusk_global_on);
        self.dusk_site.set_label(if state.dusk_excluded {
            "Enable Dusk Dark Mode on this site"
        } else {
            "Pause Dusk Dark Mode on this site"
        });
        self.curtain_pick.set_sensitive(true);
        self.curtain_reset.set_visible(state.curtain_count > 0);
        self.curtain_reset
            .set_label(&format!("Show {} Hidden Items", state.curtain_count));
        self.media.set_label(&if state.media_count > 0 {
            format!("Captured Media ({})…", state.media_count)
        } else {
            "Captured Media…".to_string()
        });
        self.vault.set_label(&if !state.vault_unlocked {
            "Unlock Vault to Autofill…".to_string()
        } else if state.vault_matches > 0 {
            format!("Fill Saved Login ({})…", state.vault_matches)
        } else {
            "Open Password Vault…".to_string()
        });
        self.vault.set_sensitive(true);
        self.shield.set_sensitive(true);
        self.bookmark.set_sensitive(true);
        self.webapp.set_sensitive(true);
        self.media.set_sensitive(true);
        self.clear.set_sensitive(true);
    }

    pub fn set_cleared(&self, host: &str) {
        self.set_status_message(&format!("Cleared cookies & site data for {host}."));
    }

    pub fn set_status_message(&self, message: &str) {
        self.status.set_text(message);
        self.status.set_visible(true);
    }

    pub fn show(&self) {
        self.popover.popup();
    }
}
