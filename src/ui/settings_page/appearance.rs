use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FlowBox, Label, Orientation};
use uuid::Uuid;

use crate::core::settings::Settings;
use crate::core::theme_model::{
    accent_by_id, parse_hex_rgb, AccentPreset, CustomTheme, SurfaceIntensity, ThemeMode,
    ACCENT_PRESETS,
};
use crate::ui::icons::icon_image;

use super::{edit, SettingsDraft};

pub(super) fn build(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    let settings = draft.borrow().clone();

    let mode = GtkBox::new(Orientation::Horizontal, 8);
    let mut mode_buttons = Vec::new();
    for (label, value, icon, tip) in [
        (
            "System",
            ThemeMode::System,
            "pane-monitor-symbolic",
            "Follow desktop theme",
        ),
        (
            "Light",
            ThemeMode::Light,
            "pane-sun-symbolic",
            "Light theme",
        ),
        ("Dark", ThemeMode::Dark, "pane-moon-symbolic", "Dark theme"),
    ] {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.theme.mode == value && settings.theme.active_custom_theme_id.is_none() {
            button.add_css_class("selected");
        }
        button.set_tooltip_text(Some(tip));
        let row = GtkBox::new(Orientation::Horizontal, 6);
        row.append(&icon_image(icon, 14));
        row.append(&Label::new(Some(label)));
        button.set_child(Some(&row));
        mode_buttons.push((value, button.clone()));
        mode.append(&button);
    }
    for (value, button) in &mode_buttons {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let mode_buttons = mode_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            edit(&draft, &on_change, |next| {
                next.theme.mode = value;
                next.theme.active_custom_theme_id = None;
            });
            for (candidate, btn) in &mode_buttons {
                set_selected(btn, *candidate == value);
            }
        });
    }
    root.append(&section("Theme mode", mode));

    let intensity = GtkBox::new(Orientation::Horizontal, 8);
    let mut intensity_buttons = Vec::new();
    for (label, value) in [
        ("No Tint", SurfaceIntensity::NoTint),
        ("Soft Tint", SurfaceIntensity::SoftTint),
        ("Strong Tint", SurfaceIntensity::StrongTint),
        ("Pure OLED", SurfaceIntensity::PureOled),
    ] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.theme.surface_intensity == value);
        intensity_buttons.push((value, button.clone()));
        intensity.append(&button);
    }
    for (value, button) in &intensity_buttons {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let intensity_buttons = intensity_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            edit(&draft, &on_change, |next| {
                next.theme.surface_intensity = value
            });
            for (candidate, btn) in &intensity_buttons {
                set_selected(btn, *candidate == value);
            }
        });
    }
    root.append(&section("Surface intensity", intensity));

    let presets = FlowBox::new();
    presets.set_halign(Align::Start);
    presets.set_selection_mode(gtk4::SelectionMode::None);
    presets.set_max_children_per_line(10);
    presets.set_min_children_per_line(4);
    presets.set_homogeneous(true);
    presets.set_row_spacing(8);
    presets.set_column_spacing(8);

    let active_preset = accent_by_id(&settings.theme.accent_id);
    let accent_caption = Label::new(Some(&format!(
        "{} — {}",
        active_preset.name, active_preset.description
    )));
    accent_caption.add_css_class("pane-settings-caption");
    accent_caption.set_halign(Align::Start);

    let mut accent_buttons = Vec::new();
    for (index, preset) in ACCENT_PRESETS.iter().enumerate() {
        let is_selected = settings.theme.active_custom_theme_id.is_none()
            && settings.theme.accent_id == preset.id;
        let button = accent_button(preset, is_selected);
        presets.insert(&button, -1);
        if let Some(child) = presets.child_at_index(index as i32) {
            child.set_visible(preset.curated);
        }
        accent_buttons.push((preset.id, button));
    }
    for (preset_id, button) in &accent_buttons {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let accent_buttons = accent_buttons.clone();
        let accent_caption = accent_caption.clone();
        let preset_id = *preset_id;
        button.connect_clicked(move |_| {
            edit(&draft, &on_change, |next| {
                next.theme.accent_id = preset_id.to_string();
                next.theme.active_custom_theme_id = None;
            });
            for (candidate, btn) in &accent_buttons {
                set_selected(btn, *candidate == preset_id);
            }
            let preset = accent_by_id(preset_id);
            accent_caption.set_text(&format!("{} — {}", preset.name, preset.description));
        });
    }

    let show_all = gtk4::CheckButton::with_label("Show all 50 accents");
    show_all.connect_toggled({
        let presets = presets.clone();
        move |toggle| {
            for (index, preset) in ACCENT_PRESETS.iter().enumerate() {
                if let Some(child) = presets.child_at_index(index as i32) {
                    child.set_visible(preset.curated || toggle.is_active());
                }
            }
        }
    });
    let accent_box = GtkBox::new(Orientation::Vertical, 8);
    accent_box.append(&presets);
    accent_box.append(&accent_caption);
    accent_box.append(&show_all);
    root.append(&section("Accent", accent_box));

    let editor = build_custom_theme_editor(draft, on_change.clone(), accent_buttons);
    root.append(&section("Custom themes", editor));
    let dusk_box = build_dusk_section(draft, on_change);
    root.append(&section("Dusk (forced dark web pages)", dusk_box));
    root
}

fn build_dusk_section(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let box_root = GtkBox::new(Orientation::Vertical, 10);
    box_root.add_css_class("pane-settings-section");

    let settings = draft.borrow().clone();
    let enabled_check = gtk4::CheckButton::with_label("Force dark mode on websites (Dusk)");
    enabled_check.set_active(settings.dusk.enabled);
    {
        let draft = draft.clone();
        let on_change = on_change.clone();
        enabled_check.connect_toggled(move |btn| {
            let active = btn.is_active();
            edit(&draft, &on_change, |next| next.dusk.enabled = active);
        });
    }

    let follow_check =
        gtk4::CheckButton::with_label("Automatically enable Dusk when Pane uses a dark theme");
    follow_check.set_active(settings.dusk.follow_theme);
    {
        let draft = draft.clone();
        let on_change = on_change.clone();
        follow_check.connect_toggled(move |btn| {
            let active = btn.is_active();
            edit(&draft, &on_change, |next| next.dusk.follow_theme = active);
        });
    }

    let caption = Label::new(Some(
        "Dusk gently darkens bright websites while preserving photos and video colors.",
    ));
    caption.add_css_class("pane-settings-caption");
    caption.set_halign(Align::Start);
    caption.set_wrap(true);

    let exclude_row = GtkBox::new(Orientation::Horizontal, 8);
    let exclude_entry = Entry::new();
    exclude_entry.set_placeholder_text(Some("Exclude domain from Dusk (e.g. docs.rs)"));
    exclude_entry.set_hexpand(true);
    let exclude_btn = Button::with_label("Exclude");
    exclude_btn.add_css_class("flat");
    exclude_btn.add_css_class("pane-outlined-action");
    exclude_row.append(&exclude_entry);
    exclude_row.append(&exclude_btn);

    let excluded_list = GtkBox::new(Orientation::Vertical, 6);
    let rebuild_slot: super::RebuildSlot = Rc::new(RefCell::new(None));
    {
        let rebuild_ref = rebuild_slot.clone();
        let excluded_list = excluded_list.clone();
        let draft = draft.clone();
        let on_change = on_change.clone();
        let func: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = excluded_list.first_child() {
                excluded_list.remove(&child);
            }
            let hosts = draft.borrow().dusk.excluded_hosts.clone();
            if hosts.is_empty() {
                let empty = Label::new(Some("No excluded domains."));
                empty.add_css_class("pane-settings-caption");
                empty.set_halign(Align::Start);
                excluded_list.append(&empty);
                return;
            }
            for host in hosts {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let label = Label::new(Some(&host));
                label.set_halign(Align::Start);
                label.set_hexpand(true);
                let remove = Button::with_label("Remove");
                remove.add_css_class("flat");
                remove.add_css_class("pane-settings-danger");
                let draft = draft.clone();
                let on_change = on_change.clone();
                let rebuild_ref = rebuild_ref.clone();
                remove.connect_clicked(move |_| {
                    edit(&draft, &on_change, |next| {
                        next.dusk.excluded_hosts.retain(|h| h != &host);
                    });
                    if let Some(cb) = rebuild_ref.borrow().as_ref() {
                        cb();
                    }
                });
                row.append(&label);
                row.append(&remove);
                excluded_list.append(&row);
            }
        });
        *rebuild_slot.borrow_mut() = Some(func.clone());
        func();
    }

    {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let entry = exclude_entry.clone();
        let rebuild_slot = rebuild_slot.clone();
        let add_exclusion = move || {
            let raw = entry.text().trim().to_ascii_lowercase();
            let host = raw.strip_prefix("www.").unwrap_or(&raw).to_string();
            if host.is_empty() || host.contains('/') || host.contains(char::is_whitespace) {
                return;
            }
            edit(&draft, &on_change, |next| {
                if !next.dusk.excluded_hosts.iter().any(|h| h == &host) {
                    next.dusk.excluded_hosts.push(host);
                }
            });
            entry.set_text("");
            if let Some(cb) = rebuild_slot.borrow().as_ref() {
                cb();
            }
        };
        let add_btn_cb = add_exclusion.clone();
        exclude_btn.connect_clicked(move |_| add_btn_cb());
        exclude_entry.connect_activate(move |_| add_exclusion());
    }

    box_root.append(&enabled_check);
    box_root.append(&follow_check);
    box_root.append(&caption);
    box_root.append(&exclude_row);
    box_root.append(&excluded_list);
    box_root
}

fn build_custom_theme_editor(
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    accent_buttons: Vec<(&'static str, Button)>,
) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 12);
    root.add_css_class("pane-settings-section");

    let name = Entry::new();
    name.set_placeholder_text(Some("Theme name (e.g. Midnight Slate)"));
    let accent = Entry::new();
    accent.set_placeholder_text(Some("Accent #RRGGBB"));
    accent.set_text("#007aff");
    let background = Entry::new();
    background.set_placeholder_text(Some("Window background #RRGGBB"));
    background.set_text("#1c1c1e");
    let surface = Entry::new();
    surface.set_placeholder_text(Some("Card surface #RRGGBB"));
    surface.set_text("#2c2c2e");
    let dark = gtk4::CheckButton::with_label("Dark base");
    dark.set_active(true);

    let status = Label::new(None);
    status.add_css_class("pane-settings-caption");
    status.set_halign(Align::Start);

    let color_row = GtkBox::new(Orientation::Horizontal, 8);
    for (field, name) in [
        (&accent, "Accent"),
        (&background, "Window"),
        (&surface, "Surface"),
    ] {
        field.set_width_chars(9);
        field.set_hexpand(true);
        field.set_tooltip_text(Some(name));
        field.update_property(&[gtk4::accessible::Property::Label(name)]);
    }
    color_row.append(&accent);
    color_row.append(&background);
    color_row.append(&surface);

    let preview_chip = gtk4::DrawingArea::new();
    preview_chip.set_content_width(120);
    preview_chip.set_content_height(32);
    let preview_colors = Rc::new(Cell::new((
        (66_u8, 133_u8, 245_u8),
        (23_u8, 25_u8, 29_u8),
        (34_u8, 37_u8, 42_u8),
    )));
    preview_chip.set_draw_func({
        let preview_colors = preview_colors.clone();
        move |_, context, width, height| {
            let (acc, bg, surf) = preview_colors.get();
            let third = f64::from(width) / 3.0;
            let h = f64::from(height);
            for (idx, (r, g, b)) in [bg, surf, acc].into_iter().enumerate() {
                context.set_source_rgb(
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                );
                context.rectangle(idx as f64 * third, 0.0, third, h);
                let _ = context.fill();
            }
        }
    });
    let update_preview = {
        let accent = accent.clone();
        let background = background.clone();
        let surface = surface.clone();
        let preview_colors = preview_colors.clone();
        let preview_chip = preview_chip.clone();
        Rc::new(move || {
            let current = preview_colors.get();
            let next = (
                parse_hex_rgb(accent.text().as_str()).unwrap_or(current.0),
                parse_hex_rgb(background.text().as_str()).unwrap_or(current.1),
                parse_hex_rgb(surface.text().as_str()).unwrap_or(current.2),
            );
            preview_colors.set(next);
            preview_chip.queue_draw();
        })
    };
    for entry in [&accent, &background, &surface] {
        let update_preview = update_preview.clone();
        entry.connect_changed(move |_| update_preview());
    }

    let create = Button::with_label("Create and Apply Theme");
    create.add_css_class("flat");
    create.add_css_class("pane-outlined-action");
    let editing_id = Rc::new(Cell::new(None::<Uuid>));

    let themes_list = GtkBox::new(Orientation::Vertical, 6);
    let rebuild_themes: super::RebuildSlot = Rc::new(RefCell::new(None));
    {
        let rebuild_ref = rebuild_themes.clone();
        let themes_list = themes_list.clone();
        let draft = draft.clone();
        let on_change = on_change.clone();
        let editing_id = editing_id.clone();
        let create = create.clone();
        let name = name.clone();
        let accent = accent.clone();
        let background = background.clone();
        let surface = surface.clone();
        let dark = dark.clone();
        let status = status.clone();
        let accent_buttons = accent_buttons.clone();

        let func: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = themes_list.first_child() {
                themes_list.remove(&child);
            }
            let snapshot = draft.borrow().clone();
            if snapshot.theme.custom_themes.is_empty() {
                let empty = Label::new(Some("No custom themes saved yet."));
                empty.add_css_class("pane-settings-caption");
                empty.set_halign(Align::Start);
                themes_list.append(&empty);
                return;
            }
            for custom in snapshot.theme.custom_themes {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let swatch = gtk4::DrawingArea::new();
                swatch.set_content_width(16);
                swatch.set_content_height(16);
                let rgb = parse_hex_rgb(&custom.accent_hex).unwrap_or((66, 133, 245));
                swatch.set_draw_func(move |_, ctx, w, h| {
                    ctx.set_source_rgb(
                        f64::from(rgb.0) / 255.0,
                        f64::from(rgb.1) / 255.0,
                        f64::from(rgb.2) / 255.0,
                    );
                    ctx.arc(
                        f64::from(w) / 2.0,
                        f64::from(h) / 2.0,
                        f64::from(w.min(h)) / 2.0,
                        0.0,
                        std::f64::consts::TAU,
                    );
                    let _ = ctx.fill();
                });
                let title = Label::new(Some(&custom.name));
                title.set_hexpand(true);
                title.set_halign(Align::Start);

                let is_active = snapshot.theme.active_custom_theme_id == Some(custom.id);
                let apply = Button::with_label(if is_active { "Applied" } else { "Apply" });
                apply.add_css_class("flat");
                apply.add_css_class("pane-theme-choice");
                set_selected(&apply, is_active);

                let edit_button = Button::with_label("Edit");
                edit_button.add_css_class("flat");
                let delete = Button::with_label("Delete");
                delete.add_css_class("flat");
                delete.add_css_class("pane-settings-action");
                delete.add_css_class("pane-settings-danger");

                let theme_id = custom.id;
                edit_button.connect_clicked({
                    let editing_id = editing_id.clone();
                    let create = create.clone();
                    let name = name.clone();
                    let accent = accent.clone();
                    let background = background.clone();
                    let surface = surface.clone();
                    let dark = dark.clone();
                    let status = status.clone();
                    move |_| {
                        editing_id.set(Some(theme_id));
                        create.set_label("Save Theme");
                        name.set_text(&custom.name);
                        accent.set_text(&custom.accent_hex);
                        background.set_text(&custom.bg_hex);
                        surface.set_text(&custom.surface_hex);
                        dark.set_active(custom.is_dark);
                        status.set_text("Editing custom theme.");
                    }
                });
                apply.connect_clicked({
                    let draft = draft.clone();
                    let on_change = on_change.clone();
                    let rebuild_ref = rebuild_ref.clone();
                    let accent_buttons = accent_buttons.clone();
                    move |_| {
                        edit(&draft, &on_change, |settings| {
                            settings.theme.active_custom_theme_id = Some(theme_id);
                        });
                        for (_, btn) in &accent_buttons {
                            btn.remove_css_class("selected");
                        }
                        if let Some(rebuild) = rebuild_ref.borrow().clone() {
                            rebuild();
                        }
                    }
                });
                delete.connect_clicked({
                    let draft = draft.clone();
                    let on_change = on_change.clone();
                    let rebuild_ref = rebuild_ref.clone();
                    let status = status.clone();
                    move |_| {
                        edit(&draft, &on_change, |settings| {
                            settings
                                .theme
                                .custom_themes
                                .retain(|candidate| candidate.id != theme_id);
                            if settings.theme.active_custom_theme_id == Some(theme_id) {
                                settings.theme.active_custom_theme_id = None;
                            }
                        });
                        status.set_text("Custom theme deleted.");
                        if let Some(rebuild) = rebuild_ref.borrow().clone() {
                            rebuild();
                        }
                    }
                });

                row.append(&swatch);
                row.append(&title);
                row.append(&apply);
                row.append(&edit_button);
                row.append(&delete);
                themes_list.append(&row);
            }
        });
        *rebuild_themes.borrow_mut() = Some(func.clone());
        func();
    }

    create.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let name = name.clone();
        let accent = accent.clone();
        let background = background.clone();
        let surface = surface.clone();
        let dark = dark.clone();
        let status = status.clone();
        let editing_id = editing_id.clone();
        let create = create.clone();
        let rebuild_themes = rebuild_themes.clone();
        let accent_buttons = accent_buttons.clone();
        move |_| {
            let (accent_hex, bg_hex, surface_hex) = (
                accent.text().trim().to_string(),
                background.text().trim().to_string(),
                surface.text().trim().to_string(),
            );
            if name.text().trim().is_empty()
                || parse_hex_rgb(&accent_hex).is_none()
                || parse_hex_rgb(&bg_hex).is_none()
                || parse_hex_rgb(&surface_hex).is_none()
            {
                status.set_text("Enter a theme name and three valid #RRGGBB colors.");
                return;
            }
            let id = editing_id.get().unwrap_or_else(Uuid::new_v4);
            let custom = CustomTheme {
                id,
                name: name.text().trim().to_string(),
                accent_hex,
                bg_hex,
                surface_hex,
                is_dark: dark.is_active(),
            };
            edit(&draft, &on_change, |settings| {
                settings.theme.active_custom_theme_id = Some(custom.id);
                if let Some(existing) = settings
                    .theme
                    .custom_themes
                    .iter_mut()
                    .find(|candidate| candidate.id == custom.id)
                {
                    *existing = custom;
                } else {
                    settings.theme.custom_themes.push(custom);
                }
            });
            for (_, btn) in &accent_buttons {
                btn.remove_css_class("selected");
            }
            editing_id.set(None);
            name.set_text("");
            create.set_label("Create and Apply Theme");
            status.set_text("Custom theme saved and applied.");
            if let Some(rebuild) = rebuild_themes.borrow().clone() {
                rebuild();
            }
        }
    });

    let footer = GtkBox::new(Orientation::Horizontal, 12);
    footer.append(&preview_chip);
    footer.append(&dark);
    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    footer.append(&spacer);
    footer.append(&create);

    root.append(&name);
    root.append(&color_row);
    root.append(&footer);
    root.append(&status);
    root.append(&themes_list);
    root
}

fn accent_button(preset: &AccentPreset, selected: bool) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-accent-choice");
    button.set_halign(Align::Center);
    button.set_valign(Align::Center);
    set_selected(&button, selected);
    button.set_tooltip_text(Some(&format!("{} — {}", preset.name, preset.description)));
    button.update_property(&[gtk4::accessible::Property::Label(preset.name)]);
    let dot = gtk4::DrawingArea::new();
    dot.set_content_width(22);
    dot.set_content_height(22);
    let rgb = preset.rgb;
    dot.set_draw_func(move |_, context, width, height| {
        let (r, g, b) = rgb;
        context.set_source_rgb(
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        );
        context.arc(
            f64::from(width) / 2.0,
            f64::from(height) / 2.0,
            f64::from(width.min(height)) / 2.0,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = context.fill();
    });
    button.set_child(Some(&dot));
    button.set_size_request(36, 36);
    button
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
