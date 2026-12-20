use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, GestureClick, Orientation, Overlay, Paned, PropagationPhase, Stack,
    Widget,
};
use uuid::Uuid;
use webkit6::WebView as WebKitWebView;

use crate::core::splits::{SplitAxis, TabSplit};
use crate::ui::icons::icon_button;

pub enum PaneContent {
    WebView(WebKitWebView),
    NewTab(GtkBox),
    Internal(GtkBox),
}

pub struct SplitPaneSlot {
    pub tab_id: Uuid,
    pub content: PaneContent,
    pub is_focused: bool,
}

#[derive(Clone)]
pub struct SplitStage {
    inner: Rc<RefCell<SplitStageInner>>,
}

struct SplitStageInner {
    stage_box: GtkBox,
    parked_stack: Stack,
    mounted: Vec<(Uuid, GtkBox, Option<WebKitWebView>)>,
    cards_by_tab: std::collections::HashMap<Uuid, GtkBox>,
    current_split_id: Option<Uuid>,
    current_split_axis: Option<SplitAxis>,
}

impl Default for SplitStage {
    fn default() -> Self {
        Self::new()
    }
}

impl SplitStage {
    pub fn new() -> Self {
        let stage_box = GtkBox::new(Orientation::Vertical, 0);
        stage_box.add_css_class("pane-stage");
        stage_box.set_hexpand(true);
        stage_box.set_vexpand(true);
        stage_box.set_overflow(gtk4::Overflow::Hidden);

        let parked_stack = Stack::new();
        parked_stack.set_size_request(0, 0);
        parked_stack.set_halign(Align::Start);
        parked_stack.set_valign(Align::Start);
        parked_stack.set_opacity(0.0);
        parked_stack.set_can_target(false);

        Self {
            inner: Rc::new(RefCell::new(SplitStageInner {
                stage_box,
                parked_stack,
                mounted: Vec::new(),
                cards_by_tab: std::collections::HashMap::new(),
                current_split_id: None,
                current_split_axis: None,
            })),
        }
    }

    pub fn widget(&self) -> Overlay {
        let overlay = Overlay::new();
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        let (stage_box, parked_stack) = {
            let inner = self.inner.borrow();
            (inner.stage_box.clone(), inner.parked_stack.clone())
        };
        overlay.set_child(Some(&stage_box));
        overlay.add_overlay(&parked_stack);
        overlay.set_measure_overlay(&parked_stack, false);
        overlay.set_clip_overlay(&parked_stack, true);
        overlay
    }

    pub fn set_sidebar_visible(&self, visible: bool) {
        let stage_box = self.inner.borrow().stage_box.clone();
        if visible {
            stage_box.remove_css_class("sidebar-hidden");
        } else {
            stage_box.add_css_class("sidebar-hidden");
        }
    }

    pub fn register_webview(&self, tab_id: Uuid, webview: &WebKitWebView) {
        if webview.parent().is_some() {
            return;
        }
        let parked_stack = self.inner.borrow().parked_stack.clone();
        parked_stack.add_named(webview, Some(&tab_id.to_string()));
    }

    pub fn remove_webview(&self, tab_id: Uuid, webview: &WebKitWebView) {
        let mounted = self
            .inner
            .borrow()
            .mounted
            .iter()
            .any(|(mounted_id, _, _)| *mounted_id == tab_id);
        if mounted {
            self.unmount_all();
        }
        detach_from_parent(webview);
        let mut inner = self.inner.borrow_mut();
        inner.cards_by_tab.remove(&tab_id);
        inner
            .mounted
            .retain(|(mounted_id, _, _)| *mounted_id != tab_id);
    }

    pub fn remove_new_tab(&self, tab_id: Uuid, page: &GtkBox) {
        let mounted = self
            .inner
            .borrow()
            .mounted
            .iter()
            .any(|(mounted_id, _, _)| *mounted_id == tab_id);
        if mounted {
            self.unmount_all();
        }
        detach_from_parent(page);
        let mut inner = self.inner.borrow_mut();
        inner.cards_by_tab.remove(&tab_id);
        inner
            .mounted
            .retain(|(mounted_id, _, _)| *mounted_id != tab_id);
    }

    pub fn remove_internal(&self, tab_id: Uuid, page: &GtkBox) {
        let mounted = self
            .inner
            .borrow()
            .mounted
            .iter()
            .any(|(mounted_id, _, _)| *mounted_id == tab_id);
        if mounted {
            self.unmount_all();
        }
        detach_from_parent(page);
        let mut inner = self.inner.borrow_mut();
        inner.cards_by_tab.remove(&tab_id);
        inner
            .mounted
            .retain(|(mounted_id, _, _)| *mounted_id != tab_id);
    }

    pub fn show_single(&self, tab_id: Uuid, content: PaneContent) {
        self.unmount_all();
        let stage_box = {
            let inner = self.inner.borrow();
            inner.stage_box.clone()
        };
        let card = GtkBox::new(Orientation::Vertical, 0);
        card.add_css_class("pane-card");
        card.set_hexpand(true);
        card.set_vexpand(true);
        card.set_overflow(gtk4::Overflow::Hidden);
        let webview = match content {
            PaneContent::WebView(webview) => {
                detach_from_parent(&webview);
                card.append(&webview);
                Some(webview)
            }
            PaneContent::NewTab(page) => {
                detach_from_parent(&page);
                card.append(&page);
                None
            }
            PaneContent::Internal(page) => {
                detach_from_parent(&page);
                card.append(&page);
                None
            }
        };
        stage_box.remove_css_class("split");
        stage_box.append(&card);
        let mut inner = self.inner.borrow_mut();
        inner.cards_by_tab.insert(tab_id, card.clone());
        inner.mounted.push((tab_id, card, webview));
        inner.current_split_id = None;
        inner.current_split_axis = None;
    }

    pub fn show_split(
        &self,
        split: &TabSplit,
        panes: Vec<SplitPaneSlot>,
        on_focus: Rc<dyn Fn(Uuid)>,
        on_unsplit: Rc<dyn Fn(Uuid)>,
        on_close: Rc<dyn Fn(Uuid)>,
        on_resize: Rc<dyn Fn(Uuid, Vec<f64>)>,
    ) {
        if panes.len() < 2 {
            if let Some(pane) = panes.into_iter().next() {
                self.show_single(pane.tab_id, pane.content);
            } else {
                self.unmount_all();
            }
            return;
        }
        self.unmount_all();
        let stage_box = {
            let inner = self.inner.borrow();
            inner.stage_box.clone()
        };
        let mut cards = Vec::with_capacity(panes.len());
        let mut mounted = Vec::with_capacity(panes.len());
        let mut cards_by_tab = std::collections::HashMap::new();
        for pane in panes {
            let card = GtkBox::new(Orientation::Vertical, 0);
            card.add_css_class("pane-card");
            card.set_size_request(80, 80);
            card.set_hexpand(true);
            card.set_vexpand(true);
            card.set_overflow(gtk4::Overflow::Hidden);
            if pane.is_focused {
                card.add_css_class("focused");
            }

            let focus = GestureClick::new();
            focus.set_button(0);
            focus.set_propagation_phase(PropagationPhase::Capture);
            {
                let on_focus = on_focus.clone();
                let tab_id = pane.tab_id;
                focus.connect_pressed(move |_, _, _, _| on_focus(tab_id));
            }
            card.add_controller(focus);

            let overlay = Overlay::new();
            overlay.set_hexpand(true);
            overlay.set_vexpand(true);
            let webview = match pane.content {
                PaneContent::WebView(webview) => {
                    detach_from_parent(&webview);
                    overlay.set_child(Some(&webview));
                    Some(webview)
                }
                PaneContent::NewTab(page) => {
                    detach_from_parent(&page);
                    overlay.set_child(Some(&page));
                    None
                }
                PaneContent::Internal(page) => {
                    detach_from_parent(&page);
                    overlay.set_child(Some(&page));
                    None
                }
            };
            let actions = GtkBox::new(Orientation::Horizontal, 3);
            actions.set_halign(Align::End);
            actions.set_valign(Align::Start);
            actions.set_margin_top(6);
            actions.set_margin_end(6);
            actions.add_css_class("pane-mini-actions");
            let unsplit = icon_button("pane-unsplit-symbolic", "Pop out pane (Ctrl+Shift+U)");
            unsplit.add_css_class("flat");
            unsplit.add_css_class("pane-mini-action");
            {
                let on_unsplit = on_unsplit.clone();
                let tab_id = pane.tab_id;
                unsplit.connect_clicked(move |_| on_unsplit(tab_id));
            }
            let close = icon_button("pane-close-symbolic", "Close pane tab");
            close.add_css_class("flat");
            close.add_css_class("pane-mini-action");
            {
                let on_close = on_close.clone();
                let tab_id = pane.tab_id;
                close.connect_clicked(move |_| on_close(tab_id));
            }
            actions.append(&unsplit);
            actions.append(&close);
            overlay.add_overlay(&actions);
            card.append(&overlay);
            cards_by_tab.insert(pane.tab_id, card.clone());
            mounted.push((pane.tab_id, card.clone(), webview));
            cards.push(card);
        }

        let mut paneds = Vec::with_capacity(cards.len().saturating_sub(1));
        let orientation = match split.axis {
            SplitAxis::Horizontal => Orientation::Horizontal,
            SplitAxis::Vertical => Orientation::Vertical,
        };
        let tree = build_paned_tree(&cards, orientation, &mut paneds);
        stage_box.add_css_class("split");
        stage_box.append(&tree);
        self.inner.borrow_mut().mounted = mounted;
        self.inner.borrow_mut().cards_by_tab = cards_by_tab;
        self.inner.borrow_mut().current_split_id = Some(split.id);
        self.inner.borrow_mut().current_split_axis = Some(split.axis);

        if paneds.is_empty() {
            return;
        }
        let resize_paneds = Rc::new(
            paneds
                .iter()
                .map(|paned| paned.downgrade())
                .collect::<Vec<_>>(),
        );
        let paneds = Rc::new(paneds);
        let initializing = Rc::new(Cell::new(true));
        for paned in paneds.iter() {
            let paneds_for_resize = resize_paneds.clone();
            let initializing = initializing.clone();
            let on_resize = on_resize.clone();
            let split_id = split.id;
            let axis = split.axis;
            paned.connect_position_notify(move |_| {
                if initializing.get() {
                    return;
                }
                let Some(live_paneds) = paneds_for_resize
                    .iter()
                    .map(|paned| paned.upgrade())
                    .collect::<Option<Vec<_>>>()
                else {
                    return;
                };
                if let Some(sizes) = sizes_from_paneds(&live_paneds, axis) {
                    on_resize(split_id, sizes);
                }
            });
        }
        let split_sizes = split.sizes.clone();
        let axis = split.axis;
        let paneds_for_init = paneds.clone();
        let initializing_for_init = initializing.clone();
        glib::idle_add_local_once(move || {
            let total_extent = paneds_for_init
                .first()
                .map_or(0, |paned| axis_extent(paned, axis));
            if total_extent > 0 {
                let sep_total = 6 * paneds_for_init.len() as i32;
                let available = (total_extent - sep_total).max(1) as f64;
                let fallback = 1.0 / (paneds_for_init.len() + 1) as f64;
                for (index, paned) in paneds_for_init.iter().enumerate() {
                    let share = split_sizes.get(index).copied().unwrap_or(fallback);
                    paned.set_position((available * share.clamp(0.0, 1.0)).round() as i32);
                }
            }
            initializing_for_init.set(false);
        });
    }

    pub fn update_focus_ring(&self, focused_tab_id: Uuid) {
        let cards = self
            .inner
            .borrow()
            .cards_by_tab
            .iter()
            .map(|(tab_id, card)| (*tab_id, card.clone()))
            .collect::<Vec<_>>();
        for (tab_id, card) in cards {
            if tab_id == focused_tab_id {
                card.add_css_class("focused");
            } else {
                card.remove_css_class("focused");
            }
        }
    }

    pub fn is_showing_split(&self, split_id: Uuid) -> bool {
        self.inner.borrow().current_split_id == Some(split_id)
    }

    pub fn matches_split(&self, split: &TabSplit, pane_is_webview: &[bool]) -> bool {
        let inner = self.inner.borrow();
        inner.current_split_id == Some(split.id)
            && inner.current_split_axis == Some(split.axis)
            && inner
                .mounted
                .iter()
                .map(|(tab_id, _, _)| *tab_id)
                .eq(split.tabs.iter().copied())
            && inner.mounted.len() == pane_is_webview.len()
            && inner
                .mounted
                .iter()
                .zip(pane_is_webview)
                .all(|((_, _, webview), expected)| webview.is_some() == *expected)
    }

    fn unmount_all(&self) {
        let (stage_box, parked_stack, mounted) = {
            let mut inner = self.inner.borrow_mut();
            let mounted = std::mem::take(&mut inner.mounted);
            inner.cards_by_tab.clear();
            inner.current_split_id = None;
            inner.current_split_axis = None;
            (inner.stage_box.clone(), inner.parked_stack.clone(), mounted)
        };
        for (tab_id, card, webview) in mounted {
            if let Some(webview) = webview {
                detach_from_parent(&webview);
                if webview.parent().is_none() {
                    parked_stack.add_named(&webview, Some(&tab_id.to_string()));
                }
            }
            if let Some(child) = card.first_child() {
                if let Ok(overlay) = child.clone().downcast::<Overlay>() {
                    overlay.set_child(None::<&Widget>);
                } else {
                    card.remove(&child);
                }
            }
        }
        while let Some(child) = stage_box.first_child() {
            stage_box.remove(&child);
        }
    }
}

fn build_paned_tree(cards: &[GtkBox], orientation: Orientation, paneds: &mut Vec<Paned>) -> Widget {
    if cards.len() == 1 {
        return cards[0].clone().upcast();
    }
    let paned = Paned::new(orientation);
    paned.add_css_class("pane-paned");
    paned.set_hexpand(true);
    paned.set_vexpand(true);
    paned.set_resize_start_child(true);
    paned.set_resize_end_child(true);
    paned.set_shrink_start_child(true);
    paned.set_shrink_end_child(true);
    paned.set_start_child(Some(&cards[0]));
    paneds.push(paned.clone());
    let rest = build_paned_tree(&cards[1..], orientation, paneds);
    paned.set_end_child(Some(&rest));
    paned.upcast()
}

fn sizes_from_paneds(paneds: &[Paned], axis: SplitAxis) -> Option<Vec<f64>> {
    let total_extent = paneds.first().map_or(0, |paned| axis_extent(paned, axis));
    if total_extent <= 0 {
        return None;
    }
    let sep_total = 6 * paneds.len() as i32;
    let available = (total_extent - sep_total).max(1) as f64;
    let mut sizes = Vec::with_capacity(paneds.len() + 1);
    let mut sum = 0.0;
    for paned in paneds {
        let share = (paned.position().max(0) as f64 / available).clamp(0.05, 0.9);
        sizes.push(share);
        sum += share;
    }
    sizes.push((1.0 - sum).max(0.05));
    Some(TabSplit::clamp_sizes(&sizes))
}

fn axis_extent(paned: &Paned, axis: SplitAxis) -> i32 {
    match axis {
        SplitAxis::Horizontal => paned.width(),
        SplitAxis::Vertical => paned.height(),
    }
}

fn detach_from_parent(widget: &impl IsA<Widget>) {
    let Some(parent) = widget.parent() else {
        return;
    };
    if let Ok(container) = parent.clone().downcast::<GtkBox>() {
        container.remove(widget);
    } else if let Ok(overlay) = parent.clone().downcast::<Overlay>() {
        overlay.set_child(None::<&Widget>);
    } else if let Ok(stack) = parent.clone().downcast::<Stack>() {
        stack.remove(widget);
    }
}
