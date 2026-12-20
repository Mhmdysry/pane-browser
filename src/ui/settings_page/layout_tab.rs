use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FileDialog, Label, Orientation};
use uuid::Uuid;

use crate::core::settings::{CustomTile, NewTabLayout, Settings, SidebarSide, ToolbarItem};
use crate::ui::icons::icon_button;

use super::{edit, SettingsDraft};

pub(super) fn build(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    let settings = draft.borrow().clone();

    let side = GtkBox::new(Orientation::Horizontal, 8);
    let mut side_buttons = Vec::new();
    for (title, value) in [("Left", SidebarSide::Left), ("Right", SidebarSide::Right)] {
        let button = Button::with_label(title);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.sidebar_side == value);
        side_buttons.push((value, button.clone()));
        side.append(&button);
    }
    for (value, button) in &side_buttons {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let side_buttons = side_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            edit(&draft, &on_change, |next| next.sidebar_side = value);
            for (candidate, btn) in &side_buttons {
                set_selected(btn, *candidate == value);
            }
        });
    }
    root.append(&section("Sidebar position", side));

    let layouts = GtkBox::new(Orientation::Horizontal, 8);
    let mut layout_buttons = Vec::new();
    for (title, value) in [
        ("Balanced", NewTabLayout::Balanced),
        ("Minimal", NewTabLayout::Minimal),
        ("Focused", NewTabLayout::Focused),
    ] {
        let button = Button::with_label(title);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.new_tab.layout == value);
        layout_buttons.push((value, button.clone()));
        layouts.append(&button);
    }
    for (value, button) in &layout_buttons {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let layout_buttons = layout_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            edit(&draft, &on_change, |next| next.new_tab.layout = value);
            for (candidate, btn) in &layout_buttons {
                set_selected(btn, *candidate == value);
            }
        });
    }
    root.append(&section("Start Page layout", layouts));

    let options = GtkBox::new(Orientation::Vertical, 4);
    for (label, current, update) in [
        (
            "Show frequently visited sites",
            settings.new_tab.show_top_sites,
            0_u8,
        ),
        ("Show keyboard hints", settings.new_tab.show_hints, 1_u8),
        ("Compact toolbar", settings.toolbar.compact_header, 2_u8),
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
    root.append(&section("Workspace options", options));

    let wallpaper = GtkBox::new(Orientation::Horizontal, 8);
    let status = Label::new(Some(
        settings
            .new_tab
            .wallpaper_path
            .as_deref()
            .unwrap_or("No wallpaper selected"),
    ));
    status.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    status.set_hexpand(true);
    status.set_halign(Align::Start);
    let choose = Button::with_label("Choose Wallpaper…");
    choose.add_css_class("flat");
    choose.add_css_class("pane-outlined-action");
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
                move |result| {
                    if let Ok(file) = result {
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
            status.set_text("No wallpaper selected");
        }
    });
    wallpaper.append(&status);
    wallpaper.append(&choose);
    wallpaper.append(&clear);

    let dim_row = GtkBox::new(Orientation::Horizontal, 8);
    let dim_label = Label::new(Some("Dimming"));
    dim_label.add_css_class("pane-settings-caption");
    let dim = gtk4::Scale::with_range(Orientation::Horizontal, 0.0, 0.85, 0.05);
    dim.set_value(settings.new_tab.wallpaper_dim);
    dim.set_draw_value(true);
    dim.set_hexpand(true);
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
    dim_row.append(&dim_label);
    dim_row.append(&dim);
    let wallpaper_box = GtkBox::new(Orientation::Vertical, 8);
    wallpaper_box.add_css_class("pane-settings-section");
    wallpaper_box.append(&wallpaper);
    wallpaper_box.append(&dim_row);
    root.append(&section("Start Page wallpaper", wallpaper_box));

    root.append(&build_tiles(draft, on_change.clone()));
    root.append(&build_toolbar(draft, on_change));
    root
}

fn build_tiles(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let section = GtkBox::new(Orientation::Vertical, 10);
    section.add_css_class("pane-settings-section");
    let heading = Label::new(Some("Custom Shortcut Tiles"));
    heading.add_css_class("pane-section-label");
    heading.set_halign(Align::Start);
    section.append(&heading);

    let form = GtkBox::new(Orientation::Horizontal, 8);
    let title = Entry::new();
    title.set_placeholder_text(Some("Title"));
    title.set_hexpand(true);
    let url = Entry::new();
    url.set_placeholder_text(Some("https://example.com"));
    url.set_hexpand(true);
    let add = Button::with_label("Add Shortcut");
    add.add_css_class("flat");
    add.add_css_class("pane-outlined-action");
    form.append(&title);
    form.append(&url);
    form.append(&add);
    section.append(&form);

    let feedback = Label::new(None);
    feedback.add_css_class("pane-settings-caption");
    feedback.set_halign(Align::Start);
    section.append(&feedback);

    let tiles_list = GtkBox::new(Orientation::Vertical, 6);
    let rebuild_tiles: super::RebuildSlot = Rc::new(RefCell::new(None));
    {
        let rebuild_ref = rebuild_tiles.clone();
        let tiles_list = tiles_list.clone();
        let draft = draft.clone();
        let on_change = on_change.clone();
        let func: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = tiles_list.first_child() {
                tiles_list.remove(&child);
            }
            let tiles = draft.borrow().new_tab.custom_tiles.clone();
            if tiles.is_empty() {
                let empty = Label::new(Some("No custom shortcuts yet."));
                empty.add_css_class("pane-settings-caption");
                empty.set_halign(Align::Start);
                tiles_list.append(&empty);
                return;
            }
            for tile in tiles {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let label = Label::new(Some(&format!("{} — {}", tile.title, tile.url)));
                label.set_hexpand(true);
                label.set_halign(Align::Start);
                label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let remove = Button::with_label("Remove");
                remove.add_css_class("flat");
                remove.add_css_class("pane-settings-action");
                remove.add_css_class("pane-settings-danger");
                remove.connect_clicked({
                    let draft = draft.clone();
                    let on_change = on_change.clone();
                    let rebuild_ref = rebuild_ref.clone();
                    let id = tile.id;
                    move |_| {
                        edit(&draft, &on_change, |next| {
                            next.new_tab
                                .custom_tiles
                                .retain(|candidate| candidate.id != id)
                        });
                        if let Some(rebuild) = rebuild_ref.borrow().clone() {
                            rebuild();
                        }
                    }
                });
                row.append(&label);
                row.append(&remove);
                tiles_list.append(&row);
            }
        });
        *rebuild_tiles.borrow_mut() = Some(func.clone());
        func();
    }

    add.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let title = title.clone();
        let url = url.clone();
        let feedback = feedback.clone();
        let rebuild_tiles = rebuild_tiles.clone();
        move |_| {
            let t = title.text().trim().to_string();
            let u = url.text().trim().to_string();
            if t.is_empty() || u.is_empty() {
                feedback.set_text("Enter both a title and a URL.");
                return;
            }
            let tile = CustomTile {
                id: Uuid::new_v4(),
                title: t,
                url: u,
            };
            edit(&draft, &on_change, |next| {
                next.new_tab.custom_tiles.push(tile)
            });
            title.set_text("");
            url.set_text("");
            feedback.set_text("Shortcut added.");
            if let Some(rebuild) = rebuild_tiles.borrow().clone() {
                rebuild();
            }
        }
    });

    section.append(&tiles_list);
    section
}

fn build_toolbar(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let section = GtkBox::new(Orientation::Vertical, 10);
    section.add_css_class("pane-settings-section");
    let heading = Label::new(Some("Toolbar Items"));
    heading.add_css_class("pane-section-label");
    heading.set_halign(Align::Start);
    section.append(&heading);

    let list_box = GtkBox::new(Orientation::Vertical, 4);
    let rebuild_toolbar: super::RebuildSlot = Rc::new(RefCell::new(None));
    {
        let rebuild_ref = rebuild_toolbar.clone();
        let list_box = list_box.clone();
        let draft = draft.clone();
        let on_change = on_change.clone();
        let func: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }
            let toolbar = draft.borrow().toolbar.clone();
            let all_items = [
                ToolbarItem::SidebarToggle,
                ToolbarItem::Back,
                ToolbarItem::Forward,
                ToolbarItem::Reload,
                ToolbarItem::Shield,
                ToolbarItem::Downloads,
                ToolbarItem::Inspector,
                ToolbarItem::Split,
                ToolbarItem::Settings,
            ];
            let mut ordered = toolbar.visible_items.clone();
            for item in all_items {
                if !ordered.contains(&item) {
                    ordered.push(item);
                }
            }
            for item in ordered {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                let toggle = gtk4::CheckButton::with_label(toolbar_label(item));
                toggle.set_active(toolbar.is_visible(item));
                toggle.set_sensitive(item != ToolbarItem::Settings);
                toggle.set_hexpand(true);
                toggle.connect_toggled({
                    let draft = draft.clone();
                    let on_change = on_change.clone();
                    let rebuild_ref = rebuild_ref.clone();
                    move |toggle| {
                        let active = toggle.is_active();
                        edit(&draft, &on_change, |next| {
                            next.toolbar.set_visible(item, active)
                        });
                        if let Some(rebuild) = rebuild_ref.borrow().clone() {
                            rebuild();
                        }
                    }
                });
                let up = icon_button("pane-up-symbolic", "Move up");
                let down = icon_button("pane-down-symbolic", "Move down");
                up.connect_clicked({
                    let draft = draft.clone();
                    let on_change = on_change.clone();
                    let rebuild_ref = rebuild_ref.clone();
                    move |_| {
                        edit(&draft, &on_change, |next| next.toolbar.move_item(item, -1));
                        if let Some(rebuild) = rebuild_ref.borrow().clone() {
                            rebuild();
                        }
                    }
                });
                down.connect_clicked({
                    let draft = draft.clone();
                    let on_change = on_change.clone();
                    let rebuild_ref = rebuild_ref.clone();
                    move |_| {
                        edit(&draft, &on_change, |next| next.toolbar.move_item(item, 1));
                        if let Some(rebuild) = rebuild_ref.borrow().clone() {
                            rebuild();
                        }
                    }
                });
                row.append(&toggle);
                row.append(&up);
                row.append(&down);
                list_box.append(&row);
            }
        });
        *rebuild_toolbar.borrow_mut() = Some(func.clone());
        func();
    }

    let reset = Button::with_label("Reset Toolbar");
    reset.add_css_class("flat");
    reset.add_css_class("pane-outlined-action");
    reset.set_halign(Align::Start);
    reset.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let rebuild_toolbar = rebuild_toolbar.clone();
        move |_| {
            edit(&draft, &on_change, |next| next.toolbar.reset());
            if let Some(rebuild) = rebuild_toolbar.borrow().clone() {
                rebuild();
            }
        }
    });
    section.append(&list_box);
    section.append(&reset);
    section
}

fn toolbar_label(item: ToolbarItem) -> &'static str {
    match item {
        ToolbarItem::SidebarToggle => "Sidebar",
        ToolbarItem::Back => "Back",
        ToolbarItem::Forward => "Forward",
        ToolbarItem::Reload => "Reload",
        ToolbarItem::Shield => "Shield",
        ToolbarItem::Downloads => "Downloads",
        ToolbarItem::Inspector => "Inspector",
        ToolbarItem::Split => "Split View",
        ToolbarItem::Settings => "Settings (always shown)",
    }
}

fn set_selected(button: &Button, selected: bool) {
    if selected {
        button.add_css_class("selected");
    } else {
        button.remove_css_class("selected");
    }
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
