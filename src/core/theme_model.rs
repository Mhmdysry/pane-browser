use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::spaces::{ProfileTintStrength, Space, SpaceAccent};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceIntensity {
    NoTint,
    #[default]
    SoftTint,
    StrongTint,
    PureOled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccentPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub rgb: (u8, u8, u8),
    pub curated: bool,
}

macro_rules! preset {
    ($id:literal, $name:literal, $description:literal, $rgb:expr, $curated:literal) => {
        AccentPreset {
            id: $id,
            name: $name,
            description: $description,
            rgb: $rgb,
            curated: $curated,
        }
    };
}

pub const ACCENT_PRESETS: &[AccentPreset] = &[
    preset!(
        "graphite",
        "Graphite",
        "Quiet charcoal",
        (92, 99, 110),
        false
    ),
    preset!("silver", "Silver", "Cool neutral", (126, 139, 151), false),
    preset!("sand", "Sand", "Warm neutral", (166, 139, 104), true),
    preset!("stone", "Stone", "Balanced gray", (132, 127, 119), false),
    preset!("slate", "Slate", "Blue-gray neutral", (100, 119, 139), true),
    preset!("blue", "Blue", "Clear everyday blue", (66, 133, 245), true),
    preset!("ocean", "Ocean", "Deep ocean blue", (38, 112, 190), false),
    preset!("sky", "Sky", "Bright open blue", (71, 166, 230), false),
    preset!(
        "navy",
        "Navy",
        "Anchored midnight blue",
        (49, 82, 151),
        false
    ),
    preset!("ice", "Ice", "Pale crisp blue", (95, 183, 210), false),
    preset!("cyan", "Cyan", "Vivid cyan", (0, 164, 190), true),
    preset!("teal", "Teal", "Measured blue-green", (30, 145, 145), true),
    preset!(
        "lagoon",
        "Lagoon",
        "Tropical blue-green",
        (28, 166, 171),
        false
    ),
    preset!(
        "glacier",
        "Glacier",
        "Cool pale teal",
        (89, 175, 177),
        false
    ),
    preset!(
        "deep-sea",
        "Deep Sea",
        "Dark marine teal",
        (30, 112, 130),
        false
    ),
    preset!("green", "Green", "Natural green", (51, 168, 115), true),
    preset!(
        "forest",
        "Forest",
        "Grounded forest green",
        (42, 127, 83),
        false
    ),
    preset!("mint", "Mint", "Fresh mint", (66, 181, 139), true),
    preset!("lime", "Lime", "Bright yellow-green", (126, 170, 53), false),
    preset!("sage", "Sage", "Soft muted green", (119, 153, 117), false),
    preset!(
        "emerald",
        "Emerald",
        "Rich jewel green",
        (18, 147, 105),
        false
    ),
    preset!("moss", "Moss", "Earthy green", (113, 139, 66), false),
    preset!("violet", "Violet", "Balanced violet", (138, 95, 205), false),
    preset!(
        "lavender",
        "Lavender",
        "Soft floral violet",
        (157, 125, 216),
        true
    ),
    preset!("indigo", "Indigo", "Deep blue-violet", (91, 91, 190), true),
    preset!("plum", "Plum", "Warm dark violet", (139, 77, 139), false),
    preset!(
        "orchid",
        "Orchid",
        "Bright floral purple",
        (183, 91, 180),
        false
    ),
    preset!(
        "amethyst",
        "Amethyst",
        "Clear gemstone purple",
        (133, 77, 181),
        false
    ),
    preset!(
        "periwinkle",
        "Periwinkle",
        "Blue-tinted violet",
        (119, 132, 215),
        false
    ),
    preset!("berry", "Berry", "Dark berry purple", (137, 65, 117), false),
    preset!("red", "Red", "Confident warm red", (212, 74, 74), true),
    preset!("rose", "Rose", "Soft rose", (211, 100, 126), true),
    preset!("coral", "Coral", "Sunlit coral", (224, 112, 91), true),
    preset!("crimson", "Crimson", "Deep red", (174, 47, 65), false),
    preset!("pink", "Pink", "Bright pink", (218, 91, 157), false),
    preset!("magenta", "Magenta", "Vivid magenta", (190, 62, 145), false),
    preset!(
        "watermelon",
        "Watermelon",
        "Fresh red-pink",
        (224, 90, 112),
        false
    ),
    preset!("blush", "Blush", "Muted pink", (191, 119, 137), false),
    preset!("orange", "Orange", "Warm orange", (224, 132, 45), true),
    preset!("amber", "Amber", "Golden amber", (211, 151, 43), true),
    preset!("gold", "Gold", "Bright golden accent", (192, 145, 42), true),
    preset!("peach", "Peach", "Soft orange-pink", (222, 150, 112), true),
    preset!("copper", "Copper", "Rich copper", (177, 101, 57), false),
    preset!(
        "tangerine",
        "Tangerine",
        "Vivid citrus orange",
        (226, 105, 37),
        false
    ),
    preset!("honey", "Honey", "Warm honey yellow", (187, 145, 51), false),
    preset!(
        "apricot",
        "Apricot",
        "Light warm orange",
        (211, 143, 82),
        false
    ),
    preset!(
        "ochre",
        "Ochre",
        "Earthy golden brown",
        (157, 113, 47),
        false
    ),
    preset!(
        "cherry",
        "Cherry",
        "Bright cherry red",
        (201, 57, 82),
        false
    ),
    preset!(
        "steel",
        "Steel",
        "Cool metallic blue",
        (95, 125, 153),
        false
    ),
    preset!(
        "seafoam",
        "Seafoam",
        "Pale green-blue",
        (89, 165, 151),
        false
    ),
];

pub fn accent_by_id(id: &str) -> &'static AccentPreset {
    ACCENT_PRESETS
        .iter()
        .find(|preset| preset.id == id)
        .unwrap_or_else(|| {
            ACCENT_PRESETS
                .iter()
                .find(|preset| preset.id == "blue")
                .expect("blue accent preset is defined")
        })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomTheme {
    pub id: Uuid,
    pub name: String,
    pub accent_hex: String,
    pub bg_hex: String,
    pub surface_hex: String,
    pub is_dark: bool,
}

pub fn parse_hex_rgb(input: &str) -> Option<(u8, u8, u8)> {
    let hex = input.strip_prefix('#').unwrap_or(input);
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ))
}

fn default_accent_id() -> String {
    "blue".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeSettings {
    #[serde(default)]
    pub mode: ThemeMode,
    #[serde(default = "default_accent_id")]
    pub accent_id: String,
    #[serde(default)]
    pub surface_intensity: SurfaceIntensity,
    #[serde(default)]
    pub active_custom_theme_id: Option<Uuid>,
    #[serde(default)]
    pub custom_themes: Vec<CustomTheme>,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            mode: ThemeMode::System,
            accent_id: default_accent_id(),
            surface_intensity: SurfaceIntensity::SoftTint,
            active_custom_theme_id: None,
            custom_themes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProfileThemeOverride {
    pub rgb: Option<(u8, u8, u8)>,
    pub tint_strength: ProfileTintStrength,
}

impl ProfileThemeOverride {
    pub fn from_space(space: &Space) -> Self {
        Self {
            rgb: space.effective_rgb(),
            tint_strength: space.tint_strength,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPalette {
    pub is_dark: bool,
    pub fg: String,
    pub fg_muted: String,
    pub hover_bg: String,
    pub active_bg: String,
    pub window_bg: String,
    pub sidebar_bg: String,
    pub card_bg: String,
    pub card_border: String,
    pub control_border: String,
    pub space_wash: String,
    pub newtab_tint: String,
    pub accent: String,
    pub accent_ring: String,
    pub accent_soft: String,
    pub accent_fg: String,
    pub space_swatch: String,
}

#[allow(dead_code)]
pub fn resolve_palette(
    theme: &ThemeSettings,
    space_accent: SpaceAccent,
    system_is_dark: bool,
) -> ResolvedPalette {
    resolve_palette_for_profile(
        theme,
        ProfileThemeOverride {
            rgb: space_accent.rgb(),
            tint_strength: ProfileTintStrength::Balanced,
        },
        system_is_dark,
    )
}

pub fn resolve_palette_for_profile(
    theme: &ThemeSettings,
    profile: ProfileThemeOverride,
    system_is_dark: bool,
) -> ResolvedPalette {
    let custom = theme
        .active_custom_theme_id
        .and_then(|id| theme.custom_themes.iter().find(|item| item.id == id));
    let is_dark = custom.map_or_else(
        || match theme.mode {
            ThemeMode::System => system_is_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        },
        |custom| custom.is_dark,
    );
    let accent_rgb = custom
        .and_then(|item| parse_hex_rgb(&item.accent_hex))
        .unwrap_or(accent_by_id(&theme.accent_id).rgb);
    let is_oled = theme.surface_intensity == SurfaceIntensity::PureOled;

    let (mut win_rgb, mut side_rgb, mut card_rgb) =
        if let Some(custom) = custom.filter(|_| !is_oled) {
            let bg = parse_hex_rgb(&custom.bg_hex)
                .unwrap_or_else(|| base_window_rgb(is_dark, theme.surface_intensity));
            let surface = parse_hex_rgb(&custom.surface_hex)
                .unwrap_or_else(|| base_card_rgb(is_dark, theme.surface_intensity));
            (bg, bg, surface)
        } else {
            (
                base_window_rgb(is_dark, theme.surface_intensity),
                base_sidebar_rgb(is_dark, theme.surface_intensity),
                base_card_rgb(is_dark, theme.surface_intensity),
            )
        };

    if !is_oled {
        if let Some(profile_rgb) = profile.rgb {
            let (w_win, w_side, w_card, _) = profile.tint_strength.blend_weights(is_dark);
            if w_win > 0.0 {
                let target_tint = safari_surface_tint(profile_rgb, is_dark);
                win_rgb = blend_rgb(win_rgb, target_tint, w_win);
                side_rgb = blend_rgb(side_rgb, target_tint, w_side);
                card_rgb = blend_rgb(card_rgb, target_tint, w_card);
            }
        }
    }

    let mut palette = ResolvedPalette {
        is_dark,
        fg: if is_dark {
            if theme.surface_intensity == SurfaceIntensity::NoTint {
                "#f2f2f2"
            } else {
                "#f0f2f6"
            }
        } else {
            "#1a1d23"
        }
        .to_string(),
        fg_muted: if is_dark { "#e0e4ec" } else { "#323741" }.to_string(),
        control_border: if is_dark { "#bcc3ce" } else { "#464e5a" }.to_string(),
        hover_bg: if is_dark {
            "rgba(255, 255, 255, 0.08)"
        } else {
            "rgba(0, 0, 0, 0.06)"
        }
        .to_string(),
        active_bg: if is_dark {
            "rgba(255, 255, 255, 0.14)"
        } else {
            "rgba(0, 0, 0, 0.10)"
        }
        .to_string(),
        window_bg: format_rgb_hex(win_rgb),
        sidebar_bg: format_rgb_hex(side_rgb),
        card_bg: format_rgb_hex(card_rgb),
        card_border: if is_dark {
            "rgba(255, 255, 255, 0.12)".to_string()
        } else {
            "rgba(0, 0, 0, 0.11)".to_string()
        },
        space_wash: String::new(),
        newtab_tint: String::new(),
        accent: String::new(),
        accent_ring: String::new(),
        accent_soft: String::new(),
        accent_fg: String::new(),
        space_swatch: String::new(),
    };
    apply_accent(&mut palette, accent_rgb, theme.surface_intensity);
    if let Some((pr, pg, pb)) = profile.rgb {
        apply_accent(&mut palette, (pr, pg, pb), theme.surface_intensity);
        palette.space_swatch = format!("rgb({pr}, {pg}, {pb})");
        palette.accent_ring = format!("rgba({pr}, {pg}, {pb}, 0.72)");
        let (tr, tg, tb) = safari_surface_tint((pr, pg, pb), is_dark);
        let (_, _, _, newtab_alpha) = profile.tint_strength.blend_weights(is_dark);
        if profile.tint_strength == ProfileTintStrength::Off {
            palette.space_wash = "transparent".to_string();
            palette.newtab_tint = "transparent".to_string();
        } else {
            let wash_alpha = if palette.is_dark { 0.11 } else { 0.07 };
            palette.space_wash = format!("rgba({tr}, {tg}, {tb}, {wash_alpha:.2})");
            palette.newtab_tint = if is_oled {
                format!("rgba({tr}, {tg}, {tb}, 0.06)")
            } else {
                format!("rgba({tr}, {tg}, {tb}, {newtab_alpha:.2})")
            };
        }
    } else {
        let (ar, ag, ab) = safari_surface_tint(accent_rgb, is_dark);
        palette.newtab_tint = match theme.surface_intensity {
            SurfaceIntensity::NoTint | SurfaceIntensity::PureOled => "transparent".to_string(),
            SurfaceIntensity::SoftTint => {
                format!(
                    "rgba({ar}, {ag}, {ab}, {})",
                    if is_dark { "0.05" } else { "0.04" }
                )
            }
            SurfaceIntensity::StrongTint => {
                format!(
                    "rgba({ar}, {ag}, {ab}, {})",
                    if is_dark { "0.10" } else { "0.08" }
                )
            }
        };
    }
    palette
}

fn format_rgb_hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn blend_rgb(base: (u8, u8, u8), tint: (u8, u8, u8), weight: f64) -> (u8, u8, u8) {
    let w = weight.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 {
        ((f64::from(a) * (1.0 - w)) + (f64::from(b) * w))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (
        mix(base.0, tint.0),
        mix(base.1, tint.1),
        mix(base.2, tint.2),
    )
}

/// Bounds the decorative tint so it stays legible when layered with hover and selection fills.
fn safari_surface_tint(rgb: (u8, u8, u8), is_dark: bool) -> (u8, u8, u8) {
    if is_dark {
        let (r, g, b) = blend_rgb(rgb, (44, 48, 56), 0.24);
        (r.min(125), g.min(125), b.min(125))
    } else {
        let (r, g, b) = blend_rgb(rgb, (245, 247, 250), 0.20);
        (r.max(135), g.max(135), b.max(135))
    }
}

fn base_window_rgb(dark: bool, intensity: SurfaceIntensity) -> (u8, u8, u8) {
    match (dark, intensity) {
        (true, SurfaceIntensity::PureOled) => (0, 0, 0),
        (false, SurfaceIntensity::PureOled) => (255, 255, 255),
        (true, SurfaceIntensity::NoTint) => (23, 23, 23),
        (true, _) => (23, 25, 29),
        (false, _) => (244, 245, 247),
    }
}

fn base_sidebar_rgb(dark: bool, intensity: SurfaceIntensity) -> (u8, u8, u8) {
    if intensity == SurfaceIntensity::PureOled {
        return if dark { (0, 0, 0) } else { (255, 255, 255) };
    }
    match (dark, intensity) {
        (true, SurfaceIntensity::NoTint) => (26, 26, 26),
        (true, SurfaceIntensity::StrongTint) => (17, 21, 28),
        (true, _) => (28, 31, 36),
        (false, SurfaceIntensity::StrongTint) => (233, 237, 243),
        (false, _) => (238, 240, 243),
    }
}

fn base_card_rgb(dark: bool, intensity: SurfaceIntensity) -> (u8, u8, u8) {
    if intensity == SurfaceIntensity::PureOled {
        return if dark { (0, 0, 0) } else { (255, 255, 255) };
    }
    match (dark, intensity) {
        (true, SurfaceIntensity::NoTint) => (31, 31, 31),
        (true, SurfaceIntensity::StrongTint) => (36, 41, 51),
        (true, _) => (34, 37, 42),
        (false, SurfaceIntensity::StrongTint) => (248, 250, 255),
        (false, _) => (255, 255, 255),
    }
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    [r, g, b]
        .into_iter()
        .map(|component| {
            let value = f64::from(component) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        })
        .zip([0.2126, 0.7152, 0.0722])
        .map(|(value, weight)| value * weight)
        .sum::<f64>()
}

fn apply_accent(palette: &mut ResolvedPalette, rgb: (u8, u8, u8), intensity: SurfaceIntensity) {
    let (r, g, b) = rgb;
    let hex = format_rgb_hex(rgb);
    let luminance = relative_luminance(rgb);
    let black_contrast = (luminance + 0.05) / 0.05;
    let white_contrast = 1.05 / (luminance + 0.05);
    palette.accent = hex.clone();
    palette.space_swatch = hex;
    palette.accent_fg = if black_contrast >= white_contrast {
        "#000000"
    } else {
        "#ffffff"
    }
    .to_string();
    palette.accent_ring = format!("rgba({r}, {g}, {b}, 0.82)");
    palette.accent_soft = format!("rgba({r}, {g}, {b}, 0.18)");
    let (r, g, b) = safari_surface_tint(rgb, palette.is_dark);
    palette.space_wash = match intensity {
        SurfaceIntensity::NoTint | SurfaceIntensity::PureOled => "transparent".to_string(),
        SurfaceIntensity::SoftTint => {
            let alpha = if palette.is_dark { 0.08 } else { 0.05 };
            format!("rgba({r}, {g}, {b}, {alpha:.2})")
        }
        SurfaceIntensity::StrongTint => {
            let alpha = if palette.is_dark { 0.16 } else { 0.11 };
            format!("rgba({r}, {g}, {b}, {alpha:.2})")
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn accent_presets_have_fifty_unique_ids_and_sixteen_curated() {
        let unique = ACCENT_PRESETS
            .iter()
            .map(|preset| preset.id)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(ACCENT_PRESETS.len(), 50);
        assert_eq!(unique.len(), 50);
        assert_eq!(
            ACCENT_PRESETS
                .iter()
                .filter(|preset| preset.curated)
                .count(),
            16
        );
    }

    #[test]
    fn parses_hex_rgb_and_rejects_malformed_values() {
        assert_eq!(parse_hex_rgb("#12aBcF"), Some((18, 171, 207)));
        assert_eq!(parse_hex_rgb("000000"), Some((0, 0, 0)));
        for invalid in ["#fff", "12345g", "##123456", "1234567", ""] {
            assert_eq!(parse_hex_rgb(invalid), None);
        }
    }

    #[test]
    fn pure_oled_and_no_tint_keep_wash_transparent_and_explicit_fg() {
        let oled_dark = ThemeSettings {
            surface_intensity: SurfaceIntensity::PureOled,
            mode: ThemeMode::Dark,
            ..ThemeSettings::default()
        };
        let dark_palette = resolve_palette(&oled_dark, SpaceAccent::None, false);
        assert_eq!(dark_palette.window_bg, "#000000");
        assert_eq!(dark_palette.space_wash, "transparent");
        assert_eq!(dark_palette.fg, "#f0f2f6");

        let oled_light = ThemeSettings {
            mode: ThemeMode::Light,
            ..oled_dark
        };
        let light_palette = resolve_palette(&oled_light, SpaceAccent::None, true);
        assert_eq!(light_palette.window_bg, "#ffffff");
        assert_eq!(light_palette.space_wash, "transparent");
        assert_eq!(light_palette.fg, "#1a1d23");

        let no_tint = ThemeSettings {
            surface_intensity: SurfaceIntensity::NoTint,
            ..ThemeSettings::default()
        };
        assert_eq!(
            resolve_palette(&no_tint, SpaceAccent::None, true).space_wash,
            "transparent"
        );
    }

    #[test]
    fn accent_foreground_uses_the_higher_contrast_color() {
        let light_accent = ThemeSettings {
            accent_id: "amber".to_string(),
            ..ThemeSettings::default()
        };
        assert_eq!(
            resolve_palette(&light_accent, SpaceAccent::None, false).accent_fg,
            "#000000"
        );
        let dark_accent = ThemeSettings {
            accent_id: "navy".to_string(),
            ..ThemeSettings::default()
        };
        assert_eq!(
            resolve_palette(&dark_accent, SpaceAccent::None, false).accent_fg,
            "#ffffff"
        );
    }

    #[test]
    fn space_accent_overrides_only_accent_colors_on_oled() {
        let theme = ThemeSettings {
            mode: ThemeMode::Dark,
            surface_intensity: SurfaceIntensity::PureOled,
            ..ThemeSettings::default()
        };
        let inherited = resolve_palette(&theme, SpaceAccent::None, false);
        let overridden = resolve_palette(&theme, SpaceAccent::Green, false);
        assert_eq!(overridden.is_dark, inherited.is_dark);
        assert_eq!(overridden.window_bg, "#000000");
        assert_eq!(overridden.sidebar_bg, inherited.sidebar_bg);
        assert_eq!(overridden.card_bg, inherited.card_bg);
        assert_eq!(overridden.accent, "#33a873");
        assert_ne!(overridden.space_wash, inherited.space_wash);
    }

    fn composite(base: (u8, u8, u8), css_color: &str) -> (u8, u8, u8) {
        if css_color == "transparent" {
            return base;
        }
        let mut components = css_color
            .strip_prefix("rgba(")
            .and_then(|color| color.strip_suffix(')'))
            .expect("palette overlay should be an RGBA color")
            .split(", ")
            .map(|part| part.parse::<f64>().unwrap());
        let rgb = (
            components.next().unwrap() as u8,
            components.next().unwrap() as u8,
            components.next().unwrap() as u8,
        );
        blend_rgb(base, rgb, components.next().unwrap())
    }

    #[test]
    fn pane_chrome_contrast_covers_tints_and_interaction_states() {
        let accents = SpaceAccent::ALL.iter().map(|accent| accent.rgb()).chain([
            Some((0, 0, 0)),
            Some((255, 255, 255)),
            Some((117, 117, 117)),
        ]);
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            for intensity in [
                SurfaceIntensity::NoTint,
                SurfaceIntensity::SoftTint,
                SurfaceIntensity::StrongTint,
                SurfaceIntensity::PureOled,
            ] {
                let theme = ThemeSettings {
                    mode,
                    surface_intensity: intensity,
                    ..ThemeSettings::default()
                };
                for rgb in accents.clone() {
                    for tint_strength in ProfileTintStrength::ALL {
                        let palette = resolve_palette_for_profile(
                            &theme,
                            ProfileThemeOverride {
                                rgb,
                                tint_strength: *tint_strength,
                            },
                            false,
                        );
                        let fg = parse_hex_rgb(&palette.fg).unwrap();
                        let muted = parse_hex_rgb(&palette.fg_muted).unwrap();
                        let border = parse_hex_rgb(&palette.control_border).unwrap();
                        let accent = parse_hex_rgb(&palette.accent).unwrap();
                        let accent_fg = parse_hex_rgb(&palette.accent_fg).unwrap();
                        assert!(contrast(accent_fg, accent) >= 4.5);
                        for background in
                            [&palette.window_bg, &palette.sidebar_bg, &palette.card_bg]
                        {
                            let base = parse_hex_rgb(background).unwrap();
                            for wash in ["transparent", &palette.space_wash, &palette.newtab_tint] {
                                let surface = composite(base, wash);
                                for state in [
                                    "transparent",
                                    &palette.hover_bg,
                                    &palette.active_bg,
                                    &palette.accent_soft,
                                ] {
                                    let bg = composite(surface, state);
                                    let context = (mode, intensity, rgb, tint_strength, bg);
                                    assert!(contrast(fg, bg) >= 4.5, "Primary text: {context:?}");
                                    assert!(
                                        contrast(muted, bg) >= 4.5,
                                        "Secondary text: {context:?}"
                                    );
                                    assert!(
                                        contrast(border, bg) >= 3.0,
                                        "Control boundary: {context:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn safari_profile_tinting_preserves_wcag_aaa_contrast_across_all_hues() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let theme = ThemeSettings {
                mode,
                surface_intensity: SurfaceIntensity::SoftTint,
                ..ThemeSettings::default()
            };
            for accent in SpaceAccent::ALL {
                for strength in ProfileTintStrength::ALL {
                    let palette = resolve_palette_for_profile(
                        &theme,
                        ProfileThemeOverride {
                            rgb: accent.rgb(),
                            tint_strength: *strength,
                        },
                        false,
                    );
                    let fg = parse_hex_rgb(&palette.fg).unwrap();
                    let win = parse_hex_rgb(&palette.window_bg).unwrap();
                    let side = parse_hex_rgb(&palette.sidebar_bg).unwrap();
                    assert!(
                        contrast(fg, win) >= 7.0,
                        "Low window contrast for {accent:?} / {strength:?} in {mode:?}"
                    );
                    assert!(
                        contrast(fg, side) >= 7.0,
                        "Low sidebar contrast for {accent:?} / {strength:?} in {mode:?}"
                    );
                }
            }
        }
        let no_tint_palette = resolve_palette_for_profile(
            &ThemeSettings {
                mode: ThemeMode::Dark,
                surface_intensity: SurfaceIntensity::NoTint,
                ..ThemeSettings::default()
            },
            ProfileThemeOverride::default(),
            true,
        );
        assert_eq!(no_tint_palette.window_bg, "#171717");
        assert_eq!(no_tint_palette.sidebar_bg, "#1a1a1a");
        assert_eq!(no_tint_palette.card_bg, "#1f1f1f");
    }
}
