use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FlowBox, Label, Orientation};
use uuid::Uuid;

use crate::core::settings::Settings;
use crate::core::theme_model::{
    parse_hex_rgb, AccentPreset, CustomTheme, SurfaceIntensity, ThemeMode, ACCENT_PRESETS,
};

use super::{edit, SettingsDraft};

pub(super) fn build(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    let settings = draft.borrow().clone();
    let mode = GtkBox::new(Orientation::Horizontal, 8);
    for (label, value, icon) in [
        ("System", ThemeMode::System, "pane-monitor-symbolic"),
        ("Light", ThemeMode::Light, "pane-sun-symbolic"),
        ("Dark", ThemeMode::Dark, "pane-moon-symbolic"),
    ] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.theme.mode == value {
            button.add_css_class("selected");
        }
        button.set_tooltip_text(Some(icon));
        let selected_button = button.clone();
        button.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            let buttons = mode.clone();
            let selected_button = selected_button.clone();
            move |_| {
                edit(&draft, &on_change, |next| {
                    next.theme.mode = value;
                    next.theme.active_custom_theme_id = None;
                });
                let mut child = buttons.first_child();
                while let Some(widget) = child {
                    let next = widget.next_sibling();
                    if let Ok(button) = widget.downcast::<Button>() {
                        button.remove_css_class("selected");
                    }
                    child = next;
                }
                selected_button.add_css_class("selected");
            }
        });
        mode.append(&button);
    }
    root.append(&section("Theme mode", mode));

    let intensity = GtkBox::new(Orientation::Horizontal, 8);
    for (label, value) in [
        ("No Tint", SurfaceIntensity::NoTint),
        ("Soft Tint", SurfaceIntensity::SoftTint),
        ("Strong Tint", SurfaceIntensity::StrongTint),
        ("Pure OLED", SurfaceIntensity::PureOled),
    ] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.theme.surface_intensity == value {
            button.add_css_class("selected");
        }
        let selected_button = button.clone();
        let buttons = intensity.clone();
        button.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            let selected_button = selected_button.clone();
            let buttons = buttons.clone();
            move |_| {
                edit(&draft, &on_change, |next| {
                    next.theme.surface_intensity = value
                });
                let mut child = buttons.first_child();
                while let Some(widget) = child {
                    let next = widget.next_sibling();
                    if let Ok(button) = widget.downcast::<Button>() {
                        button.remove_css_class("selected");
                    }
                    child = next;
                }
                selected_button.add_css_class("selected");
            }
        });
        intensity.append(&button);
    }
    root.append(&section("Surface intensity", intensity));

    let presets = FlowBox::new();
    presets.set_selection_mode(gtk4::SelectionMode::None);
    presets.set_max_children_per_line(8);
    presets.set_row_spacing(8);
    presets.set_column_spacing(8);
    let show_all = gtk4::CheckButton::with_label("Show all 50 accents");
    for preset in ACCENT_PRESETS {
        let button = accent_button(preset, settings.theme.accent_id == preset.id);
        button.set_visible(preset.curated);
        let selected_button = button.clone();
        button.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            let presets = presets.clone();
            let selected_button = selected_button.clone();
            let id = preset.id.to_string();
            move |_| {
                edit(&draft, &on_change, |next| {
                    next.theme.accent_id = id.clone();
                    next.theme.active_custom_theme_id = None;
                });
                for index in 0..ACCENT_PRESETS.len() {
                    if let Some(child) = presets.child_at_index(index as i32) {
                        if let Some(button) = child.child() {
                            button.remove_css_class("selected");
                        }
                    }
                }
                selected_button.add_css_class("selected");
            }
        });
        presets.insert(&button, -1);
    }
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
    accent_box.append(&show_all);
    root.append(&section("Accent", accent_box));

    let editor = build_custom_theme_editor(draft, on_change);
    root.append(&section("Custom themes", editor));
    root
}

fn build_custom_theme_editor(draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) -> GtkBox {
    let settings = draft.borrow().clone();
    let root = GtkBox::new(Orientation::Vertical, 8);
    root.add_css_class("pane-settings-section");
    let name = Entry::new();
    name.set_placeholder_text(Some("Theme name"));
    let accent = Entry::new();
    accent.set_placeholder_text(Some("Accent #RRGGBB"));
    accent.set_text("#4285f5");
    let background = Entry::new();
    background.set_placeholder_text(Some("Window background #RRGGBB"));
    background.set_text("#17191d");
    let surface = Entry::new();
    surface.set_placeholder_text(Some("Card surface #RRGGBB"));
    surface.set_text("#22252a");
    let dark = gtk4::CheckButton::with_label("Dark theme");
    dark.set_active(true);
    let status = Label::new(Some(""));
    status.add_css_class("pane-settings-caption");
    status.set_halign(Align::Start);
    for widget in [
        name.clone().upcast::<gtk4::Widget>(),
        accent.clone().upcast(),
        background.clone().upcast(),
        surface.clone().upcast(),
        dark.clone().upcast(),
    ] {
        root.append(&widget);
    }

    let preview = GtkBox::new(Orientation::Horizontal, 8);
    preview.add_css_class("pane-theme-preview-window");
    let preview_chip = gtk4::DrawingArea::new();
    preview_chip.set_content_width(80);
    preview_chip.set_content_height(40);
    let preview_rgb = std::rc::Rc::new(std::cell::Cell::new((66_u8, 133_u8, 245_u8)));
    preview_chip.set_draw_func({
        let preview_rgb = preview_rgb.clone();
        move |_, context, width, height| {
            let (r, g, b) = preview_rgb.get();
            context.set_source_rgb(
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
            );
            context.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
            let _ = context.fill();
        }
    });
    preview.append(&preview_chip);
    root.append(&preview);
    accent.connect_changed({
        let preview = preview.clone();
        let preview_rgb = preview_rgb.clone();
        let preview_chip = preview_chip.clone();
        move |entry| {
            if let Some((r, g, b)) = parse_hex_rgb(entry.text().as_str()) {
                preview_rgb.set((r, g, b));
                preview_chip.queue_draw();
                preview.set_tooltip_text(Some(&format!("rgb({r}, {g}, {b})")));
            }
        }
    });

    let create = Button::with_label("Create and Apply Theme");
    create.add_css_class("flat");
    create.add_css_class("pane-settings-action");
    let editing_id = std::rc::Rc::new(std::cell::Cell::new(None::<Uuid>));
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
        move |_| {
            let (accent_hex, bg_hex, surface_hex) = (
                accent.text().to_string(),
                background.text().to_string(),
                surface.text().to_string(),
            );
            if name.text().trim().is_empty()
                || parse_hex_rgb(&accent_hex).is_none()
                || parse_hex_rgb(&bg_hex).is_none()
                || parse_hex_rgb(&surface_hex).is_none()
            {
                status.set_text("Enter a name and three valid #RRGGBB colors.");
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
            editing_id.set(None);
            create.set_label("Create and Apply Theme");
            status.set_text("Custom theme created and applied.");
        }
    });
    root.append(&create);

    for custom in settings.theme.custom_themes {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let title = Label::new(Some(&custom.name));
        title.set_hexpand(true);
        title.set_halign(Align::Start);
        let apply = Button::with_label(
            if settings.theme.active_custom_theme_id == Some(custom.id) {
                "Applied"
            } else {
                "Apply"
            },
        );
        apply.add_css_class("flat");
        let edit_button = Button::with_label("Edit");
        edit_button.add_css_class("flat");
        let delete = Button::with_label("Delete");
        delete.add_css_class("flat");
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
            move |_| {
                edit(&draft, &on_change, |settings| {
                    settings.theme.active_custom_theme_id = Some(theme_id)
                })
            }
        });
        delete.connect_clicked({
            let draft = draft.clone();
            let on_change = on_change.clone();
            move |_| {
                edit(&draft, &on_change, |settings| {
                    settings
                        .theme
                        .custom_themes
                        .retain(|candidate| candidate.id != theme_id);
                    if settings.theme.active_custom_theme_id == Some(theme_id) {
                        settings.theme.active_custom_theme_id = None;
                    }
                })
            }
        });
        row.append(&title);
        row.append(&apply);
        row.append(&edit_button);
        row.append(&delete);
        root.append(&row);
    }
    root.append(&status);
    root
}

fn accent_button(preset: &AccentPreset, selected: bool) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-accent-choice");
    if selected {
        button.add_css_class("selected");
    }
    button.set_tooltip_text(Some(preset.name));
    button.update_property(&[gtk4::accessible::Property::Label(preset.name)]);
    let dot = gtk4::DrawingArea::new();
    dot.set_content_width(20);
    dot.set_content_height(20);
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
    button.set_size_request(32, 32);
    button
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
