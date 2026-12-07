use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FileDialog, Label, Orientation, ScrolledWindow};

use crate::core::settings::{NewTabLayout, SearchEngine, Settings, SidebarSide};
use crate::core::theme_model::{accent_by_id, SurfaceIntensity, ThemeMode, ACCENT_PRESETS};
use crate::ui::icons::icon_image;

pub type Draft = Rc<RefCell<Settings>>;
pub type Change = Rc<dyn Fn(Settings)>;

pub struct BuiltSteps {
    pub pages: Vec<ScrolledWindow>,
    pub refresh_ready: Rc<dyn Fn()>,
}

pub fn build_all_steps(
    draft: &Draft,
    changed: Change,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
) -> BuiltSteps {
    let shield_state = Rc::new(std::cell::Cell::new(shield_enabled));
    let on_shield = {
        let shield_state = shield_state.clone();
        Rc::new(move |enabled: bool| {
            shield_state.set(enabled);
            on_shield_change(enabled);
        }) as Rc<dyn Fn(bool)>
    };

    let (ready_box, refresh_ready) = ready_step(draft, shield_state);
    let pages = vec![
        wrap_scroll(welcome_step(draft, changed.clone())),
        wrap_scroll(appearance_step(draft, changed.clone())),
        wrap_scroll(layout_step(draft, changed.clone())),
        wrap_scroll(search_step(draft, changed.clone())),
        wrap_scroll(privacy_step(draft, changed, shield_enabled, on_shield)),
        wrap_scroll(default_browser_step()),
        wrap_scroll(ready_box),
    ];
    BuiltSteps {
        pages,
        refresh_ready,
    }
}

fn wrap_scroll(child: GtkBox) -> ScrolledWindow {
    ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .child(&child)
        .build()
}

fn welcome_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Welcome to Pane",
        "A calm, fast Linux browser built around Spaces, privacy, and a clean workspace.",
    );
    for (icon, title, body) in [
        (
            "pane-space-home-symbolic",
            "Spaces & Isolated Sessions",
            "Keep work, personal browsing, and projects in their own workspace.",
        ),
        (
            "pane-split-h-symbolic",
            "Split View & Focused New Tab",
            "Compare up to four tabs side-by-side and customize your start page.",
        ),
        (
            "pane-shield-on-symbolic",
            "Built-in Shield & Privacy",
            "Native ad/tracker blocking and sensible privacy defaults out of the box.",
        ),
        (
            "pane-palette-symbolic",
            "Deep Theming",
            "Light, Dark, Pure OLED, 50 accents, and custom palettes that respect your desktop.",
        ),
    ] {
        let card = GtkBox::new(Orientation::Horizontal, 12);
        card.add_css_class("pane-welcome-feature");
        let icon_wrap = GtkBox::new(Orientation::Horizontal, 0);
        icon_wrap.add_css_class("pane-welcome-icon-tile");
        icon_wrap.set_valign(Align::Center);
        icon_wrap.append(&icon_image(icon, 16));
        let text = GtkBox::new(Orientation::Vertical, 2);
        let heading = Label::new(Some(title));
        heading.add_css_class("pane-welcome-feature-title");
        heading.set_halign(Align::Start);
        let description = Label::new(Some(body));
        description.add_css_class("pane-welcome-caption");
        description.set_halign(Align::Start);
        description.set_wrap(true);
        text.append(&heading);
        text.append(&description);
        card.append(&icon_wrap);
        card.append(&text);
        page.append(&card);
    }

    let restore_row = GtkBox::new(Orientation::Horizontal, 8);
    let import = Button::new();
    import.add_css_class("flat");
    import.add_css_class("pane-outlined-action");
    let import_content = GtkBox::new(Orientation::Horizontal, 6);
    import_content.append(&icon_image("pane-restore-symbolic", 14));
    import_content.append(&Label::new(Some("Restore Settings Backup…")));
    import.set_child(Some(&import_content));

    let status = Label::new(None);
    status.add_css_class("pane-welcome-banner");
    status.set_halign(Align::Start);
    status.set_wrap(true);
    status.set_visible(false);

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
                move |result| {
                    if let Ok(file) = result {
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
                        status.set_visible(true);
                        match imported {
                            Ok(settings) => {
                                *draft.borrow_mut() = settings.clone();
                                changed(settings);
                                status.set_text("Settings imported. Continue when ready.");
                            }
                            Err(error) => status.set_text(&format!("Import failed: {error}")),
                        }
                    }
                }
            });
        }
    });
    restore_row.append(&import);
    page.append(&restore_row);
    page.append(&status);
    page
}

fn appearance_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Look & Feel",
        "Pick your color mode, accent, and surface intensity. Changes apply live.",
    );
    let settings = draft.borrow().clone();

    let mode_row = GtkBox::new(Orientation::Horizontal, 8);
    let mut mode_buttons = Vec::new();
    for (name, icon, value) in [
        ("System", "pane-monitor-symbolic", ThemeMode::System),
        ("Light", "pane-sun-symbolic", ThemeMode::Light),
        ("Dark", "pane-moon-symbolic", ThemeMode::Dark),
    ] {
        let button = icon_choice_button(icon, name, settings.theme.mode == value);
        mode_buttons.push((value, button.clone()));
        mode_row.append(&button);
    }
    for (value, button) in &mode_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let mode_buttons = mode_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| {
                s.theme.mode = value;
                s.theme.active_custom_theme_id = None;
            });
            for (candidate, btn) in &mode_buttons {
                set_selected(btn, *candidate == value);
            }
        });
    }
    page.append(&caption("Theme mode"));
    page.append(&mode_row);

    let accents = gtk4::FlowBox::new();
    accents.set_selection_mode(gtk4::SelectionMode::None);
    accents.set_max_children_per_line(8);
    accents.set_min_children_per_line(4);
    accents.set_homogeneous(true);
    accents.set_row_spacing(8);
    accents.set_column_spacing(8);

    let accent_caption = Label::new(Some(&accent_caption_text(&settings.theme.accent_id)));
    accent_caption.add_css_class("pane-welcome-caption");
    accent_caption.set_halign(Align::Start);

    let mut accent_buttons = Vec::new();
    for (index, preset) in ACCENT_PRESETS.iter().enumerate() {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("pane-accent-choice");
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
        button.set_size_request(32, 32);
        set_selected(&button, settings.theme.accent_id == preset.id);
        accents.insert(&button, -1);
        if let Some(child) = accents.child_at_index(index as i32) {
            child.set_visible(preset.curated);
        }
        accent_buttons.push((preset.id, button));
    }
    for (preset_id, button) in &accent_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let accent_buttons = accent_buttons.clone();
        let accent_caption = accent_caption.clone();
        let preset_id = *preset_id;
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| {
                s.theme.accent_id = preset_id.to_string();
                s.theme.active_custom_theme_id = None;
            });
            for (candidate, btn) in &accent_buttons {
                set_selected(btn, *candidate == preset_id);
            }
            accent_caption.set_text(&accent_caption_text(preset_id));
        });
    }

    let show_all = gtk4::CheckButton::with_label("Show all 50 accents");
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
    page.append(&accent_caption);
    page.append(&show_all);

    let surfaces = GtkBox::new(Orientation::Horizontal, 8);
    let mut surface_buttons = Vec::new();
    for (name, value) in [
        ("No Tint", SurfaceIntensity::NoTint),
        ("Soft Tint", SurfaceIntensity::SoftTint),
        ("Strong Tint", SurfaceIntensity::StrongTint),
        ("Pure OLED", SurfaceIntensity::PureOled),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.theme.surface_intensity == value);
        surface_buttons.push((value, button.clone()));
        surfaces.append(&button);
    }
    for (value, button) in &surface_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let surface_buttons = surface_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| s.theme.surface_intensity = value);
            for (candidate, btn) in &surface_buttons {
                set_selected(btn, *candidate == value);
            }
        });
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
    let mut side_buttons = Vec::new();
    for (name, value) in [
        ("Left sidebar", SidebarSide::Left),
        ("Right sidebar", SidebarSide::Right),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.sidebar_side == value);
        side_buttons.push((value, button.clone()));
        side.append(&button);
    }
    for (value, button) in &side_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let side_buttons = side_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| s.sidebar_side = value);
            for (candidate, btn) in &side_buttons {
                set_selected(btn, *candidate == value);
            }
        });
    }
    page.append(&caption("Sidebar position"));
    page.append(&side);

    let layouts = GtkBox::new(Orientation::Horizontal, 8);
    let mut layout_buttons = Vec::new();
    for (name, value) in [
        ("Balanced", NewTabLayout::Balanced),
        ("Minimal", NewTabLayout::Minimal),
        ("Focused", NewTabLayout::Focused),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.new_tab.layout == value);
        layout_buttons.push((value, button.clone()));
        layouts.append(&button);
    }
    for (value, button) in &layout_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let layout_buttons = layout_buttons.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| s.new_tab.layout = value);
            for (candidate, btn) in &layout_buttons {
                set_selected(btn, *candidate == value);
            }
        });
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
        "Choose a default search engine or provide a custom URL template containing %s.",
    );
    let settings = draft.borrow().clone();
    let presets = GtkBox::new(Orientation::Vertical, 6);
    let mut preset_buttons = Vec::new();
    for engine in SearchEngine::all_presets() {
        let button = Button::with_label(engine.display_name());
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        set_selected(&button, settings.search_engine == engine);
        preset_buttons.push((engine.clone(), button.clone()));
        presets.append(&button);
    }
    for (engine, button) in &preset_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let preset_buttons = preset_buttons.clone();
        let engine = engine.clone();
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| s.search_engine = engine.clone());
            for (candidate, btn) in &preset_buttons {
                set_selected(btn, *candidate == engine);
            }
        });
    }
    page.append(&presets);

    page.append(&caption("Custom search URL"));
    let custom = Entry::new();
    custom.set_placeholder_text(Some("https://search.example/?q=%s"));
    custom.set_text(&settings.custom_search_template);
    let error = Label::new(None);
    error.add_css_class("pane-welcome-caption");
    error.set_halign(Align::Start);
    custom.connect_changed({
        let draft = draft.clone();
        let changed = changed.clone();
        let error = error.clone();
        let preset_buttons = preset_buttons.clone();
        move |entry| {
            let template = entry.text().to_string();
            if template.contains("%s") {
                update(&draft, &changed, |s| {
                    s.custom_search_template = template.clone();
                    s.search_engine = SearchEngine::Custom(template);
                });
                for (_, btn) in &preset_buttons {
                    btn.remove_css_class("selected");
                }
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
        "Choose the protections Pane uses by default. You can refine any of these in Settings.",
    );
    let settings = draft.borrow().clone();
    for (title, subtitle, active, key) in [
        (
            "Global Shield",
            "Block known ad and tracker domains natively in WebKit.",
            shield_enabled,
            0_u8,
        ),
        (
            "Block third-party cookies",
            "Prevent cross-site cookie tracking across domains.",
            settings.privacy.block_third_party_cookies,
            1,
        ),
        (
            "Strip tracking parameters",
            "Remove utm_* and referral click IDs from links (enforced in Phase 2).",
            settings.privacy.strip_tracking_params,
            2,
        ),
        (
            "HTTPS-Only mode",
            "Prefer encrypted connections and warn before plain HTTP (enforced in Phase 2).",
            settings.privacy.https_only,
            3,
        ),
        (
            "Global Privacy Control & Do Not Track",
            "Signal your opt-out preference to websites.",
            settings.privacy.global_privacy_control,
            4,
        ),
        (
            "WebRTC IP leak guard",
            "Disable WebRTC peer connections by default to keep local IPs private.",
            settings.privacy.webrtc_protection,
            5,
        ),
        (
            "Clear browsing data on exit",
            "Wipe session traces automatically when closing Pane (enforced in Phase 2).",
            settings.privacy.clear_on_exit,
            6,
        ),
    ] {
        let card = GtkBox::new(Orientation::Vertical, 2);
        card.add_css_class("pane-welcome-feature");
        let toggle = gtk4::CheckButton::with_label(title);
        toggle.set_active(active);
        let desc = Label::new(Some(subtitle));
        desc.add_css_class("pane-welcome-caption");
        desc.set_halign(Align::Start);
        desc.set_wrap(true);
        desc.set_margin_start(24);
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
        card.append(&toggle);
        card.append(&desc);
        page.append(&card);
    }
    page
}

fn default_browser_step() -> GtkBox {
    let page = page(
        "Default Browser",
        "Pane uses Linux's XDG default application settings. You can change this anytime.",
    );
    let status = Label::new(Some(&default_browser_status()));
    status.add_css_class("pane-welcome-banner");
    status.set_halign(Align::Start);
    status.set_wrap(true);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let set_default = Button::new();
    set_default.add_css_class("flat");
    set_default.add_css_class("pane-outlined-action");
    let content = GtkBox::new(Orientation::Horizontal, 6);
    content.append(&icon_image("pane-external-link-symbolic", 14));
    content.append(&Label::new(Some("Set Pane as Default")));
    set_default.set_child(Some(&content));
    set_default.connect_clicked({
        let status = status.clone();
        move |_| {
            let result = Command::new("xdg-settings")
                .args(["set", "default-web-browser", "pane.desktop"])
                .output();
            status.set_text(&match result {
                Ok(output) if output.status.success() => {
                    "Pane is now your default browser.".to_string()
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
        move |_| {
            status.set_text("Skipped — you can set your default browser later in system settings.")
        }
    });
    actions.append(&set_default);
    actions.append(&not_now);
    page.append(&status);
    page.append(&actions);
    page
}

fn ready_step(draft: &Draft, shield_state: Rc<std::cell::Cell<bool>>) -> (GtkBox, Rc<dyn Fn()>) {
    let page = page(
        "You're All Set",
        "Your preferences are saved. Start browsing whenever you're ready.",
    );
    let summary = GtkBox::new(Orientation::Vertical, 8);
    page.append(&summary);

    let refresh = {
        let draft = draft.clone();
        let summary = summary.clone();
        Rc::new(move || {
            while let Some(child) = summary.first_child() {
                summary.remove(&child);
            }
            let settings = draft.borrow().clone();
            let mode = match settings.theme.mode {
                ThemeMode::System => "System",
                ThemeMode::Light => "Light",
                ThemeMode::Dark => "Dark",
            };
            let intensity = match settings.theme.surface_intensity {
                SurfaceIntensity::NoTint => "No Tint",
                SurfaceIntensity::SoftTint => "Soft Tint",
                SurfaceIntensity::StrongTint => "Strong Tint",
                SurfaceIntensity::PureOled => "Pure OLED",
            };
            let side = match settings.sidebar_side {
                SidebarSide::Left => "Left",
                SidebarSide::Right => "Right",
            };
            let layout = match settings.new_tab.layout {
                NewTabLayout::Balanced => "Balanced",
                NewTabLayout::Minimal => "Minimal",
                NewTabLayout::Focused => "Focused",
            };
            let accent = accent_by_id(&settings.theme.accent_id).name;
            let shield_label = if shield_state.get() { "On" } else { "Off" };

            for (icon, text) in [
                (
                    "pane-palette-symbolic",
                    format!("Theme: {mode} · {accent} · {intensity}"),
                ),
                (
                    "pane-layout-symbolic",
                    format!("Workspace: {side} sidebar · {layout} New Tab"),
                ),
                (
                    "pane-search-symbolic",
                    format!("Search Engine: {}", settings.search_engine.display_name()),
                ),
                (
                    "pane-shield-on-symbolic",
                    format!(
                        "Shield: {shield_label} · 3rd-party cookies {}",
                        if settings.privacy.block_third_party_cookies {
                            "blocked"
                        } else {
                            "allowed"
                        }
                    ),
                ),
            ] {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                row.add_css_class("pane-welcome-banner");
                row.append(&icon_image(icon, 14));
                let badge = Label::new(Some(&text));
                badge.set_halign(Align::Start);
                badge.set_wrap(true);
                row.append(&badge);
                summary.append(&row);
            }
        }) as Rc<dyn Fn()>
    };
    refresh();
    (page, refresh)
}

fn accent_caption_text(id: &str) -> String {
    let preset = accent_by_id(id);
    format!("{} — {}", preset.name, preset.description)
}

fn icon_choice_button(icon: &str, label: &str, selected: bool) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-theme-choice");
    set_selected(&button, selected);
    let content = GtkBox::new(Orientation::Horizontal, 6);
    content.set_halign(Align::Center);
    content.append(&icon_image(icon, 14));
    content.append(&Label::new(Some(label)));
    button.set_child(Some(&content));
    button
}

fn set_selected(button: &Button, selected: bool) {
    if selected {
        button.add_css_class("selected");
    } else {
        button.remove_css_class("selected");
    }
}

fn default_browser_status() -> String {
    match Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .output()
    {
        Ok(output) if output.status.success() => {
            let current = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if current == "pane.desktop" {
                "Pane is already your default browser.".to_string()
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
