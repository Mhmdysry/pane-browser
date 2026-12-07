mod preview;
mod steps;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, EventControllerKey, Label, Orientation, Revealer,
    RevealerTransitionType, Stack, StackTransitionType,
};

use crate::core::settings::{Settings, CURRENT_ONBOARDING_VERSION};
use crate::ui::icons::icon_image;
use crate::ui::motion::STRUCTURAL_MS;

const STEP_TITLES: [&str; 7] = [
    "Welcome",
    "Look & Feel",
    "Layout & Workspace",
    "Search Engine",
    "Privacy & Security",
    "Default Browser",
    "Ready",
];

type StepCallback = Rc<dyn Fn(usize)>;
type StepSlot = Rc<RefCell<Option<StepCallback>>>;

pub fn build_welcome_page(
    settings: Settings,
    shield_enabled: bool,
    on_change: Rc<dyn Fn(Settings)>,
    on_complete: Rc<dyn Fn(Settings)>,
    on_shield_change: Rc<dyn Fn(bool)>,
    on_backup_import: steps::BackupImport,
) -> GtkBox {
    let draft = Rc::new(RefCell::new(settings));
    let step = Rc::new(Cell::new(0_usize));
    let preview = Rc::new(preview::MiniPreview::new());

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("pane-welcome-page");
    root.set_hexpand(true);
    root.set_vexpand(true);

    let topbar = GtkBox::new(Orientation::Horizontal, 12);
    topbar.add_css_class("pane-welcome-topbar");
    let brand = GtkBox::new(Orientation::Horizontal, 8);
    brand.set_valign(Align::Center);
    brand.append(&icon_image("app.pane.Browser", 22));
    let brand_label = Label::new(Some("Pane Setup"));
    brand_label.add_css_class("pane-welcome-feature-title");
    brand.append(&brand_label);

    let header = Label::new(Some(&step_header_text(0)));
    header.add_css_class("pane-welcome-caption");
    header.set_halign(Align::Center);
    header.set_hexpand(true);

    let skip = Button::with_label("Skip setup");
    skip.add_css_class("flat");
    skip.add_css_class("pane-nav-btn");
    topbar.append(&brand);
    topbar.append(&header);
    topbar.append(&skip);
    root.append(&topbar);

    let body = GtkBox::new(Orientation::Horizontal, 0);
    body.set_hexpand(true);
    body.set_vexpand(true);

    let preview_col = GtkBox::new(Orientation::Vertical, 0);
    preview_col.add_css_class("pane-welcome-preview-column");
    preview_col.set_size_request(396, -1);
    preview_col.set_vexpand(true);
    preview_col.set_valign(Align::Fill);
    preview.root.set_vexpand(true);
    preview_col.append(&preview.root);

    let preview_revealer = Revealer::new();
    preview_revealer.set_transition_type(RevealerTransitionType::SlideRight);
    preview_revealer.set_transition_duration(STRUCTURAL_MS);
    preview_revealer.set_reveal_child(false);
    preview_revealer.set_hexpand(false);
    preview_revealer.set_vexpand(true);
    preview_revealer.set_child(Some(&preview_col));
    body.append(&preview_revealer);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(StackTransitionType::SlideLeftRight);
    stack.set_transition_duration(STRUCTURAL_MS);
    body.append(&stack);
    root.append(&body);

    let footer = GtkBox::new(Orientation::Horizontal, 12);
    footer.add_css_class("pane-welcome-footer");
    let footer_inner = GtkBox::new(Orientation::Horizontal, 12);
    footer_inner.add_css_class("pane-welcome-footer-inner");
    footer_inner.set_hexpand(true);

    let back = Button::with_label("Back");
    back.add_css_class("flat");
    back.add_css_class("pane-outlined-action");
    back.set_sensitive(false);

    let dots = GtkBox::new(Orientation::Horizontal, 6);
    dots.add_css_class("pane-welcome-dots");
    dots.set_halign(Align::Center);
    dots.set_hexpand(true);
    let dot_buttons = Rc::new(
        (0..7)
            .map(|index| {
                let dot = Button::new();
                dot.add_css_class("flat");
                dot.add_css_class("pane-welcome-dot");
                if index == 0 {
                    dot.add_css_class("active");
                }
                dot.set_tooltip_text(Some(STEP_TITLES[index]));
                dot.update_property(&[gtk4::accessible::Property::Label(&format!(
                    "Step {}: {}",
                    index + 1,
                    STEP_TITLES[index]
                ))]);
                dots.append(&dot);
                dot
            })
            .collect::<Vec<_>>(),
    );

    let next = Button::with_label("Next");
    next.add_css_class("suggested-action");
    next.add_css_class("pane-welcome-primary");

    footer_inner.append(&back);
    footer_inner.append(&dots);
    footer_inner.append(&next);
    footer.append(&footer_inner);
    root.append(&footer);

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

    let go_to_step_slot: StepSlot = Rc::new(RefCell::new(None));
    let on_advance: Rc<dyn Fn()> = {
        let step = step.clone();
        let go_to_step_slot = go_to_step_slot.clone();
        Rc::new(move || {
            if let Some(go) = go_to_step_slot.borrow().clone() {
                go(step.get() + 1);
            }
        })
    };

    let built = steps::build_all_steps(
        &draft,
        changed.clone(),
        shield_enabled,
        on_shield_change,
        on_advance,
        on_backup_import,
    );
    for (index, page) in built.pages.into_iter().enumerate() {
        stack.add_named(&page, Some(&format!("step-{index}")));
    }
    let preview_settings = draft.borrow().clone();
    preview.refresh(&preview_settings);

    let go_to_step: Rc<dyn Fn(usize)> = {
        let step = step.clone();
        let stack = stack.clone();
        let preview_revealer = preview_revealer.clone();
        let header = header.clone();
        let back = back.clone();
        let next = next.clone();
        let dot_buttons = dot_buttons.clone();
        let refresh_ready = built.refresh_ready.clone();
        Rc::new(move |target: usize| {
            let current = step.get();
            let clamped = target.min(6);
            let transition = if clamped.abs_diff(current) > 1 {
                StackTransitionType::Crossfade
            } else {
                StackTransitionType::SlideLeftRight
            };
            stack.set_transition_type(transition);
            if clamped == 6 {
                refresh_ready();
            }
            step.set(clamped);
            preview_revealer.set_reveal_child(clamped == 1 || clamped == 2);
            stack.set_visible_child_name(&format!("step-{clamped}"));
            header.set_text(&step_header_text(clamped));
            back.set_sensitive(clamped > 0);
            next.set_label(if clamped == 6 {
                "Start Browsing"
            } else {
                "Next"
            });
            for (idx, dot) in dot_buttons.iter().enumerate() {
                if idx == clamped {
                    dot.add_css_class("active");
                } else {
                    dot.remove_css_class("active");
                }
            }
        })
    };
    *go_to_step_slot.borrow_mut() = Some(go_to_step.clone());

    for (index, dot) in dot_buttons.iter().enumerate() {
        let go_to_step = go_to_step.clone();
        dot.connect_clicked(move |_| go_to_step(index));
    }

    back.connect_clicked({
        let step = step.clone();
        let go_to_step = go_to_step.clone();
        move |_| go_to_step(step.get().saturating_sub(1))
    });
    next.connect_clicked({
        let step = step.clone();
        let go_to_step = go_to_step.clone();
        let draft = draft.clone();
        let changed = changed.clone();
        let on_complete = on_complete.clone();
        move |_| {
            if step.get() == 6 {
                complete(&draft, &changed, &on_complete);
            } else {
                go_to_step(step.get() + 1);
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
    key_controller.connect_key_pressed({
        let step = step.clone();
        let go_to_step = go_to_step.clone();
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
                gdk::Key::Left if alt => {
                    go_to_step(step.get().saturating_sub(1));
                    gtk4::glib::Propagation::Stop
                }
                gdk::Key::Right if alt && step.get() < 6 => {
                    go_to_step(step.get() + 1);
                    gtk4::glib::Propagation::Stop
                }
                _ => gtk4::glib::Propagation::Proceed,
            }
        }
    });
    root.add_controller(key_controller);
    root.set_focusable(true);
    root.grab_focus();
    root
}

fn step_header_text(step: usize) -> String {
    let idx = step.min(6);
    format!("Step {} of 7 · {}", idx + 1, STEP_TITLES[idx])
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
