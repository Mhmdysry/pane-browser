use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, DropDown, Entry, Label, Orientation, ScrolledWindow,
};

use crate::core::blocker::{
    parse_domain_list, BlockReason, ManualRuleAction, ShieldLists, WebsiteBlocker,
};
use crate::ui::icons::icon_image;

type ShieldChangeCallback = Rc<dyn Fn(WebsiteBlocker, ShieldLists)>;

pub struct ShieldPageCallbacks {
    pub on_global_toggle: Rc<dyn Fn(bool)>,
    pub on_change: ShieldChangeCallback,
    pub on_route: Rc<dyn Fn(String)>,
    pub on_back: Rc<dyn Fn()>,
}

#[derive(Clone)]
struct ShieldState {
    blocker: Rc<RefCell<WebsiteBlocker>>,
    lists: Rc<RefCell<ShieldLists>>,
    on_change: ShieldChangeCallback,
    count_label: Label,
}

impl ShieldState {
    fn notify(&self) {
        let blocker = self.blocker.borrow().clone();
        let lists = self.lists.borrow().clone();
        let count: usize = lists
            .lists
            .iter()
            .chain(&lists.custom_subscriptions)
            .filter(|list| list.enabled)
            .map(|list| list.domains.len())
            .sum::<usize>()
            + blocker.custom_blocked_domains.len();
        self.count_label
            .set_text(&format!("{count} domains in active Shield & Blocker lists"));
        (self.on_change)(blocker, lists);
    }
}

pub fn build(
    blocker: WebsiteBlocker,
    lists: ShieldLists,
    global_enabled: bool,
    blocked_count: usize,
    callbacks: ShieldPageCallbacks,
    blocked_site: Option<(String, BlockReason)>,
) -> GtkBox {
    let outer = GtkBox::new(Orientation::Vertical, 0);
    outer.add_css_class("pane-internal-page");
    outer.set_hexpand(true);
    outer.set_vexpand(true);

    let root = GtkBox::new(Orientation::Vertical, 16);
    root.add_css_class("pane-shield-manager");
    root.set_hexpand(true);

    let heading = Label::new(Some("Shield & Website Blocker"));
    heading.add_css_class("pane-settings-title");
    heading.set_halign(Align::Start);
    root.append(&heading);

    if let Some((host, reason)) = blocked_site {
        append_blocked_notice(
            &root,
            &host,
            &reason,
            callbacks.on_route.clone(),
            callbacks.on_back.clone(),
        );
    }

    let summary = GtkBox::new(Orientation::Horizontal, 12);
    summary.add_css_class("pane-shield-summary");
    summary.append(&icon_image("pane-shield-on-symbolic", 20));
    let count_label = Label::new(Some(&format!(
        "{blocked_count} domains in active Shield & Blocker lists"
    )));
    count_label.add_css_class("pane-settings-caption");
    count_label.set_halign(Align::Start);
    count_label.set_hexpand(true);
    summary.append(&count_label);
    let global = CheckButton::with_label("Global Shield");
    global.set_active(global_enabled);
    global.connect_toggled({
        let on_toggle = callbacks.on_global_toggle.clone();
        move |button| on_toggle(button.is_active())
    });
    summary.append(&global);
    root.append(&summary);

    let state = ShieldState {
        blocker: Rc::new(RefCell::new(blocker)),
        lists: Rc::new(RefCell::new(lists)),
        on_change: callbacks.on_change.clone(),
        count_label,
    };

    let filter_section = section("Filter Lists");
    let filter_rows = GtkBox::new(Orientation::Vertical, 6);
    render_filter_rows(&filter_rows, &state);
    filter_section.append(&filter_rows);

    let subscription_row = GtkBox::new(Orientation::Horizontal, 8);
    let subscription_name = Entry::new();
    subscription_name.set_placeholder_text(Some("List name"));
    let subscription_url = Entry::new();
    subscription_url.set_placeholder_text(Some("https://example.org/domains.txt"));
    subscription_url.set_hexpand(true);
    let add_subscription = Button::with_label("Add List");
    add_subscription.add_css_class("flat");
    add_subscription.add_css_class("pane-outlined-action");
    let list_status = Label::new(None);
    list_status.add_css_class("pane-settings-caption");
    list_status.set_halign(Align::Start);
    list_status.set_wrap(true);
    add_subscription.connect_clicked({
        let name_entry = subscription_name.clone();
        let url_entry = subscription_url.clone();
        let filter_rows = filter_rows.clone();
        let state = state.clone();
        let status = list_status.clone();
        move |_| {
            let name = name_entry.text().trim().to_string();
            let url = url_entry.text().trim().to_string();
            if name.is_empty() || !state.lists.borrow_mut().add_subscription(name, url) {
                status.set_text("Enter a name and a valid HTTPS list URL.");
                return;
            }
            name_entry.set_text("");
            url_entry.set_text("");
            state.notify();
            render_filter_rows(&filter_rows, &state);
            status.set_text("Subscription added. Click Update Lists Now to download rules.");
        }
    });
    subscription_row.append(&subscription_name);
    subscription_row.append(&subscription_url);
    subscription_row.append(&add_subscription);
    filter_section.append(&subscription_row);

    let update_row = GtkBox::new(Orientation::Horizontal, 8);
    let update = Button::with_label("Update Lists Now");
    update.add_css_class("flat");
    update.add_css_class("pane-outlined-action");
    update_row.append(&update);
    update_row.append(&list_status);
    filter_section.append(&update_row);
    update.connect_clicked({
        let state = state.clone();
        let filter_rows = filter_rows.clone();
        let status = list_status.clone();
        move |button| {
            button.set_sensitive(false);
            status.set_text("Downloading enabled subscriptions…");
            let urls = state
                .lists
                .borrow()
                .custom_subscriptions
                .iter()
                .filter(|list| list.enabled)
                .filter_map(|list| {
                    list.subscription_url
                        .as_ref()
                        .map(|url| (list.id.clone(), url.clone()))
                })
                .collect::<Vec<_>>();
            if urls.is_empty() {
                status.set_text("No enabled remote subscriptions to update.");
                button.set_sensitive(true);
                return;
            }
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(10))
                    .timeout_read(Duration::from_secs(20))
                    .timeout_write(Duration::from_secs(10))
                    .build();
                let mut results = Vec::new();
                for (id, url) in urls {
                    let result = match agent.get(&url).call() {
                        Ok(response) => {
                            let mut body = Vec::new();
                            response
                                .into_reader()
                                .take(4 * 1024 * 1024 + 1)
                                .read_to_end(&mut body)
                                .map_err(|error| error.to_string())
                                .and_then(|_| {
                                    if body.len() > 4 * 1024 * 1024 {
                                        return Err("filter list exceeds 4 MiB".to_string());
                                    }
                                    String::from_utf8(body)
                                        .map(|body| parse_domain_list(&body))
                                        .map_err(|error| error.to_string())
                                })
                        }
                        Err(error) => Err(error.to_string()),
                    };
                    results.push((id, result));
                }
                let _ = sender.send(results);
            });
            let state = state.clone();
            let filter_rows = filter_rows.clone();
            let status = status.clone();
            let button = button.clone();
            glib::timeout_add_local(Duration::from_millis(100), move || {
                match receiver.try_recv() {
                    Ok(results) => {
                        let mut failed = 0;
                        {
                            let mut lists_mut = state.lists.borrow_mut();
                            for (id, result) in results {
                                match result {
                                    Ok(domains) => {
                                        if let Some(list) = lists_mut
                                            .custom_subscriptions
                                            .iter_mut()
                                            .find(|list| list.id == id)
                                        {
                                            list.domains = domains;
                                        }
                                    }
                                    Err(error) => {
                                        failed += 1;
                                        eprintln!("pane: failed to update filter list: {error}");
                                    }
                                }
                            }
                        }
                        state.notify();
                        render_filter_rows(&filter_rows, &state);
                        status.set_text(if failed == 0 {
                            "Filter lists updated."
                        } else {
                            "Some lists could not be updated; see the application log."
                        });
                        button.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        status.set_text("List update worker stopped unexpectedly.");
                        button.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                }
            });
        }
    });
    root.append(&filter_section);

    let manual_section = section("Manual Rules");
    let manual_entry = Entry::new();
    manual_entry.set_placeholder_text(Some("example.com"));
    manual_entry.set_hexpand(true);
    let action = DropDown::from_strings(&["Block domain", "Allow domain"]);
    let add_rule = Button::with_label("Add Rule");
    add_rule.add_css_class("flat");
    add_rule.add_css_class("pane-outlined-action");
    let manual_row = GtkBox::new(Orientation::Horizontal, 8);
    manual_row.append(&manual_entry);
    manual_row.append(&action);
    manual_row.append(&add_rule);
    manual_section.append(&manual_row);
    let manual_status = Label::new(None);
    manual_status.add_css_class("pane-settings-caption");
    manual_status.set_halign(Align::Start);
    manual_section.append(&manual_status);
    let manual_list = GtkBox::new(Orientation::Vertical, 4);
    render_manual_rules(&manual_list, &state);
    add_rule.connect_clicked({
        let entry = manual_entry.clone();
        let dropdown = action.clone();
        let state = state.clone();
        let manual_list = manual_list.clone();
        let status = manual_status.clone();
        move |_| {
            let kind = if dropdown.selected() == 1 {
                ManualRuleAction::Allow
            } else {
                ManualRuleAction::Block
            };
            let added = {
                state
                    .lists
                    .borrow_mut()
                    .add_manual_rule(&entry.text(), kind)
            };
            if added {
                state.notify();
                entry.set_text("");
                status.set_text("");
                render_manual_rules(&manual_list, &state);
            } else {
                status.set_text("Enter a valid domain that is not already listed.");
            }
        }
    });
    manual_section.append(&manual_list);
    root.append(&manual_section);

    let blocker_section = section("Website Blocker");
    let category_rows = GtkBox::new(Orientation::Vertical, 4);
    for category in &state.blocker.borrow().categories {
        let toggle = CheckButton::with_label(&category.name);
        toggle.set_active(category.enabled);
        let id = category.id.clone();
        toggle.connect_toggled({
            let state = state.clone();
            move |toggle| {
                state
                    .blocker
                    .borrow_mut()
                    .toggle_category(&id, toggle.is_active());
                state.notify();
            }
        });
        category_rows.append(&toggle);
    }
    blocker_section.append(&category_rows);
    let custom_entry = Entry::new();
    custom_entry.set_placeholder_text(Some("Block a domain, e.g. example.com"));
    custom_entry.set_hexpand(true);
    let add_domain = Button::with_label("Block Domain");
    add_domain.add_css_class("flat");
    add_domain.add_css_class("pane-outlined-action");
    let domain_row = GtkBox::new(Orientation::Horizontal, 8);
    domain_row.append(&custom_entry);
    domain_row.append(&add_domain);
    blocker_section.append(&domain_row);
    let domain_status = Label::new(None);
    domain_status.add_css_class("pane-settings-caption");
    domain_status.set_halign(Align::Start);
    blocker_section.append(&domain_status);
    let blocked_domains = GtkBox::new(Orientation::Vertical, 4);
    render_custom_domains(&blocked_domains, &state);
    add_domain.connect_clicked({
        let entry = custom_entry.clone();
        let state = state.clone();
        let blocked_domains = blocked_domains.clone();
        let status = domain_status.clone();
        move |_| {
            let added = { state.blocker.borrow_mut().add_custom_domain(&entry.text()) };
            if added {
                state.notify();
                entry.set_text("");
                status.set_text("");
                render_custom_domains(&blocked_domains, &state);
            } else {
                status.set_text("Enter a valid domain that is not already blocked.");
            }
        }
    });
    blocker_section.append(&blocked_domains);
    root.append(&blocker_section);

    let scroller = ScrolledWindow::new();
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    scroller.set_child(Some(&crate::ui::clamp::centered(&root, 840)));
    outer.append(&scroller);
    outer
}

fn section(title: &str) -> GtkBox {
    let section = GtkBox::new(Orientation::Vertical, 8);
    section.add_css_class("pane-settings-section");
    let title = Label::new(Some(title));
    title.add_css_class("pane-section-label");
    title.set_halign(Align::Start);
    section.append(&title);
    section
}

fn render_filter_rows(parent: &GtkBox, state: &ShieldState) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
    let snapshot = state.lists.borrow().clone();
    for (index, list) in snapshot.lists.iter().enumerate() {
        append_filter_row(
            parent,
            format!("{} ({} domains)", list.name, list.domains.len()),
            list.enabled,
            false,
            index,
            state,
        );
    }
    for (index, list) in snapshot.custom_subscriptions.iter().enumerate() {
        append_filter_row(
            parent,
            format!("{} ({} domains)", list.name, list.domains.len()),
            list.enabled,
            true,
            index,
            state,
        );
    }
}

fn append_filter_row(
    parent: &GtkBox,
    label_text: String,
    enabled: bool,
    is_custom: bool,
    index: usize,
    state: &ShieldState,
) {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let toggle = CheckButton::with_label(&label_text);
    toggle.set_active(enabled);
    toggle.set_hexpand(true);
    toggle.connect_toggled({
        let state = state.clone();
        move |toggle| {
            {
                let mut lists_mut = state.lists.borrow_mut();
                let target = if is_custom {
                    lists_mut.custom_subscriptions.get_mut(index)
                } else {
                    lists_mut.lists.get_mut(index)
                };
                if let Some(list) = target {
                    list.enabled = toggle.is_active();
                }
            }
            state.notify();
        }
    });
    row.append(&toggle);
    if is_custom {
        let remove = Button::with_label("Remove");
        remove.add_css_class("flat");
        remove.add_css_class("pane-settings-action");
        remove.connect_clicked({
            let state = state.clone();
            let parent = parent.clone();
            move |_| {
                {
                    let mut lists_mut = state.lists.borrow_mut();
                    if index < lists_mut.custom_subscriptions.len() {
                        lists_mut.custom_subscriptions.remove(index);
                    }
                }
                state.notify();
                render_filter_rows(&parent, &state);
            }
        });
        row.append(&remove);
    }
    parent.append(&row);
}

fn render_manual_rules(parent: &GtkBox, state: &ShieldState) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
    let rules = state.lists.borrow().manual_rules.clone();
    if rules.is_empty() {
        let empty = Label::new(Some("No manual rules added yet."));
        empty.add_css_class("pane-settings-caption");
        empty.set_halign(Align::Start);
        parent.append(&empty);
        return;
    }
    for rule in rules {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(Some(&format!(
            "{} · {}",
            match rule.action {
                ManualRuleAction::Block => "Block",
                ManualRuleAction::Allow => "Allow",
            },
            rule.domain
        )));
        label.set_halign(Align::Start);
        label.set_hexpand(true);
        row.append(&label);
        let remove = Button::with_label("Remove");
        remove.add_css_class("flat");
        remove.add_css_class("pane-settings-action");
        remove.connect_clicked({
            let state = state.clone();
            let parent = parent.clone();
            let id = rule.id;
            move |_| {
                state
                    .lists
                    .borrow_mut()
                    .manual_rules
                    .retain(|candidate| candidate.id != id);
                state.notify();
                render_manual_rules(&parent, &state);
            }
        });
        row.append(&remove);
        parent.append(&row);
    }
}

fn render_custom_domains(parent: &GtkBox, state: &ShieldState) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
    let domains = state.blocker.borrow().custom_blocked_domains.clone();
    if domains.is_empty() {
        let empty = Label::new(Some("No custom blocked domains yet."));
        empty.add_css_class("pane-settings-caption");
        empty.set_halign(Align::Start);
        parent.append(&empty);
        return;
    }
    for domain in domains {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(Some(&domain));
        label.set_halign(Align::Start);
        label.set_hexpand(true);
        row.append(&label);
        let remove = Button::with_label("Remove");
        remove.add_css_class("flat");
        remove.add_css_class("pane-settings-action");
        remove.connect_clicked({
            let state = state.clone();
            let parent = parent.clone();
            let domain = domain.clone();
            move |_| {
                state
                    .blocker
                    .borrow_mut()
                    .custom_blocked_domains
                    .retain(|candidate| candidate != &domain);
                state.notify();
                render_custom_domains(&parent, &state);
            }
        });
        row.append(&remove);
        parent.append(&row);
    }
}

fn append_blocked_notice(
    parent: &GtkBox,
    host: &str,
    reason: &BlockReason,
    on_route: Rc<dyn Fn(String)>,
    on_back: Rc<dyn Fn()>,
) {
    let notice = GtkBox::new(Orientation::Vertical, 10);
    notice.add_css_class("pane-blocked-notice");
    let title = Label::new(Some("This website is blocked"));
    title.add_css_class("pane-settings-title");
    title.set_halign(Align::Start);
    let explanation = Label::new(Some(&format!(
        "{host} was blocked by {}.",
        match reason {
            BlockReason::Custom => "a custom Website Blocker rule",
            BlockReason::Category(category) => category.as_str(),
        }
    )));
    explanation.add_css_class("pane-settings-caption");
    explanation.set_halign(Align::Start);
    explanation.set_wrap(true);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let manage = Button::with_label("Open pane://shield");
    manage.add_css_class("flat");
    manage.add_css_class("pane-outlined-action");
    manage.connect_clicked(move |_| on_route("pane://shield".to_string()));
    let back = Button::with_label("Go Back");
    back.add_css_class("flat");
    back.add_css_class("pane-outlined-action");
    back.connect_clicked(move |_| on_back());
    actions.append(&manage);
    actions.append(&back);
    notice.append(&title);
    notice.append(&explanation);
    notice.append(&actions);
    parent.append(&notice);
}
