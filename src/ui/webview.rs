use std::fs;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use uuid::Uuid;
use webkit6::prelude::*;
use webkit6::{
    CookieAcceptPolicy, HardwareAccelerationPolicy, LoadEvent, NavigationPolicyDecision,
    NetworkSession, PolicyDecisionType, Settings, UserContentInjectedFrames, UserContentManager,
    UserScript, UserScriptInjectionTime, WebView,
};

use crate::core::address::normalized_host;
use crate::core::blocker::BlockReason;
use crate::core::ids::PERSONAL_SPACE_ID;
use crate::core::media_capture::{SniffedMediaPayload, MEDIA_CAPTURE_SCRIPT};
use crate::core::privacy::strip_tracking_params;
use crate::core::session::{cache_dir, data_dir};
use crate::core::settings::PrivacySettings;
use crate::core::userscripts::{ScriptRunAt, Userscript};
use crate::ui::curtain::CurtainManager;
use crate::ui::dusk::DuskManager;
use crate::ui::shield::ShieldManager;

pub type CheckBlockedSiteFn = Rc<dyn Fn(&str) -> Option<BlockReason>>;
pub type MediaCapturedFn = Rc<dyn Fn(Uuid, SniffedMediaPayload)>;
pub type AudioChangedFn = Rc<dyn Fn(Uuid, bool)>;
pub type GmMessageFn = Rc<dyn Fn(Uuid, String)>;

/// Callbacks bridging WebKitGTK page events back to the browser window controller.
pub struct WebViewCallbacks {
    pub on_title_changed: Rc<dyn Fn(Uuid, String)>,
    pub on_uri_changed: Rc<dyn Fn(Uuid, String)>,
    pub on_loading_changed: Rc<dyn Fn(Uuid, bool)>,
    pub on_progress_changed: Rc<dyn Fn(Uuid, f64)>,
    pub on_open_new_tab: Rc<dyn Fn(String)>,
    pub on_preview: Rc<dyn Fn(String)>,
    pub on_popup_blocked: Rc<dyn Fn(String)>,
    pub on_http_warning: Rc<dyn Fn(String)>,
    pub on_blocked_site: Rc<dyn Fn(String, BlockReason)>,
    pub check_blocked_site: CheckBlockedSiteFn,
    pub is_https_bypassed: Rc<dyn Fn(&str) -> bool>,
    pub is_strip_tracking: Rc<dyn Fn() -> bool>,
    pub is_https_only: Rc<dyn Fn() -> bool>,
    pub dusk: DuskManager,
    pub curtain: CurtainManager,
    pub on_load_finished: Rc<dyn Fn(Uuid, String, String)>,
    pub on_favicon_changed: Rc<dyn Fn(Uuid, Option<gdk::Texture>)>,
    pub on_audio_changed: AudioChangedFn,
    pub on_media_captured: MediaCapturedFn,
    pub on_gm_message: GmMessageFn,
    pub on_curtain_message: GmMessageFn,
    pub on_vault_capture: GmMessageFn,
    pub userscripts: Vec<Userscript>,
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
    if let Some(cookie_manager) = session.cookie_manager() {
        cookie_manager.set_accept_policy(if privacy.block_third_party_cookies {
            CookieAcceptPolicy::NoThirdParty
        } else {
            CookieAcceptPolicy::Always
        });
    }
}

pub fn add_privacy_signals(manager: &UserContentManager, privacy: &PrivacySettings) {
    let mut assignments = Vec::new();
    if privacy.global_privacy_control {
        assignments.push(
            "Object.defineProperty(navigator,'globalPrivacyControl',{configurable:true,get:()=>true});",
        );
    }
    if privacy.do_not_track {
        assignments.push(
            "Object.defineProperty(navigator,'doNotTrack',{configurable:true,get:()=>\"1\"});",
        );
    }
    if !assignments.is_empty() {
        let privacy_script = UserScript::new(
            &assignments.join(""),
            UserContentInjectedFrames::AllFrames,
            UserScriptInjectionTime::Start,
            &[],
            &[],
        );
        manager.add_script(&privacy_script);
    }
}

pub fn apply_user_content_scripts(
    manager: &UserContentManager,
    privacy: &PrivacySettings,
    userscripts: &[Userscript],
) {
    manager.remove_all_scripts();

    add_privacy_signals(manager, privacy);

    let media_script = UserScript::new(
        MEDIA_CAPTURE_SCRIPT,
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        &[],
        &[],
    );
    manager.add_script(&media_script);

    let vault_script = UserScript::new(
        VAULT_FORM_CAPTURE_SCRIPT,
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::End,
        &[],
        &[],
    );
    manager.add_script(&vault_script);

    for script in userscripts.iter().filter(|s| s.enabled) {
        let injection_time = match script.run_at {
            ScriptRunAt::DocumentStart => UserScriptInjectionTime::Start,
            ScriptRunAt::DocumentEnd | ScriptRunAt::DocumentIdle => UserScriptInjectionTime::End,
        };
        let wrapped = script.wrap_with_gm_bridge();
        let user_script = UserScript::new(
            &wrapped,
            UserContentInjectedFrames::TopFrame,
            injection_time,
            &[],
            &[],
        );
        manager.add_script(&user_script);
    }
}

/// Builds a lazily instantiated `webkit6::WebView` with modern web-app settings and Shield attached.
#[allow(clippy::too_many_arguments)]
pub fn build_webview(
    tab_id: Uuid,
    initial_url: &str,
    initial_zoom: f64,
    session: &NetworkSession,
    privacy: &PrivacySettings,
    shield: &ShieldManager,
    callbacks: WebViewCallbacks,
    resume: Option<webkit6::WebViewSessionState>,
) -> (WebView, UserContentManager) {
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
    apply_user_content_scripts(&ucm, privacy, &callbacks.userscripts);
    let _ = ucm.register_script_message_handler("paneMedia", None);
    {
        let cb_media = callbacks.on_media_captured.clone();
        ucm.connect_script_message_received(Some("paneMedia"), move |_ucm, val| {
            let raw = val.to_str();
            if let Ok(payload) = serde_json::from_str::<SniffedMediaPayload>(raw.as_str()) {
                cb_media(tab_id, payload);
            }
        });
    }
    let _ = ucm.register_script_message_handler("paneGm", None);
    {
        let cb_gm = callbacks.on_gm_message.clone();
        ucm.connect_script_message_received(Some("paneGm"), move |_ucm, val| {
            cb_gm(tab_id, val.to_str().to_string());
        });
    }
    let _ = ucm.register_script_message_handler("paneCurtain", None);
    {
        let cb_curtain = callbacks.on_curtain_message.clone();
        ucm.connect_script_message_received(Some("paneCurtain"), move |_ucm, val| {
            cb_curtain(tab_id, val.to_str().to_string());
        });
    }
    let _ = ucm.register_script_message_handler("paneVault", None);
    {
        let cb_vault = callbacks.on_vault_capture.clone();
        ucm.connect_script_message_received(Some("paneVault"), move |_ucm, val| {
            cb_vault(tab_id, val.to_str().to_string());
        });
    }

    let initial_host = normalized_host(initial_url);
    shield.attach(&ucm, initial_host.as_deref());

    let webview = WebView::builder()
        .network_session(session)
        .user_content_manager(&ucm)
        .settings(&settings)
        .build();
    let dusk = callbacks.dusk.clone();
    dusk.attach(&webview, &ucm, initial_url);
    let curtain = callbacks.curtain.clone();
    curtain.attach(&webview, &ucm, initial_url);
    webview.set_hexpand(true);
    webview.set_vexpand(true);
    if (initial_zoom - 1.0).abs() > f64::EPSILON {
        webview.set_zoom_level(initial_zoom);
    }

    {
        let cb = callbacks.on_audio_changed.clone();
        webview.connect_is_playing_audio_notify(move |wv| {
            cb(tab_id, wv.is_playing_audio());
        });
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
        let dusk_committed = dusk.clone();
        let curtain_committed = curtain.clone();
        webview.connect_load_changed(move |wv, event| {
            if matches!(event, LoadEvent::Committed | LoadEvent::Finished) {
                if let Some(uri) = wv.uri() {
                    let uri = uri.to_string();
                    if event == LoadEvent::Committed {
                        dusk_committed.refresh_for_webview(wv, &uri);
                        curtain_committed.refresh_for_webview(wv, &uri);
                    }
                    cb_uri(tab_id, uri);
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
        let preview = callbacks.on_preview.clone();
        let cb_http = callbacks.on_http_warning.clone();
        let cb_blocked = callbacks.on_blocked_site.clone();
        let check_blocked = callbacks.check_blocked_site.clone();
        let bypass_check = callbacks.is_https_bypassed.clone();
        let is_strip_tracking = callbacks.is_strip_tracking.clone();
        let is_https_only = callbacks.is_https_only.clone();
        webview.connect_decide_policy(move |wv, decision, decision_type| {
            if let Some(action) = decision
                .downcast_ref::<NavigationPolicyDecision>()
                .and_then(|d| d.navigation_action())
            {
                if action.is_user_gesture()
                    && action.modifiers() & gdk::ModifierType::ALT_MASK.bits() != 0
                    && action.navigation_type() == webkit6::NavigationType::LinkClicked
                {
                    if let Some(url) = action
                        .request()
                        .and_then(|r| r.uri())
                        .and_then(|s| crate::core::reading::web_address(&s))
                    {
                        decision.ignore();
                        let preview = preview.clone();
                        gtk4::glib::idle_add_local_once(move || preview(url));
                        return true;
                    }
                }
            }
            match decision_type {
                PolicyDecisionType::NavigationAction => {
                    if let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() {
                        if let Some(action) = nav.navigation_action() {
                            if let Some(uri) = action.request().and_then(|req| req.uri()) {
                                let uri = uri.to_string();
                                let host = normalized_host(&uri);
                                if let Some(host) = host.as_deref() {
                                    let block_reason = check_blocked(host);
                                    if let Some(reason) = block_reason {
                                        decision.ignore();
                                        cb_blocked(host.to_string(), reason);
                                        return true;
                                    }
                                }
                                if is_https_only()
                                    && uri.starts_with("http://")
                                    && host.as_deref().is_some_and(|host| !bypass_check(host))
                                {
                                    decision.ignore();
                                    cb_http(uri);
                                    return true;
                                }
                                if is_strip_tracking() {
                                    let clean_url = strip_tracking_params(&uri);
                                    if clean_url != uri {
                                        decision.ignore();
                                        wv.load_uri(&clean_url);
                                        return true;
                                    }
                                }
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
            }
        });
    }

    // Window.open / target="_blank" fallback via `create` signal
    {
        let cb_popup = callbacks.on_popup_blocked;
        webview.connect_create(move |_wv, action| {
            if let Some(uri) = action.request().and_then(|req| req.uri()) {
                cb_popup(uri.to_string());
            }
            None
        });
    }

    if let Some(session) = resume {
        webview.restore_session_state(&session);
        if let Some(item) = webview.back_forward_list().and_then(|l| l.current_item()) {
            webview.go_to_back_forward_list_item(&item);
        } else {
            webview.load_uri(initial_url);
        }
    } else if !initial_url.is_empty() {
        webview.load_uri(initial_url);
    }

    (webview, ucm)
}

const VAULT_FORM_CAPTURE_SCRIPT: &str = r#"(function(){
if (window.__paneVaultHooked) return;
window.__paneVaultHooked = true;
document.addEventListener('submit', function(ev) {
  try {
    if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
    const form = ev.target;
    if (!form || !form.querySelectorAll) return;
    const pw = form.querySelector('input[type="password"]');
    if (!pw || !pw.value) return;
    let user = '';
    const candidates = form.querySelectorAll('input[type="email"], input[type="text"], input[type="tel"], input[name*="user" i], input[name*="mail" i]');
    for (const el of candidates) {
      if (el.type === 'password' || el.type === 'hidden') continue;
      if (el.value && el.value.trim()) { user = el.value.trim(); break; }
    }
    if (!user) return;
    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.paneVault) {
      window.webkit.messageHandlers.paneVault.postMessage(JSON.stringify({
        origin: location.origin,
        username: user,
        password: pw.value
      }));
    }
  } catch(_) {}
}, true);
})();"#;

pub fn build_vault_fill_js(username: &str, password: &str) -> String {
    let user_json = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".to_string());
    let pass_json = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(){{
  const u = {user_json};
  const p = {pass_json};
  const pwInputs = Array.from(document.querySelectorAll('input[type="password"]'));
  let filled = 0;
  for (const pw of pwInputs) {{
    if (pw.offsetParent === null && !pw.form) continue;
    pw.focus();
    pw.value = p;
    pw.dispatchEvent(new Event('input', {{ bubbles: true }}));
    pw.dispatchEvent(new Event('change', {{ bubbles: true }}));
    filled++;
    const scope = pw.form || document;
    const users = scope.querySelectorAll('input[type="email"], input[type="text"], input[name*="user" i], input[name*="mail" i]');
    for (const el of users) {{
      if (el.type === 'hidden' || el.type === 'password') continue;
      el.focus();
      el.value = u;
      el.dispatchEvent(new Event('input', {{ bubbles: true }}));
      el.dispatchEvent(new Event('change', {{ bubbles: true }}));
      break;
    }}
  }}
  return filled > 0;
}})()"#
    )
}
