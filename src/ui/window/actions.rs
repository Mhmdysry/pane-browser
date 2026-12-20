//! One action list drives both launchers, shortcuts and the browsing tools page.
use super::*;
use crate::core::settings::BrowsingTools;

macro_rules! commands {
    ($($id:ident, $label:literal, $binding:literal;)*) => {
        #[derive(Debug, Copy, Clone, Eq, PartialEq)]
        pub(super) enum Command { $($id,)* }
        impl Command {
            const ALL: &'static [Self] = &[$(Self::$id,)*];
            fn id(self) -> &'static str { match self { $(Self::$id => stringify!($id),)* } }
            pub(super) fn label(self) -> &'static str { match self { $(Self::$id => $label,)* } }
            fn default_key(self) -> &'static str { match self { $(Self::$id => $binding,)* } }
        }
    }
}

commands! {
    Tabs, "Switch tabs", "Ctrl+K";
    Palette, "Command palette", "Ctrl+Shift+P";
    History, "History", "Ctrl+H";
    Video, "Picture in Picture", "Ctrl+Alt+V";
    Panel, "Website side panel", "Ctrl+Alt+S";
    Print, "Print page", "Ctrl+P";
    Pdf, "Save as PDF", "Ctrl+Alt+P";
    Capture, "Screenshot of visible page", "Ctrl+Shift+Y";
    FullCapture, "Full-page screenshot", "Ctrl+Alt+Y";
    ReadLater, "Save for offline reading", "Ctrl+Alt+B";
    Reading, "Reading list", "Ctrl+Shift+O";
    Devices, "Tabs on other devices", "";
    Import, "Import from a browser", "";
    Passkeys, "Passkeys", "";
    Updates, "About Pane and updates", "";
    Tools, "Browsing tools", "";
    Shortcuts, "Keyboard shortcuts", "";
    Tasks, "Task manager", "Shift+Escape";
    Horizontal, "Switch between top and side tabs", "Ctrl+Shift+S";
    Sleep, "Sleep background tabs", "";
    KeepAwake, "Toggle keep this site awake", "";
    Duplicate, "Duplicate tab or selection", "Ctrl+Alt+D";
    New, "New tab", "Ctrl+T";
    Close, "Close tab", "Ctrl+W";
    Reopen, "Reopen closed tab", "Ctrl+Shift+T";
    Incognito, "New incognito window", "Ctrl+Shift+N";
    Address, "Focus address bar", "Ctrl+L";
    Settings, "Settings", "Ctrl+,";
    Sidebar, "Toggle sidebar", "Ctrl+S";
    Reload, "Reload page", "Ctrl+R";
    HardReload, "Reload without cache", "Ctrl+Shift+R";
    Back, "Go back", "Alt+Left";
    Forward, "Go forward", "Alt+Right";
    Find, "Find in page", "Ctrl+F";
    ZoomIn, "Zoom in", "Ctrl+=";
    ZoomOut, "Zoom out", "Ctrl+-";
    ResetZoom, "Actual size", "Ctrl+0";
    Downloads, "Recent downloads", "Ctrl+J";
    Queue, "Download manager", "";
    Bookmark, "Add or remove bookmark", "Ctrl+B";
    Bookmarks, "Bookmarks", "Ctrl+Shift+B";
    Pin, "Pin or unpin tab", "Ctrl+D";
    Reader, "Reader mode", "Ctrl+Alt+R";
    Dusk, "Dark pages", "";
    Translate, "Translate page", "Ctrl+Shift+L";
    Hide, "Hide distracting items", "Ctrl+Shift+H";
    Shield, "Shield rules", "";
    Fill, "Fill saved login", "Ctrl+Shift+F";
    Vault, "Password vault", "";
    Scripts, "Userscripts", "";
    Ai, "Local AI panel", "Ctrl+Shift+A";
    Split, "Split with a new tab", "Ctrl+Shift+D";
    Axis, "Flip split direction", "Ctrl+Shift+E";
    Unsplit, "Remove from split", "Ctrl+Shift+U";
    PreviousPane, "Previous split pane", "Alt+[";
    NextPane, "Next split pane", "Alt+]";
    NextTab, "Next tab", "Ctrl+Tab";
    PreviousTab, "Previous tab", "Ctrl+Shift+Tab";
    PreviousSpace, "Previous profile", "Ctrl+Alt+Left";
    NextSpace, "Next profile", "Ctrl+Alt+Right";
    Inspector, "Inspect page", "F12";
    InspectorAlt, "Inspect page (alternate)", "Ctrl+Shift+I";
    Fullscreen, "Toggle full screen", "F11";
}

impl Command {
    fn key(self, tools: &BrowsingTools) -> &str {
        tools
            .shortcuts
            .get(self.id())
            .map_or(self.default_key(), String::as_str)
    }
}

fn chord(key: gdk::Key, mods: gdk::ModifierType) -> Option<String> {
    use gdk::ModifierType as M;
    if mods.intersects(M::SUPER_MASK | M::META_MASK | M::HYPER_MASK) {
        return None;
    }
    let ctrl = mods.contains(M::CONTROL_MASK);
    let alt = mods.contains(M::ALT_MASK);
    let shift = mods.contains(M::SHIFT_MASK);
    let mut name = match key {
        gdk::Key::ISO_Left_Tab | gdk::Key::Tab => "Tab".into(),
        gdk::Key::plus | gdk::Key::KP_Add if ctrl && !alt => return Some("Ctrl+=".into()),
        gdk::Key::KP_Subtract if ctrl && !alt => return Some("Ctrl+-".into()),
        gdk::Key::Escape if shift => "Escape".into(),
        gdk::Key::Left
        | gdk::Key::Right
        | gdk::Key::Up
        | gdk::Key::Down
        | gdk::Key::Home
        | gdk::Key::End
        | gdk::Key::Page_Up
        | gdk::Key::Page_Down
        | gdk::Key::Insert
        | gdk::Key::Delete
        | gdk::Key::BackSpace
        | gdk::Key::space => key.name()?.to_string(),
        k if k >= gdk::Key::F1 && k <= gdk::Key::F24 => k.name()?.to_string(),
        _ if ctrl || alt => {
            let ch = key.to_unicode()?;
            if ch.is_control() || ch.is_whitespace() {
                return None;
            }
            ch.to_uppercase().collect()
        }
        _ => return None,
    };
    if !ctrl && !alt && !name.starts_with('F') && name != "Escape" {
        return None;
    }
    if shift || key == gdk::Key::ISO_Left_Tab {
        name.insert_str(0, "Shift+");
    }
    if alt {
        name.insert_str(0, "Alt+");
    }
    if ctrl {
        name.insert_str(0, "Ctrl+");
    }
    Some(name)
}

#[derive(Clone, Copy)]
enum Choice {
    Command(Command),
    Tab(Uuid),
}

fn matches_words(text: &str, input: &str) -> bool {
    let text = text.to_lowercase();
    input
        .to_lowercase()
        .split_whitespace()
        .all(|s| text.contains(s))
}

impl BrowserController {
    pub(super) fn handle_command_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        if key == gdk::Key::Escape {
            if self.autocomplete_popover.is_visible() {
                self.autocomplete_popover.popdown();
                self.inner.borrow_mut().autocomplete_selected = None;
                return true;
            }
            if self.address.dirty.get() && !mods.contains(gdk::ModifierType::SHIFT_MASK) {
                self.reset_address();
                self.address_entry.select_region(0, -1);
                return true;
            }
            if self.find_bar.widget().reveals_child() {
                self.find_bar.close();
                return true;
            }
            if !self.inner.borrow().marked.is_empty() {
                self.inner.borrow_mut().marked.clear();
                self.rebuild_sidebar_rows();
                return true;
            }
            if self.window.is_fullscreen() {
                self.window.unfullscreen();
                return true;
            }
        }
        let Some(key) = chord(key, mods) else {
            return false;
        };
        if let Some(index) = number_binding(&key) {
            if key.starts_with("Ctrl+") {
                self.select_tab_index_in_active_space(index);
            } else {
                self.select_space_index(index);
            }
            return true;
        }
        let cmd = {
            let state = self.inner.borrow();
            Command::ALL
                .iter()
                .copied()
                .find(|c| c.key(&state.settings.tools) == key)
        };
        let Some(cmd) = cmd else {
            return false;
        };
        if cmd == Command::Find && self.active_webview().is_none() {
            return false;
        }
        self.run_command(cmd);
        true
    }

    pub(super) fn run_command(&self, cmd: Command) {
        use Command::*;
        let active = self.inner.borrow().tabs.active_id();
        match cmd {
            Tabs | Palette => self.show_palette(cmd == Tabs),
            Tools => self.open_settings_tab("pane://tools"),
            Devices => self.open_settings_tab("pane://devices"),
            Import => self.open_settings_tab("pane://import"),
            Passkeys => self.open_settings_tab("pane://passkeys"),
            Updates => self.open_settings_tab("pane://updates"),
            History => self.open_settings_tab("pane://history"),
            Video => self.picture_in_picture(),
            Panel => self.toggle_panel(),
            Print => self.print_page(false),
            Pdf => self.print_page(true),
            Capture => self.capture(false),
            FullCapture => self.capture(true),
            ReadLater => self.save_article(),
            Reading => self.open_settings_tab("pane://reading"),
            Shortcuts => self.open_settings_tab("pane://shortcuts"),
            Tasks => self.open_settings_tab("pane://tasks"),
            Horizontal => self.change_tools(|s| s.horizontal_tabs = !s.horizontal_tabs),
            Sleep => self.sleep_background(false),
            KeepAwake => self.toggle_keep_awake(),
            Duplicate => {
                if let Some(id) = active {
                    self.duplicate_tabs(id);
                }
            }
            New => self.open_blank_tab(),
            Close => self.close_active_tab(),
            Reopen => self.reopen_last_closed_tab(),
            Incognito => build_incognito_and_present(&self.app),
            Address => self.focus_address_bar(),
            Settings => self.open_settings_tab("pane://settings"),
            Sidebar => self.toggle_sidebar(),
            Reload | HardReload | Back | Forward => {
                if let Some(view) = self.active_webview() {
                    match cmd {
                        Reload => view.reload(),
                        HardReload => view.reload_bypass_cache(),
                        Back => view.go_back(),
                        _ => view.go_forward(),
                    }
                }
            }
            Find => {
                self.find_bar.set_webview(self.active_webview().as_ref());
                self.find_bar.open();
            }
            ZoomIn => self.adjust_zoom(0.1),
            ZoomOut => self.adjust_zoom(-0.1),
            ResetZoom => self.set_zoom(1.0),
            Downloads => self.downloads.toggle(),
            Queue => self.open_settings_tab("pane://downloads"),
            Bookmark => self.toggle_active_bookmark(),
            Bookmarks => self.open_settings_tab("pane://bookmarks"),
            Pin => self.toggle_active_pin(),
            Reader => self.toggle_reader_mode(),
            Dusk => self.toggle_dusk_global(),
            Translate => self.toggle_translation_bar(),
            Hide => self.start_curtain_picker(),
            Shield => self.open_settings_tab("pane://shield"),
            Fill => self.handle_site_info_vault_action(),
            Vault => self.open_settings_tab("pane://vault"),
            Scripts => self.open_settings_tab("pane://scripts"),
            Ai => self.toggle_ai_panel(),
            Split => self.split_active_with_blank(),
            Axis => self.toggle_split_axis(),
            Unsplit => {
                if let Some(id) = active {
                    self.unsplit_tab(id);
                }
            }
            PreviousPane => self.focus_split_pane(-1),
            NextPane => self.focus_split_pane(1),
            NextTab => self.cycle_tab(1),
            PreviousTab => self.cycle_tab(-1),
            PreviousSpace => self.switch_relative_space(-1),
            NextSpace => self.switch_relative_space(1),
            Inspector | InspectorAlt => self.open_inspector(),
            Fullscreen => {
                if self.window.is_fullscreen() {
                    self.window.unfullscreen();
                } else {
                    self.window.fullscreen();
                }
            }
        }
    }

    fn show_palette(&self, tabs: bool) {
        let title = if tabs {
            "Switch tabs"
        } else {
            "Command palette"
        };
        let dialog = gtk4::Window::builder()
            .title(title)
            .transient_for(&self.window)
            .modal(true)
            .default_width(580)
            .default_height(440)
            .build();
        let body = GtkBox::new(Orientation::Vertical, 8);
        body.add_css_class("pane-palette");
        let input = Entry::new();
        input.set_placeholder_text(Some(if tabs {
            "Search tabs across profiles…"
        } else {
            "Search commands…"
        }));
        label_icon_control(&input, title);
        let list = gtk4::ListBox::new();
        list.set_selection_mode(gtk4::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        list.add_css_class("pane-action-list");
        list.set_placeholder(Some(&Label::new(Some("No matches"))));
        let scroll = ScrolledWindow::builder()
            .child(&list)
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .build();
        body.append(&input);
        body.append(&scroll);
        body.append(&Self::caption(
            "↑ ↓   Select      Enter   Open      Esc   Dismiss",
        ));
        dialog.set_child(Some(&body));
        let mut choices = Vec::new();
        {
            let inner = self.inner.borrow();
            if tabs {
                for tab in inner.tabs.tabs() {
                    let space = inner
                        .spaces
                        .get(tab.space_id)
                        .map_or("", |s| s.name.as_str());
                    let prefix = if Some(tab.id) == inner.tabs.active_id() {
                        "Current · "
                    } else {
                        ""
                    };
                    choices.push((
                        tab.display_title().to_string(),
                        format!("{prefix}{space}  ·  {}", tab.url),
                        Choice::Tab(tab.id),
                    ));
                }
                choices.sort_by_key(|(_, _, choice)| match choice {
                    Choice::Tab(id) => (
                        Some(*id) == inner.tabs.active_id(),
                        std::cmp::Reverse(inner.last_active.get(id).copied()),
                    ),
                    _ => unreachable!(),
                });
            } else {
                for c in Command::ALL {
                    choices.push((
                        c.label().to_string(),
                        c.key(&inner.settings.tools).to_string(),
                        Choice::Command(*c),
                    ));
                }
            }
        }
        let visible = Rc::new(RefCell::new(Vec::new()));
        let rebuild = {
            let visible = visible.clone();
            let list = list.clone();
            move |input: &Entry| {
                while let Some(child) = list.row_at_index(0) {
                    list.remove(&child);
                }
                let mut shown = visible.borrow_mut();
                shown.clear();
                let query = input.text();
                for (title, sub, choice) in choices
                    .iter()
                    .filter(|(t, s, _)| matches_words(&format!("{t} {s}"), &query))
                    .take(150)
                {
                    let row = GtkBox::new(
                        if tabs {
                            Orientation::Vertical
                        } else {
                            Orientation::Horizontal
                        },
                        4,
                    );
                    let text = Self::one_line(title);
                    text.set_hexpand(true);
                    row.append(&text);
                    if !sub.is_empty() {
                        row.append(&Self::caption(sub));
                    }
                    list.append(&row);
                    shown.push(*choice);
                }
                list.select_row(list.row_at_index(0).as_ref());
            }
        };
        rebuild(&input);
        input.connect_changed(rebuild);
        {
            let weak = self.self_weak.clone();
            let dialog = dialog.downgrade();
            list.connect_row_activated(move |_, row| {
                let choice = visible.borrow().get(row.index() as usize).copied();
                if let (Some(choice), Some(ctrl)) = (choice, weak.upgrade()) {
                    if let Some(window) = dialog.upgrade() {
                        window.close();
                    }
                    match choice {
                        Choice::Command(c) => ctrl.run_command(c),
                        Choice::Tab(id) => ctrl.activate_tab(id, true),
                    }
                }
            });
        }
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        let close = dialog.downgrade();
        keys.connect_key_pressed(move |_, k, _, _| {
            let selected = list.selected_row();
            match k {
                gdk::Key::Escape => {
                    if let Some(window) = close.upgrade() {
                        window.close();
                    }
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    if let Some(row) = selected {
                        row.emit_activate();
                    }
                }
                gdk::Key::Down | gdk::Key::Up => {
                    let next = selected
                        .map_or(0, |r| r.index() + if k == gdk::Key::Down { 1 } else { -1 });
                    if let Some(row) = list.row_at_index(next.max(0)) {
                        list.select_row(Some(&row));
                        let adj = scroll.vadjustment();
                        let y = row.compute_bounds(&list).map_or(0., |r| f64::from(r.y()));
                        adj.clamp_page(y, y + f64::from(row.height()));
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        dialog.add_controller(keys);
        dialog.present();
        input.grab_focus();
    }

    pub(super) fn shortcut_page(&self) -> GtkBox {
        let (root,body)=Self::tools_page("Keyboard shortcuts","Choose a shortcut to change it. Ctrl+1–9 and Alt+1–9 are reserved for tabs and profiles.");
        let input = Entry::new();
        input.set_placeholder_text(Some("Filter commands…"));
        body.append(&input);
        let mut rows = Vec::new();
        for &cmd in Command::ALL {
            let row = Self::tool_row(cmd.label(), "");
            let key = cmd.key(&self.inner.borrow().settings.tools).to_owned();
            let button = Button::with_label(if key.is_empty() { "Set shortcut" } else { &key });
            button.add_css_class("pane-outlined-action");
            let weak = self.self_weak.clone();
            button.connect_clicked(move |btn| {
                if let Some(ctrl) = weak.upgrade() {
                    ctrl.record_shortcut(cmd, btn);
                }
            });
            row.append(&button);
            body.append(&row);
            rows.push((cmd, row));
        }
        input.connect_changed(move |entry| {
            for (cmd, row) in &rows {
                row.set_visible(matches_words(cmd.label(), &entry.text()));
            }
        });
        root
    }
    fn record_shortcut(&self, cmd: Command, target: &Button) {
        let window = gtk4::Window::builder()
            .title(cmd.label())
            .transient_for(&self.window)
            .modal(true)
            .default_width(420)
            .build();
        let body = GtkBox::new(Orientation::Vertical, 12);
        body.add_css_class("pane-palette");
        let status = Label::new(Some(
            "Press a combination with Ctrl or Alt, or a function key. Escape cancels.",
        ));
        status.set_wrap(true);
        body.append(&status);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let assign = Rc::new({
            let weak = self.self_weak.clone();
            let close = window.downgrade();
            let target = target.downgrade();
            move |key: &str| {
                let Some(ctrl) = weak.upgrade() else {
                    return;
                };
                if !key.is_empty() {
                    if number_binding(key).is_some() {
                        status.set_text("This combination selects a tab or profile.");
                        return;
                    }
                    let duplicate = {
                        let guard = ctrl.inner.borrow();
                        Command::ALL
                            .iter()
                            .find(|&&other| other != cmd && other.key(&guard.settings.tools) == key)
                    };
                    if let Some(other) = duplicate {
                        status.set_text(&format!("{key} is assigned to {}. Choose another key or clear that shortcut first.",other.label()));
                        return;
                    }
                }
                ctrl.change_tools(|tools| {
                    if key == cmd.default_key() {
                        tools.shortcuts.remove(cmd.id());
                    } else {
                        tools.shortcuts.insert(cmd.id().into(), key.into());
                    }
                });
                if let Some(btn) = target.upgrade() {
                    btn.set_label(if key.is_empty() { "Set shortcut" } else { key });
                }
                if let Some(w) = close.upgrade() {
                    w.close();
                }
            }
        });
        for (label, key) in [("Restore default", cmd.default_key()), ("Clear", "")] {
            let b = Button::with_label(label);
            let assign = assign.clone();
            b.connect_clicked(move |_| assign(key));
            row.append(&b);
        }
        let cancel = Button::with_label("Cancel");
        let close = window.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(w) = close.upgrade() {
                w.close();
            }
        });
        row.append(&cancel);
        body.append(&row);
        window.set_child(Some(&body));
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        let close = window.downgrade();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape && !mods.contains(gdk::ModifierType::SHIFT_MASK) {
                if let Some(w) = close.upgrade() {
                    w.close();
                }
            } else if let Some(key) = chord(key, mods) {
                assign(&key);
            } else {
                return glib::Propagation::Proceed;
            }
            glib::Propagation::Stop
        });
        window.add_controller(keys);
        window.present();
    }
}

fn number_binding(s: &str) -> Option<usize> {
    let key = s.strip_prefix("Alt+").or_else(|| s.strip_prefix("Ctrl+"))?;
    if key.len() != 1 {
        return None;
    }
    key.parse::<usize>().ok()?.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gtk_key_values_match_the_launchers_and_page_tools() {
        use gdk::{Key as K, ModifierType as M};
        let ctrl = M::CONTROL_MASK;
        for (key, modifiers, command) in [
            (K::k, ctrl, Command::Tabs),
            (K::P, ctrl | M::SHIFT_MASK, Command::Palette),
            (K::h, ctrl, Command::History),
            (K::b, ctrl | M::ALT_MASK, Command::ReadLater),
            (K::s, ctrl | M::ALT_MASK, Command::Panel),
            (K::v, ctrl | M::ALT_MASK, Command::Video),
            (K::Escape, M::SHIFT_MASK, Command::Tasks),
            (K::ISO_Left_Tab, ctrl, Command::PreviousTab),
        ] {
            assert_eq!(
                chord(key, modifiers).as_deref(),
                Some(command.default_key())
            );
        }
        assert!(chord(K::k, M::empty()).is_none());
    }
    #[test]
    fn command_defaults_are_unique_and_reachable() {
        let mut seen = HashSet::new();
        for cmd in Command::ALL {
            let key = cmd.default_key();
            if !key.is_empty() {
                assert!(seen.insert(key));
                assert_eq!(number_binding(key), None);
            }
        }
        assert_eq!(Command::Tabs.default_key(), "Ctrl+K");
        assert!(matches_words("New incognito window", "window incog"));
        assert_eq!(number_binding("Alt+9"), Some(8));
        assert_eq!(number_binding("Ctrl+0"), None);
    }
}
