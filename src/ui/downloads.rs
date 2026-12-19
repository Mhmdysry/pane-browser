use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Label, MenuButton, Orientation, Overlay, Popover, ProgressBar,
};
use webkit6::{Download, NetworkSession};

use crate::core::downloads::{
    default_download_dir, unique_destination_path_avoiding, DownloadState,
};
use crate::ui::icons::icon_image;

struct DownloadRecord {
    download: Download,
    filename: String,
    path: Option<PathBuf>,
    state: DownloadState,
}

struct DownloadsInner {
    records: Vec<DownloadRecord>,
    list: GtkBox,
    button: MenuButton,
    count: Label,
    on_open_manager: Rc<dyn Fn()>,
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Rc<RefCell<DownloadsInner>>,
}

impl DownloadManager {
    pub fn new(session: &NetworkSession, on_open_manager: Rc<dyn Fn()>) -> Self {
        let list = GtkBox::new(Orientation::Vertical, 8);
        list.add_css_class("pane-downloads-popover");
        list.set_margin_top(12);
        list.set_margin_bottom(12);
        list.set_margin_start(12);
        list.set_margin_end(12);
        list.set_size_request(330, -1);

        let popover = Popover::new();
        popover.set_child(Some(&list));
        let icon = icon_image("pane-download-symbolic", 16);
        icon.set_halign(Align::Center);
        icon.set_valign(Align::Center);
        let count = Label::new(None);
        count.add_css_class("pane-download-badge");
        count.set_halign(Align::End);
        count.set_valign(Align::Start);
        count.set_can_target(false);
        count.set_visible(false);
        let button_overlay = Overlay::new();
        button_overlay.set_child(Some(&icon));
        button_overlay.add_overlay(&count);
        button_overlay.set_measure_overlay(&count, false);
        let button = MenuButton::new();
        button.set_child(Some(&button_overlay));
        crate::ui::icons::label_icon_control(&button, "Downloads (Ctrl+J)");
        button.add_css_class("flat");
        button.add_css_class("pane-nav-btn");
        button.set_popover(Some(&popover));

        let manager = Self {
            inner: Rc::new(RefCell::new(DownloadsInner {
                records: Vec::new(),
                list,
                button,
                count,
                on_open_manager,
            })),
        };
        manager.attach_session(session);
        manager.refresh();
        manager
    }

    pub fn attach_session(&self, session: &NetworkSession) {
        let this = self.clone();
        session.connect_download_started(move |_, download| {
            this.track(download);
        });
    }

    pub fn button(&self) -> MenuButton {
        self.inner.borrow().button.clone()
    }

    pub fn toggle(&self) {
        let button = self.button();
        if button.is_active() {
            button.popdown();
        } else {
            button.popup();
        }
    }

    pub fn clear_finished(&self) {
        self.inner
            .borrow_mut()
            .records
            .retain(|record| matches!(&record.state, DownloadState::InProgress { .. }));
        self.refresh();
    }

    fn track(&self, download: &Download) {
        let this = self.clone();
        download.connect_decide_destination(move |download, suggested| {
            let directory = default_download_dir();
            if let Err(error) = std::fs::create_dir_all(&directory) {
                eprintln!("pane: failed to create download directory: {error}");
                return false;
            }
            let reserved = this
                .inner
                .borrow()
                .records
                .iter()
                .filter(|record| matches!(&record.state, DownloadState::InProgress { .. }))
                .filter_map(|record| record.path.clone())
                .collect::<Vec<_>>();
            let destination = unique_destination_path_avoiding(&directory, suggested, &reserved);
            download.set_destination(&destination.to_string_lossy());
            {
                let mut inner = this.inner.borrow_mut();
                if let Some(record) = inner
                    .records
                    .iter_mut()
                    .find(|record| record.download == *download)
                {
                    record.filename = destination
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("download")
                        .to_string();
                    record.path = Some(destination);
                }
            }
            this.refresh();
            true
        });

        let filename = download
            .response()
            .and_then(|response| response.suggested_filename())
            .map(|name| name.to_string())
            .unwrap_or_else(|| "Download".to_string());
        self.inner.borrow_mut().records.push(DownloadRecord {
            download: download.clone(),
            filename,
            path: None,
            state: DownloadState::InProgress {
                progress: 0.0,
                received_bytes: 0,
            },
        });

        let this = self.clone();
        download.connect_estimated_progress_notify(move |download| {
            this.update_progress(download);
        });
        let this = self.clone();
        download.connect_received_data(move |download, _| {
            this.update_progress(download);
        });
        let this = self.clone();
        download.connect_finished(move |download| {
            this.set_state(download, DownloadState::Finished);
        });
        let this = self.clone();
        download.connect_failed(move |download, error| {
            this.set_state(download, DownloadState::Failed(error.to_string()));
        });
        self.refresh();
    }

    fn update_progress(&self, download: &Download) {
        let mut inner = self.inner.borrow_mut();
        if let Some(record) = inner
            .records
            .iter_mut()
            .find(|record| record.download == *download)
        {
            if !matches!(&record.state, DownloadState::Cancelled) {
                record.state = DownloadState::InProgress {
                    progress: download.estimated_progress(),
                    received_bytes: download.received_data_length(),
                };
            }
        }
        drop(inner);
        self.refresh();
    }

    fn set_state(&self, download: &Download, state: DownloadState) {
        let mut inner = self.inner.borrow_mut();
        if let Some(record) = inner
            .records
            .iter_mut()
            .find(|record| record.download == *download)
        {
            if !matches!(&record.state, DownloadState::Cancelled) {
                record.state = state;
            }
        }
        drop(inner);
        self.refresh();
    }

    fn refresh(&self) {
        let inner = self.inner.borrow_mut();
        while let Some(child) = inner.list.first_child() {
            inner.list.remove(&child);
        }

        let heading = Label::new(Some("Downloads"));
        heading.add_css_class("pane-section-label");
        heading.set_halign(gtk4::Align::Start);
        inner.list.append(&heading);

        let active_count = inner
            .records
            .iter()
            .filter(|record| matches!(&record.state, DownloadState::InProgress { .. }))
            .count();
        inner.count.set_text(&active_count.to_string());
        inner.count.set_visible(active_count > 0);

        if inner.records.is_empty() {
            let empty_box = GtkBox::new(Orientation::Vertical, 6);
            empty_box.set_halign(gtk4::Align::Center);
            empty_box.set_margin_top(10);
            empty_box.set_margin_bottom(10);
            let icon = icon_image("pane-download-symbolic", 20);
            icon.add_css_class("dim-label");
            let empty = Label::new(Some("No downloads yet"));
            empty.add_css_class("dim-label");
            empty_box.append(&icon);
            empty_box.append(&empty);
            inner.list.append(&empty_box);
            Self::append_manager_footer(&inner);
            return;
        }

        for record in &inner.records {
            let row = GtkBox::new(Orientation::Vertical, 5);
            row.add_css_class("pane-download-row");
            let heading = GtkBox::new(Orientation::Horizontal, 6);
            let name = Label::new(Some(&record.filename));
            name.set_halign(gtk4::Align::Start);
            name.set_hexpand(true);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            heading.append(&name);

            match &record.state {
                DownloadState::InProgress {
                    progress,
                    received_bytes,
                } => {
                    let percent = (*progress * 100.0).round() as u32;
                    let details = Label::new(Some(&format!(
                        "{percent}% · {}",
                        format_bytes(*received_bytes)
                    )));
                    details.add_css_class("dim-label");
                    details.set_halign(gtk4::Align::Start);
                    row.append(&heading);
                    row.append(&details);
                    let bar = ProgressBar::new();
                    bar.set_fraction(progress.clamp(0.0, 1.0));
                    row.append(&bar);
                    let cancel = Button::with_label("Cancel");
                    cancel.add_css_class("flat");
                    cancel.add_css_class("pane-download-action");
                    let download = record.download.clone();
                    let manager = self.clone();
                    cancel.connect_clicked(move |_| {
                        manager.set_state(&download, DownloadState::Cancelled);
                        download.cancel();
                    });
                    heading.append(&cancel);
                }
                DownloadState::Finished => {
                    row.append(&heading);
                    let actions = GtkBox::new(Orientation::Horizontal, 6);
                    let open = Button::with_label("Open");
                    open.add_css_class("flat");
                    open.add_css_class("pane-download-action");
                    let show = Button::with_label("Show in Folder");
                    show.add_css_class("flat");
                    show.add_css_class("pane-download-action");
                    if let Some(path) = record.path.clone() {
                        open.connect_clicked(move |_| open_with_default_app(&path));
                        if let Some(parent) = record.path.as_ref().and_then(|path| path.parent()) {
                            let parent = parent.to_path_buf();
                            show.connect_clicked(move |_| open_with_default_app(&parent));
                        } else {
                            show.set_sensitive(false);
                        }
                    } else {
                        open.set_sensitive(false);
                        show.set_sensitive(false);
                    }
                    actions.append(&open);
                    actions.append(&show);
                    row.append(&actions);
                }
                DownloadState::Failed(message) => {
                    row.append(&heading);
                    let status = Label::new(Some(&format!("Failed: {message}")));
                    status.set_halign(gtk4::Align::Start);
                    status.add_css_class("error");
                    row.append(&status);
                }
                DownloadState::Cancelled => {
                    row.append(&heading);
                    let cancelled = Label::new(Some("Cancelled"));
                    cancelled.set_halign(gtk4::Align::Start);
                    cancelled.add_css_class("dim-label");
                    row.append(&cancelled);
                }
            }
            inner.list.append(&row);
        }
        Self::append_manager_footer(&inner);
    }

    fn append_manager_footer(inner: &DownloadsInner) {
        let open_mgr = Button::with_label("Open Multi-Part Manager (pane://downloads)");
        open_mgr.add_css_class("flat");
        open_mgr.add_css_class("pane-download-action");
        open_mgr.set_halign(gtk4::Align::Fill);
        let on_open = inner.on_open_manager.clone();
        let button = inner.button.clone();
        open_mgr.connect_clicked(move |_| {
            if let Some(popover) = button.popover() {
                popover.popdown();
            }
            on_open();
        });
        inner.list.append(&open_mgr);
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.0} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

fn open_with_default_app(path: &Path) {
    if let Err(error) = Command::new("xdg-open").arg(path).spawn() {
        eprintln!("pane: failed to open {}: {error}", path.display());
    }
}
