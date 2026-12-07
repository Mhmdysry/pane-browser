use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FileDialog, Label, Orientation};
use uuid::Uuid;

use crate::core::settings::{CustomTile, NewTabLayout, Settings, SidebarSide, ToolbarItem};

use super::{edit, SettingsDraft};

pub(super) fn build(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    let settings = draft.borrow().clone();

    let side = GtkBox::new(Orientation::Horizontal, 8);
    for (title, value) in [("Left", SidebarSide::Left), ("Right", SidebarSide::Right)] {
        let button = Button::with_label(title);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.sidebar_side == value {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |_| edit(&draft, &on_change, |next| next.sidebar_side = value)
        });
        side.append(&button);
    }
    root.append(&section("Sidebar position", side));

    let layouts = GtkBox::new(Orientation::Horizontal, 8);
    for (title, value) in [
        ("Balanced", NewTabLayout::Balanced),
        ("Minimal", NewTabLayout::Minimal),
        ("Focused", NewTabLayout::Focused),
    ] {
        let button = Button::with_label(title);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.new_tab.layout == value {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |_| edit(&draft, &on_change, |next| next.new_tab.layout = value)
        });
        layouts.append(&button);
    }
    root.append(&section("New Tab layout", layouts));

    let options = GtkBox::new(Orientation::Vertical, 4);
    for (label, current, update) in [
        ("Show Top Sites", settings.new_tab.show_top_sites, 0_u8),
        ("Show keyboard hints", settings.new_tab.show_hints, 1_u8),
        ("Compact HeaderBar", settings.toolbar.compact_header, 2_u8),
    ] {
        let toggle = gtk4::CheckButton::with_label(label);
        toggle.set_active(current);
        toggle.connect_toggled({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |toggle| {
                let active = toggle.is_active();
                edit(&draft, &on_change, |next| match update {
                    0 => next.new_tab.show_top_sites = active,
                    1 => next.new_tab.show_hints = active,
                    _ => next.toolbar.compact_header = active,
                });
            }
        });
        options.append(&toggle);
    }
    root.append(&section("New Tab options", options));

    let wallpaper = GtkBox::new(Orientation::Horizontal, 8);
    let status = Label::new(Some(
        settings
            .new_tab
            .wallpaper_path
            .as_deref()
            .unwrap_or("No wallpaper"),
    ));
    status.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    status.set_hexpand(true);
    status.set_halign(Align::Start);
    let choose = Button::with_label("Choose Wallpaper…");
    choose.add_css_class("flat");
    choose.add_css_class("pane-settings-action");
    choose.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            dialog.open(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let draft = draft.clone();
                let on_change = on_change.clone();
                let status = status.clone();
                move |result| match result {
                    Ok(file) => {
                        if let Some(path) = file.path() {
                            let value = path.to_string_lossy().to_string();
                            edit(&draft, &on_change, |next| {
                                next.new_tab.wallpaper_path = Some(value.clone())
                            });
                            status.set_text(&value);
                        } else {
                            status.set_text("Wallpaper must be a local file.");
                        }
                    }
                    Err(error) => status.set_text(&format!("Wallpaper selection failed: {error}")),
                }
            });
        }
    });
    let clear = Button::with_label("Clear");
    clear.add_css_class("flat");
    clear.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let status = status.clone();
        move |_| {
            edit(&draft, &on_change, |next| {
                next.new_tab.wallpaper_path = None
            });
            status.set_text("No wallpaper");
        }
    });
    wallpaper.append(&status);
    wallpaper.append(&choose);
    wallpaper.append(&clear);
    let dim = gtk4::Scale::with_range(Orientation::Horizontal, 0.0, 0.85, 0.05);
    dim.set_value(settings.new_tab.wallpaper_dim);
    dim.set_draw_value(true);
    dim.connect_value_changed({
        let draft = draft.clone();
        let on_change = on_change.clone();
        move |scale| {
            let value = scale.value();
            edit(&draft, &on_change, |next| {
                next.new_tab.set_wallpaper_dim(value)
            });
        }
    });
    let wallpaper_box = GtkBox::new(Orientation::Vertical, 8);
    wallpaper_box.append(&wallpaper);
    wallpaper_box.append(&dim);
    root.append(&section("Wallpaper", wallpaper_box));

    root.append(&build_tiles(draft, on_change.clone(), &settings));
    root.append(&build_toolbar(draft, on_change, &settings));
    root
}

fn build_tiles(
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    settings: &Settings,
) -> GtkBox {
    let section = GtkBox::new(Orientation::Vertical, 8);
    section.add_css_class("pane-settings-section");
    section.append(&Label::new(Some("Custom Shortcut Tiles")));
    let title = Entry::new();
    title.set_placeholder_text(Some("Tile title"));
    let url = Entry::new();
    url.set_placeholder_text(Some("https://example.com"));
    let add = Button::with_label("Add Shortcut");
    add.add_css_class("flat");
    add.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let title = title.clone();
        let url = url.clone();
        move |_| {
            if title.text().trim().is_empty() || url.text().trim().is_empty() {
                return;
            }
            let tile = CustomTile {
                id: Uuid::new_v4(),
                title: title.text().trim().to_string(),
                url: url.text().trim().to_string(),
            };
            edit(&draft, &on_change, |next| {
                next.new_tab.custom_tiles.push(tile)
            });
            title.set_text("");
            url.set_text("");
        }
    });
    section.append(&title);
    section.append(&url);
    section.append(&add);
    for tile in &settings.new_tab.custom_tiles {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(Some(&format!("{} — {}", tile.title, tile.url)));
        label.set_hexpand(true);
        label.set_halign(Align::Start);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let remove = Button::with_label("Remove");
        remove.add_css_class("flat");
        remove.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            let id = tile.id;
            move |_| {
                edit(&draft, &on_change, |next| {
                    next.new_tab
                        .custom_tiles
                        .retain(|candidate| candidate.id != id)
                })
            }
        });
        row.append(&label);
        row.append(&remove);
        section.append(&row);
    }
    section
}

fn build_toolbar(
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    settings: &Settings,
) -> GtkBox {
    let section = GtkBox::new(Orientation::Vertical, 8);
    section.add_css_class("pane-settings-section");
    section.append(&Label::new(Some("Toolbar Items")));
    let items = [
        (ToolbarItem::SidebarToggle, "Sidebar"),
        (ToolbarItem::Back, "Back"),
        (ToolbarItem::Forward, "Forward"),
        (ToolbarItem::Reload, "Reload"),
        (ToolbarItem::Shield, "Shield"),
        (ToolbarItem::Downloads, "Downloads"),
        (ToolbarItem::Inspector, "Inspector"),
        (ToolbarItem::Split, "Split View"),
        (ToolbarItem::Settings, "Settings (always shown)"),
    ];
    for (item, title) in items {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let toggle = gtk4::CheckButton::with_label(title);
        toggle.set_active(settings.toolbar.is_visible(item));
        toggle.set_sensitive(item != ToolbarItem::Settings);
        toggle.set_hexpand(true);
        toggle.connect_toggled({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |toggle| {
                let active = toggle.is_active();
                edit(&draft, &on_change, |next| {
                    next.toolbar.set_visible(item, active)
                });
            }
        });
        let up = Button::with_label("↑");
        let down = Button::with_label("↓");
        up.add_css_class("flat");
        down.add_css_class("flat");
        up.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |_| edit(&draft, &on_change, |next| next.toolbar.move_item(item, -1))
        });
        down.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |_| edit(&draft, &on_change, |next| next.toolbar.move_item(item, 1))
        });
        row.append(&toggle);
        row.append(&up);
        row.append(&down);
        section.append(&row);
    }
    let reset = Button::with_label("Reset Toolbar");
    reset.add_css_class("flat");
    reset.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        move |_| edit(&draft, &on_change, |next| next.toolbar.reset())
    });
    section.append(&reset);
    section
}

fn section(title: &str, body: impl IsA<gtk4::Widget>) -> GtkBox {
    let container = GtkBox::new(Orientation::Vertical, 8);
    let heading = Label::new(Some(title));
    heading.add_css_class("pane-section-label");
    heading.set_halign(Align::Start);
    container.append(&heading);
    container.append(&body);
    container
}
