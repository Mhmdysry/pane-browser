use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Entry,
    EventControllerKey, Label, Orientation, ProgressBar, PropagationPhase, ScrolledWindow, Stack,
};
use uuid::Uuid;
use webkit6::prelude::*;
use webkit6::{NetworkSession, WebView};

use crate::core::address::{fallback_title, normalized_host, resolve_input};
use crate::core::session::{load_session, save_session, session_path, SessionData};
use crate::core::tab_model::{TabEntry, TabList};
use crate::ui::shield::ShieldManager;
use crate::ui::webview::{build_persistent_session, build_webview, WebViewCallbacks};

const BLANK_PAGE_NAME: &str = "__pane_blank__";

struct WindowInner {
    tabs: TabList,
    webviews: HashMap<Uuid, WebView>,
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
}

pub fn build_and_present(app: &Application) {
    load_css();

    let restored_session = load_session(&session_path());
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

    let root = GtkBox::new(Orientation::Horizontal, 0);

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

    let new_tab_btn = Button::with_label("+");
    new_tab_btn.add_css_class("pane-nav-btn");
    new_tab_btn.set_tooltip_text(Some("New Tab (Ctrl+T)"));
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

    let global_shield_btn = Button::new();
    global_shield_btn.add_css_class("pane-nav-btn");
    global_shield_btn.set_tooltip_text(Some("Toggle Shield ad blocker globally"));

    sidebar.append(&sidebar_header);
    sidebar.append(&tab_scroll);
    sidebar.append(&global_shield_btn);

    // --- Right main stage ---
    let main_col = GtkBox::new(Orientation::Vertical, 0);
    main_col.set_hexpand(true);
    main_col.set_vexpand(true);

    let topbar = GtkBox::new(Orientation::Horizontal, 6);
    topbar.add_css_class("pane-topbar");

    let toggle_sidebar_btn = Button::with_label("◧");
    toggle_sidebar_btn.add_css_class("pane-nav-btn");
    toggle_sidebar_btn.set_tooltip_text(Some("Toggle Sidebar (Ctrl+S)"));

    let back_btn = Button::with_label("←");
    back_btn.add_css_class("pane-nav-btn");
    back_btn.set_tooltip_text(Some("Back (Alt+Left)"));

    let forward_btn = Button::with_label("→");
    forward_btn.add_css_class("pane-nav-btn");
    forward_btn.set_tooltip_text(Some("Forward (Alt+Right)"));

    let reload_btn = Button::with_label("↻");
    reload_btn.add_css_class("pane-nav-btn");
    reload_btn.set_tooltip_text(Some("Reload (Ctrl+R)"));

    let address_entry = Entry::new();
    address_entry.add_css_class("pane-address");
    address_entry.set_hexpand(true);
    address_entry.set_placeholder_text(Some("Search or enter website"));

    let site_shield_btn = Button::with_label("Shield");
    site_shield_btn.add_css_class("pane-nav-btn");
    site_shield_btn.set_tooltip_text(Some("Pause or resume Shield on this site"));

    let inspector_btn = Button::with_label("{ }");
    inspector_btn.add_css_class("pane-nav-btn");
    inspector_btn.set_tooltip_text(Some("Web Inspector (F12)"));

    topbar.append(&toggle_sidebar_btn);
    topbar.append(&back_btn);
    topbar.append(&forward_btn);
    topbar.append(&reload_btn);
    topbar.append(&address_entry);
    topbar.append(&site_shield_btn);
    topbar.append(&inspector_btn);

    let progress_bar = ProgressBar::new();
    progress_bar.add_css_class("pane-progress");
    progress_bar.set_visible(false);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_named(&build_blank_placeholder(), Some(BLANK_PAGE_NAME));

    main_col.append(&topbar);
    main_col.append(&progress_bar);
    main_col.append(&stack);

    root.append(&sidebar);
    root.append(&main_col);
    window.set_child(Some(&root));

    let controller = BrowserController {
        inner: Rc::new(RefCell::new(WindowInner {
            tabs: tab_list,
            webviews: HashMap::new(),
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
    };

    controller.wire_controls(&new_tab_btn, &toggle_sidebar_btn, &inspector_btn);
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
    ) {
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
                if let Some(url) = resolve_input(&raw) {
                    ctrl.navigate_active(&url);
                }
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
                ctrl.shield.toggle_global();
                ctrl.persist_session();
                ctrl.refresh_chrome();
                if let Some(wv) = ctrl.active_webview() {
                    wv.reload();
                }
            });
        }

        {
            let ctrl = self.clone();
            inspector_btn.connect_clicked(move |_| {
                ctrl.open_inspector();
            });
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

            glib::Propagation::Proceed
        });

        self.window.add_controller(key_ctrl);
    }

    fn focus_address_bar(&self) {
        self.address_entry.grab_focus();
        self.address_entry.select_region(0, -1);
    }

    fn toggle_sidebar(&self) {
        let visible = {
            let mut inner = self.inner.borrow_mut();
            inner.sidebar_visible = !inner.sidebar_visible;
            inner.sidebar_visible
        };
        self.sidebar.set_visible(visible);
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
        let (removed_wv, next_active) = {
            let mut inner = self.inner.borrow_mut();
            inner.tabs.close(id);
            let wv = inner.webviews.remove(&id);
            let next = inner.tabs.active_id();
            (wv, next)
        };

        if let Some(wv) = removed_wv {
            self.stack.remove(&wv);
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
        }

        let has_webview = self.inner.borrow().webviews.contains_key(&id);
        if has_webview {
            self.stack.set_visible_child_name(&id.to_string());
        } else {
            self.stack.set_visible_child_name(BLANK_PAGE_NAME);
        }

        if save {
            self.persist_session();
        }
        self.refresh_ui();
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
            }
        };

        let wv = build_webview(tab_id, initial_url, &self.session, &self.shield, callbacks);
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

            let dot_glyph = if tab.is_loading {
                "◌"
            } else if is_lazy {
                "○"
            } else {
                "●"
            };

            let label_box = GtkBox::new(Orientation::Horizontal, 0);
            let dot = Label::new(Some(dot_glyph));
            dot.add_css_class("pane-tab-dot");

            let title = Label::new(Some(tab.display_title()));
            title.add_css_class("pane-tab-title");
            title.set_halign(Align::Start);
            title.set_hexpand(true);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            label_box.append(&dot);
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

            let close_btn = Button::with_label("×");
            close_btn.add_css_class("pane-tab-close");
            close_btn.set_tooltip_text(Some("Close Tab (Ctrl+W)"));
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
        }

        if let Some(wv) = active_wv.as_ref() {
            self.back_btn.set_sensitive(wv.can_go_back());
            self.forward_btn.set_sensitive(wv.can_go_forward());
            self.reload_btn.set_sensitive(true);
            self.reload_btn
                .set_label(if wv.is_loading() { "×" } else { "↻" });
            self.update_progress(wv.estimated_load_progress());
        } else {
            self.back_btn.set_sensitive(false);
            self.forward_btn.set_sensitive(false);
            self.reload_btn.set_sensitive(false);
            self.reload_btn.set_label("↻");
            self.progress_bar.set_visible(false);
        }

        let host = active_tab
            .as_ref()
            .and_then(|t| normalized_host(&t.url));
        let global_on = self.shield.is_enabled();
        self.global_shield_btn.set_label(if global_on {
            "Shield: On"
        } else {
            "Shield: Off"
        });

        match host {
            Some(ref h) => {
                self.site_shield_btn.set_sensitive(global_on);
                let active = self.shield.is_active_for(Some(h));
                self.site_shield_btn.set_label(if active {
                    "Shield On"
                } else {
                    "Shield Paused"
                });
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
                self.site_shield_btn.set_label("Shield");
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

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
