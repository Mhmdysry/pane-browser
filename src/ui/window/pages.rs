use super::*;
use crate::core::reading::{web_address, ReadingList};
use gtk4::gio;

const EXTRACT: &str = r#"(() => {
    const main = document.querySelector('article, [role=main], main') || document.body;
    if (!main) return '';
    const text=main.innerText.trim().replace(/\n{3,}/g,'\n\n');
    return text.length>2000000 ? '' : text;
})()"#;

impl BrowserController {
    pub(super) fn save_article(&self) {
        if self.inner.borrow().is_incognito {
            self.notice("Saving offline copies is disabled in private windows.");
            return;
        }
        let Some(view) = self.active_webview() else {
            self.notice("Open an article first.");
            return;
        };
        let Some(url) = view.uri().and_then(|uri| web_address(&uri)) else {
            self.notice("Only web articles can be saved.");
            return;
        };
        let title = view
            .title()
            .map(|s| s.to_string())
            .unwrap_or_else(|| fallback_title(&url));
        let weak = self.self_weak.clone();
        let original = view.downgrade();
        view.evaluate_javascript(
            EXTRACT,
            Some("pane-reader"),
            None,
            gio::Cancellable::NONE,
            move |res| {
                let Some(ctrl) = weak.upgrade() else {
                    return;
                };
                if original.upgrade().and_then(|v| v.uri()).as_deref() != Some(url.as_str()) {
                    return;
                }
                let Ok(value) = res else {
                    ctrl.notice("Could not read the article. Try again after it loads.");
                    return;
                };
                let text = value.to_str();
                if text.trim().is_empty() {
                    ctrl.notice("No readable article found, or the page is too long.");
                    return;
                }
                match ReadingList::open()
                    .and_then(|mut list| list.store(&url, &title, &text, current_unix_time()))
                {
                    Ok(()) => {
                        ctrl.notice("Saved for offline reading. Open Reading list to read it.")
                    }
                    Err(e) => ctrl.notice(&format!("Could not save this article. {e}")),
                }
            },
        );
    }

    pub(super) fn reading_page(&self) -> GtkBox {
        let (root,body)=Self::tools_page("Reading list","Text copies are stored on this computer. Read offline opens a local copy without contacting the website.");
        if self.inner.borrow().is_incognito {
            body.append(&Self::caption("Open the reading list in a regular window."));
            return root;
        }
        let list = match ReadingList::open() {
            Ok(list) => list,
            Err(e) => {
                body.append(&Self::caption(&format!("Unable to load the list. {e}")));
                return root;
            }
        };
        let bar = GtkBox::new(Orientation::Horizontal, 8);
        let search = Entry::new();
        search.set_placeholder_text(Some("Filter by title or address…"));
        search.set_hexpand(true);
        bar.append(&search);
        let unread = gtk4::CheckButton::with_label("Unread only");
        bar.append(&unread);
        body.append(&bar);
        let empty =
            Self::caption("No articles here yet. Choose Save for offline reading on a page.");
        body.append(&empty);
        let mut rows = Vec::new();
        for item in list.articles {
            let id = item.id;
            let row = Self::tool_row(&item.title, &item.url);
            let label = Self::caption(if item.read { "Read" } else { "Unread" });
            let read = Rc::new(Cell::new(item.read));
            let gone = Rc::new(Cell::new(false));
            row.append(&label);
            let title = item.title.clone();
            let url = item.url.clone();
            let updated = read.clone();
            let input = search.downgrade();
            row.append(&self.tool_button("Read offline", move |ctrl| {
                match ReadingList::open().and_then(|mut l| l.read(id)) {
                    Ok(text) => {
                        label.set_text("Read");
                        updated.set(true);
                        ctrl.show_article(&title, &url, &text);
                        if let Some(entry) = input.upgrade() {
                            entry.emit_by_name::<()>("changed", &[]);
                        }
                    }
                    Err(e) => ctrl.notice(&format!("Could not open this copy. {e}")),
                }
            }));
            let url = item.url.clone();
            row.append(&self.tool_button("Original", move |c| {
                if let Some(url) = web_address(&url) {
                    c.open_url_in_new_tab(url);
                }
            }));
            let input = search.downgrade();
            let removed = gone.clone();
            row.append(&self.tool_button("Remove", move |ctrl| {
                match ReadingList::open().and_then(|mut l| l.remove(id)) {
                    Ok(()) => {
                        removed.set(true);
                        if let Some(entry) = input.upgrade() {
                            entry.emit_by_name::<()>("changed", &[]);
                        }
                    }
                    Err(e) => ctrl.notice(&format!("Could not remove this article. {e}")),
                }
            }));
            body.append(&row);
            rows.push((
                format!("{} {}", item.title, item.url).to_lowercase(),
                read,
                gone,
                row,
            ));
        }
        let input = search.downgrade();
        unread.connect_toggled(move |_| {
            if let Some(e) = input.upgrade() {
                e.emit_by_name::<()>("changed", &[]);
            }
        });
        empty.set_visible(rows.is_empty());
        search.connect_changed(move |q| {
            let query = q.text().to_lowercase();
            let mut any = false;
            for (text, read, gone, row) in &rows {
                let show =
                    !gone.get() && (!unread.is_active() || !read.get()) && text.contains(&query);
                row.set_visible(show);
                any |= show;
            }
            empty.set_visible(!any);
        });
        root
    }

    fn show_article(&self, title: &str, url: &str, text: &str) {
        let window = gtk4::Window::builder()
            .title("Offline reader")
            .transient_for(&self.window)
            .default_height(760)
            .default_width(740)
            .destroy_with_parent(true)
            .build();
        let body = GtkBox::new(Orientation::Vertical, 8);
        body.add_css_class("pane-tool-page");
        let heading = Self::one_line(title);
        heading.add_css_class("pane-settings-title");
        body.append(&heading);
        body.append(&Self::caption(url));
        let content = gtk4::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .wrap_mode(gtk4::WrapMode::WordChar)
            .pixels_below_lines(6)
            .left_margin(20)
            .right_margin(20)
            .top_margin(16)
            .bottom_margin(16)
            .build();
        content.add_css_class("pane-offline-copy");
        content.buffer().set_text(text);
        body.append(
            &ScrolledWindow::builder()
                .child(&content)
                .vexpand(true)
                .build(),
        );
        window.set_child(Some(&body));
        window.present();
    }

    pub(super) fn print_page(&self, pdf: bool) {
        let Some(view) = self.active_webview() else {
            self.notice("Open a web page to print it.");
            return;
        };
        if !pdf {
            self.start_print(&view, None);
            return;
        }
        let name = format!(
            "{}.pdf",
            view.uri()
                .as_deref()
                .and_then(normalized_host)
                .unwrap_or_else(|| "Pane".into())
        );
        let dialog = gtk4::FileDialog::builder()
            .title("Save as PDF")
            .initial_name(name)
            .build();
        let weak = self.self_weak.clone();
        let uri = view.uri();
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |res| {
            let (Ok(file), Some(ctrl)) = (res, weak.upgrade()) else {
                return;
            };
            if view.uri() != uri {
                ctrl.notice("Page changed. Start the export again.");
                return;
            }
            if file.path().is_none() {
                ctrl.notice("Choose a local PDF destination.");
                return;
            }
            ctrl.start_print(&view, Some(file));
        });
    }

    fn start_print(&self, view: &WebView, pdf: Option<gio::File>) {
        let print = webkit6::PrintOperation::new(view);
        let failed = Rc::new(Cell::new(false));
        let flag = failed.clone();
        let weak = self.self_weak.clone();
        print.connect_failed(move |_, err| {
            flag.set(true);
            if let Some(c) = weak.upgrade() {
                c.notice(&format!("Printing failed. {err}"));
            }
        });
        if let Some(file) = pdf {
            let prefs = gtk4::PrintSettings::new();
            prefs.set_printer("Print to File");
            prefs.set("output-file-format", Some("pdf"));
            prefs.set("output-uri", Some(&file.uri()));
            print.set_print_settings(&prefs);
            let weak = self.self_weak.clone();
            print.connect_finished(move |_| {
                if let Some(c) = weak.upgrade() {
                    if !failed.get() {
                        if file.query_exists(gio::Cancellable::NONE) {
                            c.notice("PDF saved.");
                        } else {
                            c.notice(
                                "PDF output is unavailable. Try Print and choose Print to File.",
                            );
                        }
                    }
                }
            });
            print.print();
        } else {
            print.run_dialog(Some(&self.window));
        }
    }

    pub(super) fn capture(&self, full: bool) {
        let Some(view) = self.active_webview() else {
            self.notice("Open a page to capture it.");
            return;
        };
        let name = format!("Pane-{}.png", current_unix_time());
        let dialog = gtk4::FileDialog::builder()
            .title(if full {
                "Save full page"
            } else {
                "Save screenshot"
            })
            .initial_name(name)
            .build();
        let weak = self.self_weak.clone();
        let uri = view.uri();
        dialog.save(Some(&self.window),gio::Cancellable::NONE,move |res|{
            let (Ok(file),Some(ctrl))=(res,weak.upgrade()) else{return;};
            if uri!=view.uri(){ctrl.notice("Page changed. Try capturing again.");return;}
            let Some(path)=file.path() else {ctrl.notice("Choose a local PNG destination.");return;};
            if full {
                // A full-page allocation is several bytes per pixel. Decline excessive
                // sizes before asking the renderer for a single contiguous texture.
                let script="Math.max(document.documentElement.scrollWidth,innerWidth)*Math.max(document.documentElement.scrollHeight,innerHeight)*devicePixelRatio**2";
                let original=view.downgrade();
                view.evaluate_javascript(script,Some("pane-capture"),None,gio::Cancellable::NONE,move |res|{
                    let (Some(c),Some(view))=(weak.upgrade(),original.upgrade()) else{return;};
                    if view.uri()!=uri || !res.is_ok_and(|value|(1.0..=40_000_000.0).contains(&value.to_double())) {
                        c.notice("Page changed or exceeds 40 megapixels. Use a visible screenshot.");
                        return;
                    }
                    c.save_snapshot(&view,path,webkit6::SnapshotRegion::FullDocument);
                });
            }else{ctrl.save_snapshot(&view,path,webkit6::SnapshotRegion::Visible);}
        });
    }

    fn save_snapshot(
        &self,
        view: &WebView,
        path: std::path::PathBuf,
        region: webkit6::SnapshotRegion,
    ) {
        let weak = self.self_weak.clone();
        self.notice("Capturing page…");
        webkit6::prelude::WebViewExt::snapshot(
            view,
            region,
            webkit6::SnapshotOptions::NONE,
            gio::Cancellable::NONE,
            move |result| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(texture) => match texture.save_to_png(path) {
                        Ok(()) => c.notice("Screenshot saved."),
                        Err(e) => c.notice(&format!("Could not save the image. {e}")),
                    },
                    Err(err) => c.notice(&format!("Could not capture the page. {err}")),
                }
            },
        );
    }
}
