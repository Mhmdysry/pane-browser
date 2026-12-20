use super::*;

/// Keep the actual navigation target independent of the compact display and
/// the user's draft. GTK delegates focus to the Text child of Entry.
#[derive(Default)]
pub(super) struct AddressState {
    tab: Cell<Option<Uuid>>,
    editing: Cell<bool>,
    syncing: Cell<bool>,
    pub(super) dirty: Cell<bool>,
}

fn compact_address(raw: &str) -> String {
    use url::Position;
    let Ok(url) = url::Url::parse(raw) else {
        return raw.to_owned();
    };
    if !matches!(url.scheme(), "https" | "http") || url.host().is_none() {
        return raw.to_owned();
    }
    let host = &url[Position::BeforeHost..Position::AfterPort];
    if url.scheme() == "http" {
        format!("http://{host}")
    } else {
        host.to_owned()
    }
}

impl BrowserController {
    pub(super) fn wire_chrome(&self) {
        let weak = self.self_weak.clone();
        self.window.connect_realize(move |window| {
            let Some(surface) = window.surface() else {
                return;
            };
            let weak = weak.clone();
            surface.connect_width_notify(move |surface| {
                let Some(ctrl) = weak.upgrade() else { return };
                let narrow = surface.width() < 1056;
                if ctrl.narrow_header.replace(narrow) != narrow {
                    ctrl.apply_toolbar_settings();
                }
            });
        });

        let focus = gtk4::EventControllerFocus::new();
        let weak = self.self_weak.clone();
        focus.connect_enter(move |_| {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.address.editing.set(true);
                ctrl.reset_address();
                ctrl.address_entry.select_region(0, -1);
            }
        });
        let weak = self.self_weak.clone();
        focus.connect_leave(move |_| {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.address.editing.set(false);
                ctrl.reset_address();
            }
        });
        self.address_entry.add_controller(focus);
        let weak = self.self_weak.clone();
        self.address_entry.connect_changed(move |entry| {
            if let Some(ctrl) = weak.upgrade() {
                if ctrl.address.editing.get() && !ctrl.address.syncing.get() {
                    ctrl.address.dirty.set(true);
                    ctrl.update_autocomplete(&entry.text());
                }
            }
        });
    }

    pub(super) fn reset_address(&self) {
        self.autocomplete_popover.popdown();
        self.address.dirty.set(false);
        let Ok(mut inner) = self.inner.try_borrow_mut() else {
            return;
        };
        inner.autocomplete_selected = None;
        inner.autocomplete_suggestions.clear();
        let tab = inner.tabs.active().cloned();
        drop(inner);
        if let Some(tab) = tab {
            self.sync_address(&tab);
        }
    }

    pub(super) fn sync_address(&self, tab: &TabEntry) {
        if self.address.tab.replace(Some(tab.id)) != Some(tab.id) {
            self.address.dirty.set(false);
            self.autocomplete_popover.popdown();
            self.inner.borrow_mut().autocomplete_selected = None;
        }
        if self.address.dirty.get() {
            return;
        }
        let editing = self.address.editing.get();
        let display = if editing {
            tab.url.clone()
        } else {
            compact_address(&tab.url)
        };
        self.address_entry.remove_css_class("error");
        self.address_entry
            .set_tooltip_text((display != tab.url).then_some(tab.url.as_str()));
        gtk4::prelude::EditableExt::set_alignment(
            &self.address_entry,
            if editing { 0.0 } else { 0.5 },
        );
        if self.address_entry.text().as_str() != display {
            self.address.syncing.set(true);
            self.address_entry.set_text(&display);
            self.address.syncing.set(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::compact_address;

    #[test]
    fn compact_addresses_keep_the_real_host_port_and_insecure_scheme() {
        assert_eq!(
            compact_address("https://shop.example.com:8443/item?q=1"),
            "shop.example.com:8443"
        );
        assert_eq!(
            compact_address("https://example.org@sub.test/path"),
            "sub.test"
        );
        assert_eq!(
            compact_address("http://[::1]:8080/test"),
            "http://[::1]:8080"
        );
        assert_eq!(
            compact_address("https://www.example.com/"),
            "www.example.com"
        );
        for raw in [
            "",
            "pane://settings/privacy",
            "file:///tmp/photo.png",
            "unfinished",
        ] {
            assert_eq!(compact_address(raw), raw);
        }
    }
}
