use std::cell::RefCell;
use std::collections::{hash_map::Entry as HashEntry, HashMap};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, DropDown, Entry,
    EventControllerKey, HeaderBar, Label, MenuButton, Orientation, Popover, ProgressBar,
    PropagationPhase, ScrolledWindow, Stack,
};
use uuid::Uuid;
use webkit6::prelude::*;
use webkit6::{NetworkSession, WebView};

use crate::core::address::{
    fallback_title, normalized_host, resolve_input, resolve_input_with_engine,
};
use crate::core::history::{HistoryStore, OpenTab, Suggestion, SuggestionKind};
use crate::core::session::{data_dir, load_session, save_session, session_path, SessionData};
use crate::core::settings::{load_settings, save_settings, settings_path, SearchEngine, Settings};
use crate::core::spaces::SpaceAccent;
use crate::core::tab_model::{TabEntry, TabList};
use crate::ui::downloads::DownloadManager;
use crate::ui::find_bar::FindBar;
use crate::ui::icons::{icon_button, icon_image, register_icon_theme, set_button_icon};
use crate::ui::new_tab::{build_new_tab_view, NewTabConfig};
use crate::ui::shield::ShieldManager;
use crate::ui::theme::{is_dark_theme, SpaceThemeProvider};
use crate::ui::webview::{build_persistent_session, build_webview, WebViewCallbacks};

const BLANK_PAGE_NAME: &str = "__pane_blank__";

struct WindowInner {
    tabs: TabList,
    webviews: HashMap<Uuid, WebView>,
    new_tab_views: HashMap<Uuid, GtkBox>,
    favicons: HashMap<Uuid, gdk::Texture>,
    history: HistoryStore,
    settings: Settings,
    autocomplete_suggestions: Vec<Suggestion>,
    autocomplete_selected: Option<usize>,
    sidebar_visible: bool,
}

#[derive(Clone)]
struct BrowserController {
    inner: Rc<RefCell<WindowInner>>,
    session: NetworkSession,
    shield: ShieldManager,
    window: ApplicationWindow,
    sidebar: GtkBox,
    tab_list_box: GtkBox,
    stack: Stack,
    address_entry: Entry,
    back_btn: Button,
    forward_btn: Button,
    reload_btn: Button,
    site_shield_btn: Button,
    global_shield_btn: Button,
    progress_bar: ProgressBar,
    history_path: std::path::PathBuf,
    search_engine_dropdown: DropDown,
    custom_search_entry: Entry,
    zoom_label: Label,
    autocomplete_popover: Popover,
    autocomplete_box: GtkBox,
    find_bar: FindBar,
    downloads: DownloadManager,
    space_theme: SpaceThemeProvider,
}

pub fn build_and_present(app: &Application) {
    if let Err(error) = register_icon_theme() {
        eprintln!("pane: failed to register bundled icons: {error}");
    }
    let space_theme = SpaceThemeProvider::new();
    space_theme.apply(SpaceAccent::None, is_dark_theme());

    let restored_session = load_session(&session_path());
    let settings = load_settings(&settings_path());
    let history_path = data_dir().join("history.json");
    let history = HistoryStore::load(&history_path);
    let shield = ShieldManager::new(
        restored_session.shield_enabled,
        restored_session.shield_paused_hosts.clone(),
    );
    let network_session = build_persistent_session();
    let tab_list = TabList::from_restored(
        restored_session.to_lazy_tabs(),
        restored_session.active_tab_id,
    );

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Pane")
        .default_width(1280)
        .default_height(820)
        .build();
    window.set_icon_name(Some("app.pane.Browser"));

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("pane-window");

    // --- Left vertical sidebar ---
    let sidebar = GtkBox::new(Orientation::Vertical, 6);
    sidebar.set_width_request(224);
    sidebar.add_css_class("pane-sidebar");
    sidebar.set_visible(restored_session.sidebar_visible);

    let sidebar_header = GtkBox::new(Orientation::Horizontal, 4);
    let brand = Label::new(Some("Pane"));
    brand.add_css_class("pane-brand");
    brand.set_halign(Align::Start);
    brand.set_hexpand(true);

    let new_tab_btn = icon_button("pane-plus-symbolic", "New Tab (Ctrl+T)");
    sidebar_header.append(&brand);
    sidebar_header.append(&new_tab_btn);

    let tab_list_box = GtkBox::new(Orientation::Vertical, 2);
    tab_list_box.set_vexpand(true);

    let tab_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .child(&tab_list_box)
        .build();

    let global_shield_btn = icon_button(
        "pane-shield-on-symbolic",
        "Toggle Shield ad blocker globally",
    );

    sidebar.append(&sidebar_header);
    sidebar.append(&tab_scroll);
    sidebar.append(&global_shield_btn);

    // --- Right main stage ---
    let main_col = GtkBox::new(Orientation::Vertical, 0);
    main_col.set_hexpand(true);
    main_col.set_vexpand(true);

    let header_bar = HeaderBar::new();
    header_bar.set_show_title_buttons(true);
    header_bar.add_css_class("pane-headerbar");

    let toggle_sidebar_btn = icon_button("pane-sidebar-symbolic", "Toggle Sidebar (Ctrl+S)");

    let back_btn = icon_button("pane-back-symbolic", "Back (Alt+Left)");

    let forward_btn = icon_button("pane-forward-symbolic", "Forward (Alt+Right)");

    let reload_btn = icon_button("pane-reload-symbolic", "Reload (Ctrl+R)");

    let address_entry = Entry::new();
    address_entry.add_css_class("pane-address");
    address_entry.set_hexpand(true);
    address_entry.set_placeholder_text(Some("Search or enter website"));
    address_entry.set_max_width_chars(72);

    let site_shield_btn = icon_button(
        "pane-shield-on-symbolic",
        "Pause or resume Shield on this site",
    );

    let inspector_btn = icon_button("pane-inspector-symbolic", "Web Inspector (F12)");

    let settings_content = GtkBox::new(Orientation::Vertical, 8);
    settings_content.set_margin_top(12);
    settings_content.set_margin_bottom(12);
    settings_content.set_margin_start(12);
    settings_content.set_margin_end(12);
    settings_content.set_size_request(280, -1);
    let engine_label = Label::new(Some("Search engine"));
    engine_label.set_halign(Align::Start);
    let preset_names = SearchEngine::all_presets().map(|engine| engine.display_name());
    let search_engine_dropdown = DropDown::from_strings(&[
        preset_names[0],
        preset_names[1],
        preset_names[2],
        preset_names[3],
        "Custom",
    ]);
    let custom_search_entry = Entry::new();
    custom_search_entry.set_placeholder_text(Some("https://example.com/?q=%s"));
    custom_search_entry.set_text(&settings.custom_search_template);
    custom_search_entry.set_visible(matches!(&settings.search_engine, SearchEngine::Custom(_)));
    let zoom_row = GtkBox::new(Orientation::Horizontal, 6);
    let zoom_out_btn = icon_button("pane-down-symbolic", "Zoom out");
    let zoom_label = Label::new(Some("100%"));
    zoom_label.set_hexpand(true);
    let zoom_reset_btn = Button::with_label("Reset");
    let zoom_in_btn = icon_button("pane-plus-symbolic", "Zoom in");
    zoom_row.append(&zoom_out_btn);
    zoom_row.append(&zoom_label);
    zoom_row.append(&zoom_reset_btn);
    zoom_row.append(&zoom_in_btn);
    let settings_shield_btn = Button::with_label("Toggle Shield");
    let clear_history_btn = Button::with_label("Clear History");
    settings_content.append(&engine_label);
    settings_content.append(&search_engine_dropdown);
    settings_content.append(&custom_search_entry);
    settings_content.append(&zoom_row);
    settings_content.append(&settings_shield_btn);
    settings_content.append(&clear_history_btn);

    let settings_popover = Popover::new();
    settings_popover.set_child(Some(&settings_content));
    let settings_btn = MenuButton::new();
    settings_btn.set_child(Some(&icon_image("pane-settings-symbolic", 16)));
    settings_btn.set_tooltip_text(Some("Settings"));
    settings_btn.add_css_class("pane-nav-btn");
    settings_btn.set_popover(Some(&settings_popover));

    let downloads = DownloadManager::new(&network_session);

    header_bar.pack_start(&toggle_sidebar_btn);
    header_bar.pack_start(&back_btn);
    header_bar.pack_start(&forward_btn);
    header_bar.pack_start(&reload_btn);
    header_bar.set_title_widget(Some(&address_entry));
    header_bar.pack_end(&site_shield_btn);
    header_bar.pack_end(&downloads.button());
    header_bar.pack_end(&inspector_btn);
    header_bar.pack_end(&settings_btn);

    let progress_bar = ProgressBar::new();
    progress_bar.add_css_class("pane-progress");
    progress_bar.set_visible(false);

    let stack = Stack::new();
    stack.add_css_class("pane-stage");
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    if !restored_session.sidebar_visible {
        stack.add_css_class("sidebar-hidden");
    }
    stack.add_named(&build_blank_placeholder(), Some(BLANK_PAGE_NAME));

    let find_bar = FindBar::new();
    main_col.append(&progress_bar);
    main_col.append(&find_bar.widget());
    main_col.append(&stack);

    let autocomplete_box = GtkBox::new(Orientation::Vertical, 2);
    autocomplete_box.add_css_class("pane-autocomplete");
    let autocomplete_popover = Popover::new();
    autocomplete_popover.set_autohide(false);
    autocomplete_popover.set_has_arrow(false);
    autocomplete_popover.set_child(Some(&autocomplete_box));
    autocomplete_popover.set_parent(&address_entry);

    root.append(&sidebar);
    root.append(&main_col);
    window.set_child(Some(&root));
    window.set_titlebar(Some(&header_bar));

    let controller = BrowserController {
        inner: Rc::new(RefCell::new(WindowInner {
            tabs: tab_list,
            webviews: HashMap::new(),
            new_tab_views: HashMap::new(),
            favicons: HashMap::new(),
            history,
            settings,
            autocomplete_suggestions: Vec::new(),
            autocomplete_selected: None,
            sidebar_visible: restored_session.sidebar_visible,
        })),
        session: network_session,
        shield,
        window: window.clone(),
        sidebar,
        tab_list_box,
        stack,
        address_entry,
        back_btn,
        forward_btn,
        reload_btn,
        site_shield_btn,
        global_shield_btn,
        progress_bar,
        history_path,
        search_engine_dropdown,
        custom_search_entry,
        zoom_label,
        autocomplete_popover,
        autocomplete_box,
        find_bar,
        downloads,
        space_theme,
    };

    let settings_controls = [
        zoom_out_btn.clone(),
        zoom_in_btn.clone(),
        zoom_reset_btn.clone(),
        settings_shield_btn.clone(),
        clear_history_btn.clone(),
    ];
    controller.wire_controls(
        &new_tab_btn,
        &toggle_sidebar_btn,
        &inspector_btn,
        &settings_controls,
    );
    controller.wire_shortcuts();

    // Activate only the saved active tab — every other restored tab stays lazy until clicked.
    let active_id = controller.inner.borrow().tabs.active_id();
    if let Some(active_id) = active_id {
        controller.activate_tab(active_id, false);
    } else {
        controller.refresh_ui();
    }

    // Save session cleanly on window close.
    {
        let ctrl = controller.clone();
        window.connect_close_request(move |_| {
            ctrl.persist_session();
            glib::Propagation::Proceed
        });
    }

    window.present();

    // Focus the address bar automatically when starting on a blank tab.
    let is_blank = controller
        .inner
        .borrow()
        .tabs
        .active()
        .is_some_and(|t| t.url.is_empty());
    if is_blank {
        controller.focus_address_bar();
    }
}

impl BrowserController {
    fn wire_controls(
        &self,
        new_tab_btn: &Button,
        toggle_sidebar_btn: &Button,
        inspector_btn: &Button,
        settings_controls: &[Button; 5],
    ) {
        let [zoom_out_btn, zoom_in_btn, zoom_reset_btn, settings_shield_btn, clear_history_btn] =
            settings_controls;
        {
            let ctrl = self.clone();
            new_tab_btn.connect_clicked(move |_| {
                ctrl.open_blank_tab();
            });
        }

        {
            let ctrl = self.clone();
            toggle_sidebar_btn.connect_clicked(move |_| {
                ctrl.toggle_sidebar();
            });
        }

        {
            let ctrl = self.clone();
            self.back_btn.connect_clicked(move |_| {
                if let Some(wv) = ctrl.active_webview() {
                    wv.go_back();
                }
            });
        }

        {
            let ctrl = self.clone();
            self.forward_btn.connect_clicked(move |_| {
                if let Some(wv) = ctrl.active_webview() {
                    wv.go_forward();
                }
            });
        }

        {
            let ctrl = self.clone();
            self.reload_btn.connect_clicked(move |_| {
                if let Some(wv) = ctrl.active_webview() {
                    if wv.is_loading() {
                        wv.stop_loading();
                    } else {
                        wv.reload();
                    }
                }
            });
        }

        {
            let ctrl = self.clone();
            self.address_entry.connect_activate(move |entry| {
                let raw = entry.text().to_string();
                let selected = {
                    let inner = ctrl.inner.borrow();
                    inner
                        .autocomplete_selected
                        .and_then(|index| inner.autocomplete_suggestions.get(index).cloned())
                };
                if let Some(suggestion) = selected {
                    ctrl.activate_suggestion(suggestion);
                } else {
                    let engine = ctrl.inner.borrow().settings.search_engine.clone();
                    let resolved = if engine == SearchEngine::Google {
                        resolve_input(&raw)
                    } else {
                        resolve_input_with_engine(&raw, &engine)
                    };
                    if let Some(url) = resolved {
                        ctrl.address_entry.remove_css_class("error");
                        ctrl.address_entry.set_tooltip_text(None);
                        ctrl.autocomplete_popover.popdown();
                        ctrl.navigate_active(&url);
                    } else if !raw.trim().is_empty() {
                        ctrl.address_entry.add_css_class("error");
                        ctrl.address_entry
                            .set_tooltip_text(Some("Custom search URL must include %s"));
                    }
                }
            });
        }

        {
            let ctrl = self.clone();
            self.address_entry.connect_changed(move |entry| {
                if entry.has_focus() {
                    ctrl.update_autocomplete(&entry.text());
                }
            });
        }

        {
            let key_ctrl = EventControllerKey::new();
            let ctrl = self.clone();
            key_ctrl.connect_key_pressed(move |_, key, _, _| match key {
                gdk::Key::Down => {
                    ctrl.move_autocomplete_selection(1);
                    glib::Propagation::Stop
                }
                gdk::Key::Up => {
                    ctrl.move_autocomplete_selection(-1);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
            self.address_entry.add_controller(key_ctrl);
        }

        {
            let ctrl = self.clone();
            let entry = self.custom_search_entry.clone();
            let custom_entry = entry.clone();
            self.search_engine_dropdown
                .connect_selected_notify(move |dropdown| {
                    let selected = dropdown.selected();
                    custom_entry.set_visible(selected == 4);
                    if selected == 4 {
                        ctrl.update_search_engine(SearchEngine::Custom(
                            custom_entry.text().to_string(),
                        ));
                    } else if let Some(engine) = preset_search_engine(selected) {
                        ctrl.update_search_engine(engine);
                    }
                });
            let ctrl = self.clone();
            entry.connect_changed(move |entry| {
                if ctrl.search_engine_dropdown.selected() == 4 {
                    ctrl.update_search_engine(SearchEngine::Custom(entry.text().to_string()));
                }
            });
            let selected = match &self.inner.borrow().settings.search_engine {
                SearchEngine::Google => 0,
                SearchEngine::DuckDuckGo => 1,
                SearchEngine::Kagi => 2,
                SearchEngine::Brave => 3,
                SearchEngine::Custom(_) => 4,
            };
            self.search_engine_dropdown.set_selected(selected);
        }

        {
            let ctrl = self.clone();
            zoom_out_btn.connect_clicked(move |_| ctrl.adjust_zoom(-0.1));
        }
        {
            let ctrl = self.clone();
            zoom_in_btn.connect_clicked(move |_| ctrl.adjust_zoom(0.1));
        }
        {
            let ctrl = self.clone();
            zoom_reset_btn.connect_clicked(move |_| ctrl.set_zoom(1.0));
        }
        {
            let ctrl = self.clone();
            settings_shield_btn.connect_clicked(move |_| {
                ctrl.toggle_global_shield();
            });
        }
        {
            let ctrl = self.clone();
            clear_history_btn.connect_clicked(move |_| {
                ctrl.inner.borrow_mut().history.clear();
                if let Err(error) = ctrl.inner.borrow().history.save(&ctrl.history_path) {
                    eprintln!("pane: failed to clear browsing history: {error}");
                }
                ctrl.update_autocomplete(&ctrl.address_entry.text());
            });
        }

        {
            let ctrl = self.clone();
            self.site_shield_btn.connect_clicked(move |_| {
                ctrl.toggle_shield_for_active_site();
            });
        }

        {
            let ctrl = self.clone();
            self.global_shield_btn.connect_clicked(move |_| {
                ctrl.toggle_global_shield();
            });
        }

        {
            let ctrl = self.clone();
            inspector_btn.connect_clicked(move |_| {
                ctrl.open_inspector();
            });
        }
    }

    fn toggle_global_shield(&self) {
        self.shield.toggle_global();
        self.persist_session();
        self.refresh_chrome();
        if let Some(wv) = self.active_webview() {
            wv.reload();
        }
    }

    fn wire_shortcuts(&self) {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);

        let ctrl = self.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, modifier| {
            let has_ctrl = modifier.contains(gdk::ModifierType::CONTROL_MASK);
            let has_shift = modifier.contains(gdk::ModifierType::SHIFT_MASK);
            let has_alt = modifier.contains(gdk::ModifierType::ALT_MASK);

            if has_ctrl && !has_alt {
                match key {
                    gdk::Key::l | gdk::Key::L => {
                        ctrl.focus_address_bar();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::t | gdk::Key::T => {
                        ctrl.open_blank_tab();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::w | gdk::Key::W => {
                        ctrl.close_active_tab();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::s | gdk::Key::S if !has_shift => {
                        ctrl.toggle_sidebar();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::r | gdk::Key::R => {
                        if let Some(wv) = ctrl.active_webview() {
                            if has_shift {
                                wv.reload_bypass_cache();
                            } else {
                                wv.reload();
                            }
                        }
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::f | gdk::Key::F if !has_shift => {
                        if let Some(wv) = ctrl.active_webview() {
                            ctrl.find_bar.set_controller(wv.find_controller());
                        }
                        ctrl.find_bar.open();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::j | gdk::Key::J if !has_shift => {
                        ctrl.downloads.toggle();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::I | gdk::Key::i if has_shift => {
                        ctrl.open_inspector();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Tab => {
                        ctrl.cycle_tab(if has_shift { -1 } else { 1 });
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::ISO_Left_Tab => {
                        ctrl.cycle_tab(-1);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::_1
                    | gdk::Key::_2
                    | gdk::Key::_3
                    | gdk::Key::_4
                    | gdk::Key::_5
                    | gdk::Key::_6
                    | gdk::Key::_7
                    | gdk::Key::_8
                    | gdk::Key::_9 => {
                        if let Some(ch) = key.to_unicode() {
                            if let Some(digit) = ch.to_digit(10) {
                                ctrl.select_tab_index((digit as usize).saturating_sub(1));
                                return glib::Propagation::Stop;
                            }
                        }
                    }
                    _ => {}
                }

                match key.to_unicode() {
                    Some('+') | Some('=') => {
                        ctrl.adjust_zoom(0.1);
                        return glib::Propagation::Stop;
                    }
                    Some('-') => {
                        ctrl.adjust_zoom(-0.1);
                        return glib::Propagation::Stop;
                    }
                    Some('0') => {
                        ctrl.set_zoom(1.0);
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }

            if has_alt && !has_ctrl {
                match key {
                    gdk::Key::Left => {
                        if let Some(wv) = ctrl.active_webview() {
                            wv.go_back();
                        }
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Right => {
                        if let Some(wv) = ctrl.active_webview() {
                            wv.go_forward();
                        }
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }

            if key == gdk::Key::F12 {
                ctrl.open_inspector();
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::Escape {
                if ctrl.autocomplete_popover.is_visible() {
                    ctrl.autocomplete_popover.popdown();
                    ctrl.inner.borrow_mut().autocomplete_selected = None;
                    return glib::Propagation::Stop;
                }
                if ctrl.find_bar.widget().reveals_child() {
                    ctrl.find_bar.close();
                    return glib::Propagation::Stop;
                }
            }

            glib::Propagation::Proceed
        });

        self.window.add_controller(key_ctrl);
    }

    fn focus_address_bar(&self) {
        self.address_entry.grab_focus();
        self.address_entry.select_region(0, -1);
    }

    fn update_autocomplete(&self, query: &str) {
        let suggestions = {
            let inner = self.inner.borrow();
            let open_tabs = inner
                .tabs
                .tabs()
                .iter()
                .map(|tab| OpenTab {
                    id: tab.id,
                    url: tab.url.clone(),
                    title: tab.display_title().to_string(),
                })
                .collect::<Vec<_>>();
            inner.history.suggest(query, &open_tabs, 8)
        };
        {
            let mut inner = self.inner.borrow_mut();
            inner.autocomplete_suggestions = suggestions.clone();
            inner.autocomplete_selected = None;
        }
        self.render_autocomplete(&suggestions, None);
        if suggestions.is_empty() {
            self.autocomplete_popover.popdown();
        } else {
            self.autocomplete_popover.popup();
        }
    }

    fn move_autocomplete_selection(&self, delta: isize) {
        let selected = {
            let mut inner = self.inner.borrow_mut();
            let len = inner.autocomplete_suggestions.len();
            if len == 0 {
                return;
            }
            let current =
                inner
                    .autocomplete_selected
                    .unwrap_or_else(|| if delta < 0 { 0 } else { len - 1 });
            let next = (current as isize + delta).rem_euclid(len as isize) as usize;
            inner.autocomplete_selected = Some(next);
            next
        };
        let suggestions = self.inner.borrow().autocomplete_suggestions.clone();
        self.render_autocomplete(&suggestions, Some(selected));
    }

    fn render_autocomplete(&self, suggestions: &[Suggestion], selected: Option<usize>) {
        while let Some(child) = self.autocomplete_box.first_child() {
            self.autocomplete_box.remove(&child);
        }
        for (index, suggestion) in suggestions.iter().enumerate() {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("pane-suggestion-row");
            if selected == Some(index) {
                row.add_css_class("selected");
            }
            let text = GtkBox::new(Orientation::Vertical, 2);
            let title = Label::new(Some(&suggestion.title));
            title.set_halign(Align::Start);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let url = Label::new(Some(&suggestion.url));
            url.set_halign(Align::Start);
            url.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            url.add_css_class("dim-label");
            text.append(&title);
            text.append(&url);
            text.set_hexpand(true);
            row.append(&text);
            if matches!(&suggestion.kind, SuggestionKind::OpenTab(_)) {
                let badge = Label::new(Some("Open tab"));
                badge.add_css_class("pane-open-tab-badge");
                row.append(&badge);
            }
            let button = Button::new();
            button.add_css_class("pane-suggestion");
            button.set_child(Some(&row));
            let ctrl = self.clone();
            let suggestion = suggestion.clone();
            button.connect_clicked(move |_| ctrl.activate_suggestion(suggestion.clone()));
            self.autocomplete_box.append(&button);
        }
    }

    fn activate_suggestion(&self, suggestion: Suggestion) {
        self.autocomplete_popover.popdown();
        self.inner.borrow_mut().autocomplete_selected = None;
        match suggestion.kind {
            SuggestionKind::OpenTab(id) => {
                self.activate_tab(id, true);
                let is_blank = self
                    .inner
                    .borrow()
                    .tabs
                    .get(id)
                    .is_some_and(|tab| tab.url.is_empty());
                if is_blank {
                    self.address_entry.set_text("");
                    self.focus_address_bar();
                } else {
                    if let Some(webview) = self.active_webview() {
                        webview.grab_focus();
                    }
                    self.refresh_chrome();
                }
            }
            SuggestionKind::History => self.navigate_active(&suggestion.url),
        }
    }

    fn update_search_engine(&self, engine: SearchEngine) {
        let invalid_custom = matches!(
            &engine,
            SearchEngine::Custom(template) if !template.contains("%s")
        );
        if invalid_custom {
            self.custom_search_entry.add_css_class("error");
            self.custom_search_entry
                .set_tooltip_text(Some("Search template must include %s"));
        } else {
            self.custom_search_entry.remove_css_class("error");
            self.custom_search_entry.set_tooltip_text(None);
            self.address_entry.remove_css_class("error");
            self.address_entry.set_tooltip_text(None);
        }
        {
            let mut inner = self.inner.borrow_mut();
            if let SearchEngine::Custom(template) = &engine {
                inner.settings.custom_search_template = template.clone();
            }
            inner.settings.search_engine = engine;
        }
        self.persist_settings();
    }

    fn adjust_zoom(&self, delta: f64) {
        let host = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|tab| normalized_host(&tab.url));
        if let Some(host) = host {
            let level = self.inner.borrow().settings.zoom_for_host(&host) + delta;
            self.set_zoom(level);
        }
    }

    fn set_zoom(&self, level: f64) {
        let host = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|tab| normalized_host(&tab.url));
        let Some(host) = host else {
            return;
        };
        let (zoom, webview) = {
            let mut inner = self.inner.borrow_mut();
            inner.settings.set_zoom_for_host(&host, level);
            (
                inner.settings.zoom_for_host(&host),
                inner
                    .tabs
                    .active_id()
                    .and_then(|id| inner.webviews.get(&id).cloned()),
            )
        };
        if let Some(webview) = webview {
            webview.set_zoom_level(zoom);
        }
        self.zoom_label.set_text(&format!("{:.0}%", zoom * 100.0));
        self.persist_settings();
    }

    fn apply_zoom_for_uri(&self, id: Uuid, uri: &str) {
        let Some(host) = normalized_host(uri) else {
            return;
        };
        let (zoom, webview) = {
            let inner = self.inner.borrow();
            (
                inner.settings.zoom_for_host(&host),
                inner.webviews.get(&id).cloned(),
            )
        };
        if let Some(webview) = webview {
            webview.set_zoom_level(zoom);
        }
    }

    fn persist_settings(&self) {
        let settings = self.inner.borrow().settings.clone();
        if let Err(error) = save_settings(&settings_path(), &settings) {
            eprintln!("pane: failed to save settings: {error}");
        }
    }

    fn toggle_sidebar(&self) {
        let visible = {
            let mut inner = self.inner.borrow_mut();
            inner.sidebar_visible = !inner.sidebar_visible;
            inner.sidebar_visible
        };
        self.sidebar.set_visible(visible);
        if visible {
            self.stack.remove_css_class("sidebar-hidden");
        } else {
            self.stack.add_css_class("sidebar-hidden");
        }
        self.persist_session();
    }

    fn open_inspector(&self) {
        if let Some(wv) = self.active_webview() {
            if let Some(inspector) = wv.inspector() {
                inspector.show();
            }
        }
    }

    fn open_blank_tab(&self) {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.tabs.add(TabEntry::new_blank(), true)
        };
        self.activate_tab(id, true);
        self.focus_address_bar();
    }

    fn open_url_in_new_tab(&self, url: String) {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner
                .tabs
                .add(TabEntry::new_with_url(url, None, false), true)
        };
        self.activate_tab(id, true);
    }

    fn close_active_tab(&self) {
        let active_id = self.inner.borrow().tabs.active_id();
        if let Some(id) = active_id {
            self.close_tab(id);
        }
    }

    fn close_tab(&self, id: Uuid) {
        let (removed_wv, removed_new_tab, next_active) = {
            let mut inner = self.inner.borrow_mut();
            inner.tabs.close(id);
            inner.favicons.remove(&id);
            let wv = inner.webviews.remove(&id);
            let new_tab = inner.new_tab_views.remove(&id);
            let next = inner.tabs.active_id();
            (wv, new_tab, next)
        };

        if let Some(wv) = removed_wv {
            self.stack.remove(&wv);
        }
        if let Some(new_tab) = removed_new_tab {
            self.stack.remove(&new_tab);
        }

        if let Some(next_id) = next_active {
            self.activate_tab(next_id, true);
        } else {
            self.persist_session();
            self.refresh_ui();
        }
    }

    fn cycle_tab(&self, delta: isize) {
        let next = self.inner.borrow_mut().tabs.select_relative(delta);
        if let Some(id) = next {
            self.activate_tab(id, true);
        }
    }

    fn select_tab_index(&self, index: usize) {
        let next = self.inner.borrow_mut().tabs.select_index(index);
        if let Some(id) = next {
            self.activate_tab(id, true);
        }
    }

    /// Activates `id`, lazily constructing its `webkit6::WebView` only if it has a URL
    /// and has not been instantiated yet.
    fn activate_tab(&self, id: Uuid, save: bool) {
        let url_to_build = {
            let mut inner = self.inner.borrow_mut();
            if !inner.tabs.select(id) {
                return;
            }
            let already_built = inner.webviews.contains_key(&id);
            let url = inner
                .tabs
                .get(id)
                .map(|t| t.url.clone())
                .unwrap_or_default();
            if !already_built && !url.is_empty() {
                Some(url)
            } else {
                None
            }
        };

        if let Some(url) = url_to_build {
            self.ensure_webview(id, &url);
        } else {
            self.ensure_new_tab_view(id);
        }

        let has_webview = self.inner.borrow().webviews.contains_key(&id);
        if has_webview || self.inner.borrow().new_tab_views.contains_key(&id) {
            self.stack.set_visible_child_name(&id.to_string());
        } else {
            self.stack.set_visible_child_name(BLANK_PAGE_NAME);
        }
        let find_controller = self
            .inner
            .borrow()
            .webviews
            .get(&id)
            .and_then(|webview| webview.find_controller());
        self.find_bar.set_controller(find_controller);

        if save {
            self.persist_session();
        }
        self.refresh_ui();
    }

    fn ensure_new_tab_view(&self, tab_id: Uuid) {
        if self.inner.borrow().new_tab_views.contains_key(&tab_id) {
            return;
        }
        let config = {
            let inner = self.inner.borrow();
            NewTabConfig {
                space_name: "Personal".to_string(),
                space_icon: "pane-space-home-symbolic".to_string(),
                engine_name: inner.settings.search_engine.display_name().to_string(),
                top_sites: inner.history.top_sites(8),
                compact: false,
            }
        };
        let ctrl = self.clone();
        let on_submit = Rc::new(move |input: String| ctrl.submit_new_tab_input(input));
        let ctrl = self.clone();
        let on_open_url = Rc::new(move |url: String| ctrl.navigate_active(&url));
        let page = build_new_tab_view(&config, on_submit, on_open_url);
        let page_name = tab_id.to_string();
        let inserted = {
            let mut inner = self.inner.borrow_mut();
            match inner.new_tab_views.entry(tab_id) {
                HashEntry::Occupied(_) => false,
                HashEntry::Vacant(entry) => {
                    entry.insert(page.clone());
                    true
                }
            }
        };
        if inserted {
            self.stack.add_named(&page, Some(&page_name));
        }
    }

    fn submit_new_tab_input(&self, raw: String) {
        let engine = self.inner.borrow().settings.search_engine.clone();
        let resolved = if engine == SearchEngine::Google {
            resolve_input(&raw)
        } else {
            resolve_input_with_engine(&raw, &engine)
        };
        if let Some(url) = resolved {
            self.address_entry.remove_css_class("error");
            self.address_entry.set_tooltip_text(None);
            self.navigate_active(&url);
        } else if !raw.trim().is_empty() {
            self.address_entry.add_css_class("error");
            self.address_entry
                .set_tooltip_text(Some("Custom search URL must include %s"));
        }
    }

    fn navigate_active(&self, url: &str) {
        let Some(active_id) = self.inner.borrow().tabs.active_id() else {
            return;
        };

        let existing_wv = {
            let mut inner = self.inner.borrow_mut();
            if let Some(tab) = inner.tabs.get_mut(active_id) {
                tab.url = url.to_string();
                tab.title = fallback_title(url);
            }
            inner.webviews.get(&active_id).cloned()
        };

        if let Some(wv) = existing_wv {
            wv.load_uri(url);
            wv.grab_focus();
        } else {
            let wv = self.ensure_webview(active_id, url);
            self.stack.set_visible_child_name(&active_id.to_string());
            wv.grab_focus();
        }

        self.persist_session();
        self.refresh_ui();
    }

    fn ensure_webview(&self, tab_id: Uuid, initial_url: &str) -> WebView {
        if let Some(existing) = self.inner.borrow().webviews.get(&tab_id).cloned() {
            return existing;
        }

        let callbacks = {
            let ctrl_title = self.clone();
            let ctrl_uri = self.clone();
            let ctrl_loading = self.clone();
            let ctrl_progress = self.clone();
            let ctrl_new_tab = self.clone();
            let ctrl_finished = self.clone();
            let ctrl_favicon = self.clone();

            WebViewCallbacks {
                on_title_changed: Rc::new(move |id, title| {
                    {
                        let mut inner = ctrl_title.inner.borrow_mut();
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            tab.title = title;
                        }
                    }
                    ctrl_title.persist_session();
                    ctrl_title.refresh_ui();
                }),
                on_uri_changed: Rc::new(move |id, uri| {
                    ctrl_uri.apply_zoom_for_uri(id, &uri);
                    {
                        let mut inner = ctrl_uri.inner.borrow_mut();
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            tab.url = uri.clone();
                            if tab.title == "New Tab" || tab.title.trim().is_empty() {
                                tab.title = fallback_title(&uri);
                            }
                        }
                    }
                    ctrl_uri.persist_session();
                    ctrl_uri.refresh_ui();
                }),
                on_loading_changed: Rc::new(move |id, loading| {
                    {
                        let mut inner = ctrl_loading.inner.borrow_mut();
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            tab.is_loading = loading;
                        }
                    }
                    ctrl_loading.refresh_ui();
                }),
                on_progress_changed: Rc::new(move |id, progress| {
                    if ctrl_progress.inner.borrow().tabs.active_id() == Some(id) {
                        ctrl_progress.update_progress(progress);
                    }
                }),
                on_open_new_tab: Rc::new(move |url| {
                    ctrl_new_tab.open_url_in_new_tab(url);
                }),
                on_load_finished: Rc::new(move |id, url, title| {
                    if url.is_empty() {
                        return;
                    }
                    {
                        let mut inner = ctrl_finished.inner.borrow_mut();
                        let title = if title.trim().is_empty() {
                            fallback_title(&url)
                        } else {
                            title
                        };
                        inner
                            .history
                            .record_visit(&url, &title, current_unix_time());
                    }
                    let history = ctrl_finished.inner.borrow().history.clone();
                    if let Err(error) = history.save(&ctrl_finished.history_path) {
                        eprintln!("pane: failed to save browsing history: {error}");
                    }
                    if ctrl_finished.inner.borrow().tabs.active_id() == Some(id)
                        && ctrl_finished.address_entry.has_focus()
                    {
                        ctrl_finished.update_autocomplete(&ctrl_finished.address_entry.text());
                    }
                }),
                on_favicon_changed: Rc::new(move |id, favicon| {
                    let mut inner = ctrl_favicon.inner.borrow_mut();
                    if let Some(favicon) = favicon {
                        inner.favicons.insert(id, favicon);
                    } else {
                        inner.favicons.remove(&id);
                    }
                    drop(inner);
                    ctrl_favicon.rebuild_sidebar_rows();
                }),
            }
        };

        let initial_zoom = normalized_host(initial_url)
            .map(|host| self.inner.borrow().settings.zoom_for_host(&host))
            .unwrap_or(1.0);
        let wv = build_webview(
            tab_id,
            initial_url,
            initial_zoom,
            &self.session,
            &self.shield,
            callbacks,
        );
        let new_tab_view = { self.inner.borrow_mut().new_tab_views.remove(&tab_id) };
        if let Some(new_tab_view) = new_tab_view {
            self.stack.remove(&new_tab_view);
        }
        self.stack.add_named(&wv, Some(&tab_id.to_string()));

        {
            let mut inner = self.inner.borrow_mut();
            inner.webviews.insert(tab_id, wv.clone());
            if let Some(tab) = inner.tabs.get_mut(tab_id) {
                tab.is_built = true;
            }
        }

        wv
    }

    fn toggle_shield_for_active_site(&self) {
        let host = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|t| normalized_host(&t.url));
        let Some(host) = host else {
            return;
        };
        self.shield.toggle_host(&host);
        self.persist_session();
        self.refresh_chrome();
        if let Some(wv) = self.active_webview() {
            wv.reload();
        }
    }

    fn active_webview(&self) -> Option<WebView> {
        let inner = self.inner.borrow();
        let active_id = inner.tabs.active_id()?;
        inner.webviews.get(&active_id).cloned()
    }

    fn refresh_ui(&self) {
        self.rebuild_sidebar_rows();
        self.refresh_chrome();
    }

    fn rebuild_sidebar_rows(&self) {
        while let Some(child) = self.tab_list_box.first_child() {
            self.tab_list_box.remove(&child);
        }

        let (tabs_snapshot, active_id) = {
            let inner = self.inner.borrow();
            (inner.tabs.tabs().to_vec(), inner.tabs.active_id())
        };

        for tab in tabs_snapshot {
            let is_active = Some(tab.id) == active_id;
            let is_lazy = !tab.is_built && !tab.url.is_empty();

            let row = GtkBox::new(Orientation::Horizontal, 2);
            row.add_css_class("pane-tab-row");
            if is_active {
                row.add_css_class("active");
            }
            if is_lazy {
                row.add_css_class("lazy");
            }

            let label_box = GtkBox::new(Orientation::Horizontal, 0);
            let favicon = self.inner.borrow().favicons.get(&tab.id).cloned();
            if let Some(favicon) = favicon {
                let image = gtk4::Image::from_paintable(Some(&favicon));
                image.set_pixel_size(16);
                image.add_css_class("pane-tab-favicon");
                label_box.append(&image);
            } else if tab.is_loading {
                let spinner = gtk4::Spinner::new();
                spinner.set_spinning(true);
                label_box.append(&spinner);
            } else {
                let status = GtkBox::new(Orientation::Horizontal, 0);
                status.set_size_request(12, 12);
                status.add_css_class("pane-tab-status");
                label_box.append(&status);
            }

            let title = Label::new(Some(tab.display_title()));
            title.add_css_class("pane-tab-title");
            title.set_halign(Align::Start);
            title.set_hexpand(true);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            label_box.append(&title);

            let select_btn = Button::new();
            select_btn.add_css_class("pane-tab-select");
            select_btn.set_hexpand(true);
            select_btn.set_child(Some(&label_box));
            if !tab.url.is_empty() {
                select_btn.set_tooltip_text(Some(&tab.url));
            }
            {
                let ctrl = self.clone();
                let tab_id = tab.id;
                select_btn.connect_clicked(move |_| {
                    ctrl.activate_tab(tab_id, true);
                });
            }

            let close_btn = icon_button("pane-close-symbolic", "Close Tab (Ctrl+W)");
            close_btn.add_css_class("pane-tab-close");
            {
                let ctrl = self.clone();
                let tab_id = tab.id;
                close_btn.connect_clicked(move |_| {
                    ctrl.close_tab(tab_id);
                });
            }

            row.append(&select_btn);
            row.append(&close_btn);
            self.tab_list_box.append(&row);
        }
    }

    fn refresh_chrome(&self) {
        let (active_tab, active_wv) = {
            let inner = self.inner.borrow();
            let active = inner.tabs.active().cloned();
            let wv = active
                .as_ref()
                .and_then(|t| inner.webviews.get(&t.id).cloned());
            (active, wv)
        };

        if let Some(tab) = active_tab.as_ref() {
            let title = if tab.url.is_empty() {
                "Pane".to_string()
            } else {
                format!("{} — Pane", tab.display_title())
            };
            self.window.set_title(Some(&title));

            if !self.address_entry.has_focus() && self.address_entry.text().as_str() != tab.url {
                self.address_entry.set_text(&tab.url);
            }
            let zoom = normalized_host(&tab.url)
                .map(|host| self.inner.borrow().settings.zoom_for_host(&host))
                .unwrap_or(1.0);
            self.zoom_label.set_text(&format!("{:.0}%", zoom * 100.0));
        }

        if let Some(wv) = active_wv.as_ref() {
            self.back_btn.set_sensitive(wv.can_go_back());
            self.forward_btn.set_sensitive(wv.can_go_forward());
            self.reload_btn.set_sensitive(true);
            set_button_icon(
                &self.reload_btn,
                if wv.is_loading() {
                    "pane-stop-symbolic"
                } else {
                    "pane-reload-symbolic"
                },
                16,
            );
            self.update_progress(wv.estimated_load_progress());
        } else {
            self.back_btn.set_sensitive(false);
            self.forward_btn.set_sensitive(false);
            self.reload_btn.set_sensitive(false);
            set_button_icon(&self.reload_btn, "pane-reload-symbolic", 16);
            self.progress_bar.set_visible(false);
        }

        let host = active_tab.as_ref().and_then(|t| normalized_host(&t.url));
        let global_on = self.shield.is_enabled();
        set_button_icon(
            &self.global_shield_btn,
            if global_on {
                "pane-shield-on-symbolic"
            } else {
                "pane-shield-off-symbolic"
            },
            16,
        );
        self.global_shield_btn.set_tooltip_text(Some(if global_on {
            "Disable global Shield"
        } else {
            "Enable global Shield"
        }));

        match host {
            Some(ref h) => {
                self.site_shield_btn.set_sensitive(global_on);
                let active = self.shield.is_active_for(Some(h));
                set_button_icon(
                    &self.site_shield_btn,
                    if active {
                        "pane-shield-on-symbolic"
                    } else {
                        "pane-shield-off-symbolic"
                    },
                    16,
                );
                if active {
                    self.site_shield_btn.remove_css_class("pane-shield-paused");
                } else {
                    self.site_shield_btn.add_css_class("pane-shield-paused");
                }
                self.site_shield_btn.set_tooltip_text(Some(&format!(
                    "{} on {h}",
                    if active {
                        "Click to pause Shield"
                    } else {
                        "Click to resume Shield"
                    }
                )));
            }
            None => {
                self.site_shield_btn.set_sensitive(false);
                set_button_icon(&self.site_shield_btn, "pane-shield-on-symbolic", 16);
                self.site_shield_btn.remove_css_class("pane-shield-paused");
                self.site_shield_btn
                    .set_tooltip_text(Some("Shield applies to web pages"));
            }
        }
    }

    fn update_progress(&self, progress: f64) {
        if progress > 0.0 && progress < 1.0 {
            self.progress_bar.set_fraction(progress);
            self.progress_bar.set_visible(true);
        } else {
            self.progress_bar.set_visible(false);
        }
    }

    fn persist_session(&self) {
        let data = {
            let inner = self.inner.borrow();
            SessionData::from_runtime(
                inner.tabs.tabs(),
                inner.tabs.active_id(),
                self.shield.is_enabled(),
                self.shield.paused_hosts(),
                inner.sidebar_visible,
            )
        };
        if let Err(err) = save_session(&session_path(), &data) {
            eprintln!("pane: failed to save session: {err}");
        }
    }
}

fn build_blank_placeholder() -> GtkBox {
    let container = GtkBox::new(Orientation::Vertical, 6);
    container.set_valign(Align::Center);
    container.set_halign(Align::Center);
    container.set_hexpand(true);
    container.set_vexpand(true);

    let title = Label::new(Some("Pane"));
    title.add_css_class("pane-blank-title");

    let hints = Label::new(Some(
        "Ctrl+L address  ·  Ctrl+T new tab  ·  Ctrl+S sidebar  ·  F12 inspector",
    ));
    hints.add_css_class("pane-blank-hints");

    container.append(&title);
    container.append(&hints);
    container
}

fn preset_search_engine(index: u32) -> Option<SearchEngine> {
    SearchEngine::all_presets().get(index as usize).cloned()
}

fn current_unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
