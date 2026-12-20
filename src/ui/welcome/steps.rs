use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, FileDialog, Grid, Label, Orientation, ScrolledWindow,
};

use crate::core::settings::{NewTabLayout, SearchEngine, Settings, SidebarSide};
use crate::core::theme_model::{accent_by_id, SurfaceIntensity, ThemeMode, ACCENT_PRESETS};
use crate::ui::icons::icon_image;

pub type Draft = Rc<RefCell<Settings>>;
pub type Change = Rc<dyn Fn(Settings)>;
pub type BackupImport = Rc<dyn Fn(String, PathBuf) -> Result<Settings, String>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DefaultBrowserChoice {
    Unset,
    DefaultSet,
    Skipped,
}

pub struct BuiltSteps {
    pub pages: Vec<ScrolledWindow>,
    pub refresh_ready: Rc<dyn Fn()>,
}

pub fn build_all_steps(
    draft: &Draft,
    changed: Change,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
    on_advance: Rc<dyn Fn()>,
    on_backup_import: BackupImport,
) -> BuiltSteps {
    let shield_state = Rc::new(Cell::new(shield_enabled));
    let on_shield = {
        let shield_state = shield_state.clone();
        Rc::new(move |enabled: bool| {
            shield_state.set(enabled);
            on_shield_change(enabled);
        }) as Rc<dyn Fn(bool)>
    };
    let default_choice = Rc::new(Cell::new(DefaultBrowserChoice::Unset));

    let (ready_box, refresh_ready) = ready_step(draft, shield_state, default_choice.clone());
    let pages = vec![
        wrap_scroll(welcome_step(draft, changed.clone(), on_backup_import)),
        wrap_scroll(appearance_step(draft, changed.clone())),
        wrap_scroll(layout_step(draft, changed.clone())),
        wrap_scroll(search_step(draft, changed.clone())),
        wrap_scroll(privacy_step(draft, changed, shield_enabled, on_shield)),
        wrap_scroll(default_browser_step(default_choice, on_advance)),
        wrap_scroll(ready_box),
    ];
    BuiltSteps {
        pages,
        refresh_ready,
    }
}

fn wrap_scroll(child: GtkBox) -> ScrolledWindow {
    let width = if child.has_css_class("pane-welcome-shell") {
        840
    } else {
        636
    };
    child.set_valign(Align::Center);
    ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .child(&crate::ui::clamp::centered(&child, width))
        .build()
}

fn welcome_step(draft: &Draft, changed: Change, on_backup_import: BackupImport) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 20);
    root.add_css_class("pane-welcome-content");
    root.add_css_class("pane-welcome-shell");

    let hero = GtkBox::new(Orientation::Vertical, 10);
    hero.set_halign(Align::Center);
    let logo = icon_image("app.pane.Browser", 48);
    logo.set_halign(Align::Center);
    let heading = Label::new(Some("Welcome to Pane"));
    heading.add_css_class("pane-welcome-hero-title");
    heading.set_halign(Align::Center);
    let subtitle = Label::new(Some(
        "Choose how Pane looks, where your tabs go and how you search.",
    ));
    subtitle.add_css_class("pane-welcome-caption");
    subtitle.set_halign(Align::Center);
    subtitle.set_justify(gtk4::Justification::Center);
    subtitle.set_wrap(true);
    subtitle.set_max_width_chars(62);
    hero.append(&logo);
    hero.append(&heading);
    hero.append(&subtitle);
    root.append(&hero);

    let grid = Grid::new();
    grid.set_row_spacing(12);
    grid.set_column_spacing(12);
    grid.set_column_homogeneous(true);
    grid.set_row_homogeneous(true);

    let features = [
        (
            "pane-space-home-symbolic",
            "Separate profiles",
            "Keep work and personal tabs, favorites and sign-ins separate.",
        ),
        (
            "pane-split-h-symbolic",
            "Split view",
            "Compare up to four pages in one window.",
        ),
        (
            "pane-shield-on-symbolic",
            "Privacy controls",
            "Use Shield to block ads and trackers, with exceptions for sites you trust.",
        ),
        (
            "pane-palette-symbolic",
            "Personal themes",
            "Pick a color and wallpaper for each profile or follow your desktop theme.",
        ),
    ];
    for (idx, (icon, title, body)) in features.into_iter().enumerate() {
        let card = GtkBox::new(Orientation::Horizontal, 12);
        card.add_css_class("pane-welcome-feature");
        let icon_wrap = GtkBox::new(Orientation::Horizontal, 0);
        icon_wrap.add_css_class("pane-welcome-icon-tile");
        icon_wrap.set_valign(Align::Start);
        icon_wrap.append(&icon_image(icon, 16));
        let text = GtkBox::new(Orientation::Vertical, 4);
        text.set_hexpand(true);
        let heading = Label::new(Some(title));
        heading.add_css_class("pane-welcome-feature-title");
        heading.set_halign(Align::Start);
        let description = Label::new(Some(body));
        description.add_css_class("pane-welcome-caption");
        description.set_halign(Align::Start);
        description.set_wrap(true);
        description.set_max_width_chars(34);
        text.append(&heading);
        text.append(&description);
        card.append(&icon_wrap);
        card.append(&text);
        grid.attach(&card, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
    }
    root.append(&grid);

    let restore_row = GtkBox::new(Orientation::Horizontal, 12);
    restore_row.set_halign(Align::Center);
    let import = Button::new();
    import.add_css_class("flat");
    import.add_css_class("pane-outlined-action");
    let import_content = GtkBox::new(Orientation::Horizontal, 6);
    import_content.append(&icon_image("pane-restore-symbolic", 14));
    import_content.append(&Label::new(Some("Restore Settings Backup…")));
    import.set_child(Some(&import_content));

    let status = Label::new(None);
    status.add_css_class("pane-welcome-banner");
    status.set_halign(Align::Center);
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
    let encrypted_import = Button::with_label("Restore Encrypted Backup…");
    encrypted_import.add_css_class("flat");
    encrypted_import.add_css_class("pane-outlined-action");
    encrypted_import.connect_clicked({
        let draft = draft.clone();
        let changed = changed.clone();
        let callback = on_backup_import.clone();
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            let dialog_parent = parent.clone();
            dialog.open(dialog_parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let draft = draft.clone();
                let changed = changed.clone();
                let callback = callback.clone();
                let status = status.clone();
                move |result| {
                    if let Ok(file) = result {
                        let Some(path) = file.path() else {
                            status.set_visible(true);
                            status.set_text("Restore failed: choose a local backup file.");
                            return;
                        };
                        crate::ui::modals::prompt_passphrase(
                            parent.as_ref(),
                            "Restore encrypted backup",
                            "Restore",
                            move |passphrase| match callback(passphrase, path) {
                                Ok(settings) => {
                                    *draft.borrow_mut() = settings.clone();
                                    changed(settings);
                                    status.set_visible(true);
                                    status.set_text("Encrypted backup restored.");
                                }
                                Err(error) => {
                                    status.set_visible(true);
                                    status.set_text(&format!("Restore failed: {error}"));
                                }
                            },
                        );
                    }
                }
            });
        }
    });
    restore_row.append(&import);
    restore_row.append(&encrypted_import);
    root.append(&restore_row);
    root.append(&status);
    root
}

fn appearance_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = page(
        "Look & Feel",
        "Preview light and dark themes, then choose your accent color.",
    );
    let settings = draft.borrow().clone();

    let mode_row = GtkBox::new(Orientation::Horizontal, 8);
    mode_row.set_homogeneous(true);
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
    accents.set_halign(Align::Start);
    accents.set_selection_mode(gtk4::SelectionMode::None);
    accents.set_max_children_per_line(8);
    accents.set_min_children_per_line(6);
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
        button.set_halign(Align::Center);
        button.set_valign(Align::Center);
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
    surfaces.set_homogeneous(true);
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
        "Choose where tabs appear and what you see when you open one.",
    );
    let settings = draft.borrow().clone();

    let side = GtkBox::new(Orientation::Horizontal, 8);
    side.set_homogeneous(true);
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
    let positions = gtk4::DropDown::from_strings(&["In the sidebar", "Above the page"]);
    positions.set_selected(u32::from(settings.tools.horizontal_tabs));
    positions.connect_selected_notify({
        let draft = draft.clone();
        let changed = changed.clone();
        move |dropdown| {
            update(&draft, &changed, |settings| {
                settings.tools.horizontal_tabs = dropdown.selected() == 1;
            })
        }
    });
    page.append(&caption("Tab position"));
    positions.update_property(&[gtk4::accessible::Property::Label("Tab position")]);
    page.append(&positions);
    page.append(&caption("Sidebar position"));
    page.append(&side);

    let layouts = GtkBox::new(Orientation::Horizontal, 8);
    layouts.set_homogeneous(true);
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
    let layout_hint = Label::new(Some(new_tab_layout_caption(settings.new_tab.layout)));
    layout_hint.add_css_class("pane-welcome-caption");
    layout_hint.set_halign(Align::Start);
    layout_hint.set_wrap(true);

    for (value, button) in &layout_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let layout_buttons = layout_buttons.clone();
        let layout_hint = layout_hint.clone();
        let value = *value;
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| s.new_tab.layout = value);
            for (candidate, btn) in &layout_buttons {
                set_selected(btn, *candidate == value);
            }
            layout_hint.set_text(new_tab_layout_caption(value));
        });
    }
    page.append(&caption("Start Page layout"));
    page.append(&layouts);
    page.append(&layout_hint);

    let compact_card = GtkBox::new(Orientation::Vertical, 4);
    compact_card.add_css_class("pane-welcome-feature");
    let compact = gtk4::CheckButton::with_label("Use a compact toolbar");
    compact.set_active(settings.toolbar.compact_header);
    let compact_desc = Label::new(Some("A shorter toolbar leaves more room for the page."));
    compact_desc.add_css_class("pane-welcome-caption");
    compact_desc.set_halign(Align::Start);
    compact_desc.set_wrap(true);
    compact_desc.set_margin_start(24);
    compact.connect_toggled({
        let draft = draft.clone();
        let changed = changed.clone();
        move |button| {
            let active = button.is_active();
            update(&draft, &changed, |s| s.toolbar.compact_header = active)
        }
    });
    compact_card.append(&compact);
    compact_card.append(&compact_desc);
    page.append(&compact_card);
    page
}

fn search_step(draft: &Draft, changed: Change) -> GtkBox {
    let page = wide_page(
        "Search Engine",
        "Choose the default search engine for your address bar and New Tab page.",
    );
    let settings = draft.borrow().clone();
    let presets = GtkBox::new(Orientation::Vertical, 8);
    let mut preset_buttons = Vec::new();

    for engine in SearchEngine::all_presets() {
        let selected = settings.search_engine == engine;
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("pane-theme-choice");
        button.add_css_class("pane-engine-card");
        set_selected(&button, selected);

        let card_body = GtkBox::new(Orientation::Vertical, 4);
        card_body.set_hexpand(true);

        let top_row = GtkBox::new(Orientation::Horizontal, 8);
        let name = Label::new(Some(engine.display_name()));
        name.add_css_class("pane-welcome-feature-title");
        name.set_halign(Align::Start);
        name.set_hexpand(true);
        let badge = Label::new(Some("Default"));
        badge.add_css_class("pane-engine-badge");
        badge.set_visible(selected);
        top_row.append(&name);
        top_row.append(&badge);

        let summary = Label::new(Some(engine.summary()));
        summary.add_css_class("pane-welcome-caption");
        summary.set_halign(Align::Start);
        summary.set_wrap(true);
        summary.set_max_width_chars(68);

        card_body.append(&top_row);
        card_body.append(&summary);
        button.set_child(Some(&card_body));

        preset_buttons.push((engine.clone(), button.clone(), badge));
        presets.append(&button);
    }

    for (engine, button, _) in &preset_buttons {
        let draft = draft.clone();
        let changed = changed.clone();
        let preset_buttons = preset_buttons.clone();
        let engine = engine.clone();
        button.connect_clicked(move |_| {
            update(&draft, &changed, |s| s.search_engine = engine.clone());
            for (candidate, btn, badge) in &preset_buttons {
                let is_match = *candidate == engine;
                set_selected(btn, is_match);
                badge.set_visible(is_match);
            }
        });
    }
    page.append(&presets);

    let custom_card = GtkBox::new(Orientation::Vertical, 8);
    custom_card.add_css_class("pane-welcome-feature");
    custom_card.append(&caption("Or use a custom search URL"));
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
                for (_, btn, badge) in &preset_buttons {
                    btn.remove_css_class("selected");
                    badge.set_visible(false);
                }
                error.set_text("Custom URL saved and active.");
            } else if template.is_empty() {
                error.set_text("");
            } else {
                error.set_text("Template must include %s.");
            }
        }
    });
    custom_card.append(&custom);
    custom_card.append(&error);
    page.append(&custom_card);
    page
}

fn privacy_step(
    draft: &Draft,
    changed: Change,
    shield_enabled: bool,
    on_shield_change: Rc<dyn Fn(bool)>,
) -> GtkBox {
    let page = wide_page(
        "Privacy & Security",
        "Choose the protections Pane uses by default. You can refine any of these later.",
    );
    let settings = draft.borrow().clone();
    let grid = Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(12);
    grid.set_column_homogeneous(true);

    let options = [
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
            "Remove utm_* and referral click IDs from links (Phase 2).",
            settings.privacy.strip_tracking_params,
            2,
        ),
        (
            "HTTPS-Only mode",
            "Prefer encrypted connections and warn before plain HTTP (Phase 2).",
            settings.privacy.https_only,
            3,
        ),
        (
            "Global Privacy Control",
            "Signal your opt-out and Do Not Track preference to websites.",
            settings.privacy.global_privacy_control,
            4,
        ),
        (
            "WebRTC IP leak guard",
            "Disable WebRTC peer connections by default to protect local IPs.",
            settings.privacy.webrtc_protection,
            5,
        ),
        (
            "Clear browsing data on exit",
            "Wipe session traces automatically when closing Pane (Phase 2).",
            settings.privacy.clear_on_exit,
            6,
        ),
    ];

    for (idx, (title, subtitle, active, key)) in options.into_iter().enumerate() {
        let card = GtkBox::new(Orientation::Vertical, 4);
        card.add_css_class("pane-welcome-feature");
        let toggle = gtk4::CheckButton::with_label(title);
        toggle.set_active(active);
        let desc = Label::new(Some(subtitle));
        desc.add_css_class("pane-welcome-caption");
        desc.set_halign(Align::Start);
        desc.set_wrap(true);
        desc.set_max_width_chars(34);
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
        grid.attach(&card, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
    }
    page.append(&grid);
    page
}

fn default_browser_step(
    default_choice: Rc<Cell<DefaultBrowserChoice>>,
    on_advance: Rc<dyn Fn()>,
) -> GtkBox {
    let page = wide_page(
        "Default Browser",
        "Pane uses Linux's standard XDG default application settings. You can change this anytime.",
    );
    let card = GtkBox::new(Orientation::Vertical, 14);
    card.add_css_class("pane-welcome-section");

    let status_text = default_browser_status();
    if status_text.starts_with("Pane is already") {
        default_choice.set(DefaultBrowserChoice::DefaultSet);
    }
    let status = Label::new(Some(&status_text));
    status.add_css_class("pane-welcome-banner");
    status.set_halign(Align::Start);
    status.set_wrap(true);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let set_default = Button::new();
    set_default.add_css_class("suggested-action");
    set_default.add_css_class("pane-welcome-primary");
    let content = GtkBox::new(Orientation::Horizontal, 6);
    content.append(&icon_image("pane-external-link-symbolic", 14));
    content.append(&Label::new(Some("Set Pane as Default")));
    set_default.set_child(Some(&content));
    set_default.connect_clicked({
        let status = status.clone();
        let default_choice = default_choice.clone();
        move |_| {
            let result = Command::new("xdg-settings")
                .args(["set", "default-web-browser", "pane.desktop"])
                .output();
            status.set_text(&match result {
                Ok(output) if output.status.success() => {
                    default_choice.set(DefaultBrowserChoice::DefaultSet);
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
    not_now.add_css_class("pane-outlined-action");
    not_now.connect_clicked(move |_| {
        if default_choice.get() == DefaultBrowserChoice::Unset {
            default_choice.set(DefaultBrowserChoice::Skipped);
        }
        on_advance();
    });
    actions.append(&set_default);
    actions.append(&not_now);
    card.append(&status);
    card.append(&actions);
    page.append(&card);
    page
}

fn ready_step(
    draft: &Draft,
    shield_state: Rc<Cell<bool>>,
    default_choice: Rc<Cell<DefaultBrowserChoice>>,
) -> (GtkBox, Rc<dyn Fn()>) {
    let page = wide_page(
        "You're All Set",
        "Your workspace is configured and ready. Open Settings (Ctrl+,) anytime to refine these.",
    );
    let summary = Grid::new();
    summary.set_row_spacing(12);
    summary.set_column_spacing(12);
    summary.set_column_homogeneous(true);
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
            let default_note = match default_choice.get() {
                DefaultBrowserChoice::DefaultSet => "Set as default",
                DefaultBrowserChoice::Skipped | DefaultBrowserChoice::Unset => {
                    "Not default (skipped)"
                }
            };

            let cards = [
                (
                    "pane-palette-symbolic",
                    "Appearance",
                    format!("{mode} · {accent} · {intensity}"),
                ),
                (
                    "pane-layout-symbolic",
                    "Workspace",
                    format!("{side} sidebar · {layout} New Tab"),
                ),
                (
                    "pane-search-symbolic",
                    "Search Engine",
                    settings.search_engine.display_name().to_string(),
                ),
                (
                    "pane-shield-on-symbolic",
                    "Privacy & Default",
                    format!("Shield {shield_label} · {default_note}"),
                ),
            ];
            for (idx, (icon, label, value)) in cards.into_iter().enumerate() {
                let card = GtkBox::new(Orientation::Horizontal, 10);
                card.add_css_class("pane-welcome-feature");
                let icon_wrap = GtkBox::new(Orientation::Horizontal, 0);
                icon_wrap.add_css_class("pane-welcome-icon-tile");
                icon_wrap.set_valign(Align::Center);
                icon_wrap.append(&icon_image(icon, 16));
                let text = GtkBox::new(Orientation::Vertical, 2);
                text.set_hexpand(true);
                let title = Label::new(Some(label));
                title.add_css_class("pane-section-label");
                title.set_halign(Align::Start);
                let badge = Label::new(Some(&value));
                badge.add_css_class("pane-welcome-feature-title");
                badge.set_halign(Align::Start);
                badge.set_wrap(true);
                text.append(&title);
                text.append(&badge);
                card.append(&icon_wrap);
                card.append(&text);
                summary.attach(&card, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
            }
        }) as Rc<dyn Fn()>
    };
    refresh();
    (page, refresh)
}

fn new_tab_layout_caption(layout: NewTabLayout) -> &'static str {
    match layout {
        NewTabLayout::Balanced => "Search, favorites, shortcuts and frequently visited sites.",
        NewTabLayout::Minimal => "Keep the search field and hide site tiles.",
        NewTabLayout::Focused => "Search and saved sites, without browsing history.",
    }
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

fn wide_page(title: &str, description: &str) -> GtkBox {
    let root = page(title, description);
    root.add_css_class("pane-welcome-shell");
    root
}

fn page(title: &str, description: &str) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 14);
    root.add_css_class("pane-welcome-content");
    let heading = Label::new(Some(title));
    heading.add_css_class("pane-welcome-title");
    heading.set_halign(Align::Start);
    let caption = Label::new(Some(description));
    caption.add_css_class("pane-welcome-caption");
    caption.set_halign(Align::Start);
    caption.set_wrap(true);
    caption.set_max_width_chars(68);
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
