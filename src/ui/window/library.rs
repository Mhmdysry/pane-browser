use super::actions::Command;
use super::*;
use crate::core::history::HistoryFilter;
use crate::core::settings::BrowsingTools;

impl BrowserController {
    pub(super) fn notice(&self, text: &str) {
        self.notice_label.set_text(text);
        self.notice_label.set_visible(true);
        let n = self.notice_serial.get().wrapping_add(1);
        self.notice_serial.set(n);
        let weak = self.self_weak.clone();
        glib::timeout_add_local_once(Duration::from_secs(5), move || {
            if let Some(c) = weak.upgrade() {
                if c.notice_serial.get() == n {
                    c.notice_label.set_visible(false);
                }
            }
        });
    }

    pub(super) fn one_line(text: &str) -> Label {
        let label = Label::new(Some(text));
        label.set_xalign(0.);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_single_line_mode(true);
        label
    }

    pub(super) fn caption(text: &str) -> Label {
        let label = Self::one_line(text);
        label.add_css_class("pane-settings-caption");
        label
    }

    pub(super) fn tools_page(title: &str, subtitle: &str) -> (GtkBox, GtkBox) {
        let outer = GtkBox::new(Orientation::Vertical, 0);
        outer.add_css_class("pane-internal-page");
        outer.set_hexpand(true);
        outer.set_vexpand(true);
        let body = GtkBox::new(Orientation::Vertical, 12);
        body.add_css_class("pane-tool-page");
        let heading = Self::one_line(title);
        heading.add_css_class("pane-settings-title");
        body.append(&heading);
        let sub = Label::new(Some(subtitle));
        sub.set_xalign(0.);
        sub.set_wrap(true);
        sub.add_css_class("pane-settings-caption");
        body.append(&sub);
        let scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&crate::ui::clamp::centered(&body, 920))
            .build();
        outer.append(&scroll);
        (outer, body)
    }

    pub(super) fn tool_row(name: &str, detail: &str) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.add_css_class("pane-tool-row");
        let text = GtkBox::new(Orientation::Vertical, 4);
        text.set_hexpand(true);
        let title = Self::one_line(name);
        text.append(&title);
        if !detail.is_empty() {
            let caption = Self::caption(detail);
            caption.set_tooltip_text(Some(detail));
            text.append(&caption);
        }
        row.append(&text);
        row
    }

    pub(super) fn tool_button(&self, name: &str, action: impl Fn(&Self) + 'static) -> Button {
        let button = Button::with_label(name);
        button.set_valign(Align::Center);
        button.add_css_class("flat");
        button.add_css_class("pane-outlined-action");
        let weak = self.self_weak.clone();
        button.connect_clicked(move |_| {
            if let Some(ctrl) = weak.upgrade() {
                action(&ctrl);
            }
        });
        button
    }

    pub(super) fn change_tools(&self, change: impl FnOnce(&mut BrowsingTools)) {
        let (save, reveal_tabs) = {
            let mut state = self.inner.borrow_mut();
            let top = state.settings.tools.horizontal_tabs;
            change(&mut state.settings.tools);
            (
                !state.is_incognito && !state.is_webapp,
                top && !state.settings.tools.horizontal_tabs
                    && !state.sidebar_visible
                    && !state.is_webapp,
            )
        };
        if reveal_tabs {
            self.toggle_sidebar();
        }
        if save {
            self.persist_settings();
        }
        self.rebuild_sidebar_rows();
    }

    pub(super) fn tab_position_control(&self) -> gtk4::DropDown {
        let positions = gtk4::DropDown::from_strings(&["Sidebar", "Top"]);
        positions.update_property(&[gtk4::accessible::Property::Label("Tab position")]);
        positions.set_valign(Align::Center);
        // Keep both Layout and Browsing tools in sync with the keyboard shortcut.
        self.tab_strip
            .bind_property("visible", &positions, "selected")
            .transform_to(|_, horizontal: bool| Some(u32::from(horizontal)))
            .sync_create()
            .build();
        let weak = self.self_weak.clone();
        positions.connect_selected_notify(move |dd| {
            if let Some(ctrl) = weak.upgrade() {
                let top = dd.selected() == 1;
                if ctrl.inner.borrow().settings.tools.horizontal_tabs != top {
                    ctrl.change_tools(|s| s.horizontal_tabs = top);
                }
            }
        });
        positions
    }

    pub(super) fn browsing_tools_page(&self) -> GtkBox {
        let (root, body) = Self::tools_page(
            "Browsing tools",
            "Manage tabs and personal data, or use the command palette to find an action.",
        );
        let tools = self.inner.borrow().settings.tools.clone();
        let layout = Self::tool_row(
            "Tab position",
            "Keep profiles, favorites and pinned links in the sidebar.",
        );
        layout.append(&self.tab_position_control());
        body.append(&layout);
        let sleep = Self::tool_row(
            "Sleep inactive tabs",
            "Skip media, forms, pinned and split tabs. Select a sleeping tab to wake it.",
        );
        const MINUTES: [u32; 6] = [0, 1, 5, 15, 30, 60];
        let duration = gtk4::DropDown::from_strings(&[
            "Never",
            "1 minute",
            "5 minutes",
            "15 minutes",
            "30 minutes",
            "1 hour",
        ]);
        duration.set_selected(
            MINUTES
                .iter()
                .position(|v| *v == tools.sleep_minutes)
                .unwrap_or(0) as u32,
        );
        let weak = self.self_weak.clone();
        duration.connect_selected_notify(move |dd| {
            if let (Some(ctrl), Some(&minutes)) =
                (weak.upgrade(), MINUTES.get(dd.selected() as usize))
            {
                ctrl.change_tools(|s| s.sleep_minutes = minutes);
            }
        });
        sleep.append(&duration);
        body.append(&sleep);
        let keep = Self::tool_row(
            "Keep awake",
            "Comma-separated domains, including subdomains.",
        );
        let entry = Entry::new();
        entry.set_placeholder_text(Some("example.com"));
        entry.set_text(&tools.keep_awake.join(", "));
        keep.append(&entry);
        let input = entry.clone();
        keep.append(&self.tool_button("Save", move |ctrl| {
            let mut hosts = Vec::new();
            for value in input
                .text()
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                let host =
                    normalized_host(value).or_else(|| normalized_host(&format!("https://{value}")));
                let Some(host) = host else {
                    ctrl.notice("Enter valid site names separated by commas.");
                    return;
                };
                hosts.push(host);
            }
            hosts.sort();
            hosts.dedup();
            input.set_text(&hosts.join(", "));
            ctrl.change_tools(|s| s.keep_awake = hosts);
            ctrl.notice("Keep-awake sites saved.");
        }));
        body.append(&keep);
        for (cmd, subtitle) in [
            (
                Command::Devices,
                "Share open web addresses in a synced folder.",
            ),
            (
                Command::Import,
                "Preview bookmarks and history from another browser.",
            ),
            (
                Command::Passkeys,
                "View or remove passkeys on a FIDO2 security key.",
            ),
            (
                Command::Updates,
                "Check for releases and manage automatic updates.",
            ),
            (Command::Reading, "Read saved articles offline."),
            (
                Command::Shortcuts,
                "Change, clear or restore browser shortcuts.",
            ),
            (Command::Palette, "Find a browser action by name."),
            (Command::Tabs, "Search open tabs across profiles."),
            (
                Command::History,
                "Search visits, filter by date or remove an individual address.",
            ),
            (Command::Tasks, "See browser processes, CPU and memory use."),
            (
                Command::Bookmarks,
                "Organize bookmarks and import or export HTML.",
            ),
            (Command::Vault, "Manage saved accounts."),
        ] {
            let row = Self::tool_row(cmd.label(), subtitle);
            row.append(&self.tool_button("Open", move |c| c.run_command(cmd)));
            body.append(&row);
        }
        root
    }

    pub(super) fn history_page(&self) -> GtkBox {
        const SIZE: usize = 50;
        let (root,body)=Self::tools_page("History","Most recent visit per address. Removing an address also removes it from suggestions and Top Sites.");
        let bar = GtkBox::new(Orientation::Horizontal, 8);
        let query = Entry::new();
        query.set_hexpand(true);
        query.set_placeholder_text(Some("Search titles and addresses…"));
        label_icon_control(&query, "Search browsing history");
        let period = gtk4::DropDown::from_strings(&[
            "All time",
            "Past 24 hours",
            "Past 7 days",
            "Past 30 days",
            "Older than 30 days",
            "3 or more visits",
        ]);
        bar.append(&query);
        bar.append(&period);
        body.append(&bar);
        let info = Self::caption("");
        body.append(&info);
        let items = GtkBox::new(Orientation::Vertical, 4);
        body.append(&items);
        let nav = GtkBox::new(Orientation::Horizontal, 8);
        let prev = Button::with_label("Previous");
        let next = Button::with_label("Next");
        nav.append(&prev);
        nav.append(&next);
        body.append(&nav);
        let page = Rc::new(Cell::new(0usize));
        let rerender = Rc::new(RefCell::new(None::<Weak<dyn Fn()>>));
        let render: Rc<dyn Fn()> = Rc::new({
            let weak = self.self_weak.clone();
            let query = query.downgrade();
            let period = period.downgrade();
            let items = items.downgrade();
            let prev = prev.downgrade();
            let next = next.downgrade();
            let page = page.clone();
            let rerender = rerender.clone();
            move || {
                let (Some(ctrl), Some(query), Some(period), Some(items), Some(prev), Some(next)) = (
                    weak.upgrade(),
                    query.upgrade(),
                    period.upgrade(),
                    items.upgrade(),
                    prev.upgrade(),
                    next.upgrade(),
                ) else {
                    return;
                };
                while let Some(child) = items.first_child() {
                    items.remove(&child);
                }
                let filter = match period.selected() {
                    1 => HistoryFilter::Day,
                    2 => HistoryFilter::Week,
                    3 => HistoryFilter::Month,
                    4 => HistoryFilter::Older,
                    5 => HistoryFilter::Frequent,
                    _ => HistoryFilter::All,
                };
                let inner = ctrl.inner.borrow();
                let hits = inner
                    .history
                    .filtered(&query.text(), filter, current_unix_time());
                let last = hits.len().saturating_sub(1) / SIZE;
                page.set(page.get().min(last));
                let start = page.get() * SIZE;
                prev.set_sensitive(page.get() > 0);
                next.set_sensitive(page.get() < last);
                let count = if inner.is_incognito {
                    "History is off in this private window.".into()
                } else if hits.is_empty() {
                    "No visits match these filters.".into()
                } else {
                    format!(
                        "{}–{} of {} addresses",
                        start + 1,
                        (start + SIZE).min(hits.len()),
                        hits.len()
                    )
                };
                info.set_text(&count);
                for e in hits.iter().skip(start).take(SIZE) {
                    let when = glib::DateTime::from_unix_local(e.last_visited as i64)
                        .and_then(|d| d.format("%b %e, %Y · %H:%M"))
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let row = Self::tool_row(
                        &e.title,
                        &format!("{when}  ·  {} visits  ·  {}", e.visit_count, e.url),
                    );
                    let url = e.url.clone();
                    row.append(
                        &ctrl.tool_button("Open", move |c| c.open_url_in_new_tab(url.clone())),
                    );
                    let url = e.url.clone();
                    let rerender = rerender.clone();
                    let remove = ctrl.tool_button("Remove", move |c| {
                        let mut history = c.inner.borrow().history.clone();
                        history.forget(&url);
                        if let Err(err) = history.save(&c.history_path) {
                            c.notice(&format!("Could not save history. {err}"));
                            return;
                        }
                        c.inner.borrow_mut().history = history;
                        c.invalidate_new_tab_views();
                        if let Some(refresh) = rerender.borrow().as_ref().and_then(Weak::upgrade) {
                            refresh();
                        }
                    });
                    label_icon_control(&remove, &format!("Remove {} from history", e.url));
                    row.append(&remove);
                    items.append(&row);
                }
            }
        });
        *rerender.borrow_mut() = Some(Rc::downgrade(&render));
        render();
        {
            let page = page.clone();
            let render = render.clone();
            query.connect_changed(move |_| {
                page.set(0);
                render();
            });
        }
        {
            let page = page.clone();
            let render = render.clone();
            period.connect_selected_notify(move |_| {
                page.set(0);
                render();
            });
        }
        for (button, forward) in [(prev, false), (next, true)] {
            let page = page.clone();
            let render = render.clone();
            button.connect_clicked(move |_| {
                page.set(if forward {
                    page.get() + 1
                } else {
                    page.get().saturating_sub(1)
                });
                render();
            });
        }
        root
    }
}
