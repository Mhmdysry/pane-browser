use gtk4::{gdk, CssProvider};

use crate::core::spaces::SpaceAccent;
use crate::core::theme_model::{resolve_palette, ThemeSettings};

#[derive(Clone)]
pub struct SpaceThemeProvider {
    provider: CssProvider,
    system_is_dark: bool,
}

impl SpaceThemeProvider {
    pub fn new() -> Self {
        let system_is_dark = is_dark_theme();
        let provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
            );
        }
        Self {
            provider,
            system_is_dark,
        }
    }

    pub fn apply(&self, theme: &ThemeSettings, accent: SpaceAccent) {
        let palette = resolve_palette(theme, accent, self.system_is_dark);
        if let Some(settings) = gtk4::Settings::default() {
            settings.set_gtk_application_prefer_dark_theme(palette.is_dark);
        }
        let css = format!(
            "@define-color pane_fg {};\n@define-color pane_fg_muted {};\n@define-color pane_hover_bg {};\n@define-color pane_active_bg {};\n@define-color pane_window_bg {};\n@define-color pane_sidebar_bg {};\n@define-color pane_card_bg {};\n@define-color pane_card_border {};\n@define-color pane_space_wash {};\n@define-color pane_space_ring {};\n@define-color pane_space_swatch {};\n@define-color pane_accent {};\n@define-color pane_accent_soft {};\n@define-color pane_accent_fg {};\n{}",
            palette.fg,
            palette.fg_muted,
            palette.hover_bg,
            palette.active_bg,
            palette.window_bg,
            palette.sidebar_bg,
            palette.card_bg,
            palette.card_border,
            palette.space_wash,
            palette.accent_ring,
            palette.space_swatch,
            palette.accent,
            palette.accent_soft,
            palette.accent_fg,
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

pub fn badge_tint_class(key: &str) -> &'static str {
    const TINTS: [&str; 6] = [
        "pane-tint-0",
        "pane-tint-1",
        "pane-tint-2",
        "pane-tint-3",
        "pane-tint-4",
        "pane-tint-5",
    ];
    let hash = key.bytes().fold(5381u32, |acc, byte| {
        acc.wrapping_mul(33).wrapping_add(u32::from(byte))
    });
    TINTS[(hash as usize) % TINTS.len()]
}
