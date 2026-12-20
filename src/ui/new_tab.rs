use std::collections::HashMap;
use std::rc::Rc;

use gtk4::accessible::{Property, State};
use gtk4::prelude::*;
use gtk4::{
    glib, Align, Box as GtkBox, Button, Entry, FlowBox, Label, MenuButton, Orientation, Overlay,
    Picture, Popover, ScrolledWindow, SelectionMode,
};
use uuid::Uuid;

use crate::core::history::TopSite;
use crate::core::pins::PinEntry;
use crate::core::settings::{NewTabLayout, NewTabSettings};
use crate::core::spaces::Space;
use crate::ui::icons::{icon_button, icon_image, label_icon_control};
use crate::ui::theme::{badge_tint_class, color_dot, widget_center_in_window};

pub struct NewTabConfig {
    pub spaces: Vec<Space>,
    pub active_space_id: Uuid,
    pub engine_name: String,
    pub favorites: Vec<PinEntry>,
    pub favicons: HashMap<String, gtk4::gdk::Texture>,
    pub favicon_db: Option<webkit6::FaviconDatabase>,
    pub private: bool,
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
    pub on_customize: Rc<dyn Fn()>,
    pub on_activate_pin: Rc<dyn Fn(Uuid)>,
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
    } else {
        overlay.set_child(Some(&horizon()));
    }

    let content = GtkBox::new(Orientation::Vertical, if config.compact { 12 } else { 16 });
    content.add_css_class("pane-newtab-content");
    content.set_valign(Align::Center);
    content.set_hexpand(true);
    content.set_vexpand(true);

    if !config.compact && config.settings.layout != NewTabLayout::Focused {
        let identity = GtkBox::new(Orientation::Horizontal, 8);
        identity.set_halign(Align::Center);
        let pill_btn = MenuButton::new();
        pill_btn.add_css_class("flat");
        pill_btn.add_css_class("pane-space-badge");
        label_icon_control(
            &pill_btn,
            &format!("Switch profile ({})", active_space.name),
        );

        let pill_inner = GtkBox::new(Orientation::Horizontal, 6);
        if let Some(rgb) = active_space.effective_rgb() {
            pill_inner.append(&color_dot(Some(rgb), 8));
        }
        let pill_icon = icon_image(&active_space.icon_name(), 12);
        pill_inner.append(&pill_icon);
        let profile_name = Label::new(Some(&active_space.name));
        profile_name.set_max_width_chars(24);
        profile_name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        pill_inner.append(&profile_name);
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
            lbl.set_max_width_chars(24);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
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
            let anchor = pill_btn.downgrade();
            let icon_for_pulse = pill_icon.clone();
            let pop_ref = pop.downgrade();
            let active_space_id = active_space.id;
            row_btn.connect_clicked(move |_| {
                let origin = anchor
                    .upgrade()
                    .and_then(|anchor| widget_center_in_window(&anchor));
                if let Some(pop) = pop_ref.upgrade() {
                    pop.popdown();
                }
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
            let pop_ref = pop.downgrade();
            manage_btn.connect_clicked(move |_| {
                if let Some(pop) = pop_ref.upgrade() {
                    pop.popdown();
                }
                on_manage();
            });
        }
        pop_box.append(&manage_btn);

        pill_btn.set_popover(Some(&pop));
        identity.append(&pill_btn);
        if config.private {
            let badge = Label::new(Some("Private browsing"));
            badge.add_css_class("pane-incognito-badge");
            identity.append(&badge);
        }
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
        search.set_max_width_chars(66);
    }
    gtk4::prelude::EditableExt::set_alignment(&search, 0.5);
    let prompt = if config.compact {
        "Search or enter address".to_owned()
    } else {
        format!("Search {} or enter an address…", config.engine_name)
    };
    search.set_placeholder_text(Some(&prompt));
    {
        let on_submit = callbacks.on_submit.clone();
        search.connect_activate(move |entry| on_submit(entry.text().to_string()));
    }
    content.append(&search);

    if config.settings.layout != NewTabLayout::Minimal {
        let heading = section_header("Favorites");
        let add = shortcut_editor(callbacks.on_add_tile);
        let tiles = site_grid(config.compact);
        for pin in &config.favorites {
            let button = site_button(config, &pin.title, &pin.home_url);
            let on_activate = callbacks.on_activate_pin.clone();
            let id = pin.id;
            button.connect_clicked(move |_| on_activate(id));
            tiles.insert(&button, -1);
        }
        for tile in &config.settings.custom_tiles {
            let item = Overlay::new();
            item.add_css_class("pane-custom-tile");
            let button = site_button(config, &tile.title, &tile.url);
            let open = callbacks.on_open_url.clone();
            let url = tile.url.clone();
            button.connect_clicked(move |_| open(url.clone()));
            item.set_child(Some(&button));
            let remove = icon_button(
                "pane-close-symbolic",
                &format!("Remove shortcut: {}", tile.title),
            );
            remove.add_css_class("pane-custom-tile-remove");
            remove.set_halign(Align::End);
            remove.set_valign(Align::Start);
            let on_remove = callbacks.on_remove_tile.clone();
            let id = tile.id;
            remove.connect_clicked(move |_| on_remove(id));
            item.add_overlay(&remove);
            tiles.insert(&item, -1);
        }
        if tiles.first_child().is_some() {
            heading.append(&add);
            content.append(&heading);
            content.append(&tiles);
        } else {
            add.set_halign(Align::Center);
            content.append(&add);
        }
    }

    if config.settings.layout == NewTabLayout::Balanced
        && config.settings.show_top_sites
        && !config.top_sites.is_empty()
    {
        content.append(&section_header("Frequently visited"));
        let sites = site_grid(config.compact);
        for site in &config.top_sites {
            let button = site_button(config, &site.title, &site.url);
            let open = callbacks.on_open_url.clone();
            let url = site.url.clone();
            button.connect_clicked(move |_| open(url.clone()));
            sites.insert(&button, -1);
        }
        content.append(&sites);
    }

    let content_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .propagate_natural_width(false)
        .min_content_width(0)
        .hexpand(true)
        .vexpand(true)
        .child(&crate::ui::clamp::centered(
            &content,
            if config.compact { 408 } else { 680 },
        ))
        .build();
    let foreground = GtkBox::new(Orientation::Vertical, 0);
    foreground.append(&content_scroll);
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.add_css_class("pane-newtab-footer");
    if !config.compact && config.settings.show_hints {
        let hints = Label::new(Some(
            "Ctrl+L  Address     Ctrl+T  New tab     Ctrl+Shift+D  Split view",
        ));
        hints.add_css_class("pane-newtab-hints");
        hints.set_halign(Align::Center);
        hints.set_wrap(true);
        hints.set_justify(gtk4::Justification::Center);
        hints.set_hexpand(true);
        hints.set_margin_start(36);
        footer.append(&hints);
    }
    let customize = icon_button("pane-sliders-symbolic", "Customize Start Page");
    customize.add_css_class("pane-start-customize");
    customize.set_hexpand(config.compact || !config.settings.show_hints);
    customize.set_halign(Align::End);
    customize.set_valign(Align::Center);
    customize.connect_clicked(move |_| (callbacks.on_customize)());
    footer.append(&customize);
    foreground.append(&footer);
    overlay.add_overlay(&foreground);
    root.append(&overlay);
    root
}

fn section_header(title: &str) -> GtkBox {
    let heading = GtkBox::new(Orientation::Horizontal, 8);
    heading.add_css_class("pane-start-header");
    let label = Label::new(Some(title));
    label.set_hexpand(true);
    label.set_halign(Align::Start);
    label.set_wrap(true);
    heading.append(&label);
    heading
}

fn site_grid(compact: bool) -> FlowBox {
    let grid = FlowBox::new();
    grid.add_css_class("pane-site-grid");
    grid.set_max_children_per_line(if compact { 3 } else { 6 });
    grid.set_min_children_per_line(1);
    grid.set_selection_mode(SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_row_spacing(8);
    grid.set_column_spacing(8);
    grid.set_halign(Align::Start);
    grid
}

fn site_button(config: &NewTabConfig, title: &str, url: &str) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-site-tile");
    let title = if title.trim().is_empty() { url } else { title };
    button.set_tooltip_text(Some(&format!("{title}\n{url}")));
    button.update_property(&[Property::Label(title)]);
    let body = GtkBox::new(Orientation::Vertical, 8);
    let badge = GtkBox::new(Orientation::Vertical, 0);
    badge.set_halign(Align::Center);
    badge.add_css_class("pane-site-icon");
    if let Some(texture) = config.favicons.get(url) {
        show_favicon(&badge, texture, config.compact);
    } else {
        let initial = title
            .chars()
            .find(|ch| ch.is_alphanumeric())
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        let letter = Label::new(Some(&initial));
        letter.set_vexpand(true);
        let color = badge_tint_class(url);
        badge.add_css_class(color);
        badge.append(&letter);
        if let Some(db) = config
            .favicon_db
            .as_ref()
            .filter(|_| url.starts_with("https://") || url.starts_with("http://"))
        {
            // The profile's local WebKit cache can outlive its open tabs.
            // Never fetch an icon or keep a closed page alive for this lookup.
            let badge = badge.downgrade();
            let compact = config.compact;
            db.favicon(url, gtk4::gio::Cancellable::NONE, move |result| {
                if let (Ok(texture), Some(badge)) = (result, badge.upgrade()) {
                    if let Some(letter) = badge.first_child() {
                        badge.remove(&letter);
                    }
                    badge.remove_css_class(color);
                    show_favicon(&badge, &texture, compact);
                }
            });
        }
    }
    body.append(&badge);
    let label = Label::new(Some(title));
    label.set_single_line_mode(true);
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    label.set_max_width_chars(if config.compact { 7 } else { 11 });
    body.append(&label);
    button.set_child(Some(&body));
    button
}

fn show_favicon(badge: &GtkBox, texture: &gtk4::gdk::Texture, compact: bool) {
    let icon = gtk4::Image::from_paintable(Some(texture));
    icon.set_pixel_size(if compact { 20 } else { 32 });
    icon.set_vexpand(true);
    badge.append(&icon);
}

fn shortcut_editor(on_add_tile: Rc<dyn Fn(String, String)>) -> MenuButton {
    let add = MenuButton::new();
    add.add_css_class("flat");
    add.add_css_class("pane-custom-tile-add");
    let row = GtkBox::new(Orientation::Horizontal, 4);
    row.append(&icon_image("pane-plus-symbolic", 14));
    row.append(&Label::new(Some("Add shortcut")));
    add.set_child(Some(&row));
    let editor = GtkBox::new(Orientation::Vertical, 8);
    editor.add_css_class("pane-inline-popover");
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
    let submit = save.downgrade();
    url.connect_activate(move |_| {
        if let Some(save) = submit.upgrade().filter(|save| save.is_sensitive()) {
            save.emit_clicked();
        }
    });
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
        let title = title.clone();
        let url = url.clone();
        let menu = add.downgrade();
        save.connect_clicked(move |_| {
            if title.text().trim().is_empty() || url.text().trim().is_empty() {
                return;
            }
            on_add_tile(title.text().to_string(), url.text().to_string());
            title.set_text("");
            url.set_text("");
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
            }
        });
    }
    editor.append(&title);
    editor.append(&url);
    editor.append(&save);
    let popover = Popover::new();
    popover.set_child(Some(&editor));
    add.set_popover(Some(&popover));
    add
}

/// Translucent folds use the live profile tint. A transparent tint leaves the
/// canvas untouched for neutral and OLED themes.
fn horizon() -> gtk4::DrawingArea {
    let art = gtk4::DrawingArea::builder()
        .accessible_role(gtk4::AccessibleRole::Presentation)
        .can_target(false)
        .hexpand(true)
        .vexpand(true)
        .build();
    art.add_css_class("pane-horizon");
    art.set_draw_func(|area, cr, width, height| {
        let tint = area.color();
        let strength = (f64::from(tint.alpha()) * 4.0).min(0.32);
        if strength == 0.0 || width <= 0 || height <= 0 {
            return;
        }
        let (r, g, b) = (
            f64::from(tint.red()),
            f64::from(tint.green()),
            f64::from(tint.blue()),
        );
        cr.scale(f64::from(width), f64::from(height));
        for (start, c1, c2, end, reverse) in [
            (0.50, 0.94, 0.56, 0.87, false),
            (0.92, 0.65, 1.02, 0.47, true),
            (0.65, 0.56, 1.12, 0.76, false),
            (0.97, 0.64, 1.04, 0.64, true),
        ] {
            cr.move_to(0., start);
            cr.curve_to(0.36, c1, 0.64, c2, 1., end);
            cr.line_to(1., 1.);
            cr.line_to(0., 1.);
            cr.close_path();
            let x = if reverse { 1. } else { 0. };
            let wash = gtk4::cairo::LinearGradient::new(x, 0.6, 1. - x, 0.95);
            wash.add_color_stop_rgba(0., r, g, b, strength);
            wash.add_color_stop_rgba(0.55, r, g, b, 0.);
            wash.add_color_stop_rgba(1., r, g, b, strength * 0.55);
            let _ = cr.set_source(&wash);
            let _ = cr.fill();
        }
    });
    art
}
