mod preview;
mod steps;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, EventControllerKey, Label, Orientation, Stack};

use crate::core::settings::{Settings, CURRENT_ONBOARDING_VERSION};

pub fn build_welcome_page(
    settings: Settings,
    shield_enabled: bool,
    on_change: Rc<dyn Fn(Settings)>,
    on_complete: Rc<dyn Fn(Settings)>,
    on_shield_change: Rc<dyn Fn(bool)>,
) -> GtkBox {
    let draft = Rc::new(RefCell::new(settings));
    let step = Rc::new(Cell::new(0_usize));
    let preview = Rc::new(preview::MiniPreview::new());

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("pane-welcome-page");
    root.set_hexpand(true);
    root.set_vexpand(true);
    let preview_col = GtkBox::new(Orientation::Vertical, 0);
    preview_col.add_css_class("pane-welcome-preview-column");
    preview_col.set_hexpand(true);
    preview_col.set_vexpand(true);
    preview.root.set_margin_start(24);
    preview.root.set_margin_end(24);
    preview_col.append(&preview.root);
    root.append(&preview_col);

    let right = GtkBox::new(Orientation::Vertical, 12);
    right.set_size_request(440, -1);
    right.set_hexpand(true);
    right.set_vexpand(true);
    let header = Label::new(Some("Step 1 of 7"));
    header.add_css_class("pane-welcome-caption");
    header.set_halign(Align::Start);
    header.set_margin_top(24);
    header.set_margin_start(24);
    right.append(&header);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(gtk4::StackTransitionType::SlideLeftRight);
    stack.set_transition_duration(260);
    let changed = {
        let draft = draft.clone();
        let preview = preview.clone();
        let on_change = on_change.clone();
        Rc::new(move |settings: Settings| {
            *draft.borrow_mut() = settings.clone();
            preview.refresh(&settings);
            on_change(settings);
        }) as Rc<dyn Fn(Settings)>
    };
    for index in 0..7 {
        let page = steps::build_step(
            index,
            &draft,
            changed.clone(),
            shield_enabled,
            on_shield_change.clone(),
        );
        stack.add_named(&page, Some(&format!("step-{index}")));
    }
    let preview_settings = draft.borrow().clone();
    preview.refresh(&preview_settings);
    right.append(&stack);

    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.add_css_class("pane-welcome-footer");
    footer.set_margin_bottom(20);
    footer.set_margin_start(20);
    footer.set_margin_end(20);
    let back = Button::with_label("Back");
    back.add_css_class("flat");
    let dots = GtkBox::new(Orientation::Horizontal, 4);
    dots.add_css_class("pane-welcome-dots");
    let mut dot_buttons = Vec::new();
    for index in 0..7 {
        let dot = Button::with_label("•");
        dot.add_css_class("flat");
        dot.add_css_class("pane-welcome-dot");
        dot.set_tooltip_text(Some(&format!("Go to step {}", index + 1)));
        dot.connect_clicked({
            let step = step.clone();
            let stack = stack.clone();
            let header = header.clone();
            move |_| show_step(index, &step, &stack, &header)
        });
        dots.append(&dot);
        dot_buttons.push(dot);
    }
    let skip = Button::with_label("Skip");
    skip.add_css_class("flat");
    let next = Button::with_label("Next");
    next.add_css_class("suggested-action");
    next.add_css_class("pane-welcome-action");
    footer.append(&back);
    footer.append(&dots);
    footer.append(&skip);
    footer.append(&next);
    right.append(&footer);
    root.append(&right);
    {
        let root = root.clone();
        let preview_col = preview_col.clone();
        let right = right.clone();
        root.connect_width_notify(move |root| {
            let narrow = root.width() < 800;
            root.set_orientation(if narrow {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            });
            right.set_size_request(if narrow { -1 } else { 440 }, -1);
            preview_col.set_size_request(-1, if narrow { 180 } else { -1 });
        });
    }

    back.set_sensitive(false);
    back.connect_clicked({
        let step = step.clone();
        let stack = stack.clone();
        let header = header.clone();
        let back = back.clone();
        let next = next.clone();
        move |_| {
            let index = step.get().saturating_sub(1);
            show_step(index, &step, &stack, &header);
            back.set_sensitive(index > 0);
            next.set_label(if index == 6 { "Start Browsing" } else { "Next" });
        }
    });
    next.connect_clicked({
        let step = step.clone();
        let stack = stack.clone();
        let header = header.clone();
        let back = back.clone();
        let next = next.clone();
        let draft = draft.clone();
        let changed = changed.clone();
        let on_complete = on_complete.clone();
        move |_| {
            if step.get() == 6 {
                complete(&draft, &changed, &on_complete);
            } else {
                let index = step.get() + 1;
                show_step(index, &step, &stack, &header);
                back.set_sensitive(index > 0);
                next.set_label(if index == 6 { "Start Browsing" } else { "Next" });
            }
        }
    });
    skip.connect_clicked({
        let draft = draft.clone();
        let changed = changed.clone();
        let on_complete = on_complete.clone();
        move |_| complete(&draft, &changed, &on_complete)
    });

    let key_controller = EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    key_controller.connect_key_pressed({
        let step = step.clone();
        let stack = stack.clone();
        let header = header.clone();
        let back = back.clone();
        let next = next.clone();
        let draft = draft.clone();
        let changed = changed.clone();
        let on_complete = on_complete.clone();
        move |_, key, _, modifiers| {
            let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
            match key {
                gdk::Key::Escape => {
                    complete(&draft, &changed, &on_complete);
                    gtk4::glib::Propagation::Stop
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    if step.get() == 6 {
                        complete(&draft, &changed, &on_complete);
                    } else {
                        let index = step.get() + 1;
                        show_step(index, &step, &stack, &header);
                        back.set_sensitive(true);
                        next.set_label(if index == 6 { "Start Browsing" } else { "Next" });
                    }
                    gtk4::glib::Propagation::Stop
                }
                gdk::Key::Left if alt => {
                    let index = step.get().saturating_sub(1);
                    show_step(index, &step, &stack, &header);
                    back.set_sensitive(index > 0);
                    next.set_label(if index == 6 { "Start Browsing" } else { "Next" });
                    gtk4::glib::Propagation::Stop
                }
                gdk::Key::Right if alt && step.get() < 6 => {
                    let index = step.get() + 1;
                    show_step(index, &step, &stack, &header);
                    back.set_sensitive(true);
                    next.set_label(if index == 6 { "Start Browsing" } else { "Next" });
                    gtk4::glib::Propagation::Stop
                }
                _ => gtk4::glib::Propagation::Proceed,
            }
        }
    });
    root.add_controller(key_controller);
    root.set_focusable(true);
    root.grab_focus();
    let _ = dot_buttons;
    root
}

fn show_step(index: usize, step: &Cell<usize>, stack: &Stack, header: &Label) {
    step.set(index.min(6));
    stack.set_visible_child_name(&format!("step-{}", index.min(6)));
    header.set_text(&format!("Step {} of 7", index.min(6) + 1));
}

fn complete(
    draft: &RefCell<Settings>,
    changed: &Rc<dyn Fn(Settings)>,
    on_complete: &Rc<dyn Fn(Settings)>,
) {
    let settings = {
        let mut settings = draft.borrow_mut();
        settings.onboarding_completed_version = CURRENT_ONBOARDING_VERSION;
        settings.clone()
    };
    changed(settings.clone());
    on_complete(settings);
}
