use super::*;
use crate::core::reading::web_address;
use crate::ui::webview::add_privacy_signals;
use webkit6::{NavigationPolicyDecision, PolicyDecisionType};

impl BrowserController {
    pub(super) fn wire_page_menu(&self, view: &WebView, id: Uuid) {
        let weak = self.self_weak.clone();
        view.connect_context_menu(move |_, menu, hit| {
            let link = hit.link_uri().and_then(|uri| web_address(&uri));
            if let Some(url) = link {
                for (name, label, pin) in [
                    ("preview", "Preview link", false),
                    ("pin-panel", "Save link as this site’s side panel", true),
                ] {
                    let action = gtk4::gio::SimpleAction::new(name, None);
                    let weak = weak.clone();
                    let url = url.clone();
                    action.connect_activate(move |_, _| {
                        if let Some(c) = weak.upgrade() {
                            if c.inner.borrow().tabs.active_id() == Some(id) {
                                c.open_panel(&url, pin);
                            }
                        }
                    });
                    menu.prepend(&webkit6::ContextMenuItem::from_gaction(
                        &action, label, None,
                    ));
                }
            }
            if hit.context_is_media() {
                let action = gtk4::gio::SimpleAction::new("float-video", None);
                let weak = weak.clone();
                action.connect_activate(move |_, _| {
                    if let Some(c) = weak.upgrade() {
                        c.picture_in_picture();
                    }
                });
                menu.prepend(&webkit6::ContextMenuItem::from_gaction(
                    &action,
                    "Picture in Picture",
                    None,
                ));
            }
            false
        });
    }

    fn panel_key(&self) -> Option<String> {
        let inner = self.inner.borrow();
        let tab = inner.tabs.active()?;
        Some(format!("{}|{}", tab.space_id, normalized_host(&tab.url)?))
    }

    pub(super) fn toggle_panel(&self) {
        if self.panel.is_visible() {
            self.close_panel();
            return;
        }
        let Some(key) = self.panel_key() else {
            self.notice("Open a website to use a side panel.");
            return;
        };
        let url = {
            let state = self.inner.borrow();
            state
                .settings
                .tools
                .side_panels
                .get(&key)
                .cloned()
                .or_else(|| state.tabs.active().map(|t| t.url.clone()))
        };
        if let Some(url) = url {
            self.open_panel(&url, false);
        }
    }

    pub(super) fn close_panel(&self) {
        self.panel.set_visible(false);
        while let Some(child) = self.panel.first_child() {
            self.panel.remove(&child);
        }
        self.panel_owner.replace(None);
    }

    pub(super) fn open_panel(&self, raw: &str, pin: bool) {
        let Some(mut url) = web_address(raw) else {
            self.notice("Enter a valid web address for the panel.");
            return;
        };
        let Some(key) = self.panel_key() else {
            self.notice("Open a page before saving its side panel.");
            return;
        };
        let (space_id, privacy, allowed, blocked) = {
            let inner = self.inner.borrow();
            let host = normalized_host(&url).unwrap_or_default();
            (
                inner.active_space_id,
                inner.settings.privacy.clone(),
                inner.https_bypass.is_allowed(&host),
                inner.website_blocker.check_host(&host).is_some(),
            )
        };
        if blocked {
            self.notice("This site is blocked by your website rules.");
            return;
        }
        if url.starts_with("http://") && privacy.https_only && !allowed {
            self.notice(
                "HTTPS-only mode blocked the preview. Open the link in a tab to review it.",
            );
            return;
        }
        if privacy.strip_tracking_params {
            url = strip_tracking_params(&url);
        }
        if pin {
            let saved = url.clone();
            self.change_tools(|s| {
                s.side_panels.insert(key.clone(), saved);
            });
        }
        self.close_panel();
        self.ai_panel.widget().set_reveal_child(false);
        self.panel_owner.replace(Some(key.clone()));
        let network = self.session_for_space(space_id);
        let settings = webkit6::Settings::new();
        settings.set_enable_webrtc(!privacy.webrtc_protection);
        settings.set_enable_media_stream(false);
        let manager = UserContentManager::new();
        add_privacy_signals(&manager, &privacy);
        self.shield
            .attach(&manager, normalized_host(&url).as_deref());
        let view = WebView::builder()
            .network_session(&network)
            .settings(&settings)
            .user_content_manager(&manager)
            .hexpand(true)
            .vexpand(true)
            .build();
        self.dusk.attach(&view, &manager, &url);
        self.curtain.attach(&view, &manager, &url);
        let header = GtkBox::new(Orientation::Horizontal, 4);
        header.add_css_class("pane-panel-header");
        let back = icon_button("pane-back-symbolic", "Back in panel");
        let reload = icon_button("pane-reload-symbolic", "Reload panel");
        let address = Entry::new();
        address.set_text(&url);
        address.set_width_chars(8);
        address.set_hexpand(true);
        label_icon_control(&address, "Panel address");
        let close = self.tool_button("Close", |c| c.close_panel());
        header.append(&back);
        header.append(&reload);
        header.append(&address);
        header.append(&close);
        let buttons = GtkBox::new(Orientation::Horizontal, 4);
        buttons.add_css_class("pane-panel-header");
        let current = view.downgrade();
        let open = self.tool_button("Open in tab", move |c| {
            if let Some(link) = current
                .upgrade()
                .and_then(|v| v.uri())
                .and_then(|u| web_address(&u))
            {
                c.close_panel();
                c.open_url_in_new_tab(link);
            }
        });
        let current = view.downgrade();
        let saved = self.inner.borrow().settings.tools.side_panels.get(&key) == Some(&url);
        let pin_btn = Button::with_label(if saved {
            "Unpin panel"
        } else {
            "Pin for this site"
        });
        pin_btn.add_css_class("flat");
        let weak = self.self_weak.clone();
        let owner = key.clone();
        pin_btn.connect_clicked(move |button| {
            let Some(c) = weak.upgrade() else {
                return;
            };
            let Some(url) = current
                .upgrade()
                .and_then(|v| v.uri())
                .and_then(|s| web_address(&s))
            else {
                return;
            };
            let pinned = c.inner.borrow().settings.tools.side_panels.get(&owner) == Some(&url);
            c.change_tools(|s| {
                if pinned {
                    s.side_panels.remove(&owner);
                } else {
                    s.side_panels.insert(owner.clone(), url);
                }
            });
            button.set_label(if pinned {
                "Pin for this site"
            } else {
                "Unpin panel"
            });
        });
        buttons.append(&open);
        buttons.append(&pin_btn);
        let origin = Self::caption(
            &key.split_once('|')
                .map_or(String::new(), |(_, host)| format!("for {host}")),
        );
        origin.set_hexpand(true);
        buttons.append(&origin);
        let current = view.downgrade();
        back.connect_clicked(move |_| {
            if let Some(v) = current.upgrade() {
                v.go_back();
            }
        });
        let current = view.downgrade();
        reload.connect_clicked(move |_| {
            if let Some(v) = current.upgrade() {
                v.reload();
            }
        });
        let current = view.downgrade();
        let weak = self.self_weak.clone();
        address.connect_activate(move |input| {
            let Some(v) = current.upgrade() else {
                return;
            };
            let raw = input.text();
            let target =
                web_address(&raw).or_else(|| web_address(&format!("https://{}", raw.trim())));
            if let Some(uri) = target {
                v.load_uri(&uri);
            } else if let Some(c) = weak.upgrade() {
                c.notice("Enter an HTTP or HTTPS address.");
            }
        });
        let weak = self.self_weak.clone();
        view.connect_uri_notify(move |v| {
            if let (Some(uri), Some(c)) = (v.uri(), weak.upgrade()) {
                address.set_text(&uri);
                let pinned = c
                    .inner
                    .borrow()
                    .settings
                    .tools
                    .side_panels
                    .get(&key)
                    .map(String::as_str)
                    == Some(uri.as_str());
                pin_btn.set_label(if pinned {
                    "Unpin panel"
                } else {
                    "Pin for this site"
                });
                c.dusk.refresh_for_webview(v, &uri);
                c.curtain.refresh_for_webview(v, &uri);
            }
        });
        let weak = self.self_weak.clone();
        view.connect_decide_policy(move |wv, decision, kind| {
            if !matches!(
                kind,
                PolicyDecisionType::NavigationAction | PolicyDecisionType::NewWindowAction
            ) {
                return false;
            }
            let Some(ctrl) = weak.upgrade() else {
                decision.ignore();
                return true;
            };
            let Some(action) = decision
                .downcast_ref::<NavigationPolicyDecision>()
                .and_then(|d| d.navigation_action())
            else {
                return false;
            };
            let Some(link) = action
                .request()
                .and_then(|r| r.uri())
                .and_then(|u| web_address(&u))
            else {
                decision.ignore();
                return true;
            };
            let host = normalized_host(&link).unwrap_or_default();
            let state = ctrl.inner.borrow();
            if state.website_blocker.check_host(&host).is_some()
                || (link.starts_with("http://")
                    && state.settings.privacy.https_only
                    && !state.https_bypass.is_allowed(&host))
            {
                decision.ignore();
                ctrl.notice("Your website rules blocked this panel navigation.");
                return true;
            }
            let cleaned = if state.settings.privacy.strip_tracking_params {
                strip_tracking_params(&link)
            } else {
                link.clone()
            };
            drop(state);
            if kind == PolicyDecisionType::NewWindowAction {
                decision.ignore();
                if action.is_user_gesture() {
                    ctrl.open_url_in_new_tab(cleaned);
                }
                return true;
            }
            if cleaned != link {
                decision.ignore();
                wv.load_uri(&cleaned);
                return true;
            }
            ctrl.shield.tune(&manager, Some(&host));
            false
        });
        self.panel.append(&header);
        self.panel.append(&buttons);
        self.panel.append(&view);
        self.panel.set_visible(true);
        view.load_uri(&url);
    }

    pub(super) fn check_panel_owner(&self) {
        let owner = self.panel_owner.borrow().clone();
        if owner.is_some() && owner != self.panel_key() {
            self.close_panel();
        }
    }
}
