use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Label, Orientation};

use crate::core::settings::{NewTabLayout, Settings, SidebarSide};
use crate::core::theme_model::{accent_by_id, SurfaceIntensity, ThemeMode};
use crate::ui::icons::icon_image;

pub struct MiniPreview {
    pub root: GtkBox,
    header: GtkBox,
    url_label: Label,
    body: GtkBox,
    sidebar: GtkBox,
    stage: GtkBox,
    tiles_row: GtkBox,
    summary_label: Label,
}

impl MiniPreview {
    pub fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 16);
        root.add_css_class("pane-welcome-preview-card");
        root.set_valign(Align::Center);
        root.set_halign(Align::Fill);

        let brand = GtkBox::new(Orientation::Horizontal, 10);
        brand.set_halign(Align::Center);
        brand.append(&icon_image("app.pane.Browser", 36));
        let heading = Label::new(Some("Pane"));
        heading.add_css_class("pane-welcome-title");
        brand.append(&heading);
        root.append(&brand);

        let frame = GtkBox::new(Orientation::Vertical, 0);
        frame.add_css_class("pane-theme-preview-window");
        frame.set_hexpand(true);
        frame.set_overflow(gtk4::Overflow::Hidden);

        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.add_css_class("pane-theme-preview-header");
        let dots = GtkBox::new(Orientation::Horizontal, 4);
        dots.set_valign(Align::Center);
        for _ in 0..3 {
            let dot = GtkBox::new(Orientation::Horizontal, 0);
            dot.add_css_class("pane-preview-win-dot");
            dots.append(&dot);
        }
        let url_pill = GtkBox::new(Orientation::Horizontal, 4);
        url_pill.add_css_class("pane-preview-url-pill");
        url_pill.set_hexpand(true);
        url_pill.set_halign(Align::Center);
        url_pill.append(&icon_image("pane-lock-symbolic", 10));
        let url_label = Label::new(Some("Search or enter website"));
        url_label.add_css_class("pane-preview-url-text");
        url_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        url_pill.append(&url_label);
        header.append(&dots);
        header.append(&url_pill);
        frame.append(&header);

        let body = GtkBox::new(Orientation::Horizontal, 0);
        body.set_hexpand(true);
        body.set_vexpand(true);

        let sidebar = GtkBox::new(Orientation::Vertical, 6);
        sidebar.add_css_class("pane-theme-preview-sidebar");
        let space_row = GtkBox::new(Orientation::Horizontal, 6);
        space_row.append(&icon_image("pane-space-home-symbolic", 12));
        let space_lbl = Label::new(Some("Personal"));
        space_lbl.add_css_class("pane-preview-tab-text");
        space_row.append(&space_lbl);
        sidebar.append(&space_row);

        let tab_active = GtkBox::new(Orientation::Horizontal, 6);
        tab_active.add_css_class("pane-preview-tab");
        tab_active.add_css_class("active");
        tab_active.append(&icon_image("pane-page-symbolic", 11));
        let tab_lbl = Label::new(Some("New Tab"));
        tab_lbl.add_css_class("pane-preview-tab-text");
        tab_active.append(&tab_lbl);
        sidebar.append(&tab_active);

        let tab_idle = GtkBox::new(Orientation::Horizontal, 6);
        tab_idle.add_css_class("pane-preview-tab");
        tab_idle.append(&icon_image("pane-globe-symbolic", 11));
        let idle_lbl = Label::new(Some("Docs"));
        idle_lbl.add_css_class("pane-preview-tab-text");
        tab_idle.append(&idle_lbl);
        sidebar.append(&tab_idle);

        let stage = GtkBox::new(Orientation::Vertical, 0);
        stage.add_css_class("pane-theme-preview-stage");
        stage.set_hexpand(true);
        stage.set_vexpand(true);

        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class("pane-theme-preview-card");
        card.add_css_class("pane-card");
        card.set_hexpand(true);
        card.set_vexpand(true);
        card.set_valign(Align::Fill);

        let search_bar = GtkBox::new(Orientation::Horizontal, 6);
        search_bar.add_css_class("pane-preview-search-pill");
        search_bar.set_halign(Align::Center);
        search_bar.append(&icon_image("pane-search-symbolic", 11));
        let search_hint = Label::new(Some("Quiet browsing"));
        search_hint.add_css_class("pane-preview-url-text");
        search_bar.append(&search_hint);
        card.append(&search_bar);

        let tiles_row = GtkBox::new(Orientation::Horizontal, 6);
        tiles_row.set_halign(Align::Center);
        for _ in 0..3 {
            let tile = GtkBox::new(Orientation::Vertical, 0);
            tile.add_css_class("pane-preview-tile");
            tiles_row.append(&tile);
        }
        card.append(&tiles_row);

        stage.append(&card);
        frame.append(&body);
        root.append(&frame);

        let summary_label = Label::new(None);
        summary_label.add_css_class("pane-welcome-caption");
        summary_label.set_halign(Align::Center);
        root.append(&summary_label);

        Self {
            root,
            header,
            url_label,
            body,
            sidebar,
            stage,
            tiles_row,
            summary_label,
        }
    }

    pub fn refresh(&self, settings: &Settings) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        if settings.sidebar_side == SidebarSide::Left {
            self.body.append(&self.sidebar);
            self.body.append(&self.stage);
        } else {
            self.body.append(&self.stage);
            self.body.append(&self.sidebar);
        }
        if settings.toolbar.compact_header {
            self.header.add_css_class("compact");
        } else {
            self.header.remove_css_class("compact");
        }
        self.tiles_row
            .set_visible(settings.new_tab.layout != NewTabLayout::Minimal);
        self.url_label.set_text(&format!(
            "Search {} or enter site",
            settings.search_engine.display_name()
        ));
        let mode = match settings.theme.mode {
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        };
        let intensity = match settings.theme.surface_intensity {
            SurfaceIntensity::NoTint => "No Tint",
            SurfaceIntensity::SoftTint => "Soft Tint",
            SurfaceIntensity::StrongTint => "Strong Tint",
            SurfaceIntensity::PureOled => "Pure OLED",
        };
        let accent_name = accent_by_id(&settings.theme.accent_id).name;
        let side = match settings.sidebar_side {
            SidebarSide::Left => "Left sidebar",
            SidebarSide::Right => "Right sidebar",
        };
        self.summary_label
            .set_text(&format!("{mode} · {accent_name} · {intensity} · {side}"));
    }
}
