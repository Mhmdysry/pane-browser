use super::*;
use crate::core::devices::{Sharing, Snapshot};
use gtk4::gio;

impl BrowserController {
    pub(super) fn publish_tabs_if_due(&self) {
        let (config, urls, now) = {
            let mut state = self.inner.borrow_mut();
            let now = current_unix_time();
            if !state.sharing.enabled
                || state.is_incognito
                || state.is_webapp
                || state.sharing_busy
                || now.saturating_sub(state.last_shared) < 60
            {
                return;
            }
            state.sharing_busy = true;
            state.last_shared = now;
            (
                state.sharing.clone(),
                state.tabs.tabs().iter().map(|t| t.url.clone()).collect(),
                now,
            )
        };
        let weak = self.self_weak.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || config.publish(urls, now)).await;
            if let Some(ctrl) = weak.upgrade() {
                let mut state = ctrl.inner.borrow_mut();
                state.sharing_busy = false;
                let failed = !matches!(result, Ok(Ok(_)));
                let notify = failed && !state.sharing_error;
                state.sharing_error = failed;
                drop(state);
                if notify {
                    ctrl.notice("Could not share tabs. Check the folder in Tabs on other devices.");
                }
            }
        });
    }

    pub(super) fn devices_page(&self) -> GtkBox {
        let (root,body)=Self::tools_page("Tabs on other devices",
            "Choose the same folder on each computer using Syncthing, Nextcloud or another sync service. Tab sharing works independently of bookmark sync.");
        if self.inner.borrow().is_incognito || self.inner.borrow().is_webapp {
            body.append(&Self::caption("Tab sharing is unavailable in this window."));
            return root;
        }
        let mut config = self.inner.borrow().sharing.clone();
        if config.folder.as_os_str().is_empty() {
            if let Some(folder) = &self.inner.borrow().settings.sync.folder_path {
                config.folder = folder.into();
            }
        }
        let source = GtkBox::new(Orientation::Vertical, 8);
        let name = Entry::new();
        label_icon_control(&name, "Device name");
        name.set_max_length(50);
        name.set_text(&config.name);
        let device = Self::tool_row(
            "This computer",
            "Choose a name you recognize on your other devices.",
        );
        device.append(&name);
        source.append(&device);
        let path = Entry::new();
        path.set_hexpand(true);
        label_icon_control(&path, "Shared tab folder");
        path.set_text(&config.folder.to_string_lossy());
        path.set_placeholder_text(Some("Choose a shared folder…"));
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.append(&path);
        row.append(&self.tool_button("Choose folder…", {
            let path = path.clone();
            move |c| {
                let dialog = gtk4::FileDialog::builder()
                    .title("Choose a shared folder for tabs")
                    .modal(true)
                    .build();
                let path = path.clone();
                dialog.select_folder(Some(&c.window), gio::Cancellable::NONE, move |res| {
                    if let Some(dir) = res.ok().and_then(|f| f.path()) {
                        path.set_text(&dir.to_string_lossy());
                    }
                });
            }
        }));
        source.append(&row);
        source.set_sensitive(!config.enabled);
        body.append(&source);
        let message=Label::new(Some("Every minute Pane shares up to 200 web addresses from all regular profiles. Anyone with folder access can read the device name, sites and paths. Queries, fragments, page titles, local files and private tabs stay here. Stop sharing to remove this computer’s file or change folders."));
        message.set_wrap(true);
        message.set_xalign(0.);
        message.add_css_class("pane-settings-caption");
        body.append(&message);
        let status = Self::caption(if config.enabled {
            "Sharing is on."
        } else {
            "Sharing is off."
        });
        let peers = GtkBox::new(Orientation::Vertical, 8);
        let controls = GtkBox::new(Orientation::Horizontal, 8);
        let toggle = Button::with_label(if config.enabled {
            "Stop sharing"
        } else {
            "Share open tabs"
        });
        let refresh = Button::with_label("Sync now");
        refresh.set_sensitive(config.enabled);
        for b in [&toggle, &refresh] {
            b.add_css_class("flat");
            b.add_css_class("pane-outlined-action");
            controls.append(b);
        }
        body.append(&controls);
        body.append(&status);
        body.append(&peers);

        let request: Rc<dyn Fn(bool)> = Rc::new({
            let weak = self.self_weak.clone();
            let toggle = toggle.downgrade();
            let refresh = refresh.downgrade();
            let controls = controls.downgrade();
            move |change| {
                let (Some(ctrl), Some(toggle), Some(refresh), Some(controls)) = (
                    weak.upgrade(),
                    toggle.upgrade(),
                    refresh.upgrade(),
                    controls.upgrade(),
                ) else {
                    return;
                };
                let now = current_unix_time();
                let (next, urls) = {
                    let mut state = ctrl.inner.borrow_mut();
                    if state.sharing_busy {
                        status.set_text("Still syncing. Try again in a moment.");
                        return;
                    }
                    let mut next = state.sharing.clone();
                    if change {
                        next.enabled = !next.enabled;
                        if next.enabled {
                            next.name = name.text().trim().to_owned();
                            next.folder = path.text().trim().into();
                            if next.name.is_empty() || !next.folder.is_absolute() {
                                status.set_text(
                                    "Enter a device name and choose an absolute folder path.",
                                );
                                return;
                            }
                        }
                    }
                    if !change && !next.enabled {
                        return;
                    }
                    state.sharing_busy = true;
                    state.last_shared = now;
                    (
                        next,
                        state.tabs.tabs().iter().map(|t| t.url.clone()).collect(),
                    )
                };
                controls.set_sensitive(false);
                source.set_sensitive(false);
                status.set_text("Updating the shared folder…");
                let (weak, source, status, peers) =
                    (weak.clone(), source.clone(), status.clone(), peers.clone());
                glib::spawn_future_local(async move {
                    let enabled = next.enabled;
                    let result = gio::spawn_blocking(move || {
                        let result = (|| -> std::io::Result<(usize, Vec<Snapshot>)> {
                            if !enabled {
                                next.save()?;
                                next.clear()?;
                                return Ok((0, vec![]));
                            }
                            let count = next.publish(urls, now)?;
                            if let Err(e) = next.save() {
                                let _ = next.clear();
                                return Err(e);
                            }
                            Ok((count, next.others(now)?))
                        })();
                        (Sharing::load(), result)
                    })
                    .await;
                    let Some(ctrl) = weak.upgrade() else {
                        return;
                    };
                    ctrl.inner.borrow_mut().sharing_busy = false;
                    controls.set_sensitive(true);
                    let Ok((actual, result)) = result else {
                        status.set_text("Could not complete the sync.");
                        source.set_sensitive(!ctrl.inner.borrow().sharing.enabled);
                        return;
                    };
                    ctrl.inner.borrow_mut().sharing = actual.clone();
                    toggle.set_label(if actual.enabled {
                        "Stop sharing"
                    } else {
                        "Share open tabs"
                    });
                    refresh.set_sensitive(actual.enabled);
                    source.set_sensitive(!actual.enabled);
                    while let Some(child) = peers.first_child() {
                        peers.remove(&child);
                    }
                    match result {
                        Ok((count, others)) if actual.enabled => {
                            status.set_text(&format!("Sharing {count} addresses. {} other devices active in the past week.",others.len()));
                            if others.is_empty() {
                                peers.append(&Self::caption("No other devices yet. Share tabs on another computer, then select Sync now."));
                            }
                            for peer in others {
                                ctrl.add_peer(&peers, peer, now);
                            }
                        }
                        Ok(_) => {
                            status.set_text("Sharing is off. Removed this computer’s snapshot.")
                        }
                        Err(e) => {
                            let message = if !enabled && !actual.enabled {
                                format!("Sharing is off. Remove the old file from pane-sync/tabs when the folder reconnects. {e}")
                            } else {
                                format!("Could not sync tabs. {e}")
                            };
                            status.set_text(&message);
                            status.set_tooltip_text(Some(&message));
                        }
                    }
                });
            }
        });
        let flip = request.clone();
        toggle.connect_clicked(move |_| flip(true));
        let sync = request.clone();
        refresh.connect_clicked(move |_| sync(false));
        if config.enabled {
            request(false);
        }
        root
    }

    fn add_peer(&self, peers: &GtkBox, peer: Snapshot, now: u64) {
        let minutes = now.saturating_sub(peer.written) / 60;
        let name = if peer.name.is_empty() {
            "Unnamed computer"
        } else {
            &peer.name
        };
        let label = format!("{name} · {} tabs · {minutes} min ago", peer.addresses.len());
        let section = gtk4::Expander::new(Some(&label));
        section.set_expanded(true);
        let list = GtkBox::new(Orientation::Vertical, 4);
        for url in peer.addresses {
            let row = Self::tool_row(&url, "");
            row.set_tooltip_text(Some(&url));
            row.append(
                &self.tool_button("Open", move |ctrl| ctrl.open_url_in_new_tab(url.clone())),
            );
            list.append(&row);
        }
        section.set_child(Some(&list));
        peers.append(&section);
    }
}
