mod appearance;
mod layout_tab;
mod privacy_tab;

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, FileDialog, Label, Orientation, ScrolledWindow};

use crate::core::internal_url::InternalRoute;
use crate::core::settings::{SearchEngine, Settings};
use crate::ui::icons::icon_image;

pub(super) type SettingsDraft = Rc<RefCell<Settings>>;
pub(super) type RebuildCallback = Rc<dyn Fn()>;
pub(super) type RebuildSlot = Rc<RefCell<Option<RebuildCallback>>>;

pub struct SettingsPageCallbacks {
    pub on_change: Rc<dyn Fn(Settings)>,
    pub on_route: Rc<dyn Fn(String)>,
    pub on_welcome: Rc<dyn Fn()>,
    pub on_clear_history: Rc<dyn Fn()>,
    pub on_shield_change: Rc<dyn Fn(bool)>,
}

pub fn build_settings_page(
    route: InternalRoute,
    settings: Settings,
    shield_enabled: bool,
    callbacks: SettingsPageCallbacks,
) -> GtkBox {
    let SettingsPageCallbacks {
        on_change,
        on_route,
        on_welcome,
        on_clear_history,
        on_shield_change,
    } = callbacks;
    let draft = Rc::new(RefCell::new(settings));
    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("pane-internal-page");
    root.set_hexpand(true);
    root.set_vexpand(true);

    if route.settings_section().is_some() {
        let rail = GtkBox::new(Orientation::Vertical, 4);
        rail.add_css_class("pane-settings-rail");
        let rail_heading = Label::new(Some("Settings"));
        rail_heading.add_css_class("pane-section-label");
        rail_heading.set_halign(Align::Start);
        rail.append(&rail_heading);

        for (title, icon, target_route) in [
            (
                "Appearance",
                "pane-palette-symbolic",
                InternalRoute::SettingsAppearance,
            ),
            (
                "Layout & New Tab",
                "pane-layout-symbolic",
                InternalRoute::SettingsLayout,
            ),
            ("Search", "pane-search-symbolic", InternalRoute::Settings),
            (
                "Privacy & Security",
                "pane-shield-on-symbolic",
                InternalRoute::SettingsPrivacy,
            ),
            (
                "Backup & Reset",
                "pane-restore-symbolic",
                InternalRoute::SettingsBackup,
            ),
        ] {
            let button = rail_nav_button(title, icon, route == target_route);
            button.connect_clicked({
                let on_route = on_route.clone();
                let url = target_route.url().to_string();
                move |_| on_route(url.clone())
            });
            rail.append(&button);
        }

        let divider = GtkBox::new(Orientation::Horizontal, 0);
        divider.add_css_class("pane-section-divider");
        rail.append(&divider);

        let managers_heading = Label::new(Some("Managers"));
        managers_heading.add_css_class("pane-section-label");
        managers_heading.set_halign(Align::Start);
        rail.append(&managers_heading);

        for (title, icon, target_route) in [
            ("Shield", "pane-shield-on-symbolic", InternalRoute::Shield),
            ("Bookmarks", "pane-pin-symbolic", InternalRoute::Bookmarks),
            (
                "Downloads",
                "pane-download-symbolic",
                InternalRoute::Downloads,
            ),
            ("Scripts", "pane-inspector-symbolic", InternalRoute::Scripts),
        ] {
            let button = rail_nav_button(title, icon, route == target_route);
            button.connect_clicked({
                let on_route = on_route.clone();
                let url = target_route.url().to_string();
                move |_| on_route(url.clone())
            });
            rail.append(&button);
        }
        root.append(&rail);
    }

    let scroller = ScrolledWindow::new();
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    let content = GtkBox::new(Orientation::Vertical, 16);
    content.add_css_class("pane-settings-content");
    content.set_hexpand(true);
    let heading = Label::new(Some(route.title()));
    heading.add_css_class("pane-settings-title");
    heading.set_halign(Align::Start);
    content.append(&heading);

    match route {
        InternalRoute::Settings
        | InternalRoute::SettingsAppearance
        | InternalRoute::SettingsLayout
        | InternalRoute::SettingsPrivacy
        | InternalRoute::SettingsBackup => match route.settings_section().unwrap_or("search") {
            "appearance" => content.append(&appearance::build(&draft, on_change.clone())),
            "layout" => content.append(&layout_tab::build(&draft, on_change.clone())),
            "privacy" => content.append(&privacy_tab::build(
                &draft,
                on_change.clone(),
                shield_enabled,
                on_shield_change,
                on_clear_history,
            )),
            "backup" => append_backup(&content, &draft, on_change.clone(), on_welcome),
            _ => append_search(&content, &draft, on_change.clone()),
        },
        _ => append_placeholder(&content, route, on_route),
    }
    scroller.set_child(Some(&content));
    root.append(&scroller);
    root
}

fn rail_nav_button(title: &str, icon: &str, active: bool) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-rail-btn");
    if active {
        button.add_css_class("active");
    }
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.append(&icon_image(icon, 14));
    let label = Label::new(Some(title));
    label.set_halign(Align::Start);
    label.set_hexpand(true);
    row.append(&label);
    button.set_child(Some(&row));
    button
}

fn append_search(content: &GtkBox, draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) {
    let section = GtkBox::new(Orientation::Vertical, 12);
    section.add_css_class("pane-settings-section");
    let label = Label::new(Some("Default Search Engine"));
    label.add_css_class("pane-section-label");
    label.set_halign(Align::Start);
    section.append(&label);
    let names = ["Google", "DuckDuckGo", "Kagi", "Brave", "Ecosia", "Custom"];
    let dropdown = gtk4::DropDown::from_strings(&names);
    let settings = draft.borrow().clone();
    let selected = match &settings.search_engine {
        SearchEngine::Google => 0,
        SearchEngine::DuckDuckGo => 1,
        SearchEngine::Kagi => 2,
        SearchEngine::Brave => 3,
        SearchEngine::Ecosia => 4,
        SearchEngine::Custom(_) => 5,
    };
    dropdown.set_selected(selected);
    section.append(&dropdown);

    let template = gtk4::Entry::new();
    template.set_placeholder_text(Some("Custom search URL containing %s"));
    template.set_text(&settings.custom_search_template);
    template.set_visible(selected == 5);
    section.append(&template);

    let error = Label::new(None);
    error.add_css_class("pane-settings-caption");
    error.set_halign(Align::Start);
    section.append(&error);

    dropdown.connect_selected_notify({
        let on_change = on_change.clone();
        let template = template.clone();
        let draft = draft.clone();
        move |dropdown| {
            let idx = dropdown.selected();
            template.set_visible(idx == 5);
            edit(&draft, &on_change, |next| {
                next.search_engine = match idx {
                    0 => SearchEngine::Google,
                    1 => SearchEngine::DuckDuckGo,
                    2 => SearchEngine::Kagi,
                    3 => SearchEngine::Brave,
                    4 => SearchEngine::Ecosia,
                    _ => SearchEngine::Custom(template.text().to_string()),
                };
            });
        }
    });
    template.connect_changed({
        let on_change = on_change.clone();
        let draft = draft.clone();
        let error = error.clone();
        move |entry| {
            let value = entry.text().to_string();
            if value.contains("%s") {
                error.set_text("");
                edit(&draft, &on_change, |next| {
                    next.custom_search_template = value.clone();
                    if matches!(next.search_engine, SearchEngine::Custom(_)) {
                        next.search_engine = SearchEngine::Custom(value);
                    }
                });
            } else {
                error.set_text("Custom search URL must include %s.");
            }
        }
    });
    content.append(&section);
}

fn append_backup(
    content: &GtkBox,
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    on_welcome: Rc<dyn Fn()>,
) {
    let section = GtkBox::new(Orientation::Vertical, 12);
    section.add_css_class("pane-settings-section");
    let status = Label::new(None);
    status.add_css_class("pane-settings-caption");
    status.set_halign(Align::Start);
    status.set_wrap(true);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let export = Button::with_label("Export Settings JSON…");
    let import = Button::with_label("Import Settings JSON…");
    let welcome = Button::with_label("Run Welcome Setup Again");
    for button in [&export, &import, &welcome] {
        button.add_css_class("flat");
        button.add_css_class("pane-outlined-action");
    }
    export.connect_clicked({
        let draft = draft.clone();
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            dialog.save(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let draft = draft.clone();
                let status = status.clone();
                move |result| {
                    if let Ok(file) = result {
                        let exported = draft.borrow().export_settings_json();
                        let res = file
                            .path()
                            .ok_or_else(|| "No local file path".to_string())
                            .and_then(|path| {
                                exported
                                    .map_err(|error| error.to_string())
                                    .and_then(|json| {
                                        fs::write(path, json).map_err(|error| error.to_string())
                                    })
                            });
                        status.set_text(&res.map_or_else(
                            |error| format!("Export failed: {error}"),
                            |_| "Settings exported successfully.".to_string(),
                        ));
                    }
                }
            });
        }
    });
    import.connect_clicked({
        let draft_for_import = draft.clone();
        let on_change_for_import = on_change.clone();
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            dialog.open(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let status = status.clone();
                let on_change = on_change_for_import.clone();
                let draft = draft_for_import.clone();
                move |result| {
                    if let Ok(file) = result {
                        let loaded = file
                            .path()
                            .ok_or_else(|| "No local file path".to_string())
                            .and_then(|path| {
                                fs::read_to_string(path).map_err(|error| error.to_string())
                            })
                            .and_then(|json| {
                                Settings::import_settings_json(&json)
                                    .map_err(|error| error.to_string())
                            });
                        match loaded {
                            Ok(settings) => {
                                *draft.borrow_mut() = settings.clone();
                                on_change(settings);
                                status.set_text("Settings imported and applied.");
                            }
                            Err(error) => status.set_text(&format!("Import failed: {error}")),
                        }
                    }
                }
            });
        }
    });
    welcome.connect_clicked(move |_| on_welcome());
    actions.append(&export);
    actions.append(&import);
    actions.append(&welcome);
    section.append(&actions);
    section.append(&status);
    content.append(&section);
}

fn append_placeholder(content: &GtkBox, route: InternalRoute, on_route: Rc<dyn Fn(String)>) {
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("pane-settings-section");
    let header = GtkBox::new(Orientation::Horizontal, 8);
    header.append(&icon_image(route.icon_name(), 18));
    let label = Label::new(Some("Coming in an upcoming Plan 07 phase"));
    label.add_css_class("pane-welcome-feature-title");
    header.append(&label);
    card.append(&header);

    let message = Label::new(Some(&format!(
        "{} is wired as a native Pane route and will activate in its scheduled phase.",
        route.title()
    )));
    message.add_css_class("pane-internal-caption");
    message.set_halign(Align::Start);
    message.set_wrap(true);
    card.append(&message);

    let button = Button::with_label("Back to Settings");
    button.add_css_class("flat");
    button.add_css_class("pane-outlined-action");
    button.set_halign(Align::Start);
    button.connect_clicked(move |_| on_route("pane://settings/appearance".to_string()));
    card.append(&button);
    content.append(&card);
}

pub(super) fn edit(
    draft: &SettingsDraft,
    on_change: &Rc<dyn Fn(Settings)>,
    update: impl FnOnce(&mut Settings),
) {
    let settings = {
        let mut settings = draft.borrow_mut();
        update(&mut settings);
        settings.clone()
    };
    on_change(settings);
}
