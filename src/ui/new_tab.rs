use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, FlowBox, Label, MenuButton, Orientation, Overlay, Picture,
    SelectionMode,
};
use uuid::Uuid;

use crate::core::history::TopSite;
use crate::core::settings::{NewTabLayout, NewTabSettings};
use crate::ui::icons::{icon_button, icon_image};
use crate::ui::theme::badge_tint_class;

pub struct NewTabConfig {
    pub space_name: String,
    pub space_icon: String,
    pub engine_name: String,
    pub top_sites: Vec<TopSite>,
    pub compact: bool,
    pub settings: NewTabSettings,
}

pub fn build_new_tab_view(
    config: &NewTabConfig,
    on_submit: Rc<dyn Fn(String)>,
    on_open_url: Rc<dyn Fn(String)>,
    on_add_tile: Rc<dyn Fn(String, String)>,
    on_remove_tile: Rc<dyn Fn(Uuid)>,
) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("pane-newtab");
    if config.compact {
        root.add_css_class("compact");
    }
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_overflow(gtk4::Overflow::Hidden);

    let overlay = Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);
    let mut has_wallpaper = false;
    if let Some(path) = config.settings.wallpaper_path.as_deref() {
        if std::path::Path::new(path).is_file() {
            has_wallpaper = true;
            let picture = Picture::for_filename(path);
            picture.set_content_fit(gtk4::ContentFit::Cover);
            picture.set_can_target(false);
            picture.set_hexpand(true);
            picture.set_vexpand(true);
            overlay.set_child(Some(&picture));
            let scrim = GtkBox::new(Orientation::Vertical, 0);
            scrim.add_css_class("pane-newtab-wallpaper-scrim");
            scrim.set_opacity(config.settings.wallpaper_dim);
            scrim.set_can_target(false);
            overlay.add_overlay(&scrim);
        }
    }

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
    if config.settings.layout != NewTabLayout::Focused {
        content.append(&identity);
    }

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

    if config.settings.layout == NewTabLayout::Balanced
        && config.settings.show_top_sites
        && !config.top_sites.is_empty()
    {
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

    if config.settings.layout != NewTabLayout::Minimal {
        let tiles = FlowBox::new();
        tiles.add_css_class("pane-custom-tile-grid");
        tiles.set_halign(Align::Center);
        tiles.set_max_children_per_line(if config.compact { 2 } else { 4 });
        tiles.set_selection_mode(SelectionMode::None);
        tiles.set_row_spacing(8);
        tiles.set_column_spacing(8);
        for tile in &config.settings.custom_tiles {
            let tile_row = GtkBox::new(Orientation::Horizontal, 4);
            tile_row.add_css_class("pane-custom-tile");
            let tile_button = Button::with_label(&tile.title);
            tile_button.add_css_class("flat");
            tile_button.add_css_class("pane-custom-tile-open");
            tile_button.set_tooltip_text(Some(&tile.url));
            {
                let on_open_url = on_open_url.clone();
                let url = tile.url.clone();
                tile_button.connect_clicked(move |_| on_open_url(url.clone()));
            }
            let remove = icon_button("pane-trash-symbolic", "Remove shortcut");
            remove.add_css_class("pane-custom-tile-remove");
            {
                let on_remove_tile = on_remove_tile.clone();
                let id = tile.id;
                remove.connect_clicked(move |_| on_remove_tile(id));
            }
            tile_row.append(&tile_button);
            tile_row.append(&remove);
            tiles.insert(&tile_row, -1);
        }
        let add = MenuButton::new();
        add.add_css_class("flat");
        add.add_css_class("pane-custom-tile-add");
        add.set_label("+ Add Shortcut");
        let editor = GtkBox::new(Orientation::Vertical, 8);
        editor.set_margin_top(12);
        editor.set_margin_bottom(12);
        editor.set_margin_start(12);
        editor.set_margin_end(12);
        let title = Entry::new();
        title.set_placeholder_text(Some("Title"));
        let url = Entry::new();
        url.set_placeholder_text(Some("https://example.com"));
        let save = Button::with_label("Add");
        save.add_css_class("suggested-action");
        {
            let on_add_tile = on_add_tile.clone();
            let title = title.clone();
            let url = url.clone();
            let menu = add.clone();
            save.connect_clicked(move |_| {
                if title.text().trim().is_empty() || url.text().trim().is_empty() {
                    return;
                }
                on_add_tile(title.text().to_string(), url.text().to_string());
                title.set_text("");
                url.set_text("");
                menu.popdown();
            });
        }
        editor.append(&title);
        editor.append(&url);
        editor.append(&save);
        let popover = gtk4::Popover::new();
        popover.set_child(Some(&editor));
        add.set_popover(Some(&popover));
        tiles.insert(&add, -1);
        content.append(&tiles);
    }

    if !config.compact && config.settings.show_hints {
        let hints = Label::new(Some(
            "Ctrl+L Address  ·  Ctrl+T New Tab  ·  Ctrl+Shift+D Split  ·  Alt+1–9 Spaces",
        ));
        hints.add_css_class("pane-newtab-hints");
        content.append(&hints);
    }

    if has_wallpaper {
        overlay.add_overlay(&content);
    } else {
        overlay.set_child(Some(&content));
    }
    root.append(&overlay);
    root
}
