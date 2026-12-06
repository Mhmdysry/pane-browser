use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FlowBox, Label, Orientation, SelectionMode};

use crate::core::history::TopSite;
use crate::ui::icons::icon_image;
use crate::ui::theme::badge_tint_class;

pub struct NewTabConfig {
    pub space_name: String,
    pub space_icon: String,
    pub engine_name: String,
    pub top_sites: Vec<TopSite>,
    pub compact: bool,
}

pub fn build_new_tab_view(
    config: &NewTabConfig,
    on_submit: Rc<dyn Fn(String)>,
    on_open_url: Rc<dyn Fn(String)>,
) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("pane-newtab");
    if config.compact {
        root.add_css_class("compact");
    }
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_overflow(gtk4::Overflow::Hidden);

    let content = GtkBox::new(Orientation::Vertical, 18);
    content.add_css_class("pane-newtab-content");
    content.set_halign(Align::Center);
    content.set_valign(Align::Center);
    content.set_hexpand(true);
    content.set_vexpand(true);
    if !config.compact {
        content.set_size_request(460, -1);
    }

    let identity = GtkBox::new(Orientation::Horizontal, 10);
    identity.set_halign(Align::Center);
    identity.append(&icon_image(
        "app.pane.Browser",
        if config.compact { 26 } else { 40 },
    ));
    let title = Label::new(Some("Pane"));
    title.add_css_class("pane-newtab-title");
    identity.append(&title);

    if !config.compact {
        let space_badge = GtkBox::new(Orientation::Horizontal, 5);
        space_badge.add_css_class("pane-space-badge");
        space_badge.append(&icon_image(&config.space_icon, 12));
        space_badge.append(&Label::new(Some(&config.space_name)));
        identity.append(&space_badge);
    }
    content.append(&identity);

    let search = Entry::new();
    search.add_css_class("pane-newtab-search");
    search.set_hexpand(true);
    search.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("pane-search-symbolic"),
    );
    search.set_icon_activatable(gtk4::EntryIconPosition::Primary, false);
    if config.compact {
        search.set_width_chars(8);
        search.set_max_width_chars(28);
    } else {
        search.set_width_chars(28);
        search.set_max_width_chars(48);
    }
    search.set_placeholder_text(Some(&format!(
        "Search {} or enter website",
        config.engine_name
    )));
    {
        let on_submit = on_submit.clone();
        search.connect_activate(move |entry| on_submit(entry.text().to_string()));
    }
    content.append(&search);

    if !config.top_sites.is_empty() {
        let sites = FlowBox::new();
        sites.add_css_class("pane-topsite-grid");
        sites.set_halign(Align::Center);
        sites.set_max_children_per_line(if config.compact { 2 } else { 4 });
        sites.set_min_children_per_line(if config.compact { 1 } else { 2 });
        sites.set_selection_mode(SelectionMode::None);
        sites.set_homogeneous(true);
        sites.set_row_spacing(10);
        sites.set_column_spacing(10);
        for site in &config.top_sites {
            let tile = Button::new();
            tile.add_css_class("flat");
            tile.add_css_class("pane-topsite-card");
            tile.set_tooltip_text(Some(&site.url));
            let tile_content = GtkBox::new(Orientation::Horizontal, 10);
            let initial = site
                .host
                .chars()
                .find(|character| character.is_ascii_alphanumeric())
                .unwrap_or('?')
                .to_ascii_uppercase();
            let badge = Label::new(Some(&initial.to_string()));
            badge.add_css_class("pane-topsite-initial");
            badge.add_css_class(badge_tint_class(&site.host));
            tile_content.append(&badge);
            let labels = GtkBox::new(Orientation::Vertical, 2);
            let title = Label::new(Some(&site.title));
            title.add_css_class("pane-topsite-title");
            title.set_halign(Align::Start);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let host = Label::new(Some(&site.host));
            host.add_css_class("pane-topsite-host");
            host.set_halign(Align::Start);
            host.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            labels.append(&title);
            labels.append(&host);
            tile_content.append(&labels);
            tile.set_child(Some(&tile_content));
            {
                let on_open_url = on_open_url.clone();
                let url = site.url.clone();
                tile.connect_clicked(move |_| on_open_url(url.clone()));
            }
            sites.insert(&tile, -1);
        }
        content.append(&sites);
    }

    if !config.compact {
        let hints = Label::new(Some(
            "Ctrl+L Address  ·  Ctrl+T New Tab  ·  Ctrl+Shift+D Split  ·  Alt+1–9 Spaces",
        ));
        hints.add_css_class("pane-newtab-hints");
        content.append(&hints);
    }

    root.append(&content);
    root
}
