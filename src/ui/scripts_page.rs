use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    glib, Align, Box as GtkBox, Button, Entry, Label, Orientation, ScrolledWindow, Switch,
    TextView, WrapMode,
};
use uuid::Uuid;

use crate::core::userscripts::{
    fetch_script_code, Userscript, UserscriptStore, DEFAULT_SCRIPT_TEMPLATE,
};

type StoreSlot = Rc<RefCell<UserscriptStore>>;
type RenderFn = Rc<dyn Fn()>;
type RenderSlot = Rc<RefCell<Option<RenderFn>>>;

pub struct ScriptsPageCallbacks {
    pub on_change: Rc<dyn Fn(UserscriptStore)>,
}

#[derive(Clone)]
struct ScriptsState {
    store: StoreSlot,
    selected_id: Rc<RefCell<Option<Uuid>>>,
    on_change: Rc<dyn Fn(UserscriptStore)>,
    list_box: GtkBox,
    title_label: Label,
    meta_label: Label,
    status_label: Label,
    editor: TextView,
    update_btn: Button,
    save_btn: Button,
    delete_btn: Button,
    render: RenderSlot,
}

impl ScriptsState {
    fn commit(&self) {
        let store = self.store.borrow().clone();
        let _ = store.save(&UserscriptStore::store_path());
        (self.on_change)(store);
        if let Some(cb) = self.render.borrow().as_ref() {
            cb();
        }
    }

    fn load_selected_into_editor(&self) {
        let selected = *self.selected_id.borrow();
        let store = self.store.borrow();
        let script = selected
            .and_then(|id| store.scripts.iter().find(|s| s.id == id))
            .or_else(|| store.scripts.first());

        if let Some(script) = script {
            *self.selected_id.borrow_mut() = Some(script.id);
            self.title_label.set_text(&script.name);
            let matches = if script.matches.is_empty() {
                "none".to_string()
            } else {
                script.matches.join(", ")
            };
            let grants = if script.grants.is_empty() {
                "none".to_string()
            } else {
                script.grants.join(", ")
            };
            let source = script.source_url.as_deref().unwrap_or("Local script");
            let desc = if script.description.trim().is_empty() {
                String::new()
            } else {
                format!(" · {}", script.description.trim())
            };
            self.meta_label.set_text(&format!(
                "v{} · @match {} · @grant {} · {}{}",
                script.version, matches, grants, source, desc
            ));
            self.editor.buffer().set_text(&script.code);
            self.editor.set_editable(true);
            self.save_btn.set_sensitive(true);
            self.delete_btn.set_sensitive(true);
            self.update_btn.set_sensitive(script.source_url.is_some());
        } else {
            *self.selected_id.borrow_mut() = None;
            self.title_label.set_text("No userscript selected");
            self.meta_label
                .set_text("Create a new script or install one from an HTTPS .user.js URL.");
            self.editor.buffer().set_text("");
            self.editor.set_editable(false);
            self.save_btn.set_sensitive(false);
            self.delete_btn.set_sensitive(false);
            self.update_btn.set_sensitive(false);
        }
    }
}

pub fn build(store: UserscriptStore, callbacks: ScriptsPageCallbacks) -> GtkBox {
    let initial_selected = store.scripts.first().map(|s| s.id);
    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("pane-internal-page");
    root.set_hexpand(true);
    root.set_vexpand(true);

    // Left rail: script list and install actions.
    let rail = GtkBox::new(Orientation::Vertical, 8);
    rail.add_css_class("pane-settings-rail");
    rail.set_hexpand(false);

    let rail_title = Label::new(Some("Userscripts"));
    rail_title.add_css_class("pane-section-label");
    rail_title.set_halign(Align::Start);
    rail.append(&rail_title);

    let rail_actions = GtkBox::new(Orientation::Horizontal, 6);
    let new_btn = Button::with_label("New Script");
    new_btn.add_css_class("flat");
    new_btn.add_css_class("pane-outlined-action");
    new_btn.set_hexpand(true);
    let check_updates_btn = Button::with_label("Check Updates");
    check_updates_btn.add_css_class("flat");
    check_updates_btn.add_css_class("pane-outlined-action");
    rail_actions.append(&new_btn);
    rail_actions.append(&check_updates_btn);
    rail.append(&rail_actions);

    let url_row = GtkBox::new(Orientation::Horizontal, 6);
    let url_entry = Entry::new();
    url_entry.set_placeholder_text(Some("https://…/*.user.js"));
    url_entry.set_hexpand(true);
    url_entry.set_width_chars(10);
    url_entry.set_max_width_chars(15);
    let install_btn = Button::with_label("Install");
    install_btn.add_css_class("flat");
    install_btn.add_css_class("pane-outlined-action");
    url_row.append(&url_entry);
    url_row.append(&install_btn);
    rail.append(&url_row);

    let list_box = GtkBox::new(Orientation::Vertical, 4);
    let list_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&list_box)
        .build();
    rail.append(&list_scroll);
    root.append(&rail);

    // Right pane: metadata header + built-in code editor.
    let content = GtkBox::new(Orientation::Vertical, 12);
    content.add_css_class("pane-settings-content");
    content.set_hexpand(true);
    content.set_vexpand(true);

    let header = GtkBox::new(Orientation::Horizontal, 8);
    let title_box = GtkBox::new(Orientation::Vertical, 3);
    title_box.set_hexpand(true);
    let title_label = Label::new(Some("Userscripts"));
    title_label.add_css_class("pane-settings-title");
    title_label.set_halign(Align::Start);
    title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let meta_label = Label::new(None);
    meta_label.add_css_class("pane-settings-caption");
    meta_label.set_halign(Align::Start);
    meta_label.set_wrap(true);
    meta_label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    meta_label.set_lines(2);
    meta_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    title_box.append(&title_label);
    title_box.append(&meta_label);

    let save_btn = Button::with_label("Save & Apply");
    save_btn.add_css_class("flat");
    save_btn.add_css_class("pane-welcome-primary");
    let update_btn = Button::with_label("Update");
    update_btn.add_css_class("flat");
    update_btn.add_css_class("pane-outlined-action");
    let delete_btn = Button::with_label("Delete");
    delete_btn.add_css_class("flat");
    delete_btn.add_css_class("pane-settings-danger");

    content.append(&title_box);
    header.set_halign(Align::End);
    header.append(&update_btn);
    header.append(&delete_btn);
    header.append(&save_btn);
    content.append(&header);

    let status_label = Label::new(Some(
        "Supports Tampermonkey metadata (@match, @include, @exclude, @grant, @run-at) and GM.* APIs.",
    ));
    status_label.add_css_class("pane-settings-caption");
    status_label.set_halign(Align::Start);
    status_label.set_wrap(true);
    content.append(&status_label);

    let editor = TextView::new();
    editor.set_monospace(true);
    editor.set_wrap_mode(WrapMode::None);
    editor.set_top_margin(12);
    editor.set_bottom_margin(12);
    editor.set_left_margin(14);
    editor.set_right_margin(14);
    editor.add_css_class("pane-code-editor");

    let editor_scroll = ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .child(&editor)
        .build();
    editor_scroll.add_css_class("pane-code-editor-frame");
    content.append(&editor_scroll);
    root.append(&content);

    let state = ScriptsState {
        store: Rc::new(RefCell::new(store)),
        selected_id: Rc::new(RefCell::new(initial_selected)),
        on_change: callbacks.on_change,
        list_box,
        title_label,
        meta_label,
        status_label,
        editor,
        update_btn,
        save_btn,
        delete_btn,
        render: Rc::new(RefCell::new(None)),
    };

    {
        let st = state.clone();
        let render_fn: RenderFn = Rc::new(move || {
            while let Some(child) = st.list_box.first_child() {
                st.list_box.remove(&child);
            }
            let selected = *st.selected_id.borrow();
            let scripts = st.store.borrow().scripts.clone();
            if scripts.is_empty() {
                let empty = Label::new(Some("No userscripts installed"));
                empty.add_css_class("pane-settings-caption");
                empty.set_halign(Align::Start);
                st.list_box.append(&empty);
            } else {
                for script in scripts {
                    let row = GtkBox::new(Orientation::Horizontal, 6);
                    row.add_css_class("pane-script-row");
                    if Some(script.id) == selected {
                        row.add_css_class("selected");
                    }

                    let select_btn = Button::new();
                    select_btn.add_css_class("flat");
                    select_btn.set_hexpand(true);
                    let col = GtkBox::new(Orientation::Vertical, 1);
                    let name = Label::new(Some(&script.name));
                    name.set_halign(Align::Start);
                    name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let sub = Label::new(Some(&format!("v{}", script.version)));
                    sub.add_css_class("pane-settings-caption");
                    sub.set_halign(Align::Start);
                    col.append(&name);
                    col.append(&sub);
                    select_btn.set_child(Some(&col));

                    {
                        let st_click = st.clone();
                        let id = script.id;
                        select_btn.connect_clicked(move |_| {
                            *st_click.selected_id.borrow_mut() = Some(id);
                            st_click.load_selected_into_editor();
                            if let Some(cb) = st_click.render.borrow().as_ref() {
                                cb();
                            }
                        });
                    }

                    let toggle = Switch::new();
                    toggle.set_active(script.enabled);
                    toggle.set_valign(Align::Center);
                    {
                        let st_toggle = st.clone();
                        let id = script.id;
                        toggle.connect_state_set(move |_sw, enabled| {
                            if let Some(item) = st_toggle
                                .store
                                .borrow_mut()
                                .scripts
                                .iter_mut()
                                .find(|s| s.id == id)
                            {
                                item.enabled = enabled;
                            }
                            st_toggle.status_label.set_text(if enabled {
                                "Userscript enabled for future page loads."
                            } else {
                                "Userscript disabled."
                            });
                            st_toggle.commit();
                            glib::Propagation::Proceed
                        });
                    }

                    row.append(&select_btn);
                    row.append(&toggle);
                    st.list_box.append(&row);
                }
            }
            st.load_selected_into_editor();
        });
        *state.render.borrow_mut() = Some(render_fn);
    }

    // New Script
    {
        let st = state.clone();
        state_connect_new(&new_btn, st);
    }

    // Save & Apply
    {
        let st = state.clone();
        state.save_btn.connect_clicked(move |_| {
            let Some(id) = *st.selected_id.borrow() else {
                return;
            };
            let buf = st.editor.buffer();
            let code = buf
                .text(&buf.start_iter(), &buf.end_iter(), false)
                .to_string();
            if let Some(script) = st
                .store
                .borrow_mut()
                .scripts
                .iter_mut()
                .find(|s| s.id == id)
            {
                script.update_code(code);
            }
            st.status_label
                .set_text("Saved and applied to active and future tabs.");
            st.commit();
        });
    }

    // Delete Script
    {
        let st = state.clone();
        state.delete_btn.connect_clicked(move |_| {
            let Some(id) = *st.selected_id.borrow() else {
                return;
            };
            st.store.borrow_mut().scripts.retain(|s| s.id != id);
            *st.selected_id.borrow_mut() = st.store.borrow().scripts.first().map(|s| s.id);
            st.status_label.set_text("Deleted userscript.");
            st.commit();
        });
    }

    // Install from HTTPS URL
    {
        let st = state.clone();
        let url_entry_for_btn = url_entry.clone();
        let install_action = move |entry: &Entry| {
            let raw_url = entry.text().trim().to_string();
            if raw_url.is_empty() {
                return;
            }
            st.status_label.set_text("Fetching userscript…");
            let (tx, rx) = mpsc::channel();
            let fetch_url = raw_url.clone();
            std::thread::spawn(move || {
                let res = fetch_script_code(&fetch_url).map(|code| (fetch_url, code));
                let _ = tx.send(res);
            });
            let st_poll = st.clone();
            let entry_clear = entry.clone();
            glib::timeout_add_local(Duration::from_millis(60), move || match rx.try_recv() {
                Ok(Ok((source_url, code))) => {
                    let id = st_poll
                        .store
                        .borrow_mut()
                        .upsert_from_code(source_url, code);
                    *st_poll.selected_id.borrow_mut() = Some(id);
                    entry_clear.set_text("");
                    st_poll.status_label.set_text("Installed userscript.");
                    st_poll.commit();
                    glib::ControlFlow::Break
                }
                Ok(Err(err)) => {
                    st_poll
                        .status_label
                        .set_text(&format!("Install failed: {err}"));
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            });
        };

        let install_click = install_action.clone();
        install_btn.connect_clicked(move |_| install_click(&url_entry_for_btn));
        url_entry.connect_activate(move |entry| install_action(entry));
    }

    // Update selected script from source URL
    {
        let st = state.clone();
        state.update_btn.connect_clicked(move |_| {
            let Some(id) = *st.selected_id.borrow() else {
                return;
            };
            let source = st
                .store
                .borrow()
                .scripts
                .iter()
                .find(|s| s.id == id)
                .and_then(|s| s.source_url.clone());
            let Some(url) = source else {
                st.status_label
                    .set_text("This script has no @updateURL / source URL.");
                return;
            };
            st.status_label.set_text("Checking script update…");
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(fetch_script_code(&url));
            });
            let st_poll = st.clone();
            glib::timeout_add_local(Duration::from_millis(60), move || match rx.try_recv() {
                Ok(Ok(code)) => {
                    let mut changed = false;
                    if let Some(script) = st_poll
                        .store
                        .borrow_mut()
                        .scripts
                        .iter_mut()
                        .find(|s| s.id == id)
                    {
                        changed = script.code != code;
                        script.update_code(code);
                    }
                    st_poll.status_label.set_text(if changed {
                        "Updated script to latest version."
                    } else {
                        "Script is already up to date."
                    });
                    st_poll.commit();
                    glib::ControlFlow::Break
                }
                Ok(Err(err)) => {
                    st_poll
                        .status_label
                        .set_text(&format!("Update failed: {err}"));
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            });
        });
    }

    // Check updates across all scripts with source URLs
    {
        let st = state.clone();
        check_updates_btn.connect_clicked(move |_| {
            let snapshot = st.store.borrow().clone();
            if !snapshot.scripts.iter().any(|s| s.source_url.is_some()) {
                st.status_label
                    .set_text("No remote userscripts with @updateURL or source URL.");
                return;
            }
            st.status_label.set_text("Checking all script updates…");
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let mut updated = 0usize;
                let mut results = Vec::new();
                for script in snapshot.scripts {
                    if let Some(url) = script.source_url.as_deref() {
                        if let Ok(code) = fetch_script_code(url) {
                            if code != script.code {
                                updated += 1;
                                results.push((script.id, code));
                            }
                        }
                    }
                }
                let _ = tx.send((updated, results));
            });
            let st_poll = st.clone();
            glib::timeout_add_local(Duration::from_millis(80), move || match rx.try_recv() {
                Ok((updated, results)) => {
                    if !results.is_empty() {
                        let mut store = st_poll.store.borrow_mut();
                        for (id, code) in results {
                            if let Some(script) = store.scripts.iter_mut().find(|s| s.id == id) {
                                script.update_code(code);
                            }
                        }
                    }
                    st_poll.status_label.set_text(&format!(
                        "Update check complete: {updated} script(s) updated."
                    ));
                    st_poll.commit();
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            });
        });
    }

    if let Some(cb) = state.render.borrow().as_ref() {
        cb();
    }
    root
}

fn state_connect_new(new_btn: &Button, st: ScriptsState) {
    new_btn.connect_clicked(move |_| {
        let script = Userscript::from_code(DEFAULT_SCRIPT_TEMPLATE.to_string(), None);
        let id = script.id;
        st.store.borrow_mut().scripts.insert(0, script);
        *st.selected_id.borrow_mut() = Some(id);
        st.status_label
            .set_text("Created new userscript template. Edit and click Save & Apply.");
        st.commit();
    });
}
