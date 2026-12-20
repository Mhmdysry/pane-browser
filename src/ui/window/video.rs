//! Keep the original media element and its WebKit session alive in a transient
//! window. Moving the view preserves streams, playback position and authentication.
use super::*;

const FLOAT_VIDEO: &str = include_str!("float_video.js");
const RETURN_VIDEO: &str = "globalThis.__paneReturnVideo?.(); true;";

pub(super) struct FloatingVideo {
    pub(super) tab: Uuid,
    window: gtk4::Window,
    view: WebView,
}

fn reset_video(view: &WebView) {
    view.evaluate_javascript(
        RETURN_VIDEO,
        Some("pane-video"),
        None,
        gtk4::gio::Cancellable::NONE,
        |_| {},
    );
}

impl BrowserController {
    pub(super) fn picture_in_picture(&self) {
        if self.floating.borrow().is_some() {
            self.return_video(true);
            return;
        }
        let Some(view) = self.active_webview() else {
            self.notice("Open a video to use Picture in Picture.");
            return;
        };
        let Some(tab) = self.inner.borrow().tabs.active_id() else {
            return;
        };
        if self.inner.borrow().splits.split_for_tab(tab).is_some() {
            self.notice("Separate this tab from Split View to float its video.");
            return;
        }
        let weak = self.self_weak.clone();
        let original = view.downgrade();
        view.evaluate_javascript(
            FLOAT_VIDEO,
            Some("pane-video"),
            None,
            gtk4::gio::Cancellable::NONE,
            move |result| {
                let (Some(ctrl), Some(view)) = (weak.upgrade(), original.upgrade()) else {
                    return;
                };
                if !result.is_ok_and(|v| v.to_boolean()) {
                    ctrl.notice("No playable video was found in the main page.");
                    return;
                }
                if ctrl.floating.borrow().is_some() {
                    return;
                }
                if ctrl.inner.borrow().tabs.active_id() != Some(tab)
                    || ctrl.active_webview().as_ref() != Some(&view)
                {
                    reset_video(&view);
                    return;
                }
                ctrl.float_video(tab, view);
            },
        );
    }

    fn float_video(&self, tab: Uuid, view: WebView) {
        let window = gtk4::Window::builder()
            .title("Picture in Picture")
            .transient_for(&self.window)
            .destroy_with_parent(true)
            .default_width(520)
            .default_height(304)
            .build();
        let header = HeaderBar::new();
        let restore = self.tool_button("Return to tab", |c| c.return_video(true));
        header.pack_start(&restore);
        let host = view
            .uri()
            .as_deref()
            .and_then(normalized_host)
            .unwrap_or_default();
        header.set_title_widget(Some(&Self::one_line(&host)));
        window.set_titlebar(Some(&header));
        self.detach_and_remove_webview(tab, view.clone());
        if let Some(manager) = view.user_content_manager() {
            self.inner
                .borrow_mut()
                .user_content_managers
                .insert(tab, manager);
        }
        let placeholder = GtkBox::new(Orientation::Vertical, 12);
        placeholder.set_valign(Align::Center);
        placeholder.set_halign(Align::Center);
        placeholder.append(&Label::new(Some("Video is playing in Picture in Picture")));
        placeholder.append(&self.tool_button("Return video", |c| c.return_video(true)));
        self.stage
            .show_single(tab, PaneContent::Internal(placeholder));
        window.set_child(Some(&view));
        let weak = self.self_weak.clone();
        window.connect_close_request(move |_| {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.return_video(false);
            }
            glib::Propagation::Proceed
        });
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        let weak = self.self_weak.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(c) = weak.upgrade() {
                    c.return_video(false);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        self.floating.replace(Some(FloatingVideo {
            tab,
            view,
            window: window.clone(),
        }));
        window.present();
    }

    pub(super) fn is_floating(&self, id: Uuid) -> bool {
        self.floating.borrow().as_ref().is_some_and(|p| p.tab == id)
    }

    pub(super) fn unfloat(&self) -> Option<Uuid> {
        let floating = self.floating.take()?;
        floating.window.set_child(gtk4::Widget::NONE);
        reset_video(&floating.view);
        floating.window.destroy();
        if self.inner.borrow().webviews.contains_key(&floating.tab) {
            self.stage.register_webview(floating.tab, &floating.view);
            Some(floating.tab)
        } else {
            None
        }
    }

    pub(super) fn return_video(&self, focus: bool) {
        if let Some(tab) = self.unfloat() {
            if focus || self.inner.borrow().tabs.active_id() == Some(tab) {
                self.activate_tab(tab, true);
            }
        }
    }
}
