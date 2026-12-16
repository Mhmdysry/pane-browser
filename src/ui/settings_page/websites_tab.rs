use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation};

use crate::core::curtain::CurtainStore;
use crate::core::internal_url::InternalRoute;
use crate::core::settings::Settings;
use crate::ui::icons::icon_button;

use super::{edit, pref_group, pref_row, SettingsDraft};

pub(super) fn build(
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    curtain_store: CurtainStore,
    on_curtain_change: Rc<dyn Fn(CurtainStore)>,
    on_route: Rc<dyn Fn(String)>,
) -> GtkBox {
    let root = GtkBox::new(Orientation::Vertical, 16);

    // 1. Curtain hidden elements per site
    let curtain_state = Rc::new(RefCell::new(curtain_store));
    let curtain_host = GtkBox::new(Orientation::Vertical, 10);
    let render_curtain: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let curtain_fn: Rc<dyn Fn()> = Rc::new({
        let curtain_state = curtain_state.clone();
        let curtain_host = curtain_host.clone();
        let on_curtain_change = on_curtain_change.clone();
        let render_curtain = render_curtain.clone();
        move || {
            while let Some(child) = curtain_host.first_child() {
                curtain_host.remove(&child);
            }
            let snapshot = curtain_state.borrow().clone();
            if snapshot.rules_by_host.is_empty() {
                let empty = Label::new(Some(
                    "No hidden elements yet. Press Ctrl+Shift+H or use Site Info -> Hide Distracting Items… on any website.",
                ));
                empty.add_css_class("pane-settings-caption");
                empty.set_halign(Align::Start);
                empty.set_wrap(true);
                let box_card = GtkBox::new(Orientation::Vertical, 6);
                box_card.add_css_class("pane-settings-section");
                box_card.append(&empty);
                curtain_host.append(&box_card);
                return;
            }

            for (host, selectors) in &snapshot.rules_by_host {
                let mut rows = Vec::new();
                for selector in selectors {
                    let remove_btn = icon_button("pane-close-symbolic", "Unhide Selector");
                    let host_name = host.clone();
                    let selector_val = selector.clone();
                    let curtain_state = curtain_state.clone();
                    let on_curtain_change = on_curtain_change.clone();
                    let render_curtain = render_curtain.clone();
                    remove_btn.connect_clicked(move |_| {
                        let next = {
                            let mut guard = curtain_state.borrow_mut();
                            guard.remove_rule(&host_name, &selector_val);
                            guard.clone()
                        };
                        on_curtain_change(next);
                        if let Some(cb) = render_curtain.borrow().clone() {
                            cb();
                        }
                    });
                    rows.push(pref_row(selector, None, &remove_btn));
                }

                let reset_site = Button::with_label("Reset Host");
                reset_site.add_css_class("flat");
                reset_site.add_css_class("pane-settings-danger");
                {
                    let host_name = host.clone();
                    let curtain_state = curtain_state.clone();
                    let on_curtain_change = on_curtain_change.clone();
                    let render_curtain = render_curtain.clone();
                    reset_site.connect_clicked(move |_| {
                        let next = {
                            let mut guard = curtain_state.borrow_mut();
                            guard.clear_host(&host_name);
                            guard.clone()
                        };
                        on_curtain_change(next);
                        if let Some(cb) = render_curtain.borrow().clone() {
                            cb();
                        }
                    });
                }
                rows.push(pref_row(
                    &format!("{} ({} hidden)", host, selectors.len()),
                    None,
                    &reset_site,
                ));
                curtain_host.append(&pref_group(Some(host), rows));
            }
        }
    });
    *render_curtain.borrow_mut() = Some(curtain_fn.clone());
    curtain_fn();

    let curtain_heading = Label::new(Some("Curtain — Hidden Page Elements"));
    curtain_heading.add_css_class("pane-section-label");
    curtain_heading.set_halign(Align::Start);
    root.append(&curtain_heading);
    root.append(&curtain_host);

    // 2. Dusk paused sites & per-site zoom overrides
    let exceptions_host = GtkBox::new(Orientation::Vertical, 12);
    let render_exceptions: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let exceptions_fn: Rc<dyn Fn()> = Rc::new({
        let draft = draft.clone();
        let on_change = on_change.clone();
        let exceptions_host = exceptions_host.clone();
        let render_exceptions = render_exceptions.clone();
        move || {
            while let Some(child) = exceptions_host.first_child() {
                exceptions_host.remove(&child);
            }
            let settings = draft.borrow().clone();

            let mut dusk_rows = Vec::new();
            for host in &settings.dusk.excluded_hosts {
                let reenable = Button::with_label("Resume Dusk");
                reenable.add_css_class("flat");
                reenable.add_css_class("pane-outlined-action");
                let host_key = host.clone();
                let draft = draft.clone();
                let on_change = on_change.clone();
                let render_exceptions = render_exceptions.clone();
                reenable.connect_clicked(move |_| {
                    edit(&draft, &on_change, |next| {
                        next.dusk.excluded_hosts.retain(|h| h != &host_key);
                    });
                    if let Some(cb) = render_exceptions.borrow().clone() {
                        cb();
                    }
                });
                dusk_rows.push(pref_row(host, None, &reenable));
            }
            if !dusk_rows.is_empty() {
                exceptions_host.append(&pref_group(Some("Dusk Dark Mode Paused Sites"), dusk_rows));
            }

            let mut zoom_entries: Vec<(String, f64)> = settings
                .zoom_levels
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect();
            zoom_entries.sort_by(|a, b| a.0.cmp(&b.0));

            let mut zoom_rows = Vec::new();
            for (host, zoom) in zoom_entries {
                let pct = (zoom * 100.0).round() as i32;
                let reset = Button::with_label(&format!("{pct}% · Reset"));
                reset.add_css_class("flat");
                reset.add_css_class("pane-outlined-action");
                let host_key = host.clone();
                let draft = draft.clone();
                let on_change = on_change.clone();
                let render_exceptions = render_exceptions.clone();
                reset.connect_clicked(move |_| {
                    edit(&draft, &on_change, |next| {
                        next.zoom_levels.remove(&host_key);
                    });
                    if let Some(cb) = render_exceptions.borrow().clone() {
                        cb();
                    }
                });
                zoom_rows.push(pref_row(&host, None, &reset));
            }
            if !zoom_rows.is_empty() {
                exceptions_host.append(&pref_group(Some("Per-Site Page Zoom"), zoom_rows));
            }
        }
    });
    *render_exceptions.borrow_mut() = Some(exceptions_fn.clone());
    exceptions_fn();
    root.append(&exceptions_host);

    // 3. Quick jump to built-in content managers
    let mut manager_rows = Vec::new();
    for (title, subtitle, route) in [
        (
            "Shield Rules & Filter Lists",
            "Inspect custom block rules, allowlisted sites, and cosmetic lists.",
            InternalRoute::Shield,
        ),
        (
            "Bookmarks Manager",
            "Organize, search, and clean up saved bookmarks.",
            InternalRoute::Bookmarks,
        ),
        (
            "Download Queue & History",
            "View active transfers, speed limits, and completed downloads.",
            InternalRoute::Downloads,
        ),
        (
            "Userscripts",
            "Manage page scripts installed in your browser.",
            InternalRoute::Scripts,
        ),
    ] {
        let open = Button::with_label("Open");
        open.add_css_class("flat");
        open.add_css_class("pane-outlined-action");
        let on_route = on_route.clone();
        let target = route.url().to_string();
        open.connect_clicked(move |_| on_route(target.clone()));
        manager_rows.push(pref_row(title, Some(subtitle), &open));
    }
    root.append(&pref_group(Some("Built-In Managers"), manager_rows));

    root
}
