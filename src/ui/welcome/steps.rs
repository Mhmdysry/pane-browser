use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FileDialog, Label, Orientation};

use crate::core::settings::{NewTabLayout, SearchEngine, Settings, SidebarSide};
use crate::core::theme_model::{SurfaceIntensity, ThemeMode, ACCENT_PRESETS};

pub type Draft = Rc<RefCell<Settings>>;
pub type Change = Rc<dyn Fn(Settings)>;

pub fn build_step(
    index: usize,
    draft: &Draft,
    changed: Change,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
) -> GtkBox {
    match index {
        0 => welcome_step(draft, changed),
        1 => appearance_step(draft, changed),
        2 => layout_step(draft, changed),
        3 => search_step(draft, changed),
        4 => privacy_step(draft, changed, shield_enabled, on_shield_change),
        5 => default_browser_step(),
        _ => ready_step(draft),
    }
}

fn welcome_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Welcome to Pane",
        "A quieter browser built around Spaces, privacy, and a focused workspace.",
    );
    for (title, body) in [
        (
            "Spaces",
            "Keep work, personal browsing, and projects in their own place.",
        ),
        ("Focus", "Use a clean new tab and flexible split views."),
        (
            "Privacy",
            "A practical Shield and controls that stay easy to reach.",
        ),
        (
            "Your browser",
            "Choose the details that make Pane feel like yours.",
        ),
    ] {
        let row = GtkBox::new(Orientation::Vertical, 4);
        row.append(&Label::new(Some(title)));
        let description = Label::new(Some(body));
        description.add_css_class("pane-welcome-caption");
        description.set_halign(Align::Start);
        row.append(&description);
        page.append(&row);
    }
    let import = Button::with_label("Import Settings Backup…");
    import.add_css_class("flat");
    import.add_css_class("pane-welcome-action");
    let status = Label::new(Some(""));
    status.add_css_class("pane-welcome-banner");
    import.connect_clicked({
        let draft = draft.clone();
        let changed = changed.clone();
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            dialog.open(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let draft = draft.clone();
                let changed = changed.clone();
                let status = status.clone();
                move |result| match result {
                    Ok(file) => {
                        let imported = file
                            .path()
                            .ok_or_else(|| "Choose a local JSON file".to_string())
                            .and_then(|path| {
                                std::fs::read_to_string(path).map_err(|error| error.to_string())
                            })
                            .and_then(|json| {
                                Settings::import_settings_json(&json)
                                    .map_err(|error| error.to_string())
                            });
                        match imported {
                            Ok(settings) => {
                                *draft.borrow_mut() = settings.clone();
                                changed(settings);
                                status.set_text("Settings imported. Continue when ready.");
                            }
                            Err(error) => status.set_text(&format!("Import failed: {error}")),
                        }
                    }
                    Err(error) => status.set_text(&format!("Import cancelled: {error}")),
                }
            });
        }
    });
    page.append(&import);
    page.append(&status);
    page
}

fn appearance_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Look & Feel",
        "Set a global theme, then choose a surface and accent.",
    );
    let settings = draft.borrow().clone();
    let mode_row = GtkBox::new(Orientation::Horizontal, 8);
    for (name, value) in [
        ("System", ThemeMode::System),
        ("Light", ThemeMode::Light),
        ("Dark", ThemeMode::Dark),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.theme.mode == value {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let changed = changed.clone();
            move |_| {
                update(&draft, &changed, |s| {
                    s.theme.mode = value;
                    s.theme.active_custom_theme_id = None;
                })
            }
        });
        mode_row.append(&button);
    }
    page.append(&caption("Theme mode"));
    page.append(&mode_row);
    let accents = gtk4::FlowBox::new();
    accents.set_selection_mode(gtk4::SelectionMode::None);
    accents.set_max_children_per_line(8);
    accents.set_row_spacing(8);
    accents.set_column_spacing(8);
    let show_all = gtk4::CheckButton::with_label("Show all 50 accents");
    for preset in ACCENT_PRESETS {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("pane-accent-choice");
        button.set_tooltip_text(Some(preset.description));
        button.update_property(&[gtk4::accessible::Property::Label(preset.name)]);
        let dot = gtk4::DrawingArea::new();
        dot.set_content_width(20);
        dot.set_content_height(20);
        dot.set_draw_func(move |_, context, width, height| {
            let (r, g, b) = preset.rgb;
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
        button.set_visible(preset.curated);
        if settings.theme.accent_id == preset.id {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let changed = changed.clone();
            let id = preset.id.to_string();
            move |_| {
                update(&draft, &changed, |s| {
                    s.theme.accent_id = id.clone();
                    s.theme.active_custom_theme_id = None;
                })
            }
        });
        accents.insert(&button, -1);
    }
    show_all.connect_toggled({
        let accents = accents.clone();
        move |toggle| {
            for (index, preset) in ACCENT_PRESETS.iter().enumerate() {
                if let Some(child) = accents.child_at_index(index as i32) {
                    child.set_visible(preset.curated || toggle.is_active());
                }
            }
        }
    });
    page.append(&caption("Accent"));
    page.append(&accents);
    page.append(&show_all);
    let surfaces = GtkBox::new(Orientation::Horizontal, 8);
    for (name, value) in [
        ("No Tint", SurfaceIntensity::NoTint),
        ("Soft Tint", SurfaceIntensity::SoftTint),
        ("Strong Tint", SurfaceIntensity::StrongTint),
        ("Pure OLED", SurfaceIntensity::PureOled),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.theme.surface_intensity == value {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let changed = changed.clone();
            move |_| update(&draft, &changed, |s| s.theme.surface_intensity = value)
        });
        surfaces.append(&button);
    }
    page.append(&caption("Surface intensity"));
    page.append(&surfaces);
    page
}

fn layout_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Layout & Workspace",
        "Place the sidebar where it works best and tune your New Tab page.",
    );
    let settings = draft.borrow().clone();
    let side = GtkBox::new(Orientation::Horizontal, 8);
    for (name, value) in [
        ("Left sidebar", SidebarSide::Left),
        ("Right sidebar", SidebarSide::Right),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.sidebar_side == value {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let changed = changed.clone();
            move |_| update(&draft, &changed, |s| s.sidebar_side = value)
        });
        side.append(&button);
    }
    page.append(&side);
    let layouts = GtkBox::new(Orientation::Horizontal, 8);
    for (name, value) in [
        ("Balanced", NewTabLayout::Balanced),
        ("Minimal", NewTabLayout::Minimal),
        ("Focused", NewTabLayout::Focused),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        button.connect_clicked({
            let draft = draft.clone();
            let changed = changed.clone();
            move |_| update(&draft, &changed, |s| s.new_tab.layout = value)
        });
        layouts.append(&button);
    }
    page.append(&caption("New Tab style"));
    page.append(&layouts);
    let compact = gtk4::CheckButton::with_label("Use Compact HeaderBar");
    compact.set_active(settings.toolbar.compact_header);
    compact.connect_toggled({
        let draft = draft.clone();
        let changed = changed.clone();
        move |button| {
            let active = button.is_active();
            update(&draft, &changed, |s| s.toolbar.compact_header = active)
        }
    });
    page.append(&compact);
    page
}

fn search_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Search Engine",
        "Choose a preset or provide a custom URL template containing %s.",
    );
    let settings = draft.borrow().clone();
    for engine in SearchEngine::all_presets() {
        let button = Button::with_label(engine.display_name());
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        if settings.search_engine == engine {
            button.add_css_class("selected");
        }
        button.connect_clicked({
            let draft = draft.clone();
            let changed = changed.clone();
            move |_| update(&draft, &changed, |s| s.search_engine = engine.clone())
        });
        page.append(&button);
    }
    let custom = Entry::new();
    custom.set_placeholder_text(Some("https://search.example/?q=%s"));
    custom.set_text(&settings.custom_search_template);
    let error = Label::new(Some(""));
    error.add_css_class("pane-welcome-caption");
    custom.connect_changed({
        let draft = draft.clone();
        let changed = changed.clone();
        let error = error.clone();
        move |entry| {
            let template = entry.text().to_string();
            if template.contains("%s") {
                update(&draft, &changed, |s| {
                    s.custom_search_template = template.clone();
                    s.search_engine = SearchEngine::Custom(template);
                });
                error.set_text("");
            } else {
                error.set_text("Template must include %s.");
            }
        }
    });
    page.append(&custom);
    page.append(&error);
    page
}

fn privacy_step(
    draft: &Draft,
    changed: Change,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
) -> GtkBox {
    let page = page(
        "Privacy & Security",
        "Set the protections Pane should use by default.",
    );
    let settings = draft.borrow().clone();
    for (title, active, key) in [
        ("Global Shield", shield_enabled, 0_u8),
        (
            "Block third-party cookies",
            settings.privacy.block_third_party_cookies,
            1,
        ),
        (
            "Strip tracking parameters",
            settings.privacy.strip_tracking_params,
            2,
        ),
        ("HTTPS-only mode", settings.privacy.https_only, 3),
        (
            "Global Privacy Control and Do Not Track",
            settings.privacy.global_privacy_control,
            4,
        ),
        ("WebRTC Guard", settings.privacy.webrtc_protection, 5),
        (
            "Clear browsing data on exit",
            settings.privacy.clear_on_exit,
            6,
        ),
    ] {
        let toggle = gtk4::CheckButton::with_label(title);
        toggle.set_active(active);
        toggle.connect_toggled({
            let draft = draft.clone();
            let changed = changed.clone();
            let on_shield_change = on_shield_change.clone();
            move |toggle| {
                let active = toggle.is_active();
                if key == 0 {
                    on_shield_change(active);
                }
                update(&draft, &changed, |s| match key {
                    1 => s.privacy.block_third_party_cookies = active,
                    2 => s.privacy.strip_tracking_params = active,
                    3 => s.privacy.https_only = active,
                    4 => {
                        s.privacy.global_privacy_control = active;
                        s.privacy.do_not_track = active;
                    }
                    5 => s.privacy.webrtc_protection = active,
                    6 => s.privacy.clear_on_exit = active,
                    _ => {}
                });
            }
        });
        page.append(&toggle);
    }
    page
}

fn default_browser_step() -> GtkBox {
    let page = page(
        "Default Browser",
        "Pane uses Linux's XDG default application settings. This can be changed later.",
    );
    let status = Label::new(Some(&default_browser_status()));
    status.add_css_class("pane-welcome-banner");
    let set_default = Button::with_label("Set Pane as Default");
    set_default.add_css_class("flat");
    set_default.add_css_class("pane-welcome-action");
    set_default.connect_clicked({
        let status = status.clone();
        move |_| {
            let result = Command::new("xdg-settings")
                .args(["set", "default-web-browser", "pane.desktop"])
                .output();
            status.set_text(&match result {
                Ok(output) if output.status.success() => {
                    "Pane is now the default browser.".to_string()
                }
                Ok(output) => format!(
                    "Could not set default browser: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
                Err(error) => format!("xdg-settings unavailable: {error}"),
            });
        }
    });
    let not_now = Button::with_label("Not now");
    not_now.add_css_class("flat");
    not_now.connect_clicked({
        let status = status.clone();
        move |_| status.set_text("You can choose a default browser later in system settings.")
    });
    page.append(&status);
    page.append(&set_default);
    page.append(&not_now);
    page
}

fn ready_step(draft: &Draft) -> GtkBox {
    let settings = draft.borrow().clone();
    let page = page(
        "Ready",
        "Your preferences are saved. Start browsing whenever you are ready.",
    );
    for text in [
        format!("Theme: {:?}", settings.theme.mode),
        format!("Accent: {}", settings.theme.accent_id),
        format!("Search: {}", settings.search_engine.display_name()),
        format!("Sidebar: {:?}", settings.sidebar_side),
        format!("New Tab: {:?}", settings.new_tab.layout),
    ] {
        let badge = Label::new(Some(&text));
        badge.add_css_class("pane-welcome-banner");
        badge.set_halign(Align::Start);
        page.append(&badge);
    }
    page
}

fn default_browser_status() -> String {
    match Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .output()
    {
        Ok(output) if output.status.success() => {
            let current = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if current == "pane.desktop" {
                "Pane is already the default browser.".to_string()
            } else {
                format!(
                    "Current default: {}",
                    if current.is_empty() {
                        "unknown"
                    } else {
                        &current
                    }
                )
            }
        }
        Ok(_) => "Could not query the current default browser.".to_string(),
        Err(error) => format!("xdg-settings unavailable: {error}"),
    }
}

fn update(draft: &Draft, changed: &Change, apply: impl FnOnce(&mut Settings)) {
    let snapshot = {
        let mut settings = draft.borrow_mut();
        apply(&mut settings);
        settings.clone()
    };
    changed(snapshot);
}

fn page(title: &str, description: &str) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    root.add_css_class("pane-welcome-page");
    root.add_css_class("pane-welcome-content");
    let heading = Label::new(Some(title));
    heading.add_css_class("pane-welcome-title");
    heading.set_halign(Align::Start);
    let caption = Label::new(Some(description));
    caption.add_css_class("pane-welcome-caption");
    caption.set_halign(Align::Start);
    caption.set_wrap(true);
    root.append(&heading);
    root.append(&caption);
    root
}

fn caption(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("pane-section-label");
    label.set_halign(Align::Start);
    label
}
