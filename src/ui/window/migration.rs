use super::*;
use crate::core::migration::{profiles, Import};
use gtk4::gio;

impl BrowserController {
    pub(super) fn import_page(&self) -> GtkBox {
        let (root,body) = Self::tools_page("Import from a browser",
            "Bring bookmarks and up to 10,000 recent web addresses from Chrome, Firefox, Brave, Edge, Chromium, Vivaldi or a compatible profile. Close that browser first. Pane never writes to the source profile.");
        if self.inner.borrow().is_incognito || self.inner.borrow().is_webapp {
            body.append(&Self::caption("Import is available in a regular window."));
            return root;
        }
        let found = profiles();
        let names = gtk4::StringList::new(&[]);
        for profile in &found {
            names.append(&profile.name);
        }
        let paths = Rc::new(RefCell::new(
            found.into_iter().map(|p| p.path).collect::<Vec<_>>(),
        ));
        let dropdown = gtk4::DropDown::new(Some(names.clone()), None::<gtk4::Expression>);
        dropdown.set_hexpand(true);
        label_icon_control(&dropdown, "Source browser profile");
        let source = GtkBox::new(Orientation::Horizontal, 8);
        source.append(&dropdown);
        let path_label =
            Self::caption("Choose the folder with Bookmarks, History or places.sqlite.");
        let update = {
            let paths = paths.clone();
            let label = path_label.clone();
            move |dd: &gtk4::DropDown| {
                if let Some(path) = paths.borrow().get(dd.selected() as usize) {
                    let name = path.to_string_lossy();
                    label.set_text(&name);
                    label.set_tooltip_text(Some(&name));
                }
            }
        };
        update(&dropdown);
        dropdown.connect_selected_notify(update);
        source.append(&self.tool_button("Choose folder…", {
            let paths = paths.clone();
            let dropdown = dropdown.clone();
            move |c| {
                let dialog = gtk4::FileDialog::builder()
                    .title("Choose a browser profile folder")
                    .modal(true)
                    .build();
                let paths = paths.clone();
                let dropdown = dropdown.clone();
                let names = names.clone();
                dialog.select_folder(Some(&c.window), gio::Cancellable::NONE, move |res| {
                    if let Some(path) = res.ok().and_then(|f| f.path()) {
                        let label = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        paths.borrow_mut().push(path);
                        names.append(&label);
                        dropdown.set_selected(names.n_items() - 1);
                    }
                });
            }
        }));
        body.append(&source);
        body.append(&path_label);

        let choices = GtkBox::new(Orientation::Horizontal, 16);
        let bookmarks = gtk4::CheckButton::with_label("Bookmarks and folders");
        bookmarks.set_active(true);
        let visits = gtk4::CheckButton::with_label("Browsing history");
        choices.append(&bookmarks);
        choices.append(&visits);
        body.append(&choices);
        let progress = Label::new(Some("Preview the selection before adding it. Pane keeps your existing bookmarks and merges duplicate visits."));
        progress.set_wrap(true);
        progress.set_xalign(0.);
        progress.add_css_class("pane-settings-caption");
        body.append(&progress);
        let actions = GtkBox::new(Orientation::Horizontal, 8);
        let pending = Rc::new(RefCell::new(None::<Import>));
        let commit = self.tool_button("Import selection", {
            let pending = pending.clone();
            let progress = progress.clone();
            move |ctrl| {
                if ctrl.inner.borrow().sync_in_flight {
                    progress.set_text("A sync is in progress. Try again in a moment.");
                    return;
                }
                let Some(data) = pending.borrow_mut().take() else {
                    return;
                };
                match ctrl.commit_import(data) {
                    Ok((links, visits)) => progress.set_text(&format!(
                        "Added {links} bookmarks. Updated {visits} history entries."
                    )),
                    Err(error) => progress.set_text(&error),
                }
            }
        });
        commit.set_sensitive(false);
        let scan = self.tool_button("Preview import", {
            let dropdown = dropdown.clone();
            let bookmarks = bookmarks.clone();
            let visits = visits.clone();
            let pending = pending.clone();
            let commit = commit.clone();
            let progress = progress.clone();
            let choices = choices.clone();
            let source = source.clone();
            move |_| {
                let Some(path) = paths.borrow().get(dropdown.selected() as usize).cloned() else {
                    progress.set_text("Choose a browser profile folder first."); return;
                };
                if !source.is_sensitive(){return;}
                let (links,history) = (bookmarks.is_active(),visits.is_active());
                progress.set_text("Reading the selected files…");
                source.set_sensitive(false);
                choices.set_sensitive(false);
                commit.set_sensitive(false);
                let progress = progress.clone();
                let source = source.clone();
                let choices = choices.clone();
                let pending = pending.clone();
                let commit = commit.clone();
                glib::spawn_future_local(async move {
                    let result = gio::spawn_blocking(move || Import::read(&path,links,history)).await;
                    source.set_sensitive(true);
                    choices.set_sensitive(true);
                    match result {
                        Ok(Ok(data)) => {
                            progress.set_text(&format!("Found {} bookmarks and {} recent addresses. Skipped {} unsupported entries. Existing URLs are merged.",data.link_count(),data.visits.len(),data.skipped));
                            commit.set_sensitive(data.link_count()+data.visits.len()>0);
                            *pending.borrow_mut()=Some(data);
                        }
                        Ok(Err(message)) => progress.set_text(&message),
                        Err(_) => progress.set_text("Could not complete the preview."),
                    }
                });
            }
        });
        actions.append(&scan);
        actions.append(&commit);
        body.append(&actions);
        let reset: Rc<dyn Fn()> = Rc::new({
            let pending = pending.clone();
            let commit = commit.downgrade();
            let progress = progress.clone();
            move || {
                if let Some(btn) = commit.upgrade() {
                    btn.set_sensitive(false);
                }
                if pending.borrow_mut().take().is_some() {
                    progress.set_text("Selection changed. Preview the import again.");
                }
            }
        });
        for check in [bookmarks, visits] {
            let reset = reset.clone();
            check.connect_toggled(move |_| reset());
        }
        dropdown.connect_selected_notify(move |_| reset());
        commit.connect_clicked({
            let pending = pending.clone();
            move |button| button.set_sensitive(pending.borrow().is_some())
        });
        let more = Self::tool_row(
            "Bookmarks file",
            "Use the Bookmarks page for an HTML export from another browser.",
        );
        more.append(&self.tool_button("Open bookmarks", |c| {
            c.open_settings_tab("pane://bookmarks")
        }));
        body.append(&more);
        root
    }

    fn commit_import(&self, data: Import) -> Result<(usize, usize), String> {
        let mut bookmarks = self.inner.borrow().bookmarks.clone();
        let count = data.add_bookmarks(&mut bookmarks, current_unix_time());
        if count > 0 {
            bookmarks
                .save(&BookmarkStore::bookmarks_path())
                .map_err(|e| format!("Could not save bookmarks. {e}"))?;
            self.inner.borrow_mut().bookmarks = bookmarks;
            self.refresh_chrome();
        }
        let mut history = self.inner.borrow().history.clone();
        let visits = history.merge_import(data.visits);
        if visits > 0 {
            history
                .save(&self.history_path)
                .map_err(|e| format!("Added {count} bookmarks. Could not save history. {e}"))?;
            self.inner.borrow_mut().history = history;
            self.invalidate_new_tab_views();
        }
        Ok((count, visits))
    }
}
