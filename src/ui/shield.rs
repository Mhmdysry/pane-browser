//! Native WebKitGTK content-blocker controller (`WebKitUserContentFilterStore`).
//!
//! Architecture mirrors Search's `Shield.swift`:
//! - Compiles rules once per SHA-256 rule-set hash into WebKit's native binary filter store.
//! - Queues early tabs until compilation/loading completes so they receive the filter immediately.
//! - Supports global enable/disable and per-host pause/resume cleanly per tab's `UserContentManager`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use webkit6::{UserContentFilter, UserContentFilterStore, UserContentManager};

use crate::core::session::cache_dir;
use crate::core::shield_rules::build_shield_rules_with_extra;

#[derive(Clone)]
pub struct ShieldManager {
    inner: Rc<RefCell<ShieldInner>>,
}

struct TrackedManager {
    ucm: glib::WeakRef<UserContentManager>,
    host: Option<String>,
    applied: bool,
}

struct ShieldInner {
    store: UserContentFilterStore,
    filter: Option<UserContentFilter>,
    preparing: bool,
    enabled: bool,
    paused_hosts: HashSet<String>,
    tracked: Vec<TrackedManager>,
    additional_rules_json: String,
}

impl ShieldManager {
    pub fn new(enabled: bool, paused_hosts: Vec<String>) -> Self {
        Self::new_with_additional_rules(enabled, paused_hosts, "[]".to_string())
    }

    pub fn new_with_additional_rules(
        enabled: bool,
        paused_hosts: Vec<String>,
        additional_rules_json: String,
    ) -> Self {
        let filter_dir = cache_dir().join("content-filters");
        let _ = fs::create_dir_all(&filter_dir);
        let store = UserContentFilterStore::new(&filter_dir.to_string_lossy());

        let inner = ShieldInner {
            store,
            filter: None,
            preparing: false,
            enabled,
            paused_hosts: paused_hosts.into_iter().collect(),
            tracked: Vec::new(),
            additional_rules_json,
        };

        let manager = Self {
            inner: Rc::new(RefCell::new(inner)),
        };
        manager.prepare();
        manager
    }

    /// Loads the cached compiled filter for the current rule hash, or compiles and saves it.
    pub fn prepare(&self) {
        let (store, extra_rules) = {
            let mut inner = self.inner.borrow_mut();
            if inner.filter.is_some() || inner.preparing {
                return;
            }
            inner.preparing = true;
            (inner.store.clone(), inner.additional_rules_json.clone())
        };
        let compiled_source = match build_shield_rules_with_extra(&extra_rules) {
            Ok(source) => source,
            Err(error) => {
                self.inner.borrow_mut().preparing = false;
                eprintln!("pane: invalid custom Shield rules: {error}");
                return;
            }
        };

        let identifier = compiled_source.identifier;
        let identifier_for_save = identifier.clone();
        let json = compiled_source.json;
        let this = self.clone();
        let store_for_save = store.clone();

        store.load(
            &identifier,
            None::<&gio::Cancellable>,
            move |result| match result {
                Ok(filter) => {
                    this.on_filter_ready(filter);
                }
                Err(_) => {
                    let bytes = glib::Bytes::from(json.as_bytes());
                    let this_save = this.clone();
                    store_for_save.save(
                        &identifier_for_save,
                        &bytes,
                        None::<&gio::Cancellable>,
                        move |save_result| match save_result {
                            Ok(filter) => this_save.on_filter_ready(filter),
                            Err(err) => {
                                let mut inner = this_save.inner.borrow_mut();
                                inner.preparing = false;
                                eprintln!("pane: shield filter compile failed: {err}");
                            }
                        },
                    );
                }
            },
        );
    }

    fn on_filter_ready(&self, filter: UserContentFilter) {
        let mut inner = self.inner.borrow_mut();
        inner.preparing = false;
        inner.filter = Some(filter);
        Self::sync_all_locked(&mut inner);
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.borrow().enabled
    }

    pub fn is_active_for(&self, host: Option<&str>) -> bool {
        let inner = self.inner.borrow();
        if !inner.enabled {
            return false;
        }
        host.is_none_or(|h| !inner.paused_hosts.contains(h))
    }

    pub fn paused_hosts(&self) -> Vec<String> {
        self.inner.borrow().paused_hosts.iter().cloned().collect()
    }

    pub fn set_additional_rules(&self, rules_json: String) {
        let changed = {
            let mut inner = self.inner.borrow_mut();
            if inner.additional_rules_json == rules_json {
                false
            } else {
                if let Some(filter) = inner.filter.take() {
                    for entry in &mut inner.tracked {
                        if let Some(manager) = entry.ucm.upgrade() {
                            if entry.applied {
                                manager.remove_filter(&filter);
                            }
                            entry.applied = false;
                        }
                    }
                }
                inner.additional_rules_json = rules_json;
                inner.preparing = false;
                true
            }
        };
        if changed {
            self.prepare();
        }
    }

    pub fn toggle_global(&self) -> bool {
        let mut inner = self.inner.borrow_mut();
        inner.enabled = !inner.enabled;
        let now_enabled = inner.enabled;
        Self::sync_all_locked(&mut inner);
        now_enabled
    }

    /// Toggles per-site Shield pause for `host`. Returns `true` if Shield is now active on `host`.
    pub fn toggle_host(&self, host: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        if !inner.paused_hosts.remove(host) {
            inner.paused_hosts.insert(host.to_string());
        }
        let active = inner.enabled && !inner.paused_hosts.contains(host);
        Self::sync_all_locked(&mut inner);
        active
    }

    /// Registers a `UserContentManager` with Shield and applies the filter if ready and active.
    pub fn attach(&self, ucm: &UserContentManager, host: Option<&str>) {
        let mut inner = self.inner.borrow_mut();
        Self::prune_dead_locked(&mut inner);

        let should_apply = inner.enabled && host.is_none_or(|h| !inner.paused_hosts.contains(h));
        let mut applied = false;
        if should_apply {
            if let Some(filter) = inner.filter.as_ref() {
                ucm.add_filter(filter);
                applied = true;
            }
        }

        let weak = glib::WeakRef::new();
        weak.set(Some(ucm));
        inner.tracked.push(TrackedManager {
            ucm: weak,
            host: host.map(ToOwned::to_owned),
            applied,
        });
    }

    /// Updates Shield state for a tab's `UserContentManager` just before navigating to `host`.
    pub fn tune(&self, ucm: &UserContentManager, host: Option<&str>) {
        let mut inner = self.inner.borrow_mut();
        Self::prune_dead_locked(&mut inner);

        let desired = inner.enabled && host.is_none_or(|h| !inner.paused_hosts.contains(h));
        let filter = inner.filter.clone();

        if let Some(entry) = inner
            .tracked
            .iter_mut()
            .find(|item| item.ucm.upgrade().as_ref() == Some(ucm))
        {
            entry.host = host.map(ToOwned::to_owned);
            if let Some(filter) = filter.as_ref() {
                if desired != entry.applied {
                    if desired {
                        ucm.add_filter(filter);
                    } else {
                        ucm.remove_filter(filter);
                    }
                    entry.applied = desired;
                }
            }
        }
    }

    fn sync_all_locked(inner: &mut ShieldInner) {
        Self::prune_dead_locked(inner);
        let Some(filter) = inner.filter.clone() else {
            return;
        };
        let enabled = inner.enabled;
        for entry in &mut inner.tracked {
            let Some(ucm) = entry.ucm.upgrade() else {
                continue;
            };
            let desired = enabled
                && entry
                    .host
                    .as_deref()
                    .is_none_or(|h| !inner.paused_hosts.contains(h));
            if desired != entry.applied {
                if desired {
                    ucm.add_filter(&filter);
                } else {
                    ucm.remove_filter(&filter);
                }
                entry.applied = desired;
            }
        }
    }

    fn prune_dead_locked(inner: &mut ShieldInner) {
        inner.tracked.retain(|entry| entry.ucm.upgrade().is_some());
    }
}
