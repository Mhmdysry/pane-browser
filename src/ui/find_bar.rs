use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Entry, Label, Orientation, Revealer};
use webkit6::{FindController, FindOptions};

use crate::ui::icons::icon_button;

#[derive(Clone)]
pub struct FindBar {
    revealer: Revealer,
    entry: Entry,
    count: Label,
    controller: Rc<RefCell<Option<FindController>>>,
    generation: Rc<Cell<u64>>,
}

impl Default for FindBar {
    fn default() -> Self {
        Self::new()
    }
}

impl FindBar {
    pub fn new() -> Self {
        let content = GtkBox::new(Orientation::Horizontal, 6);
        content.add_css_class("pane-find-bar");
        let entry = Entry::new();
        entry.add_css_class("pane-find-entry");
        entry.set_icon_from_icon_name(
            gtk4::EntryIconPosition::Primary,
            Some("pane-search-symbolic"),
        );
        entry.set_icon_activatable(gtk4::EntryIconPosition::Primary, false);
        entry.set_placeholder_text(Some("Find in page"));
        entry.set_width_chars(28);
        let count = Label::new(None);
        count.add_css_class("dim-label");
        count.add_css_class("pane-find-count");
        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let previous = icon_button("pane-up-symbolic", "Previous match (Shift+Enter)");
        let next = icon_button("pane-down-symbolic", "Next match (Enter)");
        let close = icon_button("pane-close-symbolic", "Close find bar (Escape)");
        content.append(&entry);
        content.append(&count);
        content.append(&spacer);
        content.append(&previous);
        content.append(&next);
        content.append(&close);

        let revealer = Revealer::new();
        revealer.set_reveal_child(false);
        revealer.set_child(Some(&content));
        let controller: Rc<RefCell<Option<FindController>>> = Rc::new(RefCell::new(None));
        let generation = Rc::new(Cell::new(0));

        {
            let controller = controller.clone();
            let count = count.clone();
            entry.connect_changed(move |entry| {
                let query = entry.text();
                let Some(controller) = controller.borrow().clone() else {
                    count.set_text("");
                    return;
                };
                if query.is_empty() {
                    controller.search_finish();
                    count.set_text("");
                } else {
                    controller.search(query.as_str(), FindOptions::CASE_INSENSITIVE.bits(), 10_000);
                    controller.count_matches(
                        query.as_str(),
                        FindOptions::CASE_INSENSITIVE.bits(),
                        10_000,
                    );
                    count.set_text("Searching…");
                }
            });
        }

        {
            let controller = controller.clone();
            entry.connect_activate(move |_| {
                if let Some(controller) = controller.borrow().as_ref() {
                    controller.search_next();
                }
            });
        }
        {
            let controller = controller.clone();
            let key_controller = gtk4::EventControllerKey::new();
            key_controller.connect_key_pressed(move |_, key, _, modifiers| {
                if key == gtk4::gdk::Key::Return
                    && modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK)
                {
                    if let Some(controller) = controller.borrow().as_ref() {
                        controller.search_previous();
                    }
                    gtk4::glib::Propagation::Stop
                } else {
                    gtk4::glib::Propagation::Proceed
                }
            });
            entry.add_controller(key_controller);
        }

        {
            let controller = controller.clone();
            previous.connect_clicked(move |_| {
                if let Some(controller) = controller.borrow().as_ref() {
                    controller.search_previous();
                }
            });
        }
        {
            let controller = controller.clone();
            next.connect_clicked(move |_| {
                if let Some(controller) = controller.borrow().as_ref() {
                    controller.search_next();
                }
            });
        }
        {
            let revealer = revealer.clone();
            let controller = controller.clone();
            let entry = entry.clone();
            close.connect_clicked(move |_| {
                if let Some(controller) = controller.borrow().as_ref() {
                    controller.search_finish();
                }
                entry.set_text("");
                revealer.set_reveal_child(false);
            });
        }

        Self {
            revealer,
            entry,
            count,
            controller,
            generation,
        }
    }

    pub fn widget(&self) -> Revealer {
        self.revealer.clone()
    }

    pub fn set_controller(&self, controller: Option<FindController>) {
        let unchanged = match (self.controller.borrow().as_ref(), controller.as_ref()) {
            (Some(current), Some(next)) => current == next,
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return;
        }
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        if let Some(previous) = self.controller.borrow().as_ref() {
            previous.search_finish();
        }
        *self.controller.borrow_mut() = controller.clone();
        if let Some(controller) = controller {
            let count = self.count.clone();
            let current_generation = self.generation.clone();
            controller.connect_found_text(move |_, _| {
                if current_generation.get() == generation {
                    count.set_text("Match found");
                }
            });
            let count = self.count.clone();
            let current_generation = self.generation.clone();
            controller.connect_counted_matches(move |_, matches| {
                if current_generation.get() == generation {
                    if matches == 0 {
                        count.set_text("Not found");
                    } else {
                        count.set_text(&format!("{matches} matches"));
                    }
                }
            });
            let count = self.count.clone();
            let current_generation = self.generation.clone();
            controller.connect_failed_to_find_text(move |_| {
                if current_generation.get() == generation {
                    count.set_text("Not found");
                }
            });
            if !self.entry.text().is_empty() {
                controller.search(
                    self.entry.text().as_str(),
                    FindOptions::CASE_INSENSITIVE.bits(),
                    10_000,
                );
                controller.count_matches(
                    self.entry.text().as_str(),
                    FindOptions::CASE_INSENSITIVE.bits(),
                    10_000,
                );
            }
        } else {
            self.count.set_text("");
        }
    }

    pub fn open(&self) {
        self.revealer.set_reveal_child(true);
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
    }

    pub fn close(&self) {
        if let Some(controller) = self.controller.borrow().as_ref() {
            controller.search_finish();
        }
        self.entry.set_text("");
        self.revealer.set_reveal_child(false);
    }
}
