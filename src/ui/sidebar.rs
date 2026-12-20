use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gtk4::accessible::{Property, State};
use gtk4::prelude::*;
use gtk4::{gdk, glib};
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Entry, FlowBox, Image, Label, Orientation, Popover,
    Revealer, RevealerTransitionType, ScrolledWindow, SelectionMode,
};
use uuid::Uuid;

use crate::core::internal_url::InternalRoute;
use crate::core::pins::{PinEntry, PinFolder};
use crate::core::spaces::{Space, SpaceAccent, SPACE_ICONS};
use crate::core::splits::TabSplit;
use crate::core::tab_model::TabEntry;
use crate::ui::icons::{icon_button, icon_image, label_icon_control};
use crate::ui::motion::STRUCTURAL_MS;
use crate::ui::new_tab::SwitchSpaceFn;
use crate::ui::theme::{badge_tint_class, color_dot, widget_center_in_window};

pub enum TabAction {
    Mark(Uuid, bool),
    Reorder(Uuid, Uuid, bool),
    Duplicate(Uuid),
    Sleep(Uuid),
    CloseGroup(Uuid),
}

pub struct SidebarSnapshot {
    pub marked: HashSet<Uuid>,
    pub sleeping: HashSet<Uuid>,
    pub horizontal: bool,
    pub open_pins: Vec<PinEntry>,
    pub active_route: Option<InternalRoute>,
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
}

#[derive(Clone)]
pub struct SidebarCallbacks {
    pub on_tab_action: Rc<dyn Fn(TabAction)>,
    pub on_open_library: Rc<dyn Fn(InternalRoute)>,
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
    pub on_switch_space: SwitchSpaceFn,
    pub on_open_profiles_settings: Rc<dyn Fn()>,
    pub on_create_space: Rc<dyn Fn(String, SpaceAccent, String, bool)>,
    pub on_update_space: Rc<dyn Fn(Uuid, String, SpaceAccent, String, bool)>,
    pub on_delete_space: Rc<dyn Fn(Uuid)>,
    pub on_toggle_mute: Rc<dyn Fn(Uuid)>,
}

#[derive(Clone)]
pub struct SidebarView {
    root: GtkBox,
    header_space_btn: Button,
    header_space_icon: Rc<RefCell<Option<Image>>>,
    header_chevron: Rc<RefCell<Option<Image>>>,
    profile_drawer: Revealer,
    profile_drawer_box: GtkBox,
    scroll_content: GtkBox,
    space_dock: GtkBox,
    new_space_btn: Button,
    context_popover: Popover,
    space_popover: Popover,
    callbacks: SidebarCallbacks,
    latest_spaces: Rc<RefCell<Vec<Space>>>,
    latest_active_space: Rc<Cell<Uuid>>,
}

impl SidebarView {
    pub fn new(callbacks: SidebarCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 8);
        root.set_width_request(0);
        root.set_overflow(gtk4::Overflow::Hidden);
        root.add_css_class("pane-sidebar");

        let header_space_btn = Button::new();
        header_space_btn.add_css_class("flat");
        header_space_btn.add_css_class("pane-space-header");
        root.append(&header_space_btn);
        header_space_btn.update_state(&[State::Expanded(Some(false))]);

        let profile_drawer_box = GtkBox::new(Orientation::Vertical, 2);
        profile_drawer_box.add_css_class("pane-inline-switcher");
        let profile_drawer = Revealer::new();
        profile_drawer.set_transition_type(RevealerTransitionType::SlideDown);
        profile_drawer.set_transition_duration(STRUCTURAL_MS);
        profile_drawer.set_reveal_child(false);
        profile_drawer.set_visible(false);
        profile_drawer.set_child(Some(&profile_drawer_box));
        let header = header_space_btn.downgrade();
        profile_drawer.connect_reveal_child_notify(move |drawer| {
            if let Some(header) = header.upgrade() {
                header.update_state(&[State::Expanded(Some(drawer.reveals_child()))]);
            }
        });
        profile_drawer.connect_child_revealed_notify(|rev| {
            if !rev.reveals_child() && !rev.is_child_revealed() {
                rev.set_visible(false);
            }
        });
        root.append(&profile_drawer);

        let scroll_content = GtkBox::new(Orientation::Vertical, 4);
        let scroll = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .propagate_natural_width(false)
            .min_content_width(0)
            .vexpand(true)
            .child(&scroll_content)
            .build();
        root.append(&scroll);

        let space_dock = GtkBox::new(Orientation::Horizontal, 4);
        space_dock.add_css_class("pane-space-dock");
        let dock_scroll = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_width(false)
            .min_content_width(0)
            .hexpand(true)
            .child(&space_dock)
            .build();
        let footer = GtkBox::new(Orientation::Horizontal, 4);
        footer.add_css_class("pane-sidebar-footer");
        footer.append(&dock_scroll);
        let new_space_btn = icon_button("pane-plus-symbolic", "Create Profile");
        new_space_btn.add_css_class("pane-space-btn");
        footer.append(&new_space_btn);
        root.append(&footer);

        let context_popover = Popover::new();
        context_popover.set_has_arrow(false);
        context_popover.set_parent(&root);

        let space_popover = Popover::new();
        space_popover.set_has_arrow(false);
        space_popover.set_parent(&root);

        let view = Self {
            root,
            header_space_btn,
            header_space_icon: Rc::new(RefCell::new(None)),
            header_chevron: Rc::new(RefCell::new(None)),
            profile_drawer,
            profile_drawer_box,
            scroll_content,
            space_dock,
            new_space_btn,
            context_popover,
            space_popover,
            callbacks,
            latest_spaces: Rc::new(RefCell::new(Vec::new())),
            latest_active_space: Rc::new(Cell::new(Uuid::nil())),
        };
        {
            let header_space_btn = view.header_space_btn.clone();
            let profile_drawer = view.profile_drawer.clone();
            let header_chevron = view.header_chevron.clone();
            header_space_btn.connect_clicked(move |_| {
                let will_reveal = !profile_drawer.reveals_child();
                if will_reveal {
                    profile_drawer.set_visible(true);
                }
                profile_drawer.set_reveal_child(will_reveal);
                if let Some(chev) = header_chevron.borrow().as_ref() {
                    chev.set_icon_name(Some(if will_reveal {
                        "pane-chevron-up-symbolic"
                    } else {
                        "pane-chevron-down-symbolic"
                    }));
                }
            });
        }
        {
            let view = view.clone_handles();
            let new_space_btn = view.new_space_btn.clone();
            let new_space_anchor = new_space_btn.clone();
            new_space_btn.connect_clicked(move |_| {
                point_popover_to_widget(&view.space_popover, &new_space_anchor, &view.root);
                view.show_space_editor(None);
            });
        }
        view
    }

    pub fn widget(&self) -> GtkBox {
        self.root.clone()
    }

    pub fn pulse_active_profile_icon(&self) {
        if !crate::ui::theme::animations_enabled() {
            return;
        }
        self.header_space_btn.add_css_class("pane-profile-pulse");
        let icon = self.header_space_icon.borrow().clone();
        if let Some(img) = &icon {
            img.add_css_class("pane-profile-pulse");
        }
        let btn = self.header_space_btn.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(240), move || {
            btn.remove_css_class("pane-profile-pulse");
            if let Some(img) = icon {
                img.remove_css_class("pane-profile-pulse");
            }
        });
    }

    pub fn refresh(&self, snapshot: &SidebarSnapshot) {
        let previous_focus = self
            .root
            .root()
            .and_then(|root| root.focus())
            .filter(|focus| {
                focus.is_ancestor(&self.scroll_content) || focus.is_ancestor(&self.space_dock)
            });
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
            let prof_icon = icon_image(&space.icon_name(), 16);
            *self.header_space_icon.borrow_mut() = Some(prof_icon.clone());
            title.append(&prof_icon);
            let name = Label::new(Some(&space.name));
            name.set_halign(Align::Start);
            name.set_hexpand(true);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name.set_width_chars(1);
            name.add_css_class("pane-space-title");
            title.append(&name);
            if let Some(rgb) = space.effective_rgb() {
                title.append(&color_dot(Some(rgb), 8));
            }
            let chevron_name = if self.profile_drawer.reveals_child() {
                "pane-chevron-up-symbolic"
            } else {
                "pane-chevron-down-symbolic"
            };
            let chev = icon_image(chevron_name, 13);
            *self.header_chevron.borrow_mut() = Some(chev.clone());
            title.append(&chev);
            self.header_space_btn.set_child(Some(&title));
            self.header_space_btn
                .set_tooltip_text(Some("Switch or edit profile"));
            self.header_space_btn
                .update_property(&[Property::Label(&format!(
                    "Switch or edit profile ({})",
                    space.name
                ))]);
        }
        self.rebuild_inline_switcher(snapshot);

        if !snapshot.favorites.is_empty() {
            self.scroll_content.append(&section_label("Favorites"));
            let favorites = FlowBox::new();
            favorites.add_css_class("pane-favorites");
            favorites.set_max_children_per_line(4);
            favorites.set_min_children_per_line(1);
            favorites.set_homogeneous(true);
            favorites.set_row_spacing(4);
            favorites.set_column_spacing(4);
            favorites.set_selection_mode(SelectionMode::None);
            for pin in &snapshot.favorites {
                let tile = self.favorite_tile(pin, snapshot, None);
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
            let root = self.root.clone();
            let add_folder_anchor = add_folder.clone();
            add_folder.connect_clicked(move |_| {
                point_popover_to_widget(&popover, &add_folder_anchor, &root);
                let form = GtkBox::new(Orientation::Vertical, 8);
                form.add_css_class("pane-inline-popover");
                form.set_margin_top(10);
                form.set_margin_bottom(10);
                form.set_margin_start(10);
                form.set_margin_end(10);
                let name = Entry::new();
                name.set_placeholder_text(Some("Folder name"));
                let create = Button::with_label("Create Folder");
                create.add_css_class("suggested-action");
                form.append(&name);
                form.append(&create);
                {
                    let callbacks = callbacks.clone();
                    let name_entry = name.clone();
                    let popover_for_create = popover.clone();
                    create.connect_clicked(move |_| {
                        (callbacks.on_create_folder)(name_entry.text().to_string());
                        popover_for_create.popdown();
                    });
                }
                {
                    let callbacks = callbacks.clone();
                    let popover_for_activate = popover.clone();
                    name.connect_activate(move |entry| {
                        (callbacks.on_create_folder)(entry.text().to_string());
                        popover_for_activate.popdown();
                    });
                }
                popover.set_child(Some(&form));
                popover.popup();
                name.grab_focus();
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

        if snapshot.root_pins.is_empty() && snapshot.folders.is_empty() {
            let hint = Label::new(Some("Right-click a tab to pin it here."));
            hint.set_wrap(true);
            hint.set_xalign(0.0);
            hint.add_css_class("pane-sidebar-hint");
            self.scroll_content.append(&hint);
        }
        self.scroll_content.append(&section_divider());

        if !snapshot.horizontal {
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

            let mut rendered_splits = HashSet::new();
            for tab in &snapshot.regular_tabs {
                if let Some(split) = snapshot.splits.iter().find(|split| split.contains(tab.id)) {
                    if rendered_splits.insert(split.id) {
                        self.scroll_content
                            .append(&self.split_pill(split, snapshot));
                    }
                } else {
                    self.scroll_content.append(&self.tab_row(tab, snapshot));
                }
            }
            for split in &snapshot.splits {
                if rendered_splits.insert(split.id) {
                    self.scroll_content
                        .append(&self.split_pill(split, snapshot));
                }
            }
        }
        if snapshot.horizontal {
            self.scroll_content.append(&section_label("Library"));
            for route in [
                InternalRoute::Bookmarks,
                InternalRoute::History,
                InternalRoute::Reading,
                InternalRoute::Downloads,
            ] {
                let button = Button::new();
                button.set_widget_name(&format!("pane-library-{}", route.url()));
                button.add_css_class("flat");
                button.add_css_class("pane-library-item");
                let selected = snapshot.active_route == Some(route);
                if selected {
                    button.add_css_class("active");
                }
                button.update_state(&[State::Selected(Some(selected))]);
                let line = GtkBox::new(Orientation::Horizontal, 12);
                let icon = if route == InternalRoute::Reading {
                    "pane-book-open-symbolic"
                } else {
                    route.icon_name()
                };
                line.append(&icon_image(icon, 16));
                line.append(&Label::new(Some(route.title())));
                button.set_child(Some(&line));
                let open = self.callbacks.on_open_library.clone();
                button.connect_clicked(move |_| open(route));
                self.scroll_content.append(&button);
            }
        }
        for space in &snapshot.spaces {
            let button = Button::new();
            button.add_css_class("flat");
            button.add_css_class("pane-nav-btn");
            button.add_css_class("pane-space-btn");
            label_icon_control(&button, &space.name);
            button.update_state(&[State::Selected(Some(space.id == snapshot.active_space_id))]);
            button.set_widget_name(&format!("pane-profile-{}", space.id));
            let icon = icon_image(&space.icon_name(), 16);
            if let Some(rgb) = space.effective_rgb() {
                let dot = color_dot(Some(rgb), 6);
                dot.set_valign(Align::End);
                dot.set_halign(Align::End);
                let overlay = gtk4::Overlay::new();
                overlay.set_child(Some(&icon));
                overlay.add_overlay(&dot);
                button.set_child(Some(&overlay));
            } else {
                button.set_child(Some(&icon));
            }
            if space.id == snapshot.active_space_id {
                button.add_css_class("active");
            }
            let on_switch_space = self.callbacks.on_switch_space.clone();
            let space_id = space.id;
            let btn_for_origin = button.clone();
            button.connect_clicked(move |_| {
                on_switch_space(space_id, widget_center_in_window(&btn_for_origin));
            });
            self.space_dock.append(&button);
        }
        if let Some(previous) = previous_focus {
            let name = previous.widget_name();
            let replacement = name
                .starts_with("pane-")
                .then(|| find_named_control(self.root.upcast_ref(), name.as_str()))
                .flatten();
            if !replacement.is_some_and(|control| control.grab_focus()) {
                self.header_space_btn.grab_focus();
            }
        }
    }

    fn favorite_tile(
        &self,
        pin: &PinEntry,
        snapshot: &SidebarSnapshot,
        strip: Option<&Popover>,
    ) -> Button {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class(if strip.is_some() {
            "pane-strip-pin"
        } else {
            "pane-fav-tile"
        });
        button.update_property(&[Property::Label(&pin.title)]);
        let active = snapshot
            .pin_tabs
            .get(&pin.id)
            .is_some_and(|tab| Some(tab.id) == snapshot.active_tab_id);
        button.update_state(&[State::Selected(Some(active))]);
        button.set_widget_name(&format!("pane-favourite-{}", pin.id));
        if active {
            button.add_css_class("active");
        }
        button.set_tooltip_text(Some(&format!("{}\n{}", pin.title, pin.home_url)));
        let content = GtkBox::new(Orientation::Vertical, 4);
        content.set_halign(Align::Center);
        content.set_valign(Align::Center);
        if let Some(texture) = snapshot
            .pin_tabs
            .get(&pin.id)
            .and_then(|tab| snapshot.favicons.get(&tab.id))
        {
            let icon = gtk4::Image::from_paintable(Some(texture));
            icon.set_pixel_size(if strip.is_some() { 16 } else { 24 });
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
            label.set_halign(Align::Center);
            label.add_css_class(badge_tint_class(&pin.home_url));
            content.append(&label);
        }
        let title = Label::new(Some(&pin.title));
        title.add_css_class("pane-fav-title");
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.set_width_chars(1);
        title.set_max_width_chars(7);
        if strip.is_none() {
            content.append(&title);
        }
        button.set_child(Some(&content));
        {
            let on_activate = self.callbacks.on_activate_pin.clone();
            let pin_id = pin.id;
            button.connect_clicked(move |_| on_activate(pin_id));
        }
        {
            let view = self.menu_handles(strip);
            let pin = pin.clone();
            let pin_tab = snapshot.pin_tabs.get(&pin.id).cloned();
            let folders = snapshot.folders.clone();
            let spaces = snapshot.spaces.clone();
            let root = view.root.clone();
            let popover = view.context_popover.clone();
            attach_context_click(&button, &root, &popover, move || {
                view.show_pin_context(&pin, pin_tab.as_ref(), pin.is_favorite, &folders, &spaces);
            });
        }
        button
    }

    fn pin_row(&self, pin: &PinEntry, snapshot: &SidebarSnapshot) -> GtkBox {
        let pin_tab = snapshot.pin_tabs.get(&pin.id);
        let row = GtkBox::new(Orientation::Horizontal, 4);
        row.add_css_class("pane-pin-row");
        let active = pin_tab.is_some_and(|tab| Some(tab.id) == snapshot.active_tab_id);
        if active {
            row.add_css_class("active");
        }
        let button = Button::new();
        button.set_hexpand(true);
        button.add_css_class("flat");
        button.add_css_class("pane-tab-select");
        button.update_state(&[State::Selected(Some(active))]);
        button.set_widget_name(&format!("pane-pin-{}", pin.id));
        let content = GtkBox::new(Orientation::Horizontal, 8);
        if let Some(favicon) = pin_tab.and_then(|tab| snapshot.favicons.get(&tab.id)) {
            let image = gtk4::Image::from_paintable(Some(favicon));
            image.set_pixel_size(16);
            content.append(&image);
        } else {
            content.append(&icon_image("pane-pin-symbolic", 14));
        }
        let title = Label::new(Some(&pin.title));
        title.add_css_class("pane-tab-title");
        title.set_halign(Align::Start);
        title.set_hexpand(true);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.set_width_chars(1);
        content.append(&title);
        button.set_child(Some(&content));
        button.set_tooltip_text(Some(&pin.home_url));
        {
            let on_activate = self.callbacks.on_activate_pin.clone();
            let pin_id = pin.id;
            button.connect_clicked(move |_| on_activate(pin_id));
        }
        let pin_close = pin_tab.filter(|tab| tab.is_built).map(|tab| tab.id);
        if let Some(tab_id) = pin_close {
            let close = icon_button("pane-close-symbolic", "Close pinned tab and free memory");
            close.add_css_class("pane-tab-close");
            close.set_widget_name(&format!("pane-close-tab-{tab_id}"));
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
            let root = view.root.clone();
            let popover = view.context_popover.clone();
            attach_context_click(&row, &root, &popover, move || {
                view.show_pin_context(&pin, pin_tab.as_ref(), false, &folders, &spaces);
            });
        }
        row
    }

    fn folder_section(&self, folder: &PinFolder, snapshot: &SidebarSnapshot) -> GtkBox {
        let section = GtkBox::new(Orientation::Vertical, 2);
        let header = Button::new();
        header.set_widget_name(&format!("pane-folder-{}", folder.id));
        header.add_css_class("flat");
        header.add_css_class("pane-folder-header");
        let content = GtkBox::new(Orientation::Horizontal, 8);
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
        name.add_css_class("pane-folder-title");
        name.set_halign(Align::Start);
        name.set_hexpand(true);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name.set_width_chars(1);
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
                let children = GtkBox::new(Orientation::Vertical, 2);
                children.add_css_class("pane-folder-children");
                for pin in pins {
                    children.append(&self.pin_row(pin, snapshot));
                }
                section.append(&children);
            }
        }
        {
            let view = self.clone_handles();
            let folder_id = folder.id;
            let folder_name = folder.name.clone();
            let root = view.root.clone();
            let popover = view.context_popover.clone();
            attach_context_click(&header, &root, &popover, move || {
                view.show_folder_context(folder_id, &folder_name);
            });
        }
        section
    }

    fn menu_handles(&self, menu: Option<&Popover>) -> SidebarHandles {
        let mut view = self.clone_handles();
        if let Some(menu) = menu {
            view.context_popover = menu.clone();
            view.root = menu
                .parent()
                .and_then(|w| w.downcast::<GtkBox>().ok())
                .expect("tab strip menu parent");
        }
        view
    }

    pub fn refresh_strip(&self, snapshot: &SidebarSnapshot, strip: &GtkBox, menu: &Popover) {
        let previous = strip
            .root()
            .and_then(|root| root.focus())
            .filter(|focus| focus.is_ancestor(strip))
            .map(|focus| focus.widget_name());
        while let Some(child) = strip.first_child() {
            strip.remove(&child);
        }
        if !snapshot.horizontal {
            return;
        }

        // Pin buttons stay compact. The regular tabs divide the remaining
        // viewport evenly until the minimum label width requires scrolling.
        let mut active: Option<gtk4::Widget> = None;
        for pin in &snapshot.open_pins {
            let button = self.favorite_tile(pin, snapshot, Some(menu));
            if button.has_css_class("active") {
                active = Some(button.clone().upcast());
            }
            strip.append(&button);
        }
        let tabs = GtkBox::new(Orientation::Horizontal, 4);
        tabs.set_homogeneous(true);
        tabs.set_hexpand(true);
        strip.append(&tabs);
        for tab in &snapshot.regular_tabs {
            let row = self.build_tab_row(tab, snapshot, Some(menu));
            if snapshot.active_tab_id == Some(tab.id) {
                active = Some(row.clone().upcast());
            }
            tabs.append(&row);
        }
        if let Some(focus) = previous.and_then(|name| find_named_control(strip.upcast_ref(), &name))
        {
            focus.grab_focus();
        }
        if let Some(row) = active {
            let strip = strip.downgrade();
            row.add_tick_callback(move |row, _| {
                let Some(strip) = strip.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if row.width() <= 0 {
                    return glib::ControlFlow::Continue;
                }
                if let Some(scroll) = strip
                    .ancestor(ScrolledWindow::static_type())
                    .and_then(|w| w.downcast::<ScrolledWindow>().ok())
                {
                    if let Some(bounds) = row.compute_bounds(&strip) {
                        let x = f64::from(bounds.x());
                        scroll
                            .hadjustment()
                            .clamp_page(x, x + f64::from(bounds.width()));
                    }
                }
                glib::ControlFlow::Break
            });
        }
    }

    fn tab_row(&self, tab: &TabEntry, snapshot: &SidebarSnapshot) -> GtkBox {
        self.build_tab_row(tab, snapshot, None)
    }

    fn build_tab_row(
        &self,
        tab: &TabEntry,
        snapshot: &SidebarSnapshot,
        strip_menu: Option<&Popover>,
    ) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 4);
        row.add_css_class("pane-tab-row");
        let marked = snapshot.marked.contains(&tab.id);
        if marked {
            row.add_css_class("marked");
        }
        if strip_menu.is_some() {
            row.add_css_class("pane-strip-tab");
        }
        let active = snapshot.active_tab_id == Some(tab.id);
        if active {
            row.add_css_class("active");
        }
        if !tab.is_built && !tab.url.is_empty() {
            row.add_css_class("lazy");
        }
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("pane-tab-select");
        button.update_state(&[State::Selected(Some(active || marked))]);
        button.set_widget_name(&format!("pane-tab-{}", tab.id));
        button.set_hexpand(true);
        let content = GtkBox::new(Orientation::Horizontal, 8);
        if tab.is_loading {
            let spinner = gtk4::Spinner::new();
            spinner.set_size_request(16, 16);
            spinner.start();
            content.append(&spinner);
        } else if let Some(favicon) = snapshot.favicons.get(&tab.id) {
            let image = gtk4::Image::from_paintable(Some(favicon));
            image.set_pixel_size(16);
            content.append(&image);
        } else {
            let fallback_icon = if let Some(route) = InternalRoute::parse(&tab.url) {
                route.icon_name()
            } else if tab.url.is_empty() {
                "pane-page-symbolic"
            } else {
                "pane-globe-symbolic"
            };
            content.append(&icon_image(fallback_icon, 14));
        }
        if marked {
            content.append(&Label::new(Some("✓")));
        }
        if snapshot.sleeping.contains(&tab.id) {
            let asleep = Label::new(Some("Zz"));
            asleep.set_tooltip_text(Some("Sleeping · Select to wake"));
            content.append(&asleep);
        }
        let title = Label::new(Some(tab.display_title()));
        title.add_css_class("pane-tab-title");
        title.set_halign(Align::Start);
        title.set_hexpand(true);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title.set_width_chars(1);
        title.set_single_line_mode(true);
        if strip_menu.is_some() {
            content.set_halign(Align::Center);
            title.set_hexpand(false);
            title.set_max_width_chars(32);
        }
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
        if tab.pin_id.is_none() {
            attach_tab_drag(
                &button,
                tab.id,
                strip_menu.is_some(),
                self.callbacks.on_tab_action.clone(),
            );
        }
        row.append(&button);
        if tab.is_playing_audio || tab.is_muted {
            let icon_name = if tab.is_muted {
                "pane-volume-muted-symbolic"
            } else {
                "pane-volume-symbolic"
            };
            let tooltip = if tab.is_muted {
                "Unmute Tab"
            } else {
                "Mute Tab"
            };
            let audio_btn = icon_button(icon_name, tooltip);
            audio_btn.add_css_class("pane-tab-audio");
            audio_btn.set_widget_name(&format!("pane-tab-audio-{}", tab.id));
            {
                let on_mute = self.callbacks.on_toggle_mute.clone();
                let tab_id = tab.id;
                audio_btn.connect_clicked(move |_| on_mute(tab_id));
            }
            row.append(&audio_btn);
        }
        let close = icon_button(
            "pane-close-symbolic",
            &format!("Close tab: {}", tab.display_title()),
        );
        close.set_widget_name(&format!("pane-close-tab-{}", tab.id));
        close.add_css_class("pane-tab-close");
        {
            let on_close = self.callbacks.on_close_tab.clone();
            let tab_id = tab.id;
            close.connect_clicked(move |_| on_close(tab_id));
        }
        row.append(&close);

        {
            let view = self.menu_handles(strip_menu);
            let count = if marked { snapshot.marked.len() } else { 1 };
            let tab = tab.clone();
            let spaces = snapshot.spaces.clone();
            let split = snapshot
                .splits
                .iter()
                .find(|split| split.contains(tab.id))
                .cloned();
            let root = view.root.clone();
            let popover = view.context_popover.clone();
            attach_context_click(&row, &root, &popover, move || {
                view.show_tab_context(&tab, &spaces, split.as_ref(), count);
            });
        }
        row
    }

    fn split_pill(&self, split: &TabSplit, snapshot: &SidebarSnapshot) -> GtkBox {
        let group = GtkBox::new(Orientation::Vertical, 2);
        group.add_css_class("pane-split-group");
        let heading = GtkBox::new(Orientation::Horizontal, 5);
        heading.add_css_class("pane-split-heading");
        heading.append(&icon_image(
            if split.axis == crate::core::splits::SplitAxis::Horizontal {
                "pane-split-h-symbolic"
            } else {
                "pane-split-v-symbolic"
            },
            13,
        ));
        let label = Label::new(Some("Split View"));
        label.add_css_class("pane-split-label");
        label.set_halign(Align::Start);
        label.set_hexpand(true);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_width_chars(1);
        heading.append(&label);
        group.append(&heading);
        for tab_id in &split.tabs {
            let tab = snapshot
                .regular_tabs
                .iter()
                .find(|tab| tab.id == *tab_id)
                .or_else(|| snapshot.pin_tabs.values().find(|tab| tab.id == *tab_id));
            if let Some(tab) = tab {
                group.append(&self.tab_row(tab, snapshot));
            }
        }
        group
    }

    fn show_space_editor(&self, current: Option<Space>) {
        let content = GtkBox::new(Orientation::Vertical, 8);
        content.add_css_class("pane-space-editor");
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        content.set_margin_start(12);
        content.set_margin_end(12);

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
        let swatches = FlowBox::new();
        swatches.set_min_children_per_line(6);
        swatches.set_max_children_per_line(6);
        swatches.set_homogeneous(true);
        swatches.set_row_spacing(6);
        swatches.set_column_spacing(6);
        swatches.set_selection_mode(SelectionMode::None);
        let mut accent_buttons = Vec::new();
        for accent in SpaceAccent::ALL {
            let button = Button::new();
            button.add_css_class("flat");
            button.add_css_class("pane-accent-swatch");
            button.set_child(Some(&color_dot(accent.rgb(), 16)));
            label_icon_control(&button, accent.label());
            let accent = *accent;
            if selected_accent.get() == accent {
                button.add_css_class("selected");
            }
            accent_buttons.push((accent, button.clone()));
            swatches.insert(&button, -1);
        }
        for (accent, button) in &accent_buttons {
            let selected_accent = selected_accent.clone();
            let accent_buttons = accent_buttons.clone();
            let accent = *accent;
            button.connect_clicked(move |_| {
                selected_accent.set(accent);
                for (value, swatch) in &accent_buttons {
                    if *value == accent {
                        swatch.add_css_class("selected");
                    } else {
                        swatch.remove_css_class("selected");
                    }
                }
            });
        }
        let icon_picker = FlowBox::new();
        icon_picker.set_min_children_per_line(5);
        icon_picker.set_max_children_per_line(5);
        icon_picker.set_homogeneous(true);
        icon_picker.set_row_spacing(4);
        icon_picker.set_column_spacing(4);
        icon_picker.set_selection_mode(SelectionMode::None);
        let mut icon_buttons = Vec::new();
        for icon in SPACE_ICONS {
            let button = Button::new();
            button.add_css_class("flat");
            button.add_css_class("pane-space-icon-choice");
            button.set_child(Some(&icon_image(
                &format!("pane-space-{icon}-symbolic"),
                16,
            )));
            label_icon_control(&button, icon);
            if selected_icon.borrow().as_str() == *icon {
                button.add_css_class("selected");
            }
            icon_buttons.push((*icon, button.clone()));
            icon_picker.insert(&button, -1);
        }
        for (icon, button) in &icon_buttons {
            let selected_icon = selected_icon.clone();
            let icon_buttons = icon_buttons.clone();
            let icon = (*icon).to_string();
            button.connect_clicked(move |_| {
                *selected_icon.borrow_mut() = icon.clone();
                for (value, choice) in &icon_buttons {
                    if *value == icon.as_str() {
                        choice.add_css_class("selected");
                    } else {
                        choice.remove_css_class("selected");
                    }
                }
            });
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
        content.append(&section_label("Accent"));
        content.append(&swatches);
        content.append(&section_label("Icon"));
        content.append(&icon_picker);
        content.append(&share);

        let actions = GtkBox::new(Orientation::Horizontal, 8);
        let save = Button::with_label("Save");
        save.add_css_class("suggested-action");
        let delete = current
            .as_ref()
            .filter(|space| !space.is_personal())
            .map(|_| Button::with_label("Delete Space"));
        if let Some(delete) = &delete {
            delete.add_css_class("flat");
            delete.add_css_class("pane-settings-action");
            delete.add_css_class("pane-settings-danger");
            actions.append(delete);
        }
        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        actions.append(&spacer);
        actions.append(&save);
        content.append(&actions);

        let studio_btn = Button::with_label("Customize Tint & Wallpaper in Studio…");
        studio_btn.add_css_class("flat");
        studio_btn.add_css_class("pane-settings-action");
        {
            let popover = self.space_popover.clone();
            let open_studio = self.callbacks.on_open_profiles_settings.clone();
            studio_btn.connect_clicked(move |_| {
                popover.popdown();
                open_studio();
            });
        }
        content.append(&studio_btn);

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

    fn rebuild_inline_switcher(&self, snapshot: &SidebarSnapshot) {
        while let Some(child) = self.profile_drawer_box.first_child() {
            self.profile_drawer_box.remove(&child);
        }
        let active_space = snapshot
            .spaces
            .iter()
            .find(|space| space.id == snapshot.active_space_id)
            .cloned();
        for space in &snapshot.spaces {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.append(&icon_image(&space.icon_name(), 15));
            if let Some(rgb) = space.effective_rgb() {
                row.append(&color_dot(Some(rgb), 8));
            }
            let name = Label::new(Some(&space.name));
            name.set_halign(Align::Start);
            name.set_hexpand(true);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&name);
            if space.id == snapshot.active_space_id {
                let badge = Label::new(Some("Active"));
                badge.add_css_class("pane-section-label");
                row.append(&badge);
            }
            let button = Button::new();
            button.add_css_class("flat");
            button.add_css_class("pane-inline-switcher-item");
            if space.id == snapshot.active_space_id {
                button.add_css_class("active");
            }
            button.set_child(Some(&row));

            let space_id = space.id;
            let on_switch = self.callbacks.on_switch_space.clone();
            let drawer = self.profile_drawer.clone();
            let chevron = self.header_chevron.clone();
            let btn_ref = button.clone();
            button.connect_clicked(move |_| {
                let origin = widget_center_in_window(&btn_ref);
                drawer.set_reveal_child(false);
                if let Some(chev) = chevron.borrow().as_ref() {
                    chev.set_icon_name(Some("pane-chevron-down-symbolic"));
                }
                on_switch(space_id, origin);
            });
            self.profile_drawer_box.append(&button);
        }

        self.profile_drawer_box.append(&section_divider());

        let edit_btn = Button::with_label("Edit Current Profile…");
        edit_btn.add_css_class("flat");
        edit_btn.add_css_class("pane-inline-switcher-item");
        {
            let handles = self.clone_handles();
            let drawer = self.profile_drawer.clone();
            let chevron = self.header_chevron.clone();
            let anchor = self.header_space_btn.clone();
            let root = self.root.clone();
            edit_btn.connect_clicked(move |_| {
                drawer.set_reveal_child(false);
                if let Some(chev) = chevron.borrow().as_ref() {
                    chev.set_icon_name(Some("pane-chevron-down-symbolic"));
                }
                point_popover_to_widget(&handles.space_popover, &anchor, &root);
                handles.show_space_editor(active_space.clone());
            });
        }
        self.profile_drawer_box.append(&edit_btn);

        let studio_btn = Button::with_label("Manage in Settings…");
        studio_btn.add_css_class("flat");
        studio_btn.add_css_class("pane-inline-switcher-item");
        {
            let open_studio = self.callbacks.on_open_profiles_settings.clone();
            let drawer = self.profile_drawer.clone();
            let chevron = self.header_chevron.clone();
            studio_btn.connect_clicked(move |_| {
                drawer.set_reveal_child(false);
                if let Some(chev) = chevron.borrow().as_ref() {
                    chev.set_icon_name(Some("pane-chevron-down-symbolic"));
                }
                open_studio();
            });
        }
        self.profile_drawer_box.append(&studio_btn);
    }

    fn clone_handles(&self) -> SidebarHandles {
        SidebarHandles {
            root: self.root.clone(),
            header_space_btn: self.header_space_btn.clone(),
            header_space_icon: self.header_space_icon.clone(),
            header_chevron: self.header_chevron.clone(),
            profile_drawer: self.profile_drawer.clone(),
            profile_drawer_box: self.profile_drawer_box.clone(),
            context_popover: self.context_popover.clone(),
            space_popover: self.space_popover.clone(),
            new_space_btn: self.new_space_btn.clone(),
            callbacks: self.callbacks.clone(),
            latest_spaces: self.latest_spaces.clone(),
            latest_active_space: self.latest_active_space.clone(),
        }
    }
}

struct SidebarHandles {
    root: GtkBox,
    header_space_btn: Button,
    header_space_icon: Rc<RefCell<Option<Image>>>,
    header_chevron: Rc<RefCell<Option<Image>>>,
    profile_drawer: Revealer,
    profile_drawer_box: GtkBox,
    context_popover: Popover,
    space_popover: Popover,
    new_space_btn: Button,
    callbacks: SidebarCallbacks,
    latest_spaces: Rc<RefCell<Vec<Space>>>,
    latest_active_space: Rc<Cell<Uuid>>,
}

impl SidebarHandles {
    fn show_space_editor(&self, current: Option<Space>) {
        let view = SidebarView {
            root: self.root.clone(),
            header_space_btn: self.header_space_btn.clone(),
            header_space_icon: self.header_space_icon.clone(),
            header_chevron: self.header_chevron.clone(),
            profile_drawer: self.profile_drawer.clone(),
            profile_drawer_box: self.profile_drawer_box.clone(),
            scroll_content: GtkBox::new(Orientation::Vertical, 0),
            space_dock: GtkBox::new(Orientation::Horizontal, 0),
            new_space_btn: self.new_space_btn.clone(),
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
            let text = Label::new(Some(&label));
            text.set_halign(Align::Start);
            text.set_hexpand(true);
            let button = Button::new();
            button.set_child(Some(&text));
            button.add_css_class("flat");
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
        let menu = GtkBox::new(Orientation::Vertical, 8);
        menu.add_css_class("pane-context-menu");
        menu.add_css_class("pane-inline-popover");
        menu.set_margin_top(6);
        menu.set_margin_bottom(6);
        menu.set_margin_start(6);
        menu.set_margin_end(6);
        let name = Entry::new();
        name.set_text(current_name);
        name.set_placeholder_text(Some("Folder name"));
        let actions = GtkBox::new(Orientation::Horizontal, 8);
        let save = Button::with_label("Rename");
        save.add_css_class("suggested-action");
        let delete = Button::with_label("Delete Folder (Keep Pins)");
        delete.add_css_class("flat");
        delete.add_css_class("pane-settings-action");
        delete.add_css_class("pane-settings-danger");
        actions.append(&save);
        actions.append(&delete);
        menu.append(&name);
        menu.append(&actions);

        {
            let callback = self.callbacks.on_rename_folder.clone();
            let name_entry = name.clone();
            let popover = self.context_popover.clone();
            save.connect_clicked(move |_| {
                callback(folder_id, name_entry.text().to_string());
                popover.popdown();
            });
        }
        {
            let callback = self.callbacks.on_rename_folder.clone();
            let popover = self.context_popover.clone();
            name.connect_activate(move |entry| {
                callback(folder_id, entry.text().to_string());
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
        name.grab_focus();
    }

    fn show_tab_context(
        &self,
        tab: &TabEntry,
        spaces: &[Space],
        split: Option<&TabSplit>,
        count: usize,
    ) {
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
        let id = tab.id;
        let multiple = count > 1;
        let targets = if multiple {
            format!("{count} Tabs")
        } else {
            "Tab".to_owned()
        };
        let callback = self.callbacks.on_tab_action.clone();
        actions.push((
            format!("Duplicate {targets}"),
            Rc::new(move || callback(TabAction::Duplicate(id))),
        ));
        if tab.is_built && split.is_none() {
            let callback = self.callbacks.on_tab_action.clone();
            actions.push((
                format!("Sleep {targets}"),
                Rc::new(move || callback(TabAction::Sleep(id))),
            ));
        }
        if multiple {
            let callback = self.callbacks.on_tab_action.clone();
            actions.push((
                format!("Close {targets}"),
                Rc::new(move || callback(TabAction::CloseGroup(id))),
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

fn attach_context_click(
    widget: &impl IsA<gtk4::Widget>,
    root: &GtkBox,
    popover: &Popover,
    callback: impl Fn() + 'static,
) {
    let widget: gtk4::Widget = widget.clone().upcast();
    let callback = Rc::new(callback);
    let click_callback = callback.clone();
    let click_widget = widget.downgrade();
    let click_root = root.downgrade();
    let click_popover = popover.downgrade();
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(3);
    gesture.connect_pressed(move |_, _, x, y| {
        let (Some(click_widget), Some(root), Some(popover)) = (
            click_widget.upgrade(),
            click_root.upgrade(),
            click_popover.upgrade(),
        ) else {
            return;
        };
        let point = gtk4::graphene::Point::new(x as f32, y as f32);
        if let Some(point) = click_widget.compute_point(&root, &point) {
            popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(
                point.x() as i32,
                point.y() as i32,
                1,
                1,
            )));
        }
        click_callback();
    });
    widget.add_controller(gesture);

    let controller = gtk4::EventControllerKey::new();
    let anchor = widget.downgrade();
    let root = root.downgrade();
    let popover = popover.downgrade();
    controller.connect_key_pressed(move |_, key, _, modifiers| {
        let opens_context = key == gdk::Key::Menu
            || (key == gdk::Key::F10 && modifiers.contains(gdk::ModifierType::SHIFT_MASK));
        if !opens_context {
            return glib::Propagation::Proceed;
        }
        let (Some(anchor), Some(root), Some(popover)) =
            (anchor.upgrade(), root.upgrade(), popover.upgrade())
        else {
            return glib::Propagation::Proceed;
        };
        point_popover_to_widget(&popover, &anchor, &root);
        callback();
        glib::Propagation::Stop
    });
    widget.add_controller(controller);
}

fn find_named_control(widget: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
    if widget.is_focusable() && widget.widget_name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_named_control(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn point_popover_to_widget(popover: &Popover, widget: &impl IsA<gtk4::Widget>, root: &GtkBox) {
    if let Some(bounds) = widget.compute_bounds(root) {
        popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(
            bounds.x() as i32,
            bounds.y() as i32,
            bounds.width().ceil() as i32,
            bounds.height().ceil() as i32,
        )));
    }
}

fn section_label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("pane-section-label");
    label.set_halign(Align::Start);
    label.set_hexpand(true);
    label
}

fn section_divider() -> GtkBox {
    let divider = GtkBox::new(Orientation::Horizontal, 0);
    divider.add_css_class("pane-section-divider");
    divider
}

fn attach_tab_drag(button: &Button, id: Uuid, horizontal: bool, action: Rc<dyn Fn(TabAction)>) {
    let click = gtk4::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let mark = action.clone();
    click.connect_pressed(move |gesture, _, _, _| {
        let state = gesture.current_event_state();
        let range = state.contains(gdk::ModifierType::SHIFT_MASK);
        if range || state.contains(gdk::ModifierType::CONTROL_MASK) {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            mark(TabAction::Mark(id, range));
        }
    });
    button.add_controller(click);
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let mark = action.clone();
    keys.connect_key_pressed(move |_, k, _, state| {
        if k == gdk::Key::space && state.contains(gdk::ModifierType::CONTROL_MASK) {
            mark(TabAction::Mark(id, false));
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    button.add_controller(keys);
    let drag = gtk4::DragSource::new();
    drag.set_actions(gdk::DragAction::MOVE);
    drag.connect_prepare(move |_, _, _| {
        Some(gdk::ContentProvider::for_value(
            &format!("pane-tab:{id}").to_value(),
        ))
    });
    button.add_controller(drag);
    let target = gtk4::DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
    target.connect_motion(move |target, x, y| {
        if let Some(w) = target.widget() {
            let after = if horizontal {
                x > f64::from(w.width()) / 2.
            } else {
                y > f64::from(w.height()) / 2.
            };
            w.remove_css_class(if after {
                "pane-drop-before"
            } else {
                "pane-drop-after"
            });
            w.add_css_class(if after {
                "pane-drop-after"
            } else {
                "pane-drop-before"
            });
        }
        gdk::DragAction::MOVE
    });
    target.connect_leave(|target| {
        if let Some(w) = target.widget() {
            w.remove_css_class("pane-drop-before");
            w.remove_css_class("pane-drop-after");
        }
    });
    target.connect_drop(move |target, value, x, y| {
        let Some(w) = target.widget() else {
            return false;
        };
        let Some(source) = value
            .get::<String>()
            .ok()
            .and_then(|s| Uuid::parse_str(s.strip_prefix("pane-tab:")?).ok())
        else {
            return false;
        };
        if source == id || target.current_drop().and_then(|d| d.drag()).is_none() {
            return false;
        }
        let after = if horizontal {
            x > f64::from(w.width()) / 2.
        } else {
            y > f64::from(w.height()) / 2.
        };
        let action = action.clone();
        glib::idle_add_local_once(move || action(TabAction::Reorder(source, id, after)));
        true
    });
    button.add_controller(target);
}
