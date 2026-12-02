use gtk4::prelude::*;
use gtk4::{gdk, CssProvider};

use crate::core::spaces::SpaceAccent;

#[derive(Clone)]
pub struct SpaceThemeProvider {
    provider: CssProvider,
}

impl SpaceThemeProvider {
    pub fn new() -> Self {
        let provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }
        Self { provider }
    }

    pub fn apply(&self, accent: SpaceAccent, dark: bool) {
        let css = format!(
            "@define-color pane_space_wash {};\n@define-color pane_space_ring {};\n@define-color pane_space_swatch {};\n{}",
            accent.wash_rgba(dark),
            accent.ring_rgba(),
            accent.swatch_css(),
            include_str!("style.css")
        );
        self.provider.load_from_string(&css);
    }
}

pub fn is_dark_theme() -> bool {
    let Some(settings) = gtk4::Settings::default() else {
        return true;
    };
    if settings.is_gtk_application_prefer_dark_theme() {
        return true;
    }
    settings.gtk_theme_name().is_some_and(|name| {
        let lower = name.to_ascii_lowercase();
        lower.contains("dark") || lower.contains("night")
    })
}
