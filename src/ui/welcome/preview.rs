use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Label, Orientation};

use crate::core::settings::{Settings, SidebarSide};

pub struct MiniPreview {
    pub root: GtkBox,
    frame: GtkBox,
    sidebar: GtkBox,
    stage: GtkBox,
}

impl MiniPreview {
    pub fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 12);
        root.add_css_class("pane-welcome-section");
        root.set_valign(Align::Center);
        root.append(&Label::new(Some("Your Pane, your way")));
        let frame = GtkBox::new(Orientation::Horizontal, 0);
        frame.add_css_class("pane-theme-preview-window");
        frame.set_hexpand(true);
        let sidebar = GtkBox::new(Orientation::Vertical, 4);
        sidebar.add_css_class("pane-theme-preview-sidebar");
        sidebar.append(&Label::new(Some("⌂")));
        sidebar.append(&Label::new(Some("Pane")));
        let stage = GtkBox::new(Orientation::Vertical, 8);
        stage.add_css_class("pane-theme-preview-stage");
        stage.set_hexpand(true);
        stage.set_vexpand(true);
        let card = GtkBox::new(Orientation::Vertical, 0);
        card.add_css_class("pane-theme-preview-card");
        card.add_css_class("pane-card");
        card.append(&Label::new(Some("A calm space for the web")));
        stage.append(&card);
        root.append(&frame);
        Self {
            root,
            frame,
            sidebar,
            stage,
        }
    }

    pub fn refresh(&self, settings: &Settings) {
        while let Some(child) = self.frame.first_child() {
            self.frame.remove(&child);
        }
        if settings.sidebar_side == SidebarSide::Left {
            self.frame.append(&self.sidebar);
            self.frame.append(&self.stage);
        } else {
            self.frame.append(&self.stage);
            self.frame.append(&self.sidebar);
        }
        self.root.set_tooltip_text(Some(&format!(
            "{} sidebar · {:?} theme",
            match settings.sidebar_side {
                SidebarSide::Left => "Left",
                SidebarSide::Right => "Right",
            },
            settings.theme.mode
        )));
    }
}
