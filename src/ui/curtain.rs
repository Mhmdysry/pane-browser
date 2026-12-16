use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;
use webkit6::prelude::*;
use webkit6::{
    UserContentInjectedFrames, UserContentManager, UserStyleLevel, UserStyleSheet, WebView,
};

use crate::core::curtain::CurtainStore;

struct TrackedCurtainTarget {
    webview: glib::WeakRef<WebView>,
    manager: UserContentManager,
    sheet: Option<UserStyleSheet>,
}

struct CurtainInner {
    store: CurtainStore,
    tracked: Vec<TrackedCurtainTarget>,
}

#[derive(Clone)]
pub struct CurtainManager {
    inner: Rc<RefCell<CurtainInner>>,
}

impl CurtainManager {
    pub fn new(store: CurtainStore) -> Self {
        Self {
            inner: Rc::new(RefCell::new(CurtainInner {
                store,
                tracked: Vec::new(),
            })),
        }
    }

    pub fn store_snapshot(&self) -> CurtainStore {
        self.inner.borrow().store.clone()
    }

    pub fn update_store(&self, store: CurtainStore) {
        {
            self.inner.borrow_mut().store = store;
        }
        self.reconcile_all();
    }

    pub fn rule_count_for_url(&self, url: &str) -> usize {
        self.inner.borrow().store.rules_for_host(url).len()
    }

    pub fn add_rule(&self, url: &str, selector: &str) -> bool {
        let added = {
            let mut inner = self.inner.borrow_mut();
            let ok = inner.store.add_rule(url, selector);
            if ok {
                let _ = inner.store.save(&CurtainStore::store_path());
            }
            ok
        };
        if added {
            self.reconcile_all();
        }
        added
    }

    pub fn undo_last(&self, url: &str) -> bool {
        let removed = {
            let mut inner = self.inner.borrow_mut();
            let popped = inner.store.undo_last(url).is_some();
            if popped {
                let _ = inner.store.save(&CurtainStore::store_path());
            }
            popped
        };
        if removed {
            self.reconcile_all();
        }
        removed
    }

    pub fn clear_host(&self, url_or_host: &str) -> bool {
        let cleared = {
            let mut inner = self.inner.borrow_mut();
            let ok = inner.store.clear_host(url_or_host);
            if ok {
                let _ = inner.store.save(&CurtainStore::store_path());
            }
            ok
        };
        if cleared {
            self.reconcile_all();
        }
        cleared
    }

    pub fn attach(&self, webview: &WebView, manager: &UserContentManager, initial_url: &str) {
        let weak = glib::WeakRef::new();
        weak.set(Some(webview));
        let mut inner = self.inner.borrow_mut();
        inner
            .tracked
            .retain(|entry| entry.webview.upgrade().is_some());
        let sheet = inner
            .store
            .build_css_for_url(initial_url)
            .map(|css| apply_new_sheet(manager, &css));
        inner.tracked.push(TrackedCurtainTarget {
            webview: weak,
            manager: manager.clone(),
            sheet,
        });
    }

    pub fn refresh_for_webview(&self, webview: &WebView, url: &str) {
        let mut inner = self.inner.borrow_mut();
        let css = inner.store.build_css_for_url(url);
        inner
            .tracked
            .retain(|entry| entry.webview.upgrade().is_some());
        for entry in &mut inner.tracked {
            if entry.webview.upgrade().as_ref() == Some(webview) {
                replace_target_sheet(entry, css.as_deref());
            }
        }
    }

    pub fn reconcile_all(&self) {
        let mut inner = self.inner.borrow_mut();
        let store = inner.store.clone();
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
            let css = store.build_css_for_url(&url);
            replace_target_sheet(entry, css.as_deref());
        }
    }
}

fn apply_new_sheet(manager: &UserContentManager, css: &str) -> UserStyleSheet {
    let sheet = UserStyleSheet::new(
        css,
        UserContentInjectedFrames::AllFrames,
        UserStyleLevel::User,
        &[],
        &[],
    );
    manager.add_style_sheet(&sheet);
    sheet
}

fn replace_target_sheet(target: &mut TrackedCurtainTarget, css: Option<&str>) {
    if let Some(prev) = target.sheet.take() {
        target.manager.remove_style_sheet(&prev);
    }
    if let Some(css) = css {
        target.sheet = Some(apply_new_sheet(&target.manager, css));
    }
}
