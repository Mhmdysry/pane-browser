use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FileDialog, Label, Orientation, ScrolledWindow};
use uuid::Uuid;

use crate::core::bookmarks::BookmarkStore;
use crate::ui::icons::icon_image;
use crate::ui::modals::present_action_modal;

type StoreSlot = Rc<RefCell<BookmarkStore>>;
type RenderSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct BookmarksPageCallbacks {
    pub on_change: Rc<dyn Fn(BookmarkStore)>,
    pub on_open_url: Rc<dyn Fn(String, bool)>,
}

#[derive(Clone)]
struct BookmarksState {
    store: StoreSlot,
    selected_folder: Rc<RefCell<Option<Option<Uuid>>>>,
    search_query: Rc<RefCell<String>>,
    on_change: Rc<dyn Fn(BookmarkStore)>,
    on_open_url: Rc<dyn Fn(String, bool)>,
    status: Label,
    render_folders: RenderSlot,
    render_items: RenderSlot,
}

impl BookmarksState {
    fn commit(&self) {
        (self.on_change)(self.store.borrow().clone());
        if let Some(cb) = self.render_folders.borrow().as_ref() {
            cb();
        }
        if let Some(cb) = self.render_items.borrow().as_ref() {
            cb();
        }
    }
}

pub fn build(store: BookmarkStore, callbacks: BookmarksPageCallbacks) -> GtkBox {
    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("pane-internal-page");
    root.set_hexpand(true);
    root.set_vexpand(true);

    let rail = GtkBox::new(Orientation::Vertical, 6);
    rail.add_css_class("pane-settings-rail");
    let rail_title = Label::new(Some("Folders"));
    rail_title.add_css_class("pane-section-label");
    rail_title.set_halign(Align::Start);
    rail.append(&rail_title);

    let folders_box = GtkBox::new(Orientation::Vertical, 4);
    let folders_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&folders_box)
        .build();
    rail.append(&folders_scroll);

    let new_folder_row = GtkBox::new(Orientation::Horizontal, 4);
    let new_folder_entry = Entry::new();
    new_folder_entry.set_placeholder_text(Some("New folder…"));
    new_folder_entry.set_hexpand(true);
    new_folder_entry.set_width_chars(9);
    new_folder_entry.set_max_width_chars(14);
    rail.set_hexpand(false);
    let add_folder_btn = Button::with_label("Add");
    add_folder_btn.add_css_class("flat");
    add_folder_btn.add_css_class("pane-outlined-action");
    new_folder_row.append(&new_folder_entry);
    new_folder_row.append(&add_folder_btn);
    rail.append(&new_folder_row);
    root.append(&rail);

    let content = GtkBox::new(Orientation::Vertical, 16);
    content.add_css_class("pane-settings-content");
    content.set_hexpand(true);

    let header = GtkBox::new(Orientation::Horizontal, 8);
    let heading = Label::new(Some("Bookmarks"));
    heading.add_css_class("pane-settings-title");
    heading.set_halign(Align::Start);
    heading.set_hexpand(true);

    let import_btn = Button::with_label("Import HTML…");
    import_btn.add_css_class("flat");
    import_btn.add_css_class("pane-outlined-action");
    let export_btn = Button::with_label("Export HTML…");
    export_btn.add_css_class("flat");
    export_btn.add_css_class("pane-outlined-action");
    header.append(&heading);
    header.append(&import_btn);
    header.append(&export_btn);
    content.append(&header);

    let controls_row = GtkBox::new(Orientation::Horizontal, 8);
    let search_entry = Entry::new();
    search_entry.set_placeholder_text(Some("Search bookmarks by title or URL…"));
    search_entry.set_hexpand(true);
    search_entry.set_width_chars(10);
    search_entry.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("pane-search-symbolic"),
    );
    search_entry.set_icon_activatable(gtk4::EntryIconPosition::Primary, false);
    let add_bookmark_btn = Button::with_label("+ Add Bookmark");
    add_bookmark_btn.add_css_class("flat");
    add_bookmark_btn.add_css_class("pane-settings-action");
    controls_row.append(&search_entry);
    controls_row.append(&add_bookmark_btn);
    content.append(&controls_row);

    let status = Label::new(None);
    status.add_css_class("pane-settings-caption");
    status.set_halign(Align::Start);
    status.set_wrap(true);
    status.set_visible(false);
    content.append(&status);

    let items_box = GtkBox::new(Orientation::Vertical, 8);
    content.append(&items_box);

    let scroller = ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&crate::ui::clamp::centered(&content, 920))
        .build();
    root.append(&scroller);

    let state = BookmarksState {
        store: Rc::new(RefCell::new(store)),
        selected_folder: Rc::new(RefCell::new(None)),
        search_query: Rc::new(RefCell::new(String::new())),
        on_change: callbacks.on_change,
        on_open_url: callbacks.on_open_url,
        status: status.clone(),
        render_folders: Rc::new(RefCell::new(None)),
        render_items: Rc::new(RefCell::new(None)),
    };

    {
        let state_ref = state.clone();
        let folders_box_ref = folders_box.clone();
        *state.render_folders.borrow_mut() = Some(Rc::new(move || {
            rebuild_folders(&folders_box_ref, &state_ref);
        }));
    }
    {
        let state_ref = state.clone();
        let items_box_ref = items_box.clone();
        *state.render_items.borrow_mut() = Some(Rc::new(move || {
            rebuild_items(&items_box_ref, &state_ref);
        }));
    }

    if let Some(cb) = state.render_folders.borrow().as_ref() {
        cb();
    }
    if let Some(cb) = state.render_items.borrow().as_ref() {
        cb();
    }

    {
        let state = state.clone();
        let entry = new_folder_entry.clone();
        let add_folder = move || {
            let name = entry.text().to_string();
            let created = state.store.borrow_mut().add_folder(&name, None);
            if let Some(id) = created {
                entry.set_text("");
                *state.selected_folder.borrow_mut() = Some(Some(id));
                state.status.set_visible(true);
                state.status.set_text("Created bookmark folder.");
                state.commit();
            } else {
                state.status.set_visible(true);
                state.status.set_text("Enter a folder name.");
            }
        };
        let add_folder_btn_cb = add_folder.clone();
        add_folder_btn.connect_clicked(move |_| add_folder_btn_cb());
        new_folder_entry.connect_activate(move |_| add_folder());
    }

    {
        let state = state.clone();
        search_entry.connect_changed(move |entry| {
            *state.search_query.borrow_mut() = entry.text().to_string();
            if let Some(cb) = state.render_items.borrow().as_ref() {
                cb();
            }
        });
    }

    {
        let state = state.clone();
        add_bookmark_btn.connect_clicked(move |btn| {
            let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            open_bookmark_editor(parent.as_ref(), &state, None);
        });
    }

    {
        let state = state.clone();
        import_btn.connect_clicked(move |btn| {
            let dialog = FileDialog::new();
            let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            dialog.open(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let state = state.clone();
                move |result| {
                    if let Ok(file) = result {
                        let Some(path) = file.path() else {
                            state.status.set_visible(true);
                            state
                                .status
                                .set_text("Import failed: choose a local HTML file.");
                            return;
                        };
                        match fs::read_to_string(&path) {
                            Ok(html) => {
                                let count = state.store.borrow_mut().import_netscape_html(&html);
                                state.status.set_visible(true);
                                state.status.set_text(&format!(
                                    "Imported {count} bookmark(s) from Netscape HTML."
                                ));
                                state.commit();
                            }
                            Err(err) => {
                                state.status.set_visible(true);
                                state.status.set_text(&format!("Import failed: {err}"));
                            }
                        }
                    }
                }
            });
        });
    }

    {
        let state = state.clone();
        export_btn.connect_clicked(move |btn| {
            let dialog = FileDialog::new();
            dialog.set_initial_name(Some("pane-bookmarks.html"));
            let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            dialog.save(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let state = state.clone();
                move |result| {
                    if let Ok(file) = result {
                        let Some(path) = file.path() else {
                            state.status.set_visible(true);
                            state
                                .status
                                .set_text("Export failed: choose a local destination.");
                            return;
                        };
                        let html = state.store.borrow().export_netscape_html();
                        match fs::write(&path, html) {
                            Ok(()) => {
                                state.status.set_visible(true);
                                state
                                    .status
                                    .set_text("Exported bookmarks as Netscape HTML.");
                            }
                            Err(err) => {
                                state.status.set_visible(true);
                                state.status.set_text(&format!("Export failed: {err}"));
                            }
                        }
                    }
                }
            });
        });
    }

    root
}

fn rebuild_folders(container: &GtkBox, state: &BookmarksState) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let selected = *state.selected_folder.borrow();
    for (label_text, filter_val) in [("All Bookmarks", None), ("Unsorted", Some(None))] {
        let btn = folder_button(label_text, "pane-bookmark-symbolic", selected == filter_val);
        let state = state.clone();
        btn.connect_clicked(move |_| {
            *state.selected_folder.borrow_mut() = filter_val;
            if let Some(cb) = state.render_folders.borrow().as_ref() {
                cb();
            }
            if let Some(cb) = state.render_items.borrow().as_ref() {
                cb();
            }
        });
        container.append(&btn);
    }

    let folders = state.store.borrow().folders.clone();
    for folder in folders {
        let row = GtkBox::new(Orientation::Horizontal, 4);
        let btn = folder_button(
            &folder.name,
            "pane-folder-symbolic",
            selected == Some(Some(folder.id)),
        );
        btn.set_hexpand(true);
        {
            let state = state.clone();
            let folder_id = folder.id;
            btn.connect_clicked(move |_| {
                *state.selected_folder.borrow_mut() = Some(Some(folder_id));
                if let Some(cb) = state.render_folders.borrow().as_ref() {
                    cb();
                }
                if let Some(cb) = state.render_items.borrow().as_ref() {
                    cb();
                }
            });
        }
        let rename = Button::new();
        rename.set_child(Some(&icon_image("pane-edit-symbolic", 14)));
        rename.add_css_class("flat");
        crate::ui::icons::label_icon_control(&rename, "Rename folder");
        {
            let state = state.clone();
            let folder_id = folder.id;
            let folder_name = folder.name.clone();
            rename.connect_clicked(move |btn| {
                let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
                let body = GtkBox::new(Orientation::Vertical, 8);
                let name_entry = Entry::new();
                name_entry.set_text(&folder_name);
                body.append(&Label::new(Some("Folder name")));
                body.append(&name_entry);
                let state = state.clone();
                present_action_modal(
                    parent.as_ref(),
                    "Rename Folder",
                    None,
                    &body,
                    "Save",
                    false,
                    move || {
                        if state
                            .store
                            .borrow_mut()
                            .rename_folder(folder_id, &name_entry.text())
                        {
                            state.status.set_visible(true);
                            state.status.set_text("Renamed bookmark folder.");
                            state.commit();
                        }
                    },
                );
            });
        }
        let del = Button::new();
        del.set_child(Some(&icon_image("pane-trash-symbolic", 14)));
        del.add_css_class("flat");
        crate::ui::icons::label_icon_control(&del, "Delete folder (moves items out)");
        {
            let state = state.clone();
            let folder_id = folder.id;
            del.connect_clicked(move |_| {
                if state.store.borrow_mut().delete_folder(folder_id) {
                    if *state.selected_folder.borrow() == Some(Some(folder_id)) {
                        *state.selected_folder.borrow_mut() = None;
                    }
                    state.commit();
                }
            });
        }
        row.append(&btn);
        row.append(&rename);
        row.append(&del);
        container.append(&row);
    }
}

fn folder_button(title: &str, icon: &str, active: bool) -> Button {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.append(&icon_image(icon, 16));
    let label = Label::new(Some(title));
    label.set_halign(Align::Start);
    label.set_hexpand(true);
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    row.append(&label);

    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-rail-btn");
    if active {
        button.add_css_class("active");
    }
    button.set_child(Some(&row));
    button
}

fn rebuild_items(container: &GtkBox, state: &BookmarksState) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let filter = *state.selected_folder.borrow();
    let query = state.search_query.borrow().clone();
    let store_ref = state.store.borrow();
    let matches: Vec<_> = store_ref
        .search(&query, filter)
        .into_iter()
        .cloned()
        .collect();

    if matches.is_empty() {
        let empty = Label::new(Some(
            "No bookmarks match here. Press Ctrl+B on any page to save it, or import Netscape HTML.",
        ));
        empty.add_css_class("pane-settings-caption");
        empty.set_halign(Align::Start);
        empty.set_wrap(true);
        container.append(&empty);
        return;
    }

    for item in matches {
        let card = GtkBox::new(Orientation::Horizontal, 10);
        card.add_css_class("pane-settings-section");

        let meta = GtkBox::new(Orientation::Vertical, 2);
        meta.set_hexpand(true);
        let title_label = Label::new(Some(&item.title));
        title_label.set_halign(Align::Start);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_label.add_css_class("pane-site-info-host");

        let sub = match store_ref.folder_name(item.folder_id) {
            Some(folder) => format!("{} · {}", folder, item.url),
            None => item.url.clone(),
        };
        let url_label = Label::new(Some(&sub));
        url_label.set_halign(Align::Start);
        url_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        url_label.add_css_class("pane-settings-caption");
        meta.append(&title_label);
        meta.append(&url_label);
        card.append(&meta);

        let open_btn = Button::with_label("Open");
        open_btn.add_css_class("flat");
        open_btn.add_css_class("pane-settings-action");
        {
            let on_open = state.on_open_url.clone();
            let url = item.url.clone();
            open_btn.connect_clicked(move |_| on_open(url.clone(), false));
        }

        let new_tab_btn = Button::new();
        new_tab_btn.set_child(Some(&icon_image("pane-external-link-symbolic", 15)));
        new_tab_btn.add_css_class("flat");
        crate::ui::icons::label_icon_control(&new_tab_btn, "Open in new tab");
        {
            let on_open = state.on_open_url.clone();
            let url = item.url.clone();
            new_tab_btn.connect_clicked(move |_| on_open(url.clone(), true));
        }

        let edit_btn = Button::new();
        edit_btn.set_child(Some(&icon_image("pane-edit-symbolic", 15)));
        edit_btn.add_css_class("flat");
        crate::ui::icons::label_icon_control(&edit_btn, "Edit bookmark");
        {
            let state = state.clone();
            let item_id = item.id;
            edit_btn.connect_clicked(move |btn| {
                let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
                open_bookmark_editor(parent.as_ref(), &state, Some(item_id));
            });
        }

        let delete_btn = Button::new();
        delete_btn.set_child(Some(&icon_image("pane-trash-symbolic", 15)));
        delete_btn.add_css_class("flat");
        crate::ui::icons::label_icon_control(&delete_btn, "Remove bookmark");
        {
            let state = state.clone();
            let item_id = item.id;
            delete_btn.connect_clicked(move |_| {
                if state.store.borrow_mut().remove_bookmark(item_id) {
                    state.status.set_visible(true);
                    state.status.set_text("Bookmark removed.");
                    state.commit();
                }
            });
        }

        card.append(&open_btn);
        card.append(&new_tab_btn);
        card.append(&edit_btn);
        card.append(&delete_btn);
        container.append(&card);
    }
}

fn open_bookmark_editor(
    parent: Option<&gtk4::Window>,
    state: &BookmarksState,
    editing_id: Option<Uuid>,
) {
    let body = GtkBox::new(Orientation::Vertical, 10);
    let title_entry = Entry::new();
    title_entry.set_placeholder_text(Some("Title"));
    let url_entry = Entry::new();
    url_entry.set_placeholder_text(Some("https://example.com"));

    let folders = state.store.borrow().folders.clone();
    let mut folder_names = vec!["Unsorted".to_string()];
    folder_names.extend(folders.iter().map(|f| f.name.clone()));
    let folder_strs: Vec<&str> = folder_names.iter().map(String::as_str).collect();
    let folder_dropdown = gtk4::DropDown::from_strings(&folder_strs);

    if let Some(id) = editing_id {
        if let Some(existing) = state.store.borrow().items.iter().find(|i| i.id == id) {
            title_entry.set_text(&existing.title);
            url_entry.set_text(&existing.url);
            if let Some(fid) = existing.folder_id {
                if let Some(idx) = folders.iter().position(|f| f.id == fid) {
                    folder_dropdown.set_selected((idx + 1) as u32);
                }
            }
        }
    } else if let Some(Some(fid)) = *state.selected_folder.borrow() {
        if let Some(idx) = folders.iter().position(|f| f.id == fid) {
            folder_dropdown.set_selected((idx + 1) as u32);
        }
    }

    body.append(&Label::new(Some("Title")));
    body.append(&title_entry);
    body.append(&Label::new(Some("URL")));
    body.append(&url_entry);
    body.append(&Label::new(Some("Folder")));
    body.append(&folder_dropdown);

    let title = if editing_id.is_some() {
        "Edit Bookmark"
    } else {
        "Add Bookmark"
    };
    let state = state.clone();
    present_action_modal(
        parent,
        title,
        None,
        &body,
        if editing_id.is_some() { "Save" } else { "Add" },
        false,
        move || {
            let title_val = title_entry.text().to_string();
            let url_val = url_entry.text().to_string();
            let folder_idx = folder_dropdown.selected() as usize;
            let folder_id = if folder_idx == 0 {
                None
            } else {
                folders.get(folder_idx - 1).map(|f| f.id)
            };
            let result = if let Some(id) = editing_id {
                state
                    .store
                    .borrow_mut()
                    .update_bookmark(id, &title_val, &url_val, folder_id)
            } else {
                state
                    .store
                    .borrow_mut()
                    .add_bookmark(&title_val, &url_val, folder_id)
                    .map(|_| ())
            };
            state.status.set_visible(true);
            match result {
                Ok(()) => {
                    state.status.set_text(if editing_id.is_some() {
                        "Bookmark updated."
                    } else {
                        "Bookmark added."
                    });
                    state.commit();
                }
                Err(err) => state.status.set_text(err),
            }
        },
    );
}
