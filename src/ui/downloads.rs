use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, MenuButton, Orientation, Popover, ProgressBar};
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
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Rc<RefCell<DownloadsInner>>,
}

impl DownloadManager {
    pub fn new(session: &NetworkSession) -> Self {
        let list = GtkBox::new(Orientation::Vertical, 8);
        list.set_margin_top(10);
        list.set_margin_bottom(10);
        list.set_margin_start(10);
        list.set_margin_end(10);
        list.set_size_request(340, -1);

        let popover = Popover::new();
        popover.set_child(Some(&list));
        let button_content = GtkBox::new(Orientation::Horizontal, 4);
        button_content.append(&icon_image("pane-download-symbolic", 16));
        let count = Label::new(None);
        count.set_visible(false);
        button_content.append(&count);
        let button = MenuButton::new();
        button.set_child(Some(&button_content));
        button.set_tooltip_text(Some("Downloads (Ctrl+J)"));
        button.add_css_class("flat");
        button.add_css_class("pane-nav-btn");
        button.set_popover(Some(&popover));

        let manager = Self {
            inner: Rc::new(RefCell::new(DownloadsInner {
                records: Vec::new(),
                list,
                button,
                count,
            })),
        };
        manager.attach_session(session);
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

        let active_count = inner
            .records
            .iter()
            .filter(|record| matches!(&record.state, DownloadState::InProgress { .. }))
            .count();
        inner.count.set_text(&active_count.to_string());
        inner.count.set_visible(active_count > 0);

        if inner.records.is_empty() {
            let empty = Label::new(Some("No downloads yet"));
            empty.add_css_class("dim-label");
            inner.list.append(&empty);
            return;
        }

        for record in &inner.records {
            let row = GtkBox::new(Orientation::Vertical, 4);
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
                    row.append(&heading);
                    row.append(&details);
                    let bar = ProgressBar::new();
                    bar.set_fraction(progress.clamp(0.0, 1.0));
                    row.append(&bar);
                    let cancel = Button::with_label("Cancel");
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
                    let show = Button::with_label("Show in Folder");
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
                    row.append(&Label::new(Some("Cancelled")));
                }
            }
            inner.list.append(&row);
        }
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
