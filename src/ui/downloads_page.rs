use std::cell::RefCell;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    glib, Align, Box as GtkBox, Button, DropDown, Entry, FileDialog, Label, Orientation,
    ProgressBar, ScrolledWindow, Switch,
};

use crate::core::download_engine::{
    DownloadEngine, DownloadSettings, ManagedDownloadItem, ManagedDownloadStatus,
};
use crate::ui::icons::icon_image;

const SPEED_OPTIONS: &[(&str, u64)] = &[
    ("Unlimited", 0),
    ("512 KB/s", 512),
    ("2 MB/s", 2048),
    ("5 MB/s", 5120),
    ("10 MB/s", 10240),
];

const WORKER_OPTIONS: &[(&str, u8)] = &[("1 worker", 1), ("4 workers", 4), ("8 workers", 8)];

pub struct DownloadsPageCallbacks {
    pub settings: DownloadSettings,
    pub on_update_settings: Rc<dyn Fn(DownloadSettings)>,
}

pub fn build(engine: DownloadEngine, callbacks: DownloadsPageCallbacks) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);
    root.add_css_class("pane-internal-page");
    root.add_css_class("pane-settings-content");
    root.set_hexpand(true);
    root.set_vexpand(true);

    let settings = Rc::new(RefCell::new(callbacks.settings));
    let on_update_settings = callbacks.on_update_settings;

    // Header
    let header = GtkBox::new(Orientation::Horizontal, 8);
    let title_box = GtkBox::new(Orientation::Vertical, 2);
    title_box.set_hexpand(true);
    let title = Label::new(Some("Downloads"));
    title.add_css_class("pane-settings-title");
    title.set_halign(Align::Start);
    let subtitle = Label::new(Some(
        "Manage downloads, set speed limits and retry stalled transfers.",
    ));
    subtitle.add_css_class("pane-settings-caption");
    subtitle.set_halign(Align::Start);
    subtitle.set_wrap(true);
    title_box.append(&title);
    title_box.append(&subtitle);

    let clear_btn = Button::with_label("Clear Finished");
    clear_btn.add_css_class("flat");
    clear_btn.add_css_class("pane-outlined-action");
    clear_btn.set_valign(Align::Center);
    header.append(&title_box);
    header.append(&clear_btn);
    root.append(&header);

    // Enqueue card
    let add_card = GtkBox::new(Orientation::Vertical, 8);
    add_card.add_css_class("pane-settings-card");
    let add_row = GtkBox::new(Orientation::Horizontal, 8);
    let url_entry = Entry::new();
    url_entry.set_placeholder_text(Some("Paste a file address"));
    url_entry.set_hexpand(true);
    let start_btn = Button::with_label("Download");
    start_btn.add_css_class("flat");
    start_btn.add_css_class("pane-welcome-primary");
    add_row.append(&url_entry);
    add_row.append(&start_btn);
    let status_lbl = Label::new(None);
    status_lbl.add_css_class("pane-settings-caption");
    status_lbl.set_halign(Align::Start);
    status_lbl.set_visible(false);
    add_card.append(&add_row);
    add_card.append(&status_lbl);
    root.append(&add_card);

    // Preferences card (custom folder, speed limit, parallel workers, stall retry)
    let prefs_card = GtkBox::new(Orientation::Vertical, 12);
    prefs_card.add_css_class("pane-settings-card");

    let folder_lbl = Label::new(Some(&format!(
        "Save folder: {}",
        settings.borrow().effective_dir().display()
    )));
    folder_lbl.add_css_class("pane-settings-caption");
    folder_lbl.set_halign(Align::Start);
    folder_lbl.set_hexpand(true);
    folder_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

    let folder_btn = Button::with_label("Choose Folder…");
    folder_btn.add_css_class("flat");
    folder_btn.add_css_class("pane-outlined-action");

    let speed_labels: Vec<&str> = SPEED_OPTIONS.iter().map(|(l, _)| *l).collect();
    let speed_dd = DropDown::from_strings(&speed_labels);
    let current_speed = settings.borrow().speed_limit_kbps;
    let speed_idx = SPEED_OPTIONS
        .iter()
        .position(|(_, kb)| *kb == current_speed)
        .unwrap_or(0) as u32;
    speed_dd.set_selected(speed_idx);
    speed_dd.set_tooltip_text(Some("Speed limit per active transfer"));

    let worker_labels: Vec<&str> = WORKER_OPTIONS.iter().map(|(l, _)| *l).collect();
    let worker_dd = DropDown::from_strings(&worker_labels);
    let current_workers = settings.borrow().effective_segments();
    let worker_idx = WORKER_OPTIONS
        .iter()
        .position(|(_, n)| *n == current_workers)
        .unwrap_or(1) as u32;
    worker_dd.set_selected(worker_idx);
    worker_dd.set_tooltip_text(Some("Parallel HTTP Range segments per file"));

    let stall_box = GtkBox::new(Orientation::Horizontal, 6);
    stall_box.set_valign(Align::Center);
    let stall_lbl = Label::new(Some("Auto-retry stalls"));
    stall_lbl.add_css_class("pane-settings-caption");
    let stall_sw = Switch::new();
    stall_sw.set_active(settings.borrow().auto_stall_retry);
    stall_sw.set_valign(Align::Center);
    stall_box.append(&stall_lbl);
    stall_box.append(&stall_sw);

    let location = GtkBox::new(Orientation::Horizontal, 12);
    location.append(&folder_lbl);
    location.append(&folder_btn);
    prefs_card.append(&location);
    let limits = GtkBox::new(Orientation::Horizontal, 12);
    limits.append(&speed_dd);
    limits.append(&worker_dd);
    stall_box.set_hexpand(true);
    stall_box.set_halign(Align::End);
    limits.append(&stall_box);
    prefs_card.append(&limits);
    root.append(&prefs_card);

    // Queue list
    let list_box = GtkBox::new(Orientation::Vertical, 10);
    root.append(&list_box);

    let last_snapshot: Rc<RefCell<Option<Vec<ManagedDownloadItem>>>> = Rc::new(RefCell::new(None));
    type RefreshFn = Rc<dyn Fn(bool)>;
    type RefreshSlot = Rc<RefCell<Option<RefreshFn>>>;
    let render_items: RefreshFn = {
        let engine = engine.clone();
        let list_box = list_box.clone();
        let last_snapshot = last_snapshot.clone();
        let self_ref: RefreshSlot = Rc::new(RefCell::new(None));
        let self_ref_inner = self_ref.clone();
        let render = Rc::new(move |force: bool| {
            let items = engine.items_snapshot();
            if !force && last_snapshot.borrow().as_ref() == Some(&items) {
                return;
            }
            *last_snapshot.borrow_mut() = Some(items.clone());

            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }

            if items.is_empty() {
                let empty = GtkBox::new(Orientation::Vertical, 8);
                empty.add_css_class("pane-settings-card");
                empty.set_halign(Align::Fill);
                let icon = icon_image("pane-download-symbolic", 24);
                icon.add_css_class("dim-label");
                let lbl = Label::new(Some("No downloads yet"));
                lbl.add_css_class("pane-settings-caption");
                empty.append(&icon);
                empty.append(&lbl);
                list_box.append(&empty);
                return;
            }

            for item in items {
                let refresh_cb = self_ref_inner.borrow().clone();
                let card = build_item_card(&engine, &item, refresh_cb);
                list_box.append(&card);
            }
        });
        *self_ref.borrow_mut() = Some(render.clone());
        render
    };

    // Wire enqueue
    {
        let engine = engine.clone();
        let status_lbl = status_lbl.clone();
        let render_items = render_items.clone();
        let url_entry_btn = url_entry.clone();
        let enqueue_fn = move |entry: &Entry| {
            let raw = entry.text().trim().to_string();
            if raw.is_empty() {
                return;
            }
            match engine.enqueue(&raw, None) {
                Ok(_) => {
                    entry.set_text("");
                    status_lbl.set_visible(false);
                    render_items(true);
                }
                Err(err) => {
                    status_lbl.set_text(err);
                    status_lbl.set_visible(true);
                }
            }
        };
        let enqueue_click = enqueue_fn.clone();
        start_btn.connect_clicked(move |_| enqueue_click(&url_entry_btn));
        url_entry.connect_activate(move |entry| enqueue_fn(entry));
    }

    // Wire clear finished
    {
        let engine = engine.clone();
        let render_items = render_items.clone();
        clear_btn.connect_clicked(move |_| {
            engine.clear_finished();
            render_items(true);
        });
    }

    // Wire preferences
    {
        let settings = settings.clone();
        let on_update = on_update_settings.clone();
        let engine = engine.clone();
        let folder_lbl = folder_lbl.clone();
        folder_btn.connect_clicked(move |btn| {
            let dialog = FileDialog::new();
            let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            let settings = settings.clone();
            let on_update = on_update.clone();
            let engine = engine.clone();
            let folder_lbl = folder_lbl.clone();
            dialog.select_folder(
                parent.as_ref(),
                None::<&gtk4::gio::Cancellable>,
                move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let mut next = settings.borrow().clone();
                            next.custom_save_dir = Some(path.to_string_lossy().to_string());
                            *settings.borrow_mut() = next.clone();
                            folder_lbl.set_text(&format!(
                                "Save folder: {}",
                                next.effective_dir().display()
                            ));
                            engine.update_settings(next.clone());
                            on_update(next);
                        }
                    }
                },
            );
        });
    }

    {
        let settings = settings.clone();
        let on_update = on_update_settings.clone();
        let engine = engine.clone();
        speed_dd.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            let kbps = SPEED_OPTIONS.get(idx).map(|(_, k)| *k).unwrap_or(0);
            let mut next = settings.borrow().clone();
            next.speed_limit_kbps = kbps;
            *settings.borrow_mut() = next.clone();
            engine.update_settings(next.clone());
            on_update(next);
        });
    }

    {
        let settings = settings.clone();
        let on_update = on_update_settings.clone();
        let engine = engine.clone();
        worker_dd.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            let workers = WORKER_OPTIONS.get(idx).map(|(_, w)| *w).unwrap_or(4);
            let mut next = settings.borrow().clone();
            next.segments_per_file = workers;
            *settings.borrow_mut() = next.clone();
            engine.update_settings(next.clone());
            on_update(next);
        });
    }

    {
        let settings = settings.clone();
        let on_update = on_update_settings;
        let engine = engine.clone();
        stall_sw.connect_state_set(move |_sw, enabled| {
            let mut next = settings.borrow().clone();
            next.auto_stall_retry = enabled;
            *settings.borrow_mut() = next.clone();
            engine.update_settings(next.clone());
            on_update(next);
            glib::Propagation::Proceed
        });
    }

    render_items(true);

    // Auto-stopping UI refresh timer tied cleanly to root widget lifetime.
    let weak_root = root.downgrade();
    let render_poll = render_items.clone();
    glib::timeout_add_local(Duration::from_millis(250), move || {
        if weak_root.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        render_poll(false);
        glib::ControlFlow::Continue
    });

    let page = GtkBox::new(Orientation::Vertical, 0);
    page.add_css_class("pane-internal-page");
    page.append(
        &ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .child(&crate::ui::clamp::centered(&root, 880))
            .build(),
    );
    page
}

fn build_item_card(
    engine: &DownloadEngine,
    item: &ManagedDownloadItem,
    refresh_cb: Option<Rc<dyn Fn(bool)>>,
) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("pane-settings-card");

    let top = GtkBox::new(Orientation::Horizontal, 8);
    let name = Label::new(Some(&item.filename));
    name.add_css_class("pane-webapp-title");
    name.set_halign(Align::Start);
    name.set_hexpand(true);
    name.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

    let status_text = format_status_line(item);
    let badge = Label::new(Some(&status_text));
    badge.add_css_class("pane-open-tab-badge");
    top.append(&name);
    top.append(&badge);
    card.append(&top);

    let url_lbl = Label::new(Some(&item.url));
    url_lbl.add_css_class("pane-settings-caption");
    url_lbl.set_halign(Align::Start);
    url_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    card.append(&url_lbl);

    let overall = ProgressBar::new();
    overall.set_fraction(item.progress_fraction());
    card.append(&overall);

    // Per-segment progress bars
    if !item.segments.is_empty() {
        let seg_row = GtkBox::new(Orientation::Horizontal, 4);
        seg_row.set_hexpand(true);
        for seg in &item.segments {
            let seg_bar = ProgressBar::new();
            seg_bar.add_css_class("pane-segment-bar");
            seg_bar.set_hexpand(true);
            let frac = seg.fraction();
            seg_bar.set_fraction(frac);
            seg_bar.set_tooltip_text(Some(&format!(
                "Segment #{}: {:.0}%",
                seg.index + 1,
                frac * 100.0
            )));
            seg_row.append(&seg_bar);
        }
        card.append(&seg_row);
    }

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let id = item.id;
    match &item.status {
        ManagedDownloadStatus::Queued | ManagedDownloadStatus::Downloading => {
            let pause_btn = Button::with_label("Pause");
            pause_btn.add_css_class("flat");
            pause_btn.add_css_class("pane-download-action");
            let engine = engine.clone();
            let refresh = refresh_cb.clone();
            pause_btn.connect_clicked(move |_| {
                engine.pause(id);
                if let Some(cb) = refresh.as_ref() {
                    cb(true);
                }
            });
            actions.append(&pause_btn);
        }
        ManagedDownloadStatus::Paused | ManagedDownloadStatus::Failed(_) => {
            let label = if matches!(item.status, ManagedDownloadStatus::Paused) {
                "Resume"
            } else {
                "Retry"
            };
            let resume_btn = Button::with_label(label);
            resume_btn.add_css_class("flat");
            resume_btn.add_css_class("pane-download-action");
            let engine = engine.clone();
            let refresh = refresh_cb.clone();
            resume_btn.connect_clicked(move |_| {
                engine.resume(id);
                if let Some(cb) = refresh.as_ref() {
                    cb(true);
                }
            });
            actions.append(&resume_btn);
        }
        ManagedDownloadStatus::Completed => {
            if let Some(path) = item.destination.clone() {
                let open_btn = Button::with_label("Open");
                open_btn.add_css_class("flat");
                open_btn.add_css_class("pane-download-action");
                let open_path = path.clone();
                open_btn.connect_clicked(move |_| open_with_default_app(&open_path));

                let folder_btn = Button::with_label("Show in Folder");
                folder_btn.add_css_class("flat");
                folder_btn.add_css_class("pane-download-action");
                folder_btn.connect_clicked(move |_| {
                    if let Some(parent) = path.parent() {
                        open_with_default_app(parent);
                    }
                });
                actions.append(&open_btn);
                actions.append(&folder_btn);
            }
        }
    }

    let remove_btn = Button::with_label("Remove");
    remove_btn.add_css_class("flat");
    remove_btn.add_css_class("pane-download-action");
    {
        let engine = engine.clone();
        let refresh = refresh_cb;
        remove_btn.connect_clicked(move |_| {
            engine.remove(id);
            if let Some(cb) = refresh.as_ref() {
                cb(true);
            }
        });
    }
    actions.append(&remove_btn);
    card.append(&actions);
    card
}

fn format_status_line(item: &ManagedDownloadItem) -> String {
    let pct = (item.progress_fraction() * 100.0).round() as u64;
    let size = match item.total_bytes {
        Some(total) => format!(
            "{} / {}",
            format_bytes(item.downloaded_bytes),
            format_bytes(total)
        ),
        None => format_bytes(item.downloaded_bytes),
    };
    match &item.status {
        ManagedDownloadStatus::Queued => "Queued".to_string(),
        ManagedDownloadStatus::Downloading => {
            let workers = item.segments.len().max(1);
            format!(
                "{pct}% · {size} · {}/s · {workers}x",
                format_bytes(item.speed_bps)
            )
        }
        ManagedDownloadStatus::Paused => format!("Paused ({pct}% · {size})"),
        ManagedDownloadStatus::Completed => format!("Completed ({size})"),
        ManagedDownloadStatus::Failed(err) => format!("Failed: {err}"),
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
