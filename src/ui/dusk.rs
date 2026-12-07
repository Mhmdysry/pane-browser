use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;
use webkit6::prelude::*;
use webkit6::{
    UserContentInjectedFrames, UserContentManager, UserStyleLevel, UserStyleSheet, WebView,
};

use crate::core::page_tools::{is_dusk_active_for_host, DUSK_USER_CSS};
use crate::core::settings::DuskSettings;

struct TrackedDuskTarget {
    webview: glib::WeakRef<WebView>,
    manager: UserContentManager,
    sheet: Option<UserStyleSheet>,
}

struct DuskInner {
    settings: DuskSettings,
    theme_is_dark: bool,
    tracked: Vec<TrackedDuskTarget>,
}

#[derive(Clone)]
pub struct DuskManager {
    inner: Rc<RefCell<DuskInner>>,
}

impl DuskManager {
    pub fn new(settings: DuskSettings, theme_is_dark: bool) -> Self {
        Self {
            inner: Rc::new(RefCell::new(DuskInner {
                settings,
                theme_is_dark,
                tracked: Vec::new(),
            })),
        }
    }

    pub fn is_effectively_enabled(&self) -> bool {
        let inner = self.inner.borrow();
        effective_enabled(&inner.settings, inner.theme_is_dark)
    }

    pub fn update_state(&self, settings: DuskSettings, theme_is_dark: bool) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.settings = settings;
            inner.theme_is_dark = theme_is_dark;
        }
        self.reconcile_all();
    }

    pub fn attach(&self, webview: &WebView, manager: &UserContentManager, initial_url: &str) {
        let weak = glib::WeakRef::new();
        weak.set(Some(webview));
        let mut inner = self.inner.borrow_mut();
        inner
            .tracked
            .retain(|entry| entry.webview.upgrade().is_some());
        let active = effective_enabled(&inner.settings, inner.theme_is_dark)
            && is_dusk_active_for_host(true, &inner.settings.excluded_hosts, initial_url);
        let sheet = if active {
            let s = build_dusk_stylesheet();
            manager.add_style_sheet(&s);
            Some(s)
        } else {
            None
        };
        inner.tracked.push(TrackedDuskTarget {
            webview: weak,
            manager: manager.clone(),
            sheet,
        });
    }

    pub fn refresh_for_webview(&self, webview: &WebView, url: &str) {
        let mut inner = self.inner.borrow_mut();
        let enabled = effective_enabled(&inner.settings, inner.theme_is_dark);
        let should_apply = is_dusk_active_for_host(enabled, &inner.settings.excluded_hosts, url);
        inner
            .tracked
            .retain(|entry| entry.webview.upgrade().is_some());
        for entry in &mut inner.tracked {
            if entry.webview.upgrade().as_ref() == Some(webview) {
                apply_target(entry, should_apply);
            }
        }
    }

    pub fn reconcile_all(&self) {
        let mut inner = self.inner.borrow_mut();
        let enabled = effective_enabled(&inner.settings, inner.theme_is_dark);
        let excluded = inner.settings.excluded_hosts.clone();
        inner
            .tracked
            .retain(|entry| entry.webview.upgrade().is_some());
        for entry in &mut inner.tracked {
            let url = entry
                .webview
                .upgrade()
                .and_then(|wv| wv.uri())
                .map(|u| u.to_string())
                .unwrap_or_default();
            let should_apply = is_dusk_active_for_host(enabled, &excluded, &url);
            apply_target(entry, should_apply);
        }
    }
}

fn effective_enabled(settings: &DuskSettings, theme_is_dark: bool) -> bool {
    settings.enabled || (settings.follow_theme && theme_is_dark)
}

fn build_dusk_stylesheet() -> UserStyleSheet {
    UserStyleSheet::new(
        DUSK_USER_CSS,
        UserContentInjectedFrames::AllFrames,
        UserStyleLevel::User,
        &[],
        &[],
    )
}

fn apply_target(target: &mut TrackedDuskTarget, should_apply: bool) {
    match (should_apply, target.sheet.is_some()) {
        (true, false) => {
            let sheet = build_dusk_stylesheet();
            target.manager.add_style_sheet(&sheet);
            target.sheet = Some(sheet);
        }
        (false, true) => {
            if let Some(sheet) = target.sheet.take() {
                target.manager.remove_style_sheet(&sheet);
            }
        }
        _ => {}
    }
}
