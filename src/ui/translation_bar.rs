use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Label, Orientation, Revealer, RevealerTransitionType,
};

use crate::core::translate::SUPPORTED_LANGUAGES;
use crate::ui::icons::icon_button;
use crate::ui::motion::STRUCTURAL_MS;

type TranslateCallback = Rc<dyn Fn(String, String)>;
type RestoreCallback = Rc<dyn Fn()>;

pub struct TranslationBarCallbacks {
    pub on_translate: TranslateCallback,
    pub on_restore: RestoreCallback,
}

#[derive(Clone)]
pub struct TranslationBar {
    revealer: Revealer,
    source_dropdown: DropDown,
    target_dropdown: DropDown,
    translate_btn: Button,
    restore_btn: Button,
    offline_badge: Label,
    status_label: Label,
    is_busy: Rc<RefCell<bool>>,
}

impl TranslationBar {
    pub fn new(callbacks: TranslationBarCallbacks) -> Self {
        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideDown);
        revealer.set_transition_duration(STRUCTURAL_MS);
        revealer.set_reveal_child(false);
        revealer.set_visible(false);
        revealer.connect_child_revealed_notify(|rev| {
            if !rev.reveals_child() && !rev.is_child_revealed() {
                rev.set_visible(false);
            }
        });

        let row = GtkBox::new(Orientation::Horizontal, 8);
        let layout = GtkBox::new(Orientation::Vertical, 4);
        layout.add_css_class("pane-popup-notice");

        let offline_badge = Label::new(Some("Offline · Local"));
        offline_badge.add_css_class("pane-offline-badge");
        offline_badge.set_visible(false);

        let mut source_labels = vec!["Auto-detect"];
        for (_, label) in SUPPORTED_LANGUAGES {
            source_labels.push(label);
        }
        let source_dropdown = DropDown::from_strings(&source_labels);
        source_dropdown.add_css_class("pane-settings-dropdown");
        source_dropdown.set_selected(0);
        source_dropdown.update_property(&[gtk4::accessible::Property::Label("Translate from")]);

        let arrow = Label::new(Some("→"));
        arrow.add_css_class("pane-settings-caption");

        let target_labels: Vec<&str> = SUPPORTED_LANGUAGES.iter().map(|(_, l)| *l).collect();
        let target_dropdown = DropDown::from_strings(&target_labels);
        target_dropdown.add_css_class("pane-settings-dropdown");
        target_dropdown.set_selected(0);
        target_dropdown.update_property(&[gtk4::accessible::Property::Label("Translate to")]);

        let translate_btn = Button::with_label("Translate");
        translate_btn.add_css_class("flat");
        translate_btn.add_css_class("pane-welcome-primary");

        let restore_btn = Button::with_label("Show Original");
        restore_btn.add_css_class("flat");
        restore_btn.add_css_class("pane-outlined-action");
        restore_btn.set_sensitive(false);

        let status_label = Label::new(Some("Page text is sent only when you select Translate."));
        status_label.add_css_class("pane-settings-caption");
        status_label.set_halign(Align::Start);
        status_label.set_hexpand(true);
        status_label.set_wrap(true);
        status_label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        status_label.set_xalign(0.0);

        let close_btn = icon_button("pane-close-symbolic", "Close translation bar");

        let status_row = GtkBox::new(Orientation::Horizontal, 8);
        status_row.append(&offline_badge);
        row.append(&source_dropdown);
        row.append(&arrow);
        row.append(&target_dropdown);
        row.append(&translate_btn);
        row.append(&restore_btn);
        status_row.append(&status_label);
        close_btn.set_hexpand(true);
        close_btn.set_halign(Align::End);
        row.append(&close_btn);
        layout.append(&row);
        layout.append(&status_row);
        revealer.set_child(Some(&layout));

        let bar = Self {
            revealer,
            source_dropdown,
            target_dropdown,
            translate_btn,
            restore_btn,
            offline_badge,
            status_label,
            is_busy: Rc::new(RefCell::new(false)),
        };

        {
            let translate_btn = bar.translate_btn.clone();
            let bar = bar.clone();
            let on_translate = callbacks.on_translate.clone();
            translate_btn.connect_clicked(move |_| {
                if *bar.is_busy.borrow() {
                    return;
                }
                let source = bar.selected_source_code().to_string();
                let target = bar.selected_target_code().to_string();
                on_translate(source, target);
            });
        }
        {
            let restore_btn = bar.restore_btn.clone();
            let bar = bar.clone();
            let on_restore = callbacks.on_restore.clone();
            restore_btn.connect_clicked(move |_| {
                on_restore();
                bar.restore_btn.set_sensitive(false);
                bar.set_status("Restored original page text.", false);
            });
        }
        {
            let revealer = bar.revealer.clone();
            close_btn.connect_clicked(move |_| revealer.set_reveal_child(false));
        }
        bar
    }

    pub fn widget(&self) -> &Revealer {
        &self.revealer
    }

    pub fn set_offline_mode(&self, offline: bool) {
        self.offline_badge.set_visible(offline);
    }

    pub fn open(&self, default_target_lang: &str, is_offline_local: bool) {
        if let Some(idx) = SUPPORTED_LANGUAGES
            .iter()
            .position(|(code, _)| *code == default_target_lang)
        {
            self.target_dropdown.set_selected(idx as u32);
        }
        self.offline_badge.set_visible(is_offline_local);
        self.set_status(
            if is_offline_local {
                "Page text stays on this device."
            } else {
                "Page text is sent only when you select Translate."
            },
            false,
        );
        self.revealer.set_visible(true);
        self.revealer.set_reveal_child(true);
    }

    pub fn toggle(&self, default_target_lang: &str, is_offline_local: bool) {
        if self.revealer.reveals_child() {
            self.close();
        } else {
            self.open(default_target_lang, is_offline_local);
        }
    }

    pub fn close(&self) {
        self.revealer.set_reveal_child(false);
    }

    pub fn set_busy(&self, busy: bool, status: &str) {
        *self.is_busy.borrow_mut() = busy;
        self.translate_btn.set_sensitive(!busy);
        self.set_status(status, false);
    }

    pub fn set_translated(&self, target_lang_code: &str, count: usize) {
        *self.is_busy.borrow_mut() = false;
        self.translate_btn.set_sensitive(true);
        self.restore_btn.set_sensitive(true);
        let lang_name = SUPPORTED_LANGUAGES
            .iter()
            .find(|(code, _)| *code == target_lang_code)
            .map(|(_, name)| *name)
            .unwrap_or(target_lang_code);
        self.set_status(
            &format!("Translated {count} text segments to {lang_name}."),
            false,
        );
    }

    pub fn set_status(&self, text: &str, is_error: bool) {
        if is_error {
            *self.is_busy.borrow_mut() = false;
            self.translate_btn.set_sensitive(true);
            self.status_label.add_css_class("error");
        } else {
            self.status_label.remove_css_class("error");
        }
        self.status_label.set_text(text);
    }

    fn selected_source_code(&self) -> &'static str {
        let idx = self.source_dropdown.selected() as usize;
        if idx == 0 {
            "auto"
        } else {
            SUPPORTED_LANGUAGES
                .get(idx - 1)
                .map(|(code, _)| *code)
                .unwrap_or("auto")
        }
    }

    fn selected_target_code(&self) -> &'static str {
        let idx = self.target_dropdown.selected() as usize;
        SUPPORTED_LANGUAGES
            .get(idx)
            .map(|(code, _)| *code)
            .unwrap_or("en")
    }
}
