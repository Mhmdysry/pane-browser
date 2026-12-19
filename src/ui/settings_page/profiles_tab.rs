use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, FileDialog, FlowBox, Label, Orientation, SelectionMode,
    Switch,
};
use uuid::Uuid;

use crate::core::spaces::{
    normalize_profile_hex, parse_profile_hex_rgb, ProfileTintStrength, Space, SpaceAccent,
    SPACE_ICONS,
};
use crate::ui::icons::icon_image;
use crate::ui::new_tab::SwitchSpaceFn;
use crate::ui::theme::{color_dot, widget_center_in_window};

use super::{pref_group, pref_row, ProfileAppearanceFn, RebuildCallback, RebuildSlot};

#[derive(Clone)]
pub(super) struct ProfilesTabCallbacks {
    pub spaces: Vec<Space>,
    pub active_space_id: Uuid,
    pub on_create_space: Rc<dyn Fn(String, SpaceAccent, String, bool) -> Uuid>,
    pub on_update_space: Rc<dyn Fn(Uuid, String, SpaceAccent, String, bool)>,
    pub on_update_profile_appearance: ProfileAppearanceFn,
    pub on_delete_space: Rc<dyn Fn(Uuid)>,
    pub on_switch_space: SwitchSpaceFn,
}

pub(super) fn build(callbacks: ProfilesTabCallbacks) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    let spaces = Rc::new(RefCell::new(callbacks.spaces.clone()));
    let active_space_id = Rc::new(Cell::new(callbacks.active_space_id));
    let selected_id = Rc::new(Cell::new(callbacks.active_space_id));

    let selector_wrap = GtkBox::new(Orientation::Vertical, 10);
    selector_wrap.add_css_class("pane-settings-section");
    let selector_bar = FlowBox::new();
    selector_bar.set_selection_mode(SelectionMode::None);
    selector_bar.set_row_spacing(6);
    selector_bar.set_column_spacing(6);
    selector_bar.set_min_children_per_line(2);
    selector_bar.set_max_children_per_line(5);
    selector_wrap.append(&selector_bar);

    let editor_host = GtkBox::new(Orientation::Vertical, 14);
    root.append(&selector_wrap);
    root.append(&editor_host);

    let rebuild: RebuildSlot = Rc::new(RefCell::new(None));
    let render_fn: RebuildCallback = Rc::new({
        let spaces = spaces.clone();
        let active_space_id = active_space_id.clone();
        let selected_id = selected_id.clone();
        let selector_bar = selector_bar.clone();
        let editor_host = editor_host.clone();
        let callbacks = callbacks.clone();
        let rebuild = rebuild.clone();
        move || {
            while let Some(child) = selector_bar.first_child() {
                selector_bar.remove(&child);
            }
            while let Some(child) = editor_host.first_child() {
                editor_host.remove(&child);
            }

            let list = spaces.borrow().clone();
            if !list.iter().any(|s| s.id == selected_id.get()) {
                if let Some(first) = list.first() {
                    selected_id.set(first.id);
                }
            }

            for space in &list {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.append(&icon_image(&space.icon_name(), 15));
                if let Some(rgb) = space.effective_rgb() {
                    row.append(&color_dot(Some(rgb), 8));
                }
                row.append(&Label::new(Some(&space.name)));
                if space.id == active_space_id.get() {
                    let active_dot = Label::new(Some("Active"));
                    active_dot.add_css_class("pane-section-label");
                    row.append(&active_dot);
                }

                let btn = Button::new();
                btn.add_css_class("flat");
                btn.add_css_class("pane-theme-choice");
                if space.id == selected_id.get() {
                    btn.add_css_class("selected");
                }
                btn.set_child(Some(&row));
                let space_id = space.id;
                let selected_id = selected_id.clone();
                let rebuild = rebuild.clone();
                btn.connect_clicked(move |_| {
                    selected_id.set(space_id);
                    if let Some(cb) = rebuild.borrow().clone() {
                        cb();
                    }
                });
                selector_bar.insert(&btn, -1);
            }

            let new_row = GtkBox::new(Orientation::Horizontal, 6);
            new_row.append(&icon_image("pane-plus-symbolic", 14));
            new_row.append(&Label::new(Some("New Profile")));
            let new_btn = Button::new();
            new_btn.add_css_class("flat");
            new_btn.add_css_class("pane-outlined-action");
            new_btn.set_child(Some(&new_row));
            {
                let spaces = spaces.clone();
                let selected_id = selected_id.clone();
                let on_create = callbacks.on_create_space.clone();
                let rebuild = rebuild.clone();
                new_btn.connect_clicked(move |_| {
                    let count = spaces.borrow().len() + 1;
                    let name = format!("Profile {count}");
                    let accent = SpaceAccent::Indigo;
                    let icon = "work".to_string();
                    let new_id = on_create(name.clone(), accent, icon.clone(), false);
                    spaces.borrow_mut().push(Space {
                        id: new_id,
                        name,
                        accent,
                        icon,
                        shares_sign_ins: false,
                        custom_color: None,
                        tint_strength: ProfileTintStrength::Balanced,
                        wallpaper_path: None,
                    });
                    selected_id.set(new_id);
                    if let Some(cb) = rebuild.borrow().clone() {
                        cb();
                    }
                });
            }
            selector_bar.insert(&new_btn, -1);

            let Some(current) = list.into_iter().find(|s| s.id == selected_id.get()) else {
                return;
            };
            build_profile_editor(
                &editor_host,
                current,
                spaces.clone(),
                active_space_id.clone(),
                selected_id.clone(),
                callbacks.clone(),
                rebuild.clone(),
            );
        }
    });
    *rebuild.borrow_mut() = Some(render_fn.clone());
    render_fn();
    root
}

fn build_profile_editor(
    host: &GtkBox,
    space: Space,
    spaces: Rc<RefCell<Vec<Space>>>,
    active_space_id: Rc<Cell<Uuid>>,
    selected_id: Rc<Cell<Uuid>>,
    callbacks: ProfilesTabCallbacks,
    rebuild: RebuildSlot,
) {
    let name_entry = Entry::new();
    name_entry.set_text(&space.name);
    name_entry.set_width_chars(22);

    let name_save_btn = Button::with_label("Rename");
    name_save_btn.add_css_class("flat");
    name_save_btn.add_css_class("pane-outlined-action");

    let name_controls = GtkBox::new(Orientation::Horizontal, 6);
    name_controls.append(&name_entry);
    name_controls.append(&name_save_btn);
    {
        let spaces = spaces.clone();
        let on_update = callbacks.on_update_space.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        let name_entry = name_entry.clone();
        name_save_btn.connect_clicked(move |_| {
            let next_name = name_entry.text().trim().to_string();
            if next_name.is_empty() {
                return;
            }
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.name = next_name;
                    Some((
                        item.name.clone(),
                        item.accent,
                        item.icon.clone(),
                        item.shares_sign_ins,
                    ))
                } else {
                    None
                }
            };
            if let Some((n, accent, icon, shares)) = updated {
                on_update(space_id, n, accent, icon, shares);
                if let Some(cb) = rebuild.borrow().clone() {
                    cb();
                }
            }
        });
    }

    let switch_row_control: GtkBox = GtkBox::new(Orientation::Horizontal, 8);
    if space.id != active_space_id.get() {
        let switch_btn = Button::with_label("Switch to Profile");
        switch_btn.add_css_class("suggested-action");
        let on_switch = callbacks.on_switch_space.clone();
        let active_space_id = active_space_id.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        switch_btn.connect_clicked(move |btn| {
            let origin = widget_center_in_window(btn);
            active_space_id.set(space_id);
            on_switch(space_id, origin);
            if let Some(cb) = rebuild.borrow().clone() {
                cb();
            }
        });
        switch_row_control.append(&switch_btn);
    } else {
        let label = Label::new(Some("Currently active in this window"));
        label.add_css_class("pane-settings-caption");
        switch_row_control.append(&label);
    }

    let share_switch = Switch::new();
    share_switch.set_valign(Align::Center);
    share_switch.set_active(space.shares_sign_ins);
    share_switch.set_sensitive(!space.is_personal());
    {
        let spaces = spaces.clone();
        let on_update = callbacks.on_update_space.clone();
        let space_id = space.id;
        share_switch.connect_state_set(move |_, active| {
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.shares_sign_ins = active;
                    Some((
                        item.name.clone(),
                        item.accent,
                        item.icon.clone(),
                        item.shares_sign_ins,
                    ))
                } else {
                    None
                }
            };
            if let Some((n, accent, icon, shares)) = updated {
                on_update(space_id, n, accent, icon, shares);
            }
            gtk4::glib::Propagation::Proceed
        });
    }

    let identity_group = pref_group(
        Some("Identity & Cookies"),
        vec![
            pref_row("Profile Name", None, &name_controls),
            pref_row("Active Profile", None, &switch_row_control),
            pref_row(
                "Share Logins with Personal",
                Some(if space.is_personal() {
                    "Personal uses the primary session."
                } else {
                    "Turn off to isolate cookies, sign-ins, and site storage."
                }),
                &share_switch,
            ),
        ],
    );
    host.append(&identity_group);

    // Palette + custom hex + tint strength
    let palette_box = GtkBox::new(Orientation::Vertical, 10);
    let swatches = FlowBox::new();
    swatches.set_min_children_per_line(6);
    swatches.set_max_children_per_line(6);
    swatches.set_homogeneous(true);
    swatches.set_row_spacing(8);
    swatches.set_column_spacing(8);
    swatches.set_selection_mode(SelectionMode::None);

    for accent in SpaceAccent::ALL {
        let btn = Button::new();
        btn.add_css_class("flat");
        btn.add_css_class("pane-accent-swatch");
        if space.custom_color.is_none() && space.accent == *accent {
            btn.add_css_class("selected");
        }
        btn.set_tooltip_text(Some(accent.label()));
        btn.set_child(Some(&color_dot(accent.rgb(), 20)));
        let accent = *accent;
        let spaces = spaces.clone();
        let on_update = callbacks.on_update_space.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        btn.connect_clicked(move |_| {
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.accent = accent;
                    item.custom_color = None;
                    Some((
                        item.name.clone(),
                        item.accent,
                        item.icon.clone(),
                        item.shares_sign_ins,
                    ))
                } else {
                    None
                }
            };
            if let Some((n, a, icon, shares)) = updated {
                on_update(space_id, n, a, icon, shares);
                if let Some(cb) = rebuild.borrow().clone() {
                    cb();
                }
            }
        });
        swatches.insert(&btn, -1);
    }
    palette_box.append(&swatches);

    let hex_row = GtkBox::new(Orientation::Horizontal, 8);
    let hex_preview = GtkBox::new(Orientation::Horizontal, 0);
    if let Some(rgb) = space.effective_rgb() {
        hex_preview.append(&color_dot(Some(rgb), 18));
    }
    let hex_entry = Entry::new();
    hex_entry.set_placeholder_text(Some("#3B82F6"));
    hex_entry.set_width_chars(10);
    if let Some(custom) = &space.custom_color {
        hex_entry.set_text(custom);
    }
    let hex_apply = Button::with_label("Apply Hex");
    hex_apply.add_css_class("flat");
    hex_apply.add_css_class("pane-outlined-action");
    let hex_status = Label::new(None);
    hex_status.add_css_class("pane-settings-caption");
    {
        let spaces = spaces.clone();
        let on_app = callbacks.on_update_profile_appearance.clone();
        let rebuild = rebuild.clone();
        let hex_entry = hex_entry.clone();
        let hex_status = hex_status.clone();
        let space_id = space.id;
        hex_apply.connect_clicked(move |_| {
            let raw = hex_entry.text().to_string();
            let Some(normalized) = normalize_profile_hex(&raw) else {
                hex_status.set_text("Enter a valid #RRGGBB hex color.");
                return;
            };
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.custom_color = Some(normalized.clone());
                    Some((item.tint_strength, item.wallpaper_path.clone()))
                } else {
                    None
                }
            };
            if let Some((strength, wallpaper)) = updated {
                on_app(space_id, Some(normalized), strength, wallpaper);
                if let Some(cb) = rebuild.borrow().clone() {
                    cb();
                }
            }
        });
    }
    hex_row.append(&hex_preview);
    hex_row.append(&hex_entry);
    hex_row.append(&hex_apply);
    hex_row.append(&hex_status);
    palette_box.append(&hex_row);

    {
        let preview = hex_preview.clone();
        hex_entry.connect_changed(move |entry| {
            while let Some(c) = preview.first_child() {
                preview.remove(&c);
            }
            if let Some(rgb) = parse_profile_hex_rgb(&entry.text()) {
                preview.append(&color_dot(Some(rgb), 18));
            }
        });
    }

    let strength_row = GtkBox::new(Orientation::Horizontal, 6);
    for strength in ProfileTintStrength::ALL {
        let btn = Button::with_label(strength.label());
        btn.add_css_class("flat");
        btn.add_css_class("pane-theme-choice");
        if space.tint_strength == *strength {
            btn.add_css_class("selected");
        }
        let strength = *strength;
        let spaces = spaces.clone();
        let on_app = callbacks.on_update_profile_appearance.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        btn.connect_clicked(move |_| {
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.tint_strength = strength;
                    Some((item.custom_color.clone(), item.wallpaper_path.clone()))
                } else {
                    None
                }
            };
            if let Some((custom, wallpaper)) = updated {
                on_app(space_id, custom, strength, wallpaper);
                if let Some(cb) = rebuild.borrow().clone() {
                    cb();
                }
            }
        });
        strength_row.append(&btn);
    }

    let wallpaper_controls = GtkBox::new(Orientation::Horizontal, 8);
    let wall_label = Label::new(Some(
        space
            .wallpaper_path
            .as_deref()
            .unwrap_or("Inherit global wallpaper"),
    ));
    wall_label.add_css_class("pane-settings-caption");
    wall_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    wall_label.set_max_width_chars(24);
    let wall_choose = Button::with_label("Choose…");
    wall_choose.add_css_class("flat");
    wall_choose.add_css_class("pane-outlined-action");
    {
        let spaces = spaces.clone();
        let on_app = callbacks.on_update_profile_appearance.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        wall_choose.connect_clicked(move |btn| {
            let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            let dialog = FileDialog::new();
            let spaces = spaces.clone();
            let on_app = on_app.clone();
            let rebuild = rebuild.clone();
            dialog.open(
                parent.as_ref(),
                None::<&gtk4::gio::Cancellable>,
                move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let value = path.to_string_lossy().to_string();
                            let updated = {
                                let mut guard = spaces.borrow_mut();
                                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                                    item.wallpaper_path = Some(value.clone());
                                    Some((item.custom_color.clone(), item.tint_strength))
                                } else {
                                    None
                                }
                            };
                            if let Some((custom, strength)) = updated {
                                on_app(space_id, custom, strength, Some(value));
                                if let Some(cb) = rebuild.borrow().clone() {
                                    cb();
                                }
                            }
                        }
                    }
                },
            );
        });
    }
    let wall_clear = Button::with_label("Reset");
    wall_clear.add_css_class("flat");
    wall_clear.set_sensitive(space.wallpaper_path.is_some());
    {
        let spaces = spaces.clone();
        let on_app = callbacks.on_update_profile_appearance.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        wall_clear.connect_clicked(move |_| {
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.wallpaper_path = None;
                    Some((item.custom_color.clone(), item.tint_strength))
                } else {
                    None
                }
            };
            if let Some((custom, strength)) = updated {
                on_app(space_id, custom, strength, None);
                if let Some(cb) = rebuild.borrow().clone() {
                    cb();
                }
            }
        });
    }
    wallpaper_controls.append(&wall_label);
    wallpaper_controls.append(&wall_choose);
    wallpaper_controls.append(&wall_clear);

    let icon_row = GtkBox::new(Orientation::Horizontal, 4);
    for icon in SPACE_ICONS {
        let btn = Button::new();
        btn.add_css_class("flat");
        btn.add_css_class("pane-space-icon-choice");
        if space.icon == *icon {
            btn.add_css_class("selected");
        }
        crate::ui::icons::label_icon_control(&btn, icon);
        btn.update_state(&[gtk4::accessible::State::Selected(Some(space.icon == *icon))]);
        btn.set_child(Some(&icon_image(
            &format!("pane-space-{icon}-symbolic"),
            15,
        )));
        let next_icon = (*icon).to_string();
        let spaces = spaces.clone();
        let on_update = callbacks.on_update_space.clone();
        let rebuild = rebuild.clone();
        let space_id = space.id;
        btn.connect_clicked(move |_| {
            let updated = {
                let mut guard = spaces.borrow_mut();
                if let Some(item) = guard.iter_mut().find(|s| s.id == space_id) {
                    item.icon = next_icon.clone();
                    Some((
                        item.name.clone(),
                        item.accent,
                        item.icon.clone(),
                        item.shares_sign_ins,
                    ))
                } else {
                    None
                }
            };
            if let Some((n, accent, icon_val, shares)) = updated {
                on_update(space_id, n, accent, icon_val, shares);
                if let Some(cb) = rebuild.borrow().clone() {
                    cb();
                }
            }
        });
        icon_row.append(&btn);
    }

    let palette_container = GtkBox::new(Orientation::Vertical, 6);
    let palette_title = Label::new(Some("Safari Profile Color Palette"));
    palette_title.add_css_class("pane-section-label");
    palette_title.set_halign(Align::Start);
    palette_container.append(&palette_title);
    palette_container.append(&palette_box);

    let tint_group = pref_group(
        Some("Color & Background Tint"),
        vec![
            pref_row(
                "Background Tint Strength",
                Some("Blends profile color cleanly into toolbar, sidebar, and New Tab surfaces."),
                &strength_row,
            ),
            pref_row("Start Page Wallpaper", None, &wallpaper_controls),
            pref_row("Profile Symbol", None, &icon_row),
        ],
    );

    let swatch_card = GtkBox::new(Orientation::Vertical, 10);
    swatch_card.add_css_class("pane-settings-section");
    swatch_card.append(&palette_container);
    host.append(&swatch_card);
    host.append(&tint_group);

    if !space.is_personal() {
        let delete_btn = Button::with_label("Delete Profile");
        delete_btn.add_css_class("flat");
        delete_btn.add_css_class("pane-outlined-action");
        delete_btn.add_css_class("pane-settings-danger");
        delete_btn.set_halign(Align::Start);
        let space_id = space.id;
        delete_btn.connect_clicked(move |_| {
            spaces.borrow_mut().retain(|s| s.id != space_id);
            (callbacks.on_delete_space)(space_id);
            selected_id.set(active_space_id.get());
            if let Some(cb) = rebuild.borrow().clone() {
                cb();
            }
        });
        host.append(&delete_btn);
    }
}
