use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    glib, Align, Box as GtkBox, Button, Label, MenuButton, Orientation, Popover, ScrolledWindow,
};

use crate::core::media_capture::{
    detect_ffmpeg, remux_or_fetch_media, suggested_media_filename, CapturedMediaItem,
};
use crate::ui::icons::icon_image;

pub struct MediaPopoverCallbacks {
    pub save_dir: Rc<dyn Fn() -> PathBuf>,
    pub on_queue_multipart: Rc<dyn Fn(String, Option<String>)>,
}

struct MediaPopoverInner {
    button: MenuButton,
    badge: Label,
    list: GtkBox,
    status: Label,
    ffmpeg_available: bool,
    items: Vec<CapturedMediaItem>,
    callbacks: MediaPopoverCallbacks,
}

#[derive(Clone)]
pub struct MediaPopover {
    inner: Rc<RefCell<MediaPopoverInner>>,
}

impl MediaPopover {
    pub fn new(callbacks: MediaPopoverCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 8);
        root.add_css_class("pane-downloads-popover");
        root.set_margin_top(12);
        root.set_margin_bottom(12);
        root.set_margin_start(12);
        root.set_margin_end(12);
        root.set_size_request(340, -1);

        let heading_row = GtkBox::new(Orientation::Horizontal, 6);
        let heading = Label::new(Some("Media Capture"));
        heading.add_css_class("pane-section-label");
        heading.set_halign(Align::Start);
        heading.set_hexpand(true);
        let ffmpeg_available = detect_ffmpeg().is_some();
        let ffmpeg_badge = Label::new(Some(if ffmpeg_available {
            "ffmpeg ready"
        } else {
            "direct mode"
        }));
        ffmpeg_badge.add_css_class("pane-open-tab-badge");
        heading_row.append(&heading);
        heading_row.append(&ffmpeg_badge);
        root.append(&heading_row);

        let list = GtkBox::new(Orientation::Vertical, 6);
        let scroll = ScrolledWindow::builder()
            .max_content_height(300)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&list)
            .build();
        root.append(&scroll);

        let status = Label::new(None);
        status.add_css_class("pane-settings-caption");
        status.set_halign(Align::Start);
        status.set_wrap(true);
        status.set_visible(false);
        root.append(&status);

        let popover = Popover::new();
        popover.set_child(Some(&root));

        let icon = icon_image("pane-film-symbolic", 16);
        icon.set_halign(Align::Center);
        icon.set_valign(Align::Center);
        let badge = Label::new(None);
        badge.add_css_class("pane-download-badge");
        badge.set_halign(Align::End);
        badge.set_valign(Align::Start);
        badge.set_can_target(false);
        badge.set_visible(false);
        let button_overlay = gtk4::Overlay::new();
        button_overlay.set_child(Some(&icon));
        button_overlay.add_overlay(&badge);
        button_overlay.set_measure_overlay(&badge, false);

        let button = MenuButton::new();
        button.set_child(Some(&button_overlay));
        crate::ui::icons::label_icon_control(&button, "Media Capture");
        button.add_css_class("flat");
        button.add_css_class("pane-nav-btn");
        button.set_popover(Some(&popover));

        let mgr = Self {
            inner: Rc::new(RefCell::new(MediaPopoverInner {
                button,
                badge,
                list,
                status,
                ffmpeg_available,
                items: Vec::new(),
                callbacks,
            })),
        };
        mgr.refresh();
        mgr
    }

    pub fn button(&self) -> MenuButton {
        self.inner.borrow().button.clone()
    }

    pub fn set_items(&self, items: Vec<CapturedMediaItem>) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.items = items;
        }
        self.refresh();
    }

    pub fn show(&self) {
        self.inner.borrow().button.popup();
    }

    fn refresh(&self) {
        let inner = self.inner.borrow();
        while let Some(child) = inner.list.first_child() {
            inner.list.remove(&child);
        }

        let count = inner.items.len();
        inner.badge.set_text(&count.to_string());
        inner.badge.set_visible(count > 0);

        if inner.items.is_empty() {
            let empty = Label::new(Some(
                "No video, audio, HLS/DASH streams, or subtitles detected on this page yet.",
            ));
            empty.add_css_class("pane-settings-caption");
            empty.set_halign(Align::Start);
            empty.set_wrap(true);
            inner.list.append(&empty);
            return;
        }

        for item in &inner.items {
            let row = GtkBox::new(Orientation::Vertical, 4);
            row.add_css_class("pane-download-row");

            let top = GtkBox::new(Orientation::Horizontal, 6);
            let title = Label::new(Some(&item.label));
            title.set_halign(Align::Start);
            title.set_hexpand(true);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let kind_text = if item.mime_type.trim().is_empty() {
                item.kind.label().to_string()
            } else {
                format!("{} · {}", item.kind.label(), item.mime_type)
            };
            let kind = Label::new(Some(&kind_text));
            kind.add_css_class("pane-open-tab-badge");
            top.append(&title);
            top.append(&kind);
            row.append(&top);

            let url_lbl = Label::new(Some(&item.url));
            url_lbl.add_css_class("pane-settings-caption");
            url_lbl.set_halign(Align::Start);
            url_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            row.append(&url_lbl);

            let actions = GtkBox::new(Orientation::Horizontal, 6);
            let save_label = if item.kind.needs_remux() && inner.ffmpeg_available {
                "Remux to MP4"
            } else {
                "Save Stream"
            };
            let save_btn = Button::with_label(save_label);
            save_btn.add_css_class("flat");
            save_btn.add_css_class("pane-download-action");
            {
                let item = item.clone();
                let save_dir_fn = inner.callbacks.save_dir.clone();
                let status = inner.status.clone();
                let button = save_btn.clone();
                save_btn.connect_clicked(move |_| {
                    button.set_sensitive(false);
                    status.set_visible(true);
                    status.set_text(&format!("Capturing {}…", item.kind.label()));
                    let dir = save_dir_fn();
                    let (tx, rx) = mpsc::channel();
                    let item_bg = item.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(remux_or_fetch_media(&item_bg, &dir));
                    });
                    let status_poll = status.clone();
                    let button_poll = button.clone();
                    glib::timeout_add_local(Duration::from_millis(80), move || {
                        match rx.try_recv() {
                            Ok(Ok(path)) => {
                                let name =
                                    path.file_name().and_then(|s| s.to_str()).unwrap_or("media");
                                status_poll.set_text(&format!("Saved {name}"));
                                button_poll.set_sensitive(true);
                                glib::ControlFlow::Break
                            }
                            Ok(Err(err)) => {
                                status_poll.set_text(&format!("Capture failed: {err}"));
                                button_poll.set_sensitive(true);
                                glib::ControlFlow::Break
                            }
                            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                            Err(mpsc::TryRecvError::Disconnected) => {
                                button_poll.set_sensitive(true);
                                glib::ControlFlow::Break
                            }
                        }
                    });
                });
            }
            actions.append(&save_btn);

            if !item.kind.needs_remux() {
                let queue_btn = Button::with_label("Multi-Part Queue");
                queue_btn.add_css_class("flat");
                queue_btn.add_css_class("pane-download-action");
                let url = item.url.clone();
                let filename = suggested_media_filename(item, false);
                let on_queue = inner.callbacks.on_queue_multipart.clone();
                let status = inner.status.clone();
                queue_btn.connect_clicked(move |_| {
                    on_queue(url.clone(), Some(filename.clone()));
                    status.set_visible(true);
                    status.set_text("Queued in Multi-Part Download Manager.");
                });
                actions.append(&queue_btn);
            }

            row.append(&actions);
            inner.list.append(&row);
        }
    }
}
