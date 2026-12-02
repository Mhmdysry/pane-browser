use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Entry, FlowBox, Label, Orientation, Popover,
    ScrolledWindow, SelectionMode,
};
use uuid::Uuid;

use crate::core::pins::{PinEntry, PinFolder};
use crate::core::spaces::{Space, SpaceAccent, SPACE_ICONS};
use crate::core::splits::TabSplit;
use crate::core::tab_model::TabEntry;
use crate::ui::icons::{icon_button, icon_image};

pub struct SidebarSnapshot {
    pub spaces: Vec<Space>,
    pub active_space_id: Uuid,
    pub favorites: Vec<PinEntry>,
    pub folders: Vec<PinFolder>,
    pub folder_pins: HashMap<Uuid, Vec<PinEntry>>,
    pub root_pins: Vec<PinEntry>,
    pub regular_tabs: Vec<TabEntry>,
    pub pin_tabs: HashMap<Uuid, TabEntry>,
    pub active_tab_id: Option<Uuid>,
    pub splits: Vec<TabSplit>,
    pub favicons: HashMap<Uuid, gtk4::gdk::Texture>,
    pub shield_enabled: bool,
}

#[derive(Clone)]
pub struct SidebarCallbacks {
    pub on_new_tab: Rc<dyn Fn()>,
    pub on_select_tab: Rc<dyn Fn(Uuid)>,
    pub on_close_tab: Rc<dyn Fn(Uuid)>,
    pub on_activate_pin: Rc<dyn Fn(Uuid)>,
    pub on_reset_pin_home: Rc<dyn Fn(Uuid)>,
    pub on_pin_tab: Rc<dyn Fn(Uuid, bool)>,
    pub on_unpin: Rc<dyn Fn(Uuid)>,
    pub on_move_pin_to_folder: Rc<dyn Fn(Uuid, Option<Uuid>)>,
    pub on_move_pin_to_space: Rc<dyn Fn(Uuid, Uuid)>,
    pub on_create_folder: Rc<dyn Fn(String)>,
    pub on_toggle_folder: Rc<dyn Fn(Uuid)>,
    pub on_rename_folder: Rc<dyn Fn(Uuid, String)>,
    pub on_delete_folder: Rc<dyn Fn(Uuid)>,
    pub on_move_tab_to_space: Rc<dyn Fn(Uuid, Uuid)>,
    pub on_split_with_tab: Rc<dyn Fn(Uuid)>,
    pub on_unsplit_tab: Rc<dyn Fn(Uuid)>,
    pub on_switch_space: Rc<dyn Fn(Uuid)>,
    pub on_create_space: Rc<dyn Fn(String, SpaceAccent, String, bool)>,
    pub on_update_space: Rc<dyn Fn(Uuid, String, SpaceAccent, String, bool)>,
    pub on_delete_space: Rc<dyn Fn(Uuid)>,
    pub on_toggle_global_shield: Rc<dyn Fn()>,
}

#[derive(Clone)]
pub struct SidebarView {
    root: GtkBox,
    header_space_btn: Button,
    scroll_content: GtkBox,
    space_dock: GtkBox,
    context_popover: Popover,
    space_popover: Popover,
    callbacks: SidebarCallbacks,
    latest_spaces: Rc<RefCell<Vec<Space>>>,
    latest_active_space: Rc<Cell<Uuid>>,
}

impl SidebarView {
    pub fn new(callbacks: SidebarCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 6);
        root.set_width_request(240);
        root.add_css_class("pane-sidebar");

        let header_space_btn = Button::new();
        header_space_btn.add_css_class("pane-space-header");
        root.append(&header_space_btn);

        let scroll_content = GtkBox::new(Orientation::Vertical, 4);
        let scroll = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .vexpand(true)
            .child(&scroll_content)
            .build();
        root.append(&scroll);

        let space_dock = GtkBox::new(Orientation::Horizontal, 3);
        space_dock.add_css_class("pane-space-dock");
        let dock_scroll = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .child(&space_dock)
            .build();
        root.append(&dock_scroll);

        let context_popover = Popover::new();
        context_popover.set_has_arrow(false);
        context_popover.set_parent(&root);

        let space_popover = Popover::new();
        space_popover.set_has_arrow(false);
        space_popover.set_parent(&root);

        let view = Self {
            root,
            header_space_btn,
            scroll_content,
            space_dock,
            context_popover,
            space_popover,
            callbacks,
            latest_spaces: Rc::new(RefCell::new(Vec::new())),
            latest_active_space: Rc::new(Cell::new(Uuid::nil())),
        };
        {
            let view = view.clone_handles();
            let header_space_btn = view.header_space_btn.clone();
            header_space_btn.connect_clicked(move |_| {
                if let Some(space) = view
                    .latest_spaces
                    .borrow()
                    .iter()
                    .find(|space| space.id == view.latest_active_space.get())
                    .cloned()
                {
                    view.show_space_editor(Some(space));
                }
            });
        }
        view
    }

    pub fn widget(&self) -> GtkBox {
        self.root.clone()
    }

    pub fn refresh(&self, snapshot: &SidebarSnapshot) {
        while let Some(child) = self.scroll_content.first_child() {
            self.scroll_content.remove(&child);
        }
        while let Some(child) = self.space_dock.first_child() {
            self.space_dock.remove(&child);
        }

        self.latest_active_space.set(snapshot.active_space_id);
        *self.latest_spaces.borrow_mut() = snapshot.spaces.clone();
        let active_space = snapshot
            .spaces
            .iter()
            .find(|space| space.id == snapshot.active_space_id);
        if let Some(space) = active_space {
            let title = GtkBox::new(Orientation::Horizontal, 8);
            title.append(&icon_image(&space.icon_name(), 18));
            let name = Label::new(Some(&space.name));
            name.set_halign(Align::Start);
            name.set_hexpand(true);
            name.add_css_class("pane-space-title");
            title.append(&name);
            title.append(&icon_image("pane-settings-symbolic", 14));
            self.header_space_btn.set_child(Some(&title));
            self.header_space_btn
                .set_tooltip_text(Some("Edit current Space"));
        }

        if !snapshot.favorites.is_empty() {
            self.scroll_content.append(&section_label("Favorites"));
            let favorites = FlowBox::new();
            favorites.set_max_children_per_line(3);
            favorites.set_min_children_per_line(2);
            favorites.set_homogeneous(true);
            favorites.set_row_spacing(5);
            favorites.set_column_spacing(5);
            favorites.set_selection_mode(SelectionMode::None);
            for pin in &snapshot.favorites {
                let tile = self.favorite_tile(pin, snapshot);
                favorites.insert(&tile, -1);
            }
            self.scroll_content.append(&favorites);
        }

        let heading = GtkBox::new(Orientation::Horizontal, 4);
        heading.append(&section_label("Pinned"));
        let add_folder = icon_button("pane-plus-symbolic", "Create Pin Folder");
        add_folder.add_css_class("pane-small-action");
        {
            let callbacks = self.callbacks.clone();
            let popover = self.context_popover.clone();
            add_folder.connect_clicked(move |_| {
                let form = GtkBox::new(Orientation::Vertical, 6);
                let name = Entry::new();
                name.set_placeholder_text(Some("Folder name"));
                let create = Button::with_label("Create Folder");
                form.append(&name);
                form.append(&create);
                let callbacks = callbacks.clone();
                let name_entry = name.clone();
                let popover_for_create = popover.clone();
                create.connect_clicked(move |_| {
                    (callbacks.on_create_folder)(name_entry.text().to_string());
                    popover_for_create.popdown();
                });
                popover.set_child(Some(&form));
                popover.popup();
            });
        }
        heading.append(&add_folder);
        self.scroll_content.append(&heading);

        for pin in &snapshot.root_pins {
            self.scroll_content.append(&self.pin_row(pin, snapshot));
        }
        for folder in &snapshot.folders {
            self.scroll_content
                .append(&self.folder_section(folder, snapshot));
        }

        self.scroll_content.append(&section_divider());

        let tabs_heading = GtkBox::new(Orientation::Horizontal, 4);
        tabs_heading.append(&section_label("Tabs"));
        let new_tab = icon_button("pane-plus-symbolic", "New Tab (Ctrl+T)");
        new_tab.add_css_class("pane-small-action");
        {
            let on_new_tab = self.callbacks.on_new_tab.clone();
            new_tab.connect_clicked(move |_| on_new_tab());
        }
        tabs_heading.append(&new_tab);
        self.scroll_content.append(&tabs_heading);

        for tab in &snapshot.regular_tabs {
            self.scroll_content.append(&self.tab_row(tab, snapshot));
        }

        for split in &snapshot.splits {
            self.scroll_content
                .append(&self.split_pill(split, snapshot));
        }

        for space in &snapshot.spaces {
            let button = icon_button(&space.icon_name(), &space.name);
            button.add_css_class("pane-space-btn");
            if space.id == snapshot.active_space_id {
                button.add_css_class("active");
            }
            let on_switch_space = self.callbacks.on_switch_space.clone();
            let space_id = space.id;
            button.connect_clicked(move |_| on_switch_space(space_id));
            self.space_dock.append(&button);
        }
        let new_space = icon_button("pane-plus-symbolic", "Create Space");
        new_space.add_css_class("pane-space-btn");
        {
            let view = self.clone_handles();
            new_space.connect_clicked(move |_| view.show_space_editor(None));
        }
        self.space_dock.append(&new_space);

        let shield = icon_button(
            if snapshot.shield_enabled {
                "pane-shield-on-symbolic"
            } else {
                "pane-shield-off-symbolic"
            },
            "Toggle Shield",
        );
        shield.add_css_class("pane-space-btn");
        {
            let on_toggle = self.callbacks.on_toggle_global_shield.clone();
            shield.connect_clicked(move |_| on_toggle());
        }
        self.space_dock.append(&shield);
    }

    fn favorite_tile(&self, pin: &PinEntry, snapshot: &SidebarSnapshot) -> Button {
        let button = Button::new();
        button.add_css_class("pane-fav-tile");
        button.set_tooltip_text(Some(&format!("{}\n{}", pin.title, pin.home_url)));
        let content = GtkBox::new(Orientation::Vertical, 3);
        content.set_halign(Align::Center);
        if let Some(texture) = snapshot
            .pin_tabs
            .get(&pin.id)
            .and_then(|tab| snapshot.favicons.get(&tab.id))
        {
            let icon = gtk4::Image::from_paintable(Some(texture));
            icon.set_pixel_size(18);
            content.append(&icon);
        } else {
            let initial = pin
                .title
                .chars()
                .find(|character| character.is_ascii_alphanumeric())
                .unwrap_or('?')
                .to_ascii_uppercase()
                .to_string();
            let label = Label::new(Some(&initial));
            label.add_css_class("pane-fav-initial");
            content.append(&label);
        }
        let title = Label::new(Some(&pin.title));
        title.add_css_class("pane-fav-title");
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        content.append(&title);
        button.set_child(Some(&content));
        {
            let on_activate = self.callbacks.on_activate_pin.clone();
            let pin_id = pin.id;
            button.connect_clicked(move |_| on_activate(pin_id));
        }
        {
            let view = self.clone_handles();
            let pin = pin.clone();
            let pin_tab = snapshot.pin_tabs.get(&pin.id).cloned();
            let folders = snapshot.folders.clone();
            let spaces = snapshot.spaces.clone();
            attach_context_click(&button, move || {
                view.show_pin_context(&pin, pin_tab.as_ref(), true, &folders, &spaces);
            });
        }
        button
    }

    fn pin_row(&self, pin: &PinEntry, snapshot: &SidebarSnapshot) -> GtkBox {
        let pin_tab = snapshot.pin_tabs.get(&pin.id);
        let row = GtkBox::new(Orientation::Horizontal, 4);
        row.add_css_class("pane-pin-row");
        let button = Button::new();
        button.set_hexpand(true);
        button.add_css_class("pane-tab-select");
        let content = GtkBox::new(Orientation::Horizontal, 7);
        content.append(&icon_image("pane-pin-symbolic", 14));
        let title = Label::new(Some(&pin.title));
        title.set_halign(Align::Start);
        title.set_hexpand(true);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        content.append(&title);
        button.set_child(Some(&content));
        {
            let on_activate = self.callbacks.on_activate_pin.clone();
            let pin_id = pin.id;
            button.connect_clicked(move |_| on_activate(pin_id));
        }
        let pin_close = pin_tab.filter(|tab| tab.is_built).map(|tab| tab.id);
        if let Some(tab_id) = pin_close {
            let close = icon_button("pane-close-symbolic", "Close pinned tab and free memory");
            close.add_css_class("pane-tab-close");
            let on_close = self.callbacks.on_close_tab.clone();
            close.connect_clicked(move |_| on_close(tab_id));
            row.append(&button);
            row.append(&close);
        } else {
            row.append(&button);
        }
        {
            let view = self.clone_handles();
            let pin = pin.clone();
            let pin_tab = pin_tab.cloned();
            let folders = snapshot.folders.clone();
            let spaces = snapshot.spaces.clone();
            attach_context_click(&row, move || {
                view.show_pin_context(&pin, pin_tab.as_ref(), false, &folders, &spaces);
            });
        }
        row
    }

    fn folder_section(&self, folder: &PinFolder, snapshot: &SidebarSnapshot) -> GtkBox {
        let section = GtkBox::new(Orientation::Vertical, 2);
        let header = Button::new();
        header.add_css_class("pane-folder-header");
        let content = GtkBox::new(Orientation::Horizontal, 6);
        content.append(&icon_image(
            if folder.collapsed {
                "pane-chevron-right-symbolic"
            } else {
                "pane-chevron-down-symbolic"
            },
            12,
        ));
        content.append(&icon_image(
            if folder.collapsed {
                "pane-folder-symbolic"
            } else {
                "pane-folder-open-symbolic"
            },
            14,
        ));
        let name = Label::new(Some(&folder.name));
        name.set_halign(Align::Start);
        content.append(&name);
        header.set_child(Some(&content));
        {
            let on_toggle = self.callbacks.on_toggle_folder.clone();
            let folder_id = folder.id;
            header.connect_clicked(move |_| on_toggle(folder_id));
        }
        section.append(&header);
        if !folder.collapsed {
            if let Some(pins) = snapshot.folder_pins.get(&folder.id) {
                for pin in pins {
                    section.append(&self.pin_row(pin, snapshot));
                }
            }
        }
        {
            let view = self.clone_handles();
            let folder_id = folder.id;
            let folder_name = folder.name.clone();
            attach_context_click(&header, move || {
                view.show_folder_context(folder_id, &folder_name);
            });
        }
        section
    }

    fn tab_row(&self, tab: &TabEntry, snapshot: &SidebarSnapshot) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.add_css_class("pane-tab-row");
        if snapshot.active_tab_id == Some(tab.id) {
            row.add_css_class("active");
        }
        let button = Button::new();
        button.add_css_class("pane-tab-select");
        button.set_hexpand(true);
        let content = GtkBox::new(Orientation::Horizontal, 6);
        if let Some(favicon) = snapshot.favicons.get(&tab.id) {
            let image = gtk4::Image::from_paintable(Some(favicon));
            image.set_pixel_size(16);
            content.append(&image);
        } else {
            content.append(&icon_image("pane-search-symbolic", 14));
        }
        let title = Label::new(Some(tab.display_title()));
        title.set_halign(Align::Start);
        title.set_hexpand(true);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        content.append(&title);
        button.set_child(Some(&content));
        if !tab.url.is_empty() {
            button.set_tooltip_text(Some(&tab.url));
        }
        {
            let on_select = self.callbacks.on_select_tab.clone();
            let tab_id = tab.id;
            button.connect_clicked(move |_| on_select(tab_id));
        }
        let close = icon_button("pane-close-symbolic", "Close Tab (Ctrl+W)");
        close.add_css_class("pane-tab-close");
        {
            let on_close = self.callbacks.on_close_tab.clone();
            let tab_id = tab.id;
            close.connect_clicked(move |_| on_close(tab_id));
        }
        row.append(&button);
        row.append(&close);

        {
            let view = self.clone_handles();
            let tab = tab.clone();
            let spaces = snapshot.spaces.clone();
            let split = snapshot
                .splits
                .iter()
                .find(|split| split.contains(tab.id))
                .cloned();
            attach_context_click(&row, move || {
                view.show_tab_context(&tab, &spaces, split.as_ref());
            });
        }
        row
    }

    fn split_pill(&self, split: &TabSplit, snapshot: &SidebarSnapshot) -> GtkBox {
        let group = GtkBox::new(Orientation::Horizontal, 2);
        group.add_css_class("pane-split-group");
        group.append(&icon_image(
            if split.axis == crate::core::splits::SplitAxis::Horizontal {
                "pane-split-h-symbolic"
            } else {
                "pane-split-v-symbolic"
            },
            14,
        ));
        for tab_id in &split.tabs {
            let tab = snapshot
                .regular_tabs
                .iter()
                .find(|tab| tab.id == *tab_id)
                .or_else(|| snapshot.pin_tabs.values().find(|tab| tab.id == *tab_id));
            if let Some(tab) = tab {
                let button = Button::with_label(tab.display_title());
                button.add_css_class("pane-split-tab");
                let on_select = self.callbacks.on_select_tab.clone();
                let id = tab.id;
                button.connect_clicked(move |_| on_select(id));
                group.append(&button);
            }
        }
        group
    }

    fn show_space_editor(&self, current: Option<Space>) {
        let content = GtkBox::new(Orientation::Vertical, 8);
        content.add_css_class("pane-space-editor");
        content.set_margin_top(10);
        content.set_margin_bottom(10);
        content.set_margin_start(10);
        content.set_margin_end(10);

        let name = Entry::new();
        name.set_placeholder_text(Some("Space name"));
        let selected_accent = Rc::new(Cell::new(
            current
                .as_ref()
                .map_or(SpaceAccent::None, |space| space.accent),
        ));
        let selected_icon = Rc::new(RefCell::new(
            current
                .as_ref()
                .map_or_else(|| "work".to_string(), |space| space.icon.clone()),
        ));
        let swatches = GtkBox::new(Orientation::Horizontal, 5);
        for accent in SpaceAccent::ALL {
            let button = Button::new();
            button.add_css_class("pane-accent-swatch");
            button.add_css_class(&format!("accent-{}", accent.label().to_ascii_lowercase()));
            button.set_tooltip_text(Some(accent.label()));
            let selected_accent = selected_accent.clone();
            let accent = *accent;
            button.connect_clicked(move |_| selected_accent.set(accent));
            swatches.append(&button);
        }
        let icon_picker = GtkBox::new(Orientation::Horizontal, 3);
        for icon in SPACE_ICONS {
            let button = Button::new();
            button.add_css_class("pane-space-icon-choice");
            button.set_child(Some(&icon_image(
                &format!("pane-space-{icon}-symbolic"),
                16,
            )));
            button.set_tooltip_text(Some(icon));
            let selected_icon = selected_icon.clone();
            let icon = (*icon).to_string();
            button.connect_clicked(move |_| *selected_icon.borrow_mut() = icon.clone());
            icon_picker.append(&button);
        }
        let share = CheckButton::with_label("Share logins with Personal");
        share.set_active(current.as_ref().is_some_and(|space| space.shares_sign_ins));
        if current.as_ref().is_some_and(Space::is_personal) {
            share.set_active(true);
            share.set_sensitive(false);
        }
        if let Some(space) = &current {
            name.set_text(&space.name);
        }
        content.append(&name);
        content.append(&Label::new(Some("Accent")));
        content.append(&swatches);
        content.append(&Label::new(Some("Icon")));
        content.append(&icon_picker);
        content.append(&share);

        let actions = GtkBox::new(Orientation::Horizontal, 5);
        let save = Button::with_label("Save");
        save.add_css_class("suggested-action");
        let delete = current
            .as_ref()
            .filter(|space| !space.is_personal())
            .map(|_| Button::with_label("Delete Space"));
        actions.append(&save);
        if let Some(delete) = &delete {
            actions.append(delete);
        }
        content.append(&actions);

        {
            let callbacks = self.callbacks.clone();
            let name = name.clone();
            let accent = selected_accent.clone();
            let icon = selected_icon.clone();
            let share = share.clone();
            let current = current.clone();
            let popover = self.space_popover.clone();
            save.connect_clicked(move |_| {
                let name = name.text().to_string();
                let icon = icon.borrow().clone();
                if let Some(space) = &current {
                    (callbacks.on_update_space)(
                        space.id,
                        name,
                        accent.get(),
                        icon,
                        share.is_active(),
                    );
                } else {
                    (callbacks.on_create_space)(name, accent.get(), icon, share.is_active());
                }
                popover.popdown();
            });
        }
        if let (Some(space), Some(delete)) = (current, delete) {
            let callbacks = self.callbacks.clone();
            let popover = self.space_popover.clone();
            delete.connect_clicked(move |_| {
                (callbacks.on_delete_space)(space.id);
                popover.popdown();
            });
        }
        self.space_popover.set_child(Some(&content));
        self.space_popover.popup();
    }

    fn clone_handles(&self) -> SidebarHandles {
        SidebarHandles {
            root: self.root.clone(),
            header_space_btn: self.header_space_btn.clone(),
            context_popover: self.context_popover.clone(),
            space_popover: self.space_popover.clone(),
            callbacks: self.callbacks.clone(),
            latest_spaces: self.latest_spaces.clone(),
            latest_active_space: self.latest_active_space.clone(),
        }
    }
}

struct SidebarHandles {
    root: GtkBox,
    header_space_btn: Button,
    context_popover: Popover,
    space_popover: Popover,
    callbacks: SidebarCallbacks,
    latest_spaces: Rc<RefCell<Vec<Space>>>,
    latest_active_space: Rc<Cell<Uuid>>,
}

impl SidebarHandles {
    fn show_space_editor(&self, current: Option<Space>) {
        let view = SidebarView {
            root: self.root.clone(),
            header_space_btn: self.header_space_btn.clone(),
            scroll_content: GtkBox::new(Orientation::Vertical, 0),
            space_dock: GtkBox::new(Orientation::Horizontal, 0),
            context_popover: self.context_popover.clone(),
            space_popover: self.space_popover.clone(),
            callbacks: self.callbacks.clone(),
            latest_spaces: self.latest_spaces.clone(),
            latest_active_space: self.latest_active_space.clone(),
        };
        view.show_space_editor(current);
    }

    fn show_context(&self, actions: Vec<(String, Rc<dyn Fn()>)>) {
        let menu = GtkBox::new(Orientation::Vertical, 2);
        menu.add_css_class("pane-context-menu");
        for (label, action) in actions {
            let button = Button::with_label(&label);
            button.add_css_class("pane-context-action");
            let popover = self.context_popover.clone();
            button.connect_clicked(move |_| {
                action();
                popover.popdown();
            });
            menu.append(&button);
        }
        self.context_popover.set_child(Some(&menu));
        self.context_popover.popup();
    }

    fn show_pin_context(
        &self,
        pin: &PinEntry,
        tab: Option<&TabEntry>,
        favorite: bool,
        folders: &[PinFolder],
        spaces: &[Space],
    ) {
        let mut actions = Vec::new();
        let callback = self.callbacks.on_reset_pin_home.clone();
        let pin_id = pin.id;
        actions.push((
            "Return to Pinned URL".to_string(),
            Rc::new(move || callback(pin_id)) as Rc<dyn Fn()>,
        ));
        if favorite || pin.folder_id.is_some() {
            let callback = self.callbacks.on_move_pin_to_folder.clone();
            let pin_id = pin.id;
            actions.push((
                "Move to Pinned List".to_string(),
                Rc::new(move || callback(pin_id, None)),
            ));
        }
        for folder in folders {
            let callback = self.callbacks.on_move_pin_to_folder.clone();
            let pin_id = pin.id;
            let folder_id = folder.id;
            actions.push((
                format!("Move to {}", folder.name),
                Rc::new(move || callback(pin_id, Some(folder_id))),
            ));
        }
        for space in spaces.iter().filter(|space| space.id != pin.space_id) {
            let callback = self.callbacks.on_move_pin_to_space.clone();
            let pin_id = pin.id;
            let space_id = space.id;
            actions.push((
                format!("Move Pin to {}", space.name),
                Rc::new(move || callback(pin_id, space_id)),
            ));
        }
        if let Some(tab) = tab {
            let callback = self.callbacks.on_split_with_tab.clone();
            let tab_id = tab.id;
            actions.push((
                "Open in Split View".to_string(),
                Rc::new(move || callback(tab_id)),
            ));
            if tab.is_built {
                let callback = self.callbacks.on_close_tab.clone();
                let tab_id = tab.id;
                actions.push((
                    "Close Tab (Free RAM)".to_string(),
                    Rc::new(move || callback(tab_id)),
                ));
            }
        }
        let callback = self.callbacks.on_unpin.clone();
        let pin_id = pin.id;
        actions.push(("Unpin".to_string(), Rc::new(move || callback(pin_id))));
        self.show_context(actions);
    }

    fn show_folder_context(&self, folder_id: Uuid, current_name: &str) {
        let menu = GtkBox::new(Orientation::Vertical, 6);
        menu.add_css_class("pane-context-menu");
        let name = Entry::new();
        name.set_text(current_name);
        name.set_placeholder_text(Some("Folder name"));
        let actions = GtkBox::new(Orientation::Horizontal, 5);
        let save = Button::with_label("Rename");
        save.add_css_class("suggested-action");
        let delete = Button::with_label("Delete Folder (Keep Pins)");
        actions.append(&save);
        actions.append(&delete);
        menu.append(&name);
        menu.append(&actions);

        {
            let callback = self.callbacks.on_rename_folder.clone();
            let name = name.clone();
            let popover = self.context_popover.clone();
            save.connect_clicked(move |_| {
                callback(folder_id, name.text().to_string());
                popover.popdown();
            });
        }
        {
            let callback = self.callbacks.on_delete_folder.clone();
            let popover = self.context_popover.clone();
            delete.connect_clicked(move |_| {
                callback(folder_id);
                popover.popdown();
            });
        }
        self.context_popover.set_child(Some(&menu));
        self.context_popover.popup();
    }

    fn show_tab_context(&self, tab: &TabEntry, spaces: &[Space], split: Option<&TabSplit>) {
        let mut actions = Vec::new();
        if let Some(pin_id) = tab.pin_id {
            let callback = self.callbacks.on_unpin.clone();
            actions.push((
                "Unpin".to_string(),
                Rc::new(move || callback(pin_id)) as Rc<dyn Fn()>,
            ));
        } else {
            let callback = self.callbacks.on_pin_tab.clone();
            let tab_id = tab.id;
            actions.push((
                "Pin as Favorite".to_string(),
                Rc::new(move || callback(tab_id, true)) as Rc<dyn Fn()>,
            ));
            let callback = self.callbacks.on_pin_tab.clone();
            let tab_id = tab.id;
            actions.push((
                "Pin to Sidebar".to_string(),
                Rc::new(move || callback(tab_id, false)),
            ));
        }
        if split.is_some() {
            let callback = self.callbacks.on_unsplit_tab.clone();
            let tab_id = tab.id;
            actions.push(("Unsplit".to_string(), Rc::new(move || callback(tab_id))));
        } else {
            let callback = self.callbacks.on_split_with_tab.clone();
            let tab_id = tab.id;
            actions.push((
                "Open in Split View".to_string(),
                Rc::new(move || callback(tab_id)),
            ));
        }
        for space in spaces.iter().filter(|space| space.id != tab.space_id) {
            let callback = self.callbacks.on_move_tab_to_space.clone();
            let tab_id = tab.id;
            let space_id = space.id;
            actions.push((
                format!("Move to {}", space.name),
                Rc::new(move || callback(tab_id, space_id)),
            ));
        }
        let callback = self.callbacks.on_close_tab.clone();
        let tab_id = tab.id;
        actions.push(("Close Tab".to_string(), Rc::new(move || callback(tab_id))));
        self.show_context(actions);
    }
}

fn attach_context_click(widget: &impl IsA<gtk4::Widget>, callback: impl Fn() + 'static) {
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    gesture.connect_pressed(move |_, _, _, _| callback());
    widget.add_controller(gesture);
}

fn section_label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("pane-section-label");
    label.set_halign(Align::Start);
    label
}

fn section_divider() -> GtkBox {
    let divider = GtkBox::new(Orientation::Horizontal, 0);
    divider.add_css_class("pane-section-divider");
    divider
}
