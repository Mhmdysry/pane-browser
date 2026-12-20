use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Entry, Label, Orientation, Revealer, RevealerTransitionType};
use webkit6::prelude::WebViewExt;
use webkit6::{FindController, FindOptions, WebView};

use crate::ui::icons::icon_button;
use crate::ui::motion::STRUCTURAL_MS;

#[derive(Clone)]
struct FindTarget {
    webview: glib::WeakRef<WebView>,
    controller: FindController,
}

impl FindTarget {
    fn alive_controller(&self) -> Option<FindController> {
        self.webview.upgrade()?;
        Some(self.controller.clone())
    }

    fn finish_if_alive(&self) {
        if self.webview.upgrade().is_some() {
            self.controller.search_finish();
        }
    }
}

#[derive(Clone)]
pub struct FindBar {
    revealer: Revealer,
    entry: Entry,
    count: Label,
    target: Rc<RefCell<Option<FindTarget>>>,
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
        entry.set_width_chars(14);
        entry.set_max_width_chars(32);
        entry.update_property(&[gtk4::accessible::Property::Label("Find in page")]);
        let count = Label::new(None);
        count.add_css_class("pane-find-count");
        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let previous = icon_button("pane-up-symbolic", "Previous match (Shift+Enter)");
        let next = icon_button("pane-down-symbolic", "Next match (Enter)");
        let close = icon_button("pane-close-symbolic", "Close find bar (Escape)");
        content.append(&spacer);
        content.append(&entry);
        content.append(&count);
        content.append(&previous);
        content.append(&next);
        content.append(&close);

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideDown);
        revealer.set_transition_duration(STRUCTURAL_MS);
        revealer.set_reveal_child(false);
        revealer.set_visible(false);
        revealer.set_child(Some(&content));
        revealer.connect_child_revealed_notify(|rev| {
            if !rev.reveals_child() && !rev.is_child_revealed() {
                rev.set_visible(false);
            }
        });
        let target: Rc<RefCell<Option<FindTarget>>> = Rc::new(RefCell::new(None));
        let generation = Rc::new(Cell::new(0));

        {
            let target = target.clone();
            let count = count.clone();
            entry.connect_changed(move |entry| {
                let query = entry.text();
                let Some(controller) = active_controller(&target) else {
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
            let target = target.clone();
            entry.connect_activate(move |_| {
                if let Some(controller) = active_controller(&target) {
                    controller.search_next();
                }
            });
        }
        {
            let target = target.clone();
            let key_controller = gtk4::EventControllerKey::new();
            key_controller.connect_key_pressed(move |_, key, _, modifiers| {
                if key == gtk4::gdk::Key::Return
                    && modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK)
                {
                    if let Some(controller) = active_controller(&target) {
                        controller.search_previous();
                    }
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            entry.add_controller(key_controller);
        }

        {
            let target = target.clone();
            previous.connect_clicked(move |_| {
                if let Some(controller) = active_controller(&target) {
                    controller.search_previous();
                }
            });
        }
        {
            let target = target.clone();
            next.connect_clicked(move |_| {
                if let Some(controller) = active_controller(&target) {
                    controller.search_next();
                }
            });
        }
        {
            let revealer = revealer.clone();
            let target = target.clone();
            let entry = entry.clone();
            close.connect_clicked(move |_| {
                if let Some(controller) = active_controller(&target) {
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
            target,
            generation,
        }
    }

    pub fn widget(&self) -> Revealer {
        self.revealer.clone()
    }

    /// Binds the FindBar to `webview`, or detaches cleanly when `None` (e.g. New Tab / `pane://`).
    /// Must never touch a `FindController` after its owning `WebView` has begun disposal.
    pub fn set_webview(&self, webview: Option<&WebView>) {
        let already_bound = {
            let guard = self.target.borrow();
            match (guard.as_ref(), webview) {
                (Some(current), Some(next)) => current.webview.upgrade().as_ref() == Some(next),
                (None, None) => true,
                _ => false,
            }
        };
        if already_bound {
            return;
        }

        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        if let Some(previous) = self.target.borrow_mut().take() {
            previous.finish_if_alive();
        }

        let Some(webview) = webview else {
            self.count.set_text("");
            return;
        };
        let Some(controller) = webview.find_controller() else {
            self.count.set_text("");
            return;
        };

        let weak = glib::WeakRef::new();
        weak.set(Some(webview));
        *self.target.borrow_mut() = Some(FindTarget {
            webview: weak,
            controller: controller.clone(),
        });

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
    }

    /// Detaches before `webview` is removed/dropped so `search_finish` never touches a dead view.
    pub fn detach_webview(&self, webview: &WebView) {
        let should_clear = {
            let guard = self.target.borrow();
            match guard.as_ref() {
                Some(current) => match current.webview.upgrade() {
                    Some(live) => &live == webview,
                    None => true,
                },
                None => false,
            }
        };
        if !should_clear {
            return;
        }
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(previous) = self.target.borrow_mut().take() {
            previous.finish_if_alive();
        }
        self.count.set_text("");
    }

    pub fn open(&self) {
        self.revealer.set_visible(true);
        self.revealer.set_reveal_child(true);
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
    }

    pub fn close(&self) {
        if let Some(controller) = active_controller(&self.target) {
            controller.search_finish();
        }
        self.entry.set_text("");
        self.revealer.set_reveal_child(false);
    }
}

fn active_controller(target: &RefCell<Option<FindTarget>>) -> Option<FindController> {
    target
        .borrow()
        .as_ref()
        .and_then(FindTarget::alive_controller)
}
