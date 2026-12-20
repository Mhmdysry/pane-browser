use super::*;
use crate::core::processes::Sampler;
use crate::ui::sidebar::TabAction;
use std::time::Instant;

fn matches_exception(host: &str, rules: &[String]) -> bool {
    rules
        .iter()
        .any(|r| host == r || host.strip_suffix(r).is_some_and(|p| p.ends_with('.')))
}

impl BrowserController {
    fn group(&self, id: Uuid) -> Vec<Uuid> {
        let state = self.inner.borrow();
        if state.marked.contains(&id) {
            state
                .tabs
                .regular_tabs_in_space(state.active_space_id)
                .iter()
                .filter(|t| state.marked.contains(&t.id))
                .map(|t| t.id)
                .collect()
        } else {
            vec![id]
        }
    }

    pub(super) fn duplicate_tabs(&self, id: Uuid) {
        let ids = self.group(id);
        let copies = {
            let mut state = self.inner.borrow_mut();
            let space = state.active_space_id;
            state.tabs.duplicate(&ids, space)
        };
        if let Some(&first) = copies.first() {
            self.activate_tab(first, true);
        }
    }

    pub(super) fn tab_action(&self, action: TabAction) {
        match action {
            TabAction::Mark(id, range) => {
                let mut state = self.inner.borrow_mut();
                if range {
                    let ids: Vec<_> = state
                        .tabs
                        .regular_tabs_in_space(state.active_space_id)
                        .iter()
                        .map(|t| t.id)
                        .collect();
                    let anchor = state.mark_anchor.or_else(|| state.tabs.active_id());
                    let from = ids.iter().position(|t| Some(*t) == anchor);
                    if let Some(to) = ids.iter().position(|t| *t == id) {
                        let from = from.unwrap_or(to);
                        state.marked = ids[from.min(to)..=from.max(to)].iter().copied().collect();
                    }
                } else {
                    if !state.marked.insert(id) {
                        state.marked.remove(&id);
                    }
                    state.mark_anchor = Some(id);
                }
                drop(state);
                self.rebuild_sidebar_rows();
            }
            TabAction::Reorder(source, target, after) => {
                let ids = self.group(source);
                let changed = self.inner.borrow_mut().tabs.reorder(&ids, target, after);
                if changed {
                    self.persist_session();
                    self.rebuild_sidebar_rows();
                }
            }
            TabAction::Duplicate(id) => self.duplicate_tabs(id),
            TabAction::CloseGroup(id) => {
                for tab in self.group(id) {
                    self.close_tab(tab);
                }
            }
            TabAction::Sleep(id) => {
                let group = self.group(id);
                if self
                    .inner
                    .borrow()
                    .tabs
                    .active_id()
                    .is_some_and(|a| group.contains(&a))
                {
                    self.notice(
                        "Active tabs stay awake. Switch to another tab to put this one to sleep.",
                    );
                }
                for tab in group {
                    self.try_sleep(tab, false);
                }
            }
        }
    }

    pub(super) fn toggle_keep_awake(&self) {
        let Some(host) = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|t| normalized_host(&t.url))
        else {
            self.notice("Open a website to choose a keep-awake exception.");
            return;
        };
        let exists = self
            .inner
            .borrow()
            .settings
            .tools
            .keep_awake
            .contains(&host);
        self.change_tools(|s| {
            if exists {
                s.keep_awake.retain(|h| h != &host);
            } else {
                s.keep_awake.push(host.clone());
            }
        });
        self.notice(&if exists {
            format!("Removed {host} from keep-awake sites.")
        } else {
            format!("{host} will stay awake.")
        });
    }

    pub(super) fn sleep_background(&self, automatic: bool) {
        let candidates = {
            let s = self.inner.borrow();
            if s.is_webapp || (automatic && s.settings.tools.sleep_minutes == 0) {
                return;
            }
            s.webviews
                .keys()
                .copied()
                .filter(|id| s.tabs.active_id() != Some(*id))
                .collect::<Vec<_>>()
        };
        for id in candidates {
            self.try_sleep(id, automatic);
        }
    }

    fn can_sleep(&self, id: Uuid, automatic: bool) -> Option<WebView> {
        let s = self.inner.borrow();
        let tab = s.tabs.get(id)?;
        let host = normalized_host(&tab.url)?;
        let webview = s.webviews.get(&id)?;
        let rules = &s.settings.tools;
        if self.is_floating(id)
            || s.tabs.active_id() == Some(id)
            || s.splits.split_for_tab(id).is_some()
            || tab.pin_id.is_some()
            || s.reader_tabs.contains(&id)
            || tab.is_loading
            || webview.is_loading()
            || webview.is_playing_audio()
            || [
                webview.camera_capture_state(),
                webview.microphone_capture_state(),
                webview.display_capture_state(),
            ]
            .iter()
            .any(|v| *v != webkit6::MediaCaptureState::None)
            || matches_exception(&host, &rules.keep_awake)
            || (automatic
                && (rules.sleep_minutes == 0
                    || s.last_active.get(&id).is_none_or(|t| {
                        t.elapsed() < Duration::from_secs(60 * u64::from(rules.sleep_minutes))
                    })))
        {
            return None;
        }
        Some(webview.clone())
    }

    fn try_sleep(&self, id: Uuid, automatic: bool) {
        let Some(view) = self.can_sleep(id, automatic) else {
            return;
        };
        let original = view.downgrade();
        let prior_uri = view.uri();
        let weak = self.self_weak.clone();
        // Do not discard edits in a background form or an active media stream.
        view.evaluate_javascript(r#"(() => {
          const fields = document.querySelectorAll('input, textarea, select, [contenteditable=true]');
          for(const f of fields) {
            if(f.isContentEditable) return false;
            if(f.type==='file') { if(f.files.length) return false; continue; }
            if(f.type==='checkbox' || f.type==='radio') { if(f.checked!==f.defaultChecked) return false; continue; }
            if(f.tagName==='SELECT') { if(Array.from(f.options).some(o=>o.selected!==o.defaultSelected)) return false; continue; }
            if(f.value!==f.defaultValue) return false;
          }
          return !Array.from(document.querySelectorAll('video,audio')).some(m=>!m.paused && !m.ended);
        })()"#,None,None,None::<&gtk4::gio::Cancellable>,move |result|{
            let Some(ctrl)=weak.upgrade() else{return;};
            let Some(current)=ctrl.can_sleep(id,automatic) else {return;};
            if Some(&current)!=original.upgrade().as_ref() || prior_uri!=current.uri(){return;}
            if !result.is_ok_and(|v|v.to_boolean()) {
                if !automatic {ctrl.notice("Kept a tab awake to protect edited content or playback.");}
                return;
            }
            let session=current.session_state();
            {
                let mut s=ctrl.inner.borrow_mut();
                s.webviews.remove(&id);
                s.sleeping.insert(id,session);
                s.captured_media.remove(&id);
                if let Some(t)=s.tabs.get_mut(id){t.is_built=false;t.is_playing_audio=false;}
            }
            ctrl.detach_and_remove_webview(id,current);
            ctrl.rebuild_sidebar_rows();
        });
    }

    pub(super) fn task_page(&self) -> GtkBox {
        let (root,body)=Self::tools_page("Task manager","Processes can serve multiple tabs. Memory shows resident size. CPU is measured per core every two seconds.");
        let metrics = GtkBox::new(Orientation::Vertical, 4);
        body.append(&metrics);
        let action = GtkBox::new(Orientation::Horizontal, 8);
        action.append(&self.tool_button("Sleep background tabs", |c| c.sleep_background(false)));
        action
            .append(&self.tool_button("Tab preferences", |c| c.open_settings_tab("pane://tools")));
        body.append(&action);
        let tabs = GtkBox::new(Orientation::Vertical, 4);
        body.append(&tabs);
        let weak = self.self_weak.clone();
        let metrics = metrics.downgrade();
        let tabs = tabs.downgrade();
        let mut monitor = Sampler::default();
        let mut old = Vec::new();
        let update = move || {
            let (Some(ctrl), Some(metrics), Some(tabs)) =
                (weak.upgrade(), metrics.upgrade(), tabs.upgrade())
            else {
                return glib::ControlFlow::Break;
            };
            if !metrics.is_mapped() {
                return glib::ControlFlow::Continue;
            }
            let tasks = monitor.sample();
            while let Some(child) = metrics.first_child() {
                metrics.remove(&child);
            }
            for task in tasks {
                let cpu = task
                    .cpu
                    .map_or_else(|| "Sampling…".into(), |n| format!("{n:.1}% CPU"));
                let row = Self::tool_row(&task.name, &format!("PID {}", task.pid));
                row.append(&Label::new(Some(&format!(
                    "{:.1} MiB   ·   {cpu}",
                    task.rss_kib as f64 / 1024.
                ))));
                metrics.append(&row);
            }
            let snapshot = {
                let inner = ctrl.inner.borrow();
                inner
                    .tabs
                    .tabs()
                    .iter()
                    .map(|t| {
                        let status = if inner.sleeping.contains_key(&t.id) {
                            "Sleeping"
                        } else if inner.webviews.contains_key(&t.id) {
                            "Live"
                        } else if t.url.is_empty() || InternalRoute::parse(&t.url).is_some() {
                            "Browser page"
                        } else {
                            "Unloaded"
                        };
                        (
                            t.id,
                            t.display_title().to_owned(),
                            status,
                            inner.tabs.active_id() == Some(t.id),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            if old != snapshot {
                while let Some(child) = tabs.first_child() {
                    tabs.remove(&child);
                }
                for (id, title, state, active) in &snapshot {
                    let id = *id;
                    let row = Self::tool_row(title, state);
                    if !active {
                        row.append(&ctrl.tool_button(
                            if *state == "Sleeping" {
                                "Wake"
                            } else {
                                "Switch"
                            },
                            move |c| c.activate_tab(id, true),
                        ));
                        if ctrl.can_sleep(id, false).is_some() {
                            row.append(&ctrl.tool_button("Sleep", move |c| c.try_sleep(id, false)));
                        }
                        row.append(&ctrl.tool_button("Close", move |c| c.close_tab(id)));
                    }
                    tabs.append(&row);
                }
                old = snapshot;
            }
            glib::ControlFlow::Continue
        };
        let update = Rc::new(RefCell::new(update));
        let first = update.clone();
        glib::idle_add_local_once(move || {
            let _ = (first.borrow_mut())();
        });
        glib::timeout_add_local(Duration::from_secs(2), move || (update.borrow_mut())());
        root
    }

    pub(super) fn mark_activity(state: &mut WindowInner, id: Uuid) {
        let now = Instant::now();
        if let Some(previous) = state.tabs.active_id() {
            state.last_active.insert(previous, now);
        }
        state.last_active.insert(id, now);
        state.marked.clear();
        state.mark_anchor = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn site_exceptions_match_only_label_boundaries() {
        let rules = vec!["example.com".into()];
        assert!(matches_exception("example.com", &rules));
        assert!(matches_exception("call.example.com", &rules));
        assert!(!matches_exception("notexample.com", &rules));
    }
}
