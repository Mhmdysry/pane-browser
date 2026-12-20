use std::time::Instant;

use gtk4::{gdk, glib, prelude::*, CssProvider};

use crate::core::theme_model::{resolve_palette_for_profile, ProfileThemeOverride, ThemeSettings};

#[derive(Clone)]
pub struct SpaceThemeProvider {
    _base_provider: CssProvider,
    token_provider: CssProvider,
    system_is_dark: bool,
}

impl SpaceThemeProvider {
    pub fn new() -> Self {
        let system_is_dark = is_dark_theme();
        let base_provider = CssProvider::new();
        base_provider.load_from_string(include_str!("style.css"));
        let token_provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &base_provider,
                gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
            );
            gtk4::style_context_add_provider_for_display(
                &display,
                &token_provider,
                gtk4::STYLE_PROVIDER_PRIORITY_USER + 2,
            );
        }
        Self {
            _base_provider: base_provider,
            token_provider,
            system_is_dark,
        }
    }

    pub fn apply_profile(&self, theme: &ThemeSettings, profile: ProfileThemeOverride) -> bool {
        let t0 = Instant::now();
        let palette = resolve_palette_for_profile(theme, profile, self.system_is_dark);
        if let Some(settings) = gtk4::Settings::default() {
            // GTK 4.20 introduced this setting. Keep compatibility with the
            // GTK 4.12 build target and with older installed runtimes.
            if let Some(property) = settings.find_property(COLOR_SCHEME) {
                let scheme = if palette.is_dark { "dark" } else { "light" };
                if let Some(value) = glib::EnumClass::with_type(property.value_type())
                    .and_then(|class| class.to_value_by_nick(scheme))
                {
                    if scheme_name(&settings).as_deref() != Some(scheme) {
                        settings.set_property_from_value(COLOR_SCHEME, &value);
                    }
                }
            } else if settings.is_gtk_application_prefer_dark_theme() != palette.is_dark {
                settings.set_gtk_application_prefer_dark_theme(palette.is_dark);
            }
        }
        let tokens = format!(
            "@define-color pane_fg {};\n@define-color pane_fg_muted {};\n@define-color pane_hover_bg {};\n@define-color pane_active_bg {};\n@define-color pane_window_bg {};\n@define-color pane_sidebar_bg {};\n@define-color pane_card_bg {};\n@define-color pane_card_border {};\n@define-color pane_control_border {};\n@define-color pane_space_wash {};\n@define-color pane_newtab_tint {};\n@define-color pane_space_ring {};\n@define-color pane_space_swatch {};\n@define-color pane_accent {};\n@define-color pane_accent_soft {};\n@define-color pane_accent_fg {};\n",
            palette.fg,
            palette.fg_muted,
            palette.hover_bg,
            palette.active_bg,
            palette.window_bg,
            palette.sidebar_bg,
            palette.card_bg,
            palette.card_border,
            palette.control_border,
            palette.space_wash,
            palette.newtab_tint,
            palette.accent_ring,
            palette.space_swatch,
            palette.accent,
            palette.accent_soft,
            palette.accent_fg,
        );
        self.token_provider.load_from_string(&tokens);
        if std::env::var_os("PANE_PERF_LOG").is_some() {
            eprintln!("pane-perf: theme_apply_us={}", t0.elapsed().as_micros());
        }
        palette.is_dark
    }
}

pub fn animations_enabled() -> bool {
    gtk4::Settings::default().is_none_or(|settings| settings.is_gtk_enable_animations())
}

const COLOR_SCHEME: &str = "gtk-interface-color-scheme";

fn scheme_name(settings: &gtk4::Settings) -> Option<String> {
    settings.find_property(COLOR_SCHEME)?;
    let value = settings.property_value(COLOR_SCHEME);
    let (_, scheme) = glib::EnumValue::from_value(&value)?;
    Some(scheme.nick().to_owned())
}

pub fn is_dark_theme() -> bool {
    let Some(settings) = gtk4::Settings::default() else {
        return true;
    };
    match scheme_name(&settings).as_deref() {
        Some("dark") => return true,
        Some("light") => return false,
        None if settings.is_gtk_application_prefer_dark_theme() => return true,
        _ => {}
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

pub fn color_dot(rgb: Option<(u8, u8, u8)>, size: i32) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::new();
    area.set_content_width(size);
    area.set_content_height(size);
    area.set_valign(gtk4::Align::Center);
    area.set_halign(gtk4::Align::Center);
    area.set_can_target(false);
    area.set_draw_func(move |_area, cr, w, h| {
        let cx = f64::from(w) * 0.5;
        let cy = f64::from(h) * 0.5;
        let radius = (cx.min(cy) - 0.5).max(1.0);
        if let Some((r, g, b)) = rgb {
            cr.set_source_rgb(
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
            );
            cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        } else {
            cr.set_source_rgba(0.62, 0.65, 0.72, 0.65);
            cr.set_line_width(1.2);
            cr.arc(cx, cy, (radius - 0.6).max(1.0), 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
        }
    });
    area
}

pub fn widget_center_in_window(
    widget: &impl gtk4::prelude::IsA<gtk4::Widget>,
) -> Option<(f64, f64)> {
    let root = widget.root()?;
    let root_widget = root.upcast::<gtk4::Widget>();
    let bounds = widget.compute_bounds(&root_widget)?;
    Some((
        f64::from(bounds.x()) + f64::from(bounds.width()) * 0.5,
        f64::from(bounds.y()) + f64::from(bounds.height()) * 0.5,
    ))
}
