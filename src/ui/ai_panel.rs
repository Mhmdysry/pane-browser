use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, Label, Orientation, Revealer, RevealerTransitionType,
    ScrolledWindow,
};

use crate::core::local_ai::ChatMessage;
use crate::ui::icons::{icon_button, icon_image};
use crate::ui::motion::STRUCTURAL_MS;

type PromptCallback = Rc<dyn Fn(String)>;
type SimpleCallback = Rc<dyn Fn()>;

pub struct AiPanelCallbacks {
    pub on_summarize: SimpleCallback,
    pub on_ask: PromptCallback,
    pub on_open_settings: SimpleCallback,
}

#[derive(Clone)]
pub struct AiPanel {
    revealer: Revealer,
    feed_box: GtkBox,
    scroller: ScrolledWindow,
    prompt_entry: Entry,
    summarize_btn: Button,
    send_btn: Button,
    status_label: Label,
    messages: Rc<RefCell<Vec<ChatMessage>>>,
    active_assistant_label: Rc<RefCell<Option<Label>>>,
    busy: Rc<RefCell<bool>>,
}

impl AiPanel {
    pub fn new(callbacks: AiPanelCallbacks) -> Self {
        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideLeft);
        revealer.set_transition_duration(STRUCTURAL_MS);
        revealer.set_reveal_child(false);
        revealer.set_visible(false);
        revealer.connect_child_revealed_notify(|rev| {
            if !rev.reveals_child() && !rev.is_child_revealed() {
                rev.set_visible(false);
            }
        });

        let shell = GtkBox::new(Orientation::Vertical, 12);
        shell.add_css_class("pane-ai-panel");
        shell.set_width_request(320);
        shell.set_hexpand(false);
        shell.set_vexpand(true);

        // Header
        let header = GtkBox::new(Orientation::Horizontal, 8);
        let title_icon = icon_image("pane-m3-sparkle-symbolic", 16);
        let title_col = GtkBox::new(Orientation::Vertical, 2);
        title_col.set_hexpand(true);
        let title = Label::new(Some("Local AI"));
        title.add_css_class("pane-pref-title");
        title.set_halign(Align::Start);
        let status_label = Label::new(Some("Local connection"));
        status_label.add_css_class("pane-settings-caption");
        status_label.set_halign(Align::Start);
        status_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_col.append(&title);
        title_col.append(&status_label);

        let settings_btn = icon_button("pane-m3-settings-symbolic", "Configure Local AI");
        let clear_btn = Button::with_label("Clear");
        clear_btn.add_css_class("flat");
        clear_btn.add_css_class("pane-outlined-action");
        let close_btn = icon_button("pane-close-symbolic", "Close Local AI Panel");

        header.append(&title_icon);
        header.append(&title_col);
        header.append(&clear_btn);
        header.append(&settings_btn);
        header.append(&close_btn);
        shell.append(&header);

        // Quick action bar
        let actions_row = GtkBox::new(Orientation::Horizontal, 8);
        let summarize_btn = Button::with_label("Summarize this page");
        summarize_btn.add_css_class("suggested-action");
        summarize_btn.add_css_class("pane-welcome-primary");
        summarize_btn.set_hexpand(true);
        actions_row.append(&summarize_btn);
        shell.append(&actions_row);

        // Transcript feed
        let scroller = ScrolledWindow::new();
        scroller.set_vexpand(true);
        scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let feed_box = GtkBox::new(Orientation::Vertical, 8);
        feed_box.set_margin_end(4);
        let intro = Label::new(Some(
            "Ask about the open page or summarize it with your local model.",
        ));
        intro.add_css_class("pane-settings-caption");
        intro.set_wrap(true);
        intro.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        intro.set_xalign(0.0);
        intro.set_halign(Align::Start);
        feed_box.append(&intro);
        scroller.set_child(Some(&feed_box));
        shell.append(&scroller);

        // Prompt composer
        let composer = GtkBox::new(Orientation::Horizontal, 6);
        let prompt_entry = Entry::new();
        prompt_entry.add_css_class("pane-settings-search");
        prompt_entry.set_width_chars(12);
        prompt_entry.set_hexpand(true);
        prompt_entry.update_property(&[gtk4::accessible::Property::Label("Ask about this page")]);
        prompt_entry.set_placeholder_text(Some("Ask about this page…"));
        let send_btn = Button::with_label("Ask");
        send_btn.add_css_class("flat");
        send_btn.add_css_class("pane-outlined-action");
        composer.append(&prompt_entry);
        composer.append(&send_btn);
        shell.append(&composer);

        revealer.set_child(Some(&shell));

        let panel = Self {
            revealer,
            feed_box,
            scroller,
            prompt_entry,
            summarize_btn,
            send_btn,
            status_label,
            messages: Rc::new(RefCell::new(Vec::new())),
            active_assistant_label: Rc::new(RefCell::new(None)),
            busy: Rc::new(RefCell::new(false)),
        };

        {
            let on_sum = Rc::clone(&callbacks.on_summarize);
            let p = panel.clone();
            panel.summarize_btn.connect_clicked(move |_| {
                if !*p.busy.borrow() {
                    on_sum();
                }
            });
        }
        {
            let on_ask = Rc::clone(&callbacks.on_ask);
            let p = panel.clone();
            let submit = Rc::new(move || {
                if *p.busy.borrow() {
                    return;
                }
                let q = p.prompt_entry.text().trim().to_string();
                if q.is_empty() {
                    return;
                }
                p.prompt_entry.set_text("");
                on_ask(q);
            });
            {
                let submit = Rc::clone(&submit);
                panel.send_btn.connect_clicked(move |_| submit());
            }
            {
                let submit = Rc::clone(&submit);
                panel.prompt_entry.connect_activate(move |_| submit());
            }
        }
        {
            let on_settings = Rc::clone(&callbacks.on_open_settings);
            settings_btn.connect_clicked(move |_| on_settings());
        }
        {
            let p = panel.clone();
            clear_btn.connect_clicked(move |_| p.clear_conversation());
        }
        {
            let rev = panel.revealer.clone();
            close_btn.connect_clicked(move |_| rev.set_reveal_child(false));
        }

        panel
    }

    pub fn widget(&self) -> &Revealer {
        &self.revealer
    }

    pub fn toggle(&self) {
        if self.revealer.reveals_child() {
            self.revealer.set_reveal_child(false);
        } else {
            self.revealer.set_visible(true);
            self.revealer.set_reveal_child(true);
            self.prompt_entry.grab_focus();
        }
    }

    pub fn open(&self) {
        self.revealer.set_visible(true);
        self.revealer.set_reveal_child(true);
        self.prompt_entry.grab_focus();
    }

    pub fn set_status(&self, text: &str) {
        self.status_label.set_text(text);
        self.status_label.set_tooltip_text(Some(text));
    }

    pub fn history_snapshot(&self) -> Vec<ChatMessage> {
        self.messages.borrow().clone()
    }

    pub fn begin_turn(&self, user_prompt: &str) {
        self.messages.borrow_mut().push(ChatMessage {
            role: "user".to_string(),
            content: user_prompt.to_string(),
        });

        let user_card = GtkBox::new(Orientation::Vertical, 4);
        user_card.add_css_class("pane-ai-msg-user");
        let user_label = Label::new(Some(user_prompt));
        user_label.set_wrap(true);
        user_label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        user_label.set_xalign(0.0);
        user_label.set_halign(Align::Start);
        user_label.set_selectable(true);
        user_card.append(&user_label);
        self.feed_box.append(&user_card);

        let ai_card = GtkBox::new(Orientation::Vertical, 6);
        ai_card.add_css_class("pane-ai-msg-assistant");
        let ai_head = GtkBox::new(Orientation::Horizontal, 6);
        let role_lbl = Label::new(Some("Assistant"));
        role_lbl.add_css_class("pane-section-label");
        role_lbl.set_hexpand(true);
        role_lbl.set_halign(Align::Start);
        let copy_btn = Button::with_label("Copy");
        copy_btn.add_css_class("flat");
        copy_btn.add_css_class("pane-outlined-action");
        ai_head.append(&role_lbl);
        ai_head.append(&copy_btn);

        let ai_label = Label::new(Some("Thinking…"));
        ai_label.set_wrap(true);
        ai_label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        ai_label.set_xalign(0.0);
        ai_label.set_halign(Align::Start);
        ai_label.set_selectable(true);
        {
            let lbl = ai_label.clone();
            copy_btn.connect_clicked(move |_| {
                if let Some(display) = gdk::Display::default() {
                    display.clipboard().set_text(&lbl.text());
                }
            });
        }
        ai_card.append(&ai_head);
        ai_card.append(&ai_label);
        self.feed_box.append(&ai_card);

        *self.active_assistant_label.borrow_mut() = Some(ai_label);
        *self.busy.borrow_mut() = true;
        self.summarize_btn.set_sensitive(false);
        self.send_btn.set_sensitive(false);
        self.scroll_to_bottom();
    }

    pub fn append_chunk(&self, chunk: &str) {
        if let Some(lbl) = self.active_assistant_label.borrow().as_ref() {
            let current = lbl.text();
            if current == "Thinking…" {
                lbl.set_text(chunk);
            } else {
                lbl.set_text(&format!("{current}{chunk}"));
            }
            self.scroll_to_bottom();
        }
    }

    pub fn finish_turn(&self, full_response: Result<String, String>) {
        *self.busy.borrow_mut() = false;
        self.summarize_btn.set_sensitive(true);
        self.send_btn.set_sensitive(true);
        match full_response {
            Ok(text) => {
                if let Some(lbl) = self.active_assistant_label.borrow().as_ref() {
                    lbl.set_text(text.trim());
                }
                self.messages.borrow_mut().push(ChatMessage {
                    role: "assistant".to_string(),
                    content: text,
                });
            }
            Err(err) => {
                if let Some(lbl) = self.active_assistant_label.borrow().as_ref() {
                    lbl.add_css_class("error");
                    lbl.set_text(&err);
                }
                self.messages.borrow_mut().pop();
            }
        }
        *self.active_assistant_label.borrow_mut() = None;
        self.scroll_to_bottom();
    }

    fn clear_conversation(&self) {
        if *self.busy.borrow() {
            return;
        }
        self.messages.borrow_mut().clear();
        *self.active_assistant_label.borrow_mut() = None;
        while let Some(child) = self.feed_box.first_child() {
            self.feed_box.remove(&child);
        }
        let intro = Label::new(Some(
            "Conversation cleared. Ask about the active page anytime.",
        ));
        intro.add_css_class("pane-settings-caption");
        intro.set_wrap(true);
        intro.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        intro.set_xalign(0.0);
        intro.set_halign(Align::Start);
        self.feed_box.append(&intro);
    }

    fn scroll_to_bottom(&self) {
        let vadj = self.scroller.vadjustment();
        vadj.set_value((vadj.upper() - vadj.page_size()).max(0.0));
    }
}
