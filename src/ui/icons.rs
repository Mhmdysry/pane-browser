use std::fs;
use std::io;

use gtk4::prelude::*;
use gtk4::{Button, Image};

use crate::core::session::cache_dir;

const ICON_CACHE_VERSION: &str = "m2b-v9";

const SYMBOLS: &[(&str, &str)] = &[
    (
        "sidebar",
        r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/><path d="M5.5 8.5h1.5M5.5 11.5h1.5"/>"#,
    ),
    ("back", r#"<path d="M15 5.5 8.5 12 15 18.5"/>"#),
    ("forward", r#"<path d="m9 5.5 6.5 6.5L9 18.5"/>"#),
    (
        "reload",
        r#"<path d="M19.4 13.3A7.5 7.5 0 1 1 18 7.5"/><path d="M18 3.8v3.7h-3.7"/>"#,
    ),
    (
        "stop",
        r#"<rect x="6" y="6" width="12" height="12" rx="2.5"/>"#,
    ),
    ("plus", r#"<path d="M12 5v14M5 12h14"/>"#),
    ("minus", r#"<path d="M5 12h14"/>"#),
    ("close", r#"<path d="M6.5 6.5 17.5 17.5M17.5 6.5l-11 11"/>"#),
    (
        "shield-on",
        r#"<path d="M12 3.2 19 6v5.2c0 4.6-2.9 7.9-7 9.6-4.1-1.7-7-5-7-9.6V6z"/><path d="m9.2 12.2 2 2 3.8-4.2"/>"#,
    ),
    (
        "shield-off",
        r#"<path d="M12 3.2 19 6v5.2c0 4.6-2.9 7.9-7 9.6-4.1-1.7-7-5-7-9.6V6z"/><path d="m9.5 9.5 5 5m0-5-5 5"/>"#,
    ),
    (
        "download",
        r#"<path d="M12 4v11m-4-4 4 4 4-4"/><path d="M4.5 16.5v2a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-2"/>"#,
    ),
    (
        "inspector",
        r#"<path d="m8.5 7-4.5 5 4.5 5M15.5 7l4.5 5-4.5 5M13.5 5l-3 14"/>"#,
    ),
    (
        "settings",
        r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#,
    ),
    (
        "search",
        r#"<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 4.5 4.5"/>"#,
    ),
    (
        "lock",
        r#"<rect x="5" y="10.5" width="14" height="9.5" rx="2.5"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3"/>"#,
    ),
    (
        "globe",
        r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5a13 13 0 0 1 0 17M12 3.5a13 13 0 0 0 0 17"/>"#,
    ),
    (
        "page",
        r#"<path d="M7.5 3.5h6L18 8v12.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 6 20.5V5A1.5 1.5 0 0 1 7.5 3.5z"/><path d="M13.5 3.5V8H18"/>"#,
    ),
    ("up", r#"<path d="m5.5 15 6.5-6.5L18.5 15"/>"#),
    ("down", r#"<path d="m5.5 9 6.5 6.5L18.5 9"/>"#),
    (
        "pin",
        r#"<path d="M14 4 20 10l-1.5 1.5-2-.5-3.5 3.5.5 2.5-1.3 1.3-6.5-6.5L7 10.5l2.5.5L13 7.5l-.5-2z"/><path d="M9 15 4 20"/>"#,
    ),
    (
        "pin-filled",
        r#"<path d="M14 4 20 10l-1.5 1.5-2-.5-3.5 3.5.5 2.5-1.3 1.3-6.5-6.5L7 10.5l2.5.5L13 7.5l-.5-2z"/><path d="M9 15 4 20"/>"#,
    ),
    (
        "folder",
        r#"<path d="M3 6.5a2 2 0 0 1 2-2h4.2l2 2.2H19a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#,
    ),
    (
        "folder-open",
        r#"<path d="M3 18V6.5a2 2 0 0 1 2-2h4l2 2h7.5a2 2 0 0 1 2 2V10"/><path d="M3 18h14.5l3-8H6.5z"/>"#,
    ),
    ("chevron-right", r#"<path d="m9.5 6 6 6-6 6"/>"#),
    ("chevron-down", r#"<path d="m6 9.5 6 6 6-6"/>"#),
    (
        "reset-home",
        r#"<path d="M4.5 11.5 12 4.5l7.5 7"/><path d="M6.5 10v8.5h11V10"/><path d="M10 18.5v-4.5h4v4.5"/>"#,
    ),
    (
        "split-h",
        r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M12 4v16"/>"#,
    ),
    (
        "split-v",
        r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 12h18"/>"#,
    ),
    (
        "unsplit",
        r#"<path d="M14 4h6v6"/><path d="M20 4 12.5 11.5"/><path d="M18.5 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7.5a2 2 0 0 1 2-2h4"/>"#,
    ),
    (
        "space-home",
        r#"<path d="M3.5 11 12 4l8.5 7"/><path d="M6 9.5v9.5a1.5 1.5 0 0 0 1.5 1.5h9A1.5 1.5 0 0 0 18 19V9.5"/><path d="M10 20.5v-5.5h4v5.5"/>"#,
    ),
    (
        "space-work",
        r#"<rect x="3" y="7" width="18" height="13" rx="2.5"/><path d="M8.5 7V5a1.5 1.5 0 0 1 1.5-1.5h4A1.5 1.5 0 0 1 15.5 5v2M3 12.5h18"/>"#,
    ),
    (
        "space-code",
        r#"<path d="m8.5 7-5 5 5 5M15.5 7l5 5-5 5M13.5 5l-3 14"/>"#,
    ),
    (
        "space-terminal",
        r#"<rect x="3" y="4.5" width="18" height="15" rx="3"/><path d="m7 10 3 2.5L7 15m5.5 0H17"/>"#,
    ),
    (
        "space-reading",
        r#"<path d="M12 6.5c-2.5-2-5.5-2.5-8.5-1.5v13c3-1 6-.5 8.5 1.5m0-13c2.5-2 5.5-2.5 8.5-1.5v13c-3-1-6-.5-8.5 1.5m0-13v13"/>"#,
    ),
    (
        "space-music",
        r#"<path d="M9.5 17V6l9-2v11"/><circle cx="7" cy="17.5" r="2.5"/><circle cx="16" cy="15.5" r="2.5"/>"#,
    ),
    (
        "space-ideas",
        r#"<path d="M9 17.5h6M9.8 20.5h4.4"/><path d="M12 3.5a6 6 0 0 0-3.8 10.6c.8.7 1.3 1.5 1.3 2.4h5c0-.9.5-1.7 1.3-2.4A6 6 0 0 0 12 3.5z"/>"#,
    ),
    (
        "space-globe",
        r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5a13 13 0 0 1 0 17M12 3.5a13 13 0 0 0 0 17"/>"#,
    ),
    (
        "space-heart",
        r#"<path d="M12 20S4 14.8 4 9.2a4.5 4.5 0 0 1 8-2.8 4.5 4.5 0 0 1 8 2.8C20 14.8 12 20 12 20z"/>"#,
    ),
    (
        "space-shopping",
        r#"<path d="M5 8h14l-1.2 11.5a1.5 1.5 0 0 1-1.5 1.3H7.7a1.5 1.5 0 0 1-1.5-1.3z"/><path d="M8.5 8V6.5a3.5 3.5 0 0 1 7 0V8"/>"#,
    ),
    (
        "palette",
        r#"<path d="M12 3.5a8.5 8.5 0 1 0 0 17h1.2a2.1 2.1 0 0 0 1.5-3.6 1.8 1.8 0 0 1 1.3-3.1h1.3a3.2 3.2 0 0 0 3.2-3.2A8.5 8.5 0 0 0 12 3.5z"/><circle cx="7.5" cy="11" r="1"/><circle cx="10" cy="7.5" r="1"/><circle cx="15" cy="7.5" r="1"/>"#,
    ),
    (
        "layout",
        r#"<rect x="3.5" y="4" width="17" height="16" rx="2.5"/><path d="M9 4v16M12.5 9h5M12.5 12h5M12.5 15h3"/>"#,
    ),
    (
        "sun",
        r#"<circle cx="12" cy="12" r="4"/><path d="M12 2.8v2M12 19.2v2M21.2 12h-2M4.8 12h-2m15.7-6.5-1.4 1.4M6.9 17.1l-1.4 1.4m13 0-1.4-1.4M6.9 6.9 5.5 5.5"/>"#,
    ),
    (
        "moon",
        r#"<path d="M19.5 14.2A8 8 0 0 1 9.8 4.5a8.5 8.5 0 1 0 9.7 9.7z"/>"#,
    ),
    (
        "monitor",
        r#"<rect x="3.5" y="4" width="17" height="13" rx="2"/><path d="M8.5 21h7M12 17v4"/>"#,
    ),
    ("check", r#"<path d="m5 12.5 4.5 4.5L19 7.5"/>"#),
    (
        "sparkles",
        r#"<path d="m12 3 1.6 5.4L19 10l-5.4 1.6L12 17l-1.6-5.4L5 10l5.4-1.6L12 3zM19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8L19 15z"/>"#,
    ),
    (
        "image",
        r#"<rect x="3.5" y="4" width="17" height="16" rx="2"/><circle cx="9" cy="9" r="1.5"/><path d="m4 17 5-5 3.5 3.5 2.5-2.5 5 5"/>"#,
    ),
    (
        "restore",
        r#"<path d="M4.5 8.5A8 8 0 1 1 4 12"/><path d="M4.5 4.5v4h4M12 7v5l3 2"/>"#,
    ),
    (
        "sliders",
        r#"<path d="M4 6h7m4 0h5M4 12h3m4 0h9M4 18h9m4 0h3"/><circle cx="13" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="15" cy="18" r="2"/>"#,
    ),
    (
        "edit",
        r#"<path d="m4 16.5-.8 4.3 4.3-.8L19 8.5 15.5 5 4 16.5zM13.5 7 17 10.5"/>"#,
    ),
    (
        "trash",
        r#"<path d="M4.5 7h15M10 11v6m4-6v6M6.5 7l1 13h9l1-13M9 7V4h6v3"/>"#,
    ),
    ("arrow-right", r#"<path d="M4 12h15m-6-6 6 6-6 6"/>"#),
    ("arrow-left", r#"<path d="M20 12H5m6 6-6-6 6-6"/>"#),
    (
        "external-link",
        r#"<path d="M13 5h6v6M19 5l-9 9"/><path d="M18 13v5a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 18V7.5A1.5 1.5 0 0 1 6.5 6H12"/>"#,
    ),
    (
        "book-open",
        r#"<path d="M12 6.5c-2.5-1.8-5.5-2.3-8.5-1.5v13c3-.8 6-.3 8.5 1.5m0-13c2.5-1.8 5.5-2.3 8.5-1.5v13c-3-.8-6-.3-8.5 1.5m0-13v13"/>"#,
    ),
    (
        "bookmark",
        r#"<path d="M6.5 4.5h11a1.5 1.5 0 0 1 1.5 1.5v14l-7-4-7 4V6a1.5 1.5 0 0 1 1.5-1.5z"/>"#,
    ),
    (
        "translate",
        r#"<path d="M4.5 6.5h9M9 4.5v2m2.5 0c-.8 3.2-2.6 5.8-5.5 7.5"/><path d="M7.5 9.5c1 1.6 2.4 3 4 4M13.5 19.5l3.5-8.5 3.5 8.5M14.7 16.8h4.6"/>"#,
    ),
    (
        "history",
        r#"<path d="M4.5 9A7.8 7.8 0 1 1 4.2 13"/><path d="M4.5 4.8V9h4.2M12 8v4.2l2.8 1.8"/>"#,
    ),
    (
        "webapp",
        r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M3.5 9h17M12 12v5m-2.5-2.5h5"/>"#,
    ),
    (
        "volume",
        r#"<path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7M18.5 6a9 9 0 0 1 0 12"/>"#,
    ),
    (
        "volume-muted",
        r#"<path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M21 9l-6 6M15 9l6 6"/>"#,
    ),
    (
        "film",
        r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 4v16M17 4v16M3 12h18M3 8h4M3 16h4M17 8h4M17 16h4"/>"#,
    ),
    (
        "code",
        r#"<path d="M16 18l5-6-5-6M8 6l-5 6 5 6M13.5 4l-3 16"/>"#,
    ),
    (
        "sliders",
        r#"<path d="M4 7h16M4 17h16M4 12h16"/><circle cx="9" cy="7" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="10" cy="17" r="2"/>"#,
    ),
    (
        "users",
        r#"<circle cx="9" cy="8.5" r="3"/><path d="M3.5 19c0-3 2.5-5 5.5-5s5.5 2 5.5 5"/><circle cx="16.5" cy="9.5" r="2.3"/><path d="M16.5 14c2.3 0 4.2 1.6 4.5 4.2"/>"#,
    ),
    (
        "eye-off",
        r#"<path d="M3.5 3.5l17 17"/><path d="M10.6 5.2A9.5 9.5 0 0 1 21 12a11 11 0 0 1-3.1 4.2M14.2 18.2A9.2 9.2 0 0 1 3 12a11 11 0 0 1 4.4-5.2"/>"#,
    ),
    ("chevron-down", r#"<path d="M6.5 9.5l5.5 5.5 5.5-5.5"/>"#),
    ("chevron-up", r#"<path d="M6.5 14.5l5.5-5.5 5.5 5.5"/>"#),
    // Material 3 Expressive rounded symbolic icons for Quick Settings & Settings
    (
        "m3-shield",
        r#"<path d="M12 3.2 5 6.2v5.4c0 4.4 2.9 8.2 7 9.4 4.1-1.2 7-5 7-9.4V6.2l-7-3z"/><path d="M9.3 12.1 11.2 14l3.8-4"/>"#,
    ),
    (
        "m3-dusk",
        r#"<path d="M13.5 4a8 8 0 1 0 6.5 12.6A6.5 6.5 0 0 1 13.5 4z"/><circle cx="17.5" cy="6.5" r="1"/>"#,
    ),
    (
        "m3-reader",
        r#"<rect x="4" y="3.5" width="16" height="17" rx="3.5"/><path d="M8 8.5h8M8 12h8M8 15.5h5"/>"#,
    ),
    (
        "m3-curtain",
        r#"<path d="M3.5 3.5l17 17"/><path d="M10.4 5.3A9.5 9.5 0 0 1 21 12a10.6 10.6 0 0 1-3 4M14 18.2A9.2 9.2 0 0 1 3 12a10.6 10.6 0 0 1 4.4-5.1"/><circle cx="12" cy="12" r="2.2"/>"#,
    ),
    (
        "m3-translate",
        r#"<rect x="3.5" y="4" width="17" height="16" rx="4"/><path d="M7.5 15.5 10.5 8.5l3 7M8.4 13.5h4.2M15.2 9.5h2.3M16.3 9.5v6"/>"#,
    ),
    (
        "m3-webapp",
        r#"<rect x="3.5" y="4" width="17" height="16" rx="4"/><path d="M12 9v6.5m-2.8-2.6L12 15.8l2.8-2.9"/>"#,
    ),
    (
        "m3-bookmarks",
        r#"<path d="M6.5 4.2h11a2 2 0 0 1 2 2v13.6l-7.5-3.8-7.5 3.8V6.2a2 2 0 0 1 2-2z"/>"#,
    ),
    (
        "m3-downloads",
        r#"<path d="M12 4.5v9.5m-3.5-3.3L12 14.3l3.5-3.6"/><rect x="4.5" y="16.5" width="15" height="3" rx="1.5"/>"#,
    ),
    (
        "m3-scripts",
        r#"<rect x="3.5" y="4.5" width="17" height="15" rx="4"/><path d="m10 9.5-2.5 2.5 2.5 2.5M14 9.5l2.5 2.5-2.5 2.5"/>"#,
    ),
    (
        "m3-settings",
        r#"<circle cx="12" cy="12" r="3"/><rect x="3.5" y="3.5" width="17" height="17" rx="5"/><path d="M12 5.5v1.5M12 17v1.5M5.5 12H7M17 12h1.5"/>"#,
    ),
    (
        "m3-incognito",
        r#"<path d="M4.5 11.5h15l-1.6-5a2 2 0 0 0-1.9-1.4H8a2 2 0 0 0-1.9 1.4l-1.6 5z"/><circle cx="8.5" cy="16" r="2.5"/><circle cx="15.5" cy="16" r="2.5"/><path d="M11 16h2"/>"#,
    ),
    (
        "m3-reopen",
        r#"<path d="M4.5 9.5a7.5 7.5 0 1 1-.5 4.8"/><path d="M4.5 5v4.5H9"/>"#,
    ),
    (
        "m3-sync",
        r#"<path d="M19.5 10a7.5 7.5 0 0 0-13.2-2.7"/><path d="M19.5 5.5V10H15M4.5 14a7.5 7.5 0 0 0 13.2 2.7"/><path d="M4.5 18.5V14H9"/>"#,
    ),
    (
        "m3-vault",
        r#"<circle cx="8.5" cy="12" r="3.5"/><path d="M12 12h8.5M18 12v3M15.5 12v2.2"/>"#,
    ),
    (
        "m3-sparkle",
        r#"<path d="M12 3.5c.8 4.4 4.1 7.7 8.5 8.5-4.4.8-7.7 4.1-8.5 8.5-.8-4.4-4.1-7.7-8.5-8.5 4.4-.8 7.7-4.1 8.5-8.5z"/>"#,
    ),
];

pub fn register_icon_theme() -> io::Result<()> {
    let icons_dir = cache_dir().join("icons");
    fs::create_dir_all(&icons_dir)?;
    let version_path = icons_dir.join(".version");
    let current_version = fs::read_to_string(&version_path).ok();

    if current_version.as_deref() != Some(ICON_CACHE_VERSION) {
        for (name, body) in SYMBOLS {
            let filename = icons_dir.join(format!("pane-{name}-symbolic.svg"));
            fs::write(&filename, symbolic_svg(name, body))?;
        }
        fs::write(
            icons_dir.join("app.pane.Browser.svg"),
            include_str!("../../assets/app.pane.Browser.svg"),
        )?;
        fs::write(version_path, ICON_CACHE_VERSION)?;
    }

    let display = gtk4::gdk::Display::default().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotConnected,
            "GTK display is not available for icon registration",
        )
    })?;
    gtk4::IconTheme::for_display(&display).add_search_path(&icons_dir);
    Ok(())
}

fn symbolic_svg(name: &str, body: &str) -> String {
    let mut svg_body = String::with_capacity(body.len() + 256);
    let mut remaining = body;
    let mut pin_path_index = 0;
    while let Some((shape_start, shape_name)) = ["<path", "<rect", "<circle"]
        .iter()
        .filter_map(|shape| remaining.find(shape).map(|index| (index, *shape)))
        .min_by_key(|(index, _)| *index)
    {
        svg_body.push_str(&remaining[..shape_start]);
        let shape_end = remaining[shape_start..]
            .find("/>")
            .map(|index| shape_start + index + 2)
            .unwrap_or(remaining.len());
        let shape = &remaining[shape_start..shape_end];
        if name == "pin-filled" && shape_name == "<path" && pin_path_index == 0 {
            svg_body.push_str(&shape[..shape.len() - 2]);
            svg_body.push_str(
                r##" class="foreground-fill" gpa:fill="foreground" fill="#bebebe" stroke="none"/>"##,
            );
        } else {
            svg_body.push_str(&shape[..shape.len() - 2]);
            svg_body.push_str(
                r##" class="transparent-fill foreground-stroke" gpa:stroke="foreground" fill="none" stroke="#bebebe" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"##,
            );
        }
        if shape_name == "<path" {
            pin_path_index += 1;
        }
        remaining = &remaining[shape_end..];
    }
    svg_body.push_str(remaining);

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:gpa="https://www.gtk.org/grappa" gpa:state="0" gpa:version="1" width="24" height="24" viewBox="0 0 24 24">{svg_body}</svg>"##
    )
}

pub fn icon_image(icon_name: &str, pixel_size: i32) -> Image {
    let image = Image::from_icon_name(icon_name);
    image.set_pixel_size(pixel_size);
    image
}

pub fn icon_button(icon_name: &str, tooltip: &str) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-nav-btn");
    set_button_icon(&button, icon_name, 16);
    label_icon_control(&button, tooltip);
    button
}

pub fn label_icon_control(control: &impl IsA<gtk4::Widget>, tooltip: &str) {
    let control: &gtk4::Widget = control.as_ref();
    control.set_tooltip_text(Some(tooltip));
    let name = tooltip
        .rsplit_once(" (Ctrl")
        .map_or(tooltip, |(name, _)| name);
    control.update_property(&[gtk4::accessible::Property::Label(name)]);
}

pub fn set_button_icon(button: &Button, icon_name: &str, pixel_size: i32) {
    button.set_child(Some(&icon_image(icon_name, pixel_size)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_symbolic_icons_have_explicit_gtk_shape_attributes() {
        for (name, body) in SYMBOLS {
            let svg = symbolic_svg(name, body);
            assert!(svg.contains("xmlns:gpa="), "{name} lacks the GPA namespace");
            assert!(
                svg.contains(r#"viewBox="0 0 24 24""#),
                "{name} must use the 24x24 optical grid"
            );

            if *name == "pin-filled" {
                assert!(svg.contains(
                    r##"class="foreground-fill" gpa:fill="foreground" fill="#bebebe" stroke="none""##
                ));
                assert!(svg.contains(
                    r#"class="transparent-fill foreground-stroke" gpa:stroke="foreground" fill="none""#
                ));
            } else {
                assert!(
                    svg.contains(
                        r#"class="transparent-fill foreground-stroke" gpa:stroke="foreground" fill="none""#
                    ),
                    "{name} lacks explicit symbolic stroke attributes"
                );
            }

            for shape_name in ["<path", "<rect", "<circle"] {
                for shape in svg.split(shape_name).skip(1) {
                    let attributes = shape.split("/>").next().unwrap_or(shape);
                    assert!(
                        attributes.contains("fill="),
                        "{name} has a {shape_name} without an explicit fill attribute"
                    );
                }
            }
        }
    }
}
