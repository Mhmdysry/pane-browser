use std::fs;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use uuid::Uuid;
use webkit6::prelude::*;
use webkit6::{
    CookieAcceptPolicy, HardwareAccelerationPolicy, LoadEvent, NavigationPolicyDecision,
    NetworkSession, PolicyDecisionType, Settings, UserContentManager, WebView,
};

use crate::core::address::normalized_host;
use crate::core::ids::PERSONAL_SPACE_ID;
use crate::core::session::{cache_dir, data_dir};
use crate::core::settings::PrivacySettings;
use crate::ui::shield::ShieldManager;

/// Callbacks bridging WebKitGTK page events back to the browser window controller.
pub struct WebViewCallbacks {
    pub on_title_changed: Rc<dyn Fn(Uuid, String)>,
    pub on_uri_changed: Rc<dyn Fn(Uuid, String)>,
    pub on_loading_changed: Rc<dyn Fn(Uuid, bool)>,
    pub on_progress_changed: Rc<dyn Fn(Uuid, f64)>,
    pub on_open_new_tab: Rc<dyn Fn(String)>,
    pub on_load_finished: Rc<dyn Fn(Uuid, String, String)>,
    pub on_favicon_changed: Rc<dyn Fn(Uuid, Option<gdk::Texture>)>,
}

/// Builds the shared persistent `NetworkSession` so logins, cookies, and storage
/// survive restarts on sites like YouTube and Google Docs.
pub fn build_persistent_session() -> NetworkSession {
    build_session_for_space(PERSONAL_SPACE_ID, true)
}

pub fn build_session_for_space(space_id: Uuid, is_personal: bool) -> NetworkSession {
    let (web_data, web_cache) = if is_personal {
        (
            data_dir().join("webkit-data"),
            cache_dir().join("webkit-cache"),
        )
    } else {
        (
            data_dir()
                .join("spaces")
                .join(space_id.to_string())
                .join("webkit-data"),
            cache_dir()
                .join("spaces")
                .join(space_id.to_string())
                .join("webkit-cache"),
        )
    };
    let _ = fs::create_dir_all(&web_data);
    let _ = fs::create_dir_all(&web_cache);

    let session = NetworkSession::new(
        Some(&web_data.to_string_lossy()),
        Some(&web_cache.to_string_lossy()),
    );
    if let Some(data_manager) = session.website_data_manager() {
        data_manager.set_favicons_enabled(true);
    }
    session
}

pub fn apply_session_privacy(session: &NetworkSession, privacy: &PrivacySettings) {
    if let Some(manager) = session.website_data_manager() {
        manager
            .cookie_manager()
            .set_accept_policy(if privacy.block_third_party_cookies {
                CookieAcceptPolicy::NoThirdParty
            } else {
                CookieAcceptPolicy::Always
            });
    }
}

/// Builds a lazily instantiated `webkit6::WebView` with modern web-app settings and Shield attached.
pub fn build_webview(
    tab_id: Uuid,
    initial_url: &str,
    initial_zoom: f64,
    session: &NetworkSession,
    privacy: &PrivacySettings,
    shield: &ShieldManager,
    callbacks: WebViewCallbacks,
) -> WebView {
    let settings = Settings::new();
    settings.set_enable_developer_extras(true);
    settings.set_enable_smooth_scrolling(true);
    settings.set_enable_webrtc(!privacy.webrtc_protection);
    apply_session_privacy(session, privacy);
    settings.set_enable_media_stream(true);
    settings.set_enable_mediasource(true);
    settings.set_enable_encrypted_media(true);
    settings.set_enable_fullscreen(true);
    settings.set_enable_webgl(true);
    settings.set_enable_webaudio(true);
    settings.set_enable_back_forward_navigation_gestures(true);
    settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Always);

    let ucm = UserContentManager::new();
    let initial_host = normalized_host(initial_url);
    shield.attach(&ucm, initial_host.as_deref());

    let webview = WebView::builder()
        .network_session(session)
        .user_content_manager(&ucm)
        .settings(&settings)
        .build();
    webview.set_hexpand(true);
    webview.set_vexpand(true);
    if (initial_zoom - 1.0).abs() > f64::EPSILON {
        webview.set_zoom_level(initial_zoom);
    }

    {
        let cb = callbacks.on_favicon_changed.clone();
        webview.connect_favicon_notify(move |wv| {
            cb(tab_id, wv.favicon());
        });
    }

    // Title updates
    {
        let cb = callbacks.on_title_changed.clone();
        webview.connect_title_notify(move |wv| {
            if let Some(title) = wv.title() {
                let text = title.to_string();
                if !text.trim().is_empty() {
                    cb(tab_id, text);
                }
            }
        });
    }

    // URI updates
    {
        let cb = callbacks.on_uri_changed.clone();
        webview.connect_uri_notify(move |wv| {
            if let Some(uri) = wv.uri() {
                cb(tab_id, uri.to_string());
            }
        });
    }

    // Loading state
    {
        let cb = callbacks.on_loading_changed.clone();
        webview.connect_is_loading_notify(move |wv| {
            cb(tab_id, wv.is_loading());
        });
    }

    // Load lifecycle (refresh title/URI/nav state on commit & finish)
    {
        let cb_loading = callbacks.on_loading_changed.clone();
        let cb_uri = callbacks.on_uri_changed.clone();
        let cb_finished = callbacks.on_load_finished.clone();
        webview.connect_load_changed(move |wv, event| {
            if matches!(event, LoadEvent::Committed | LoadEvent::Finished) {
                if let Some(uri) = wv.uri() {
                    cb_uri(tab_id, uri.to_string());
                }
            }
            if event == LoadEvent::Finished {
                cb_loading(tab_id, false);
                let uri = wv.uri().map(|uri| uri.to_string()).unwrap_or_default();
                let title = wv
                    .title()
                    .map(|title| title.to_string())
                    .unwrap_or_default();
                cb_finished(tab_id, uri, title);
            }
        });
    }

    // Load progress
    {
        let cb = callbacks.on_progress_changed.clone();
        webview.connect_estimated_load_progress_notify(move |wv| {
            cb(tab_id, wv.estimated_load_progress());
        });
    }

    // Policy decisions: tune Shield per target host before navigation starts,
    // and route target="_blank" new-window actions into Pane tabs.
    {
        let shield_clone = shield.clone();
        let ucm_clone = ucm.clone();
        let cb_new_tab = callbacks.on_open_new_tab.clone();
        webview.connect_decide_policy(move |_wv, decision, decision_type| match decision_type {
            PolicyDecisionType::NavigationAction => {
                if let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() {
                    if let Some(action) = nav.navigation_action() {
                        if let Some(uri) = action.request().and_then(|req| req.uri()) {
                            let host = normalized_host(uri.as_str());
                            shield_clone.tune(&ucm_clone, host.as_deref());
                        }
                    }
                }
                false
            }
            PolicyDecisionType::NewWindowAction => {
                if let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() {
                    if let Some(action) = nav.navigation_action() {
                        if let Some(uri) = action.request().and_then(|req| req.uri()) {
                            cb_new_tab(uri.to_string());
                            decision.ignore();
                            return true;
                        }
                    }
                }
                false
            }
            _ => false,
        });
    }

    // Window.open / target="_blank" fallback via `create` signal
    {
        let cb_new_tab = callbacks.on_open_new_tab;
        webview.connect_create(move |_wv, action| {
            if let Some(uri) = action.request().and_then(|req| req.uri()) {
                cb_new_tab(uri.to_string());
            }
            None
        });
    }

    if !initial_url.is_empty() {
        webview.load_uri(initial_url);
    }

    webview
}
