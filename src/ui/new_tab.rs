use std::rc::Rc;

use gtk4::accessible::{Property, State};
use gtk4::prelude::*;
use gtk4::{
    glib, Align, Box as GtkBox, Button, Entry, FlowBox, Label, MenuButton, Orientation, Overlay,
    Picture, Popover, ScrolledWindow, SelectionMode,
};
use uuid::Uuid;

use crate::core::history::TopSite;
use crate::core::settings::{NewTabLayout, NewTabSettings};
use crate::core::spaces::Space;
use crate::ui::icons::{icon_button, icon_image, label_icon_control};
use crate::ui::theme::{badge_tint_class, color_dot, widget_center_in_window};

pub struct NewTabConfig {
    pub spaces: Vec<Space>,
    pub active_space_id: Uuid,
    pub engine_name: String,
    pub top_sites: Vec<TopSite>,
    pub compact: bool,
    pub settings: NewTabSettings,
}

pub type SwitchSpaceFn = Rc<dyn Fn(Uuid, Option<(f64, f64)>)>;

pub struct NewTabCallbacks {
    pub on_submit: Rc<dyn Fn(String)>,
    pub on_open_url: Rc<dyn Fn(String)>,
    pub on_add_tile: Rc<dyn Fn(String, String)>,
    pub on_remove_tile: Rc<dyn Fn(Uuid)>,
    pub on_switch_space: SwitchSpaceFn,
    pub on_manage_profiles: Rc<dyn Fn()>,
}

pub fn build_new_tab_view(config: &NewTabConfig, callbacks: NewTabCallbacks) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("pane-newtab");
    if config.compact {
        root.add_css_class("compact");
    }
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_overflow(gtk4::Overflow::Hidden);

    let active_space = config
        .spaces
        .iter()
        .find(|s| s.id == config.active_space_id)
        .cloned()
        .unwrap_or_else(Space::personal);

    let overlay = Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);
    let mut has_wallpaper = false;
    let effective_wallpaper = active_space
        .wallpaper_path
        .as_deref()
        .filter(|p| std::path::Path::new(p).is_file())
        .or_else(|| {
            config
                .settings
                .wallpaper_path
                .as_deref()
                .filter(|p| std::path::Path::new(p).is_file())
        });
    if let Some(path) = effective_wallpaper {
        has_wallpaper = true;
        root.add_css_class("has-wallpaper");
        let picture = Picture::builder()
            .file(&gtk4::gio::File::for_path(path))
            .content_fit(gtk4::ContentFit::Cover)
            .accessible_role(gtk4::AccessibleRole::Presentation)
            .can_target(false)
            .build();
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        overlay.set_child(Some(&picture));
        let scrim = GtkBox::new(Orientation::Vertical, 0);
        scrim.add_css_class("pane-newtab-wallpaper-scrim");
        scrim.set_opacity(config.settings.wallpaper_dim);
        scrim.set_can_target(false);
        overlay.add_overlay(&scrim);
    }

    let content = GtkBox::new(Orientation::Vertical, if config.compact { 12 } else { 16 });
    content.add_css_class("pane-newtab-content");
    content.set_halign(Align::Center);
    content.set_valign(Align::Center);
    content.set_hexpand(true);
    content.set_vexpand(true);

    let identity = GtkBox::new(Orientation::Horizontal, 12);
    identity.set_halign(Align::Center);
    identity.append(&icon_image(
        "app.pane.Browser",
        if config.compact { 26 } else { 40 },
    ));
    let title = Label::new(Some("Pane"));
    title.add_css_class("pane-newtab-title");
    identity.append(&title);

    if !config.compact {
        let pill_btn = MenuButton::new();
        pill_btn.add_css_class("flat");
        pill_btn.add_css_class("pane-space-badge");
        label_icon_control(
            &pill_btn,
            &format!("Switch profile ({})", active_space.name),
        );

        let pill_inner = GtkBox::new(Orientation::Horizontal, 6);
        pill_inner.append(&color_dot(active_space.effective_rgb(), 8));
        let pill_icon = icon_image(&active_space.icon_name(), 12);
        pill_inner.append(&pill_icon);
        pill_inner.append(&Label::new(Some(&active_space.name)));
        let chev = icon_image("pane-chevron-down-symbolic", 11);
        chev.add_css_class("dim-label");
        pill_inner.append(&chev);
        pill_btn.set_child(Some(&pill_inner));

        let pop_box = GtkBox::new(Orientation::Vertical, 4);
        pop_box.add_css_class("pane-context-menu");
        pop_box.set_margin_top(6);
        pop_box.set_margin_bottom(6);
        pop_box.set_margin_start(6);
        pop_box.set_margin_end(6);
        pop_box.set_size_request(210, -1);

        let pop = Popover::new();
        pop.set_child(Some(&pop_box));

        let pop_hdr = Label::new(Some("Profiles"));
        pop_hdr.add_css_class("pane-section-label");
        pop_hdr.set_halign(Align::Start);
        pop_hdr.set_margin_start(6);
        pop_box.append(&pop_hdr);

        for space in &config.spaces {
            let row_btn = Button::new();
            row_btn.add_css_class("flat");
            row_btn.add_css_class("pane-context-item");
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.append(&color_dot(space.effective_rgb(), 9));
            row.append(&icon_image(&space.icon_name(), 14));
            let lbl = Label::new(Some(&space.name));
            lbl.set_halign(Align::Start);
            lbl.set_hexpand(true);
            row.append(&lbl);
            if space.id == config.active_space_id {
                let badge = Label::new(Some("Active"));
                badge.add_css_class("pane-open-tab-badge");
                row.append(&badge);
            }
            row_btn.set_child(Some(&row));
            row_btn.update_state(&[State::Selected(Some(space.id == config.active_space_id))]);

            let on_switch = callbacks.on_switch_space.clone();
            let space_id = space.id;
            let anchor = pill_btn.clone();
            let icon_for_pulse = pill_icon.clone();
            let pop_ref = pop.clone();
            let active_space_id = active_space.id;
            row_btn.connect_clicked(move |_| {
                let origin = widget_center_in_window(&anchor);
                pop_ref.popdown();
                if space_id == active_space_id && crate::ui::theme::animations_enabled() {
                    icon_for_pulse.add_css_class("pane-profile-pulse");
                    let icon_clear = icon_for_pulse.clone();
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(240),
                        move || {
                            icon_clear.remove_css_class("pane-profile-pulse");
                        },
                    );
                }
                on_switch(space_id, origin);
            });
            pop_box.append(&row_btn);
        }

        let div = GtkBox::new(Orientation::Horizontal, 0);
        div.add_css_class("pane-section-divider");
        pop_box.append(&div);

        let manage_btn = Button::new();
        manage_btn.add_css_class("flat");
        manage_btn.add_css_class("pane-context-item");
        let manage_row = GtkBox::new(Orientation::Horizontal, 8);
        manage_row.append(&icon_image("pane-sliders-symbolic", 14));
        let manage_lbl = Label::new(Some("Customize Profiles…"));
        manage_lbl.set_halign(Align::Start);
        manage_row.append(&manage_lbl);
        manage_btn.set_child(Some(&manage_row));
        {
            let on_manage = callbacks.on_manage_profiles.clone();
            let pop_ref = pop.clone();
            manage_btn.connect_clicked(move |_| {
                pop_ref.popdown();
                on_manage();
            });
        }
        pop_box.append(&manage_btn);

        pill_btn.set_popover(Some(&pop));
        identity.append(&pill_btn);
    }
    if config.settings.layout != NewTabLayout::Focused {
        content.append(&identity);
    }

    let search = Entry::new();
    search.add_css_class("pane-newtab-search");
    search.update_property(&[Property::Label("Search or enter a website address")]);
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
        search.set_width_chars(12);
        search.set_max_width_chars(52);
    }
    search.set_placeholder_text(Some(&format!(
        "Search {} or enter an address…",
        config.engine_name
    )));
    {
        let on_submit = callbacks.on_submit.clone();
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
        sites.set_max_children_per_line(if config.compact { 1 } else { 4 });
        sites.set_min_children_per_line(1);
        sites.set_selection_mode(SelectionMode::None);
        sites.set_homogeneous(true);
        sites.set_row_spacing(8);
        sites.set_column_spacing(8);
        for site in &config.top_sites {
            let tile = Button::new();
            tile.add_css_class("flat");
            tile.add_css_class("pane-topsite-card");
            tile.set_tooltip_text(Some(&site.url));
            let tile_content = GtkBox::new(Orientation::Horizontal, 12);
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
            if config.compact {
                title.set_max_width_chars(18);
            }
            let host = Label::new(Some(&site.host));
            host.add_css_class("pane-topsite-host");
            host.set_halign(Align::Start);
            host.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            if config.compact {
                host.set_max_width_chars(18);
            }
            labels.append(&title);
            labels.append(&host);
            tile_content.append(&labels);
            tile.set_child(Some(&tile_content));
            {
                let on_open_url = callbacks.on_open_url.clone();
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
        tiles.set_max_children_per_line(if config.compact { 1 } else { 4 });
        tiles.set_selection_mode(SelectionMode::None);
        tiles.set_row_spacing(8);
        tiles.set_column_spacing(8);
        for tile in &config.settings.custom_tiles {
            let tile_row = GtkBox::new(Orientation::Horizontal, 4);
            tile_row.add_css_class("pane-custom-tile");
            let tile_button = Button::new();
            let label = Label::new(Some(&tile.title));
            label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            label.set_width_chars(1);
            label.set_max_width_chars(18);
            tile_button.set_child(Some(&label));
            tile_button.add_css_class("flat");
            tile_button.add_css_class("pane-custom-tile-open");
            tile_button.set_tooltip_text(Some(&tile.url));
            {
                let on_open_url = callbacks.on_open_url.clone();
                let url = tile.url.clone();
                tile_button.connect_clicked(move |_| on_open_url(url.clone()));
            }
            let remove = icon_button(
                "pane-trash-symbolic",
                &format!("Remove shortcut: {}", tile.title),
            );
            remove.add_css_class("pane-custom-tile-remove");
            {
                let on_remove_tile = callbacks.on_remove_tile.clone();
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
        title.update_property(&[Property::Label("Shortcut title")]);
        let url = Entry::new();
        url.set_placeholder_text(Some("https://example.com"));
        url.update_property(&[Property::Label("Shortcut address")]);
        let save = Button::with_label("Add");
        save.add_css_class("flat");
        save.add_css_class("pane-welcome-primary");
        save.set_sensitive(false);
        for entry in [&title, &url] {
            let title = title.downgrade();
            let url = url.downgrade();
            let save = save.downgrade();
            entry.connect_changed(move |_| {
                if let (Some(title), Some(url), Some(save)) =
                    (title.upgrade(), url.upgrade(), save.upgrade())
                {
                    save.set_sensitive(
                        !title.text().trim().is_empty() && !url.text().trim().is_empty(),
                    );
                }
            });
        }
        {
            let on_add_tile = callbacks.on_add_tile.clone();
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
        let popover = Popover::new();
        popover.set_child(Some(&editor));
        add.set_popover(Some(&popover));
        tiles.insert(&add, -1);
        content.append(&tiles);
    }

    if !config.compact && config.settings.show_hints {
        let hints = Label::new(Some(
            "Ctrl+L Address  ·  Ctrl+T New Tab  ·  Ctrl+Shift+D Split  ·  Alt+1–9 Profiles",
        ));
        hints.add_css_class("pane-newtab-hints");
        hints.set_wrap(true);
        hints.set_max_width_chars(64);
        hints.set_justify(gtk4::Justification::Center);
        content.append(&hints);
    }

    let content_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .propagate_natural_width(false)
        .min_content_width(0)
        .hexpand(true)
        .vexpand(true)
        .child(&content)
        .build();

    if has_wallpaper {
        overlay.add_overlay(&content_scroll);
    } else {
        overlay.set_child(Some(&content_scroll));
    }
    root.append(&overlay);
    root
}
