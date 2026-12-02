use std::fs;
use std::io;

use gtk4::prelude::*;
use gtk4::{Button, Image};

use crate::core::session::cache_dir;

const ICON_CACHE_VERSION: &str = "m2b-v3";

const SYMBOLS: &[(&str, &str)] = &[
    (
        "sidebar",
        r#"<rect x="2" y="2" width="12" height="12" rx="2"/><path d="M6 2v12"/>"#,
    ),
    (
        "back",
        r#"<path d="M9.5 3 4 8l5.5 5"/><path d="M4.5 8H14"/>"#,
    ),
    (
        "forward",
        r#"<path d="m6.5 3 5.5 5-5.5 5"/><path d="M11.5 8H2"/>"#,
    ),
    (
        "reload",
        r#"<path d="M13.5 6A5.5 5.5 0 0 0 4 3L2.5 5"/><path d="M2.5 2v3h3"/><path d="M2.5 10A5.5 5.5 0 0 0 12 13l1.5-2"/><path d="M13.5 14v-3h-3"/>"#,
    ),
    ("stop", r#"<path d="M4 4h8v8H4z"/>"#),
    ("plus", r#"<path d="M8 3v10M3 8h10"/>"#),
    ("minus", r#"<path d="M3 8h10"/>"#),
    ("close", r#"<path d="m4 4 8 8M12 4l-8 8"/>"#),
    (
        "shield-on",
        r#"<path d="M8 2 13 4v3.5c0 3.1-2 5.2-5 6.5-3-1.3-5-3.4-5-6.5V4z"/><path d="m5.5 7.5 1.7 1.7 3.5-3.5"/>"#,
    ),
    (
        "shield-off",
        r#"<path d="M8 2 13 4v3.5c0 3.1-2 5.2-5 6.5-3-1.3-5-3.4-5-6.5V4z"/><path d="m6 6 4 4m0-4-4 4"/>"#,
    ),
    (
        "download",
        r#"<path d="M8 2v8m-3-3 3 3 3-3"/><path d="M3 11v2h10v-2"/>"#,
    ),
    (
        "inspector",
        r#"<path d="m5.5 3-3 5 3 5M10.5 3l3 5-3 5M9 2 7 14"/>"#,
    ),
    (
        "settings",
        r#"<circle cx="8" cy="8" r="2.3"/><path d="M8 1.8v1.4m0 9.6v1.4M1.8 8h1.4m9.6 0h1.4M3.6 3.6l1 1m6.8 6.8 1 1m0-9.8-1 1m-6.8 6.8-1 1"/>"#,
    ),
    (
        "search",
        r#"<circle cx="7" cy="7" r="4.5"/><path d="m10.5 10.5 3 3"/>"#,
    ),
    ("up", r#"<path d="m3 10 5-5 5 5"/>"#),
    ("down", r#"<path d="m3 6 5 5 5-5"/>"#),
    (
        "pin",
        r#"<path d="m5 2 6 1-1 3 2 2-1 1-2-2-3 1-1-6z"/><path d="m7 8-4 5"/>"#,
    ),
    (
        "pin-filled",
        r##"<path d="m5 2 6 1-1 3 2 2-1 1-2-2-3 1-1-6z"/><path d="m7 8-4 5"/>"##,
    ),
    ("folder", r#"<path d="M1.8 4h4l1.4 1.5h7v7.7H1.8z"/>"#),
    (
        "folder-open",
        r#"<path d="M1.5 4h4L7 5.5h7l-1.2 7H2.1z"/><path d="M2 8h11"/>"#,
    ),
    ("chevron-right", r#"<path d="m6 3 5 5-5 5"/>"#),
    ("chevron-down", r#"<path d="m3 6 5 5 5-5"/>"#),
    (
        "reset-home",
        r#"<path d="m2 7 6-5 6 5v6H4V7"/><path d="M6 13V9h4v4"/><path d="M2 3v3h3"/>"#,
    ),
    (
        "split-h",
        r#"<rect x="2" y="2" width="12" height="12" rx="2"/><path d="M8 2v12"/>"#,
    ),
    (
        "split-v",
        r#"<rect x="2" y="2" width="12" height="12" rx="2"/><path d="M2 8h12"/>"#,
    ),
    (
        "unsplit",
        r#"<path d="M9 2h5v5"/><path d="M14 2 8.5 7.5"/><path d="M13 9.5V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h3.5"/>"#,
    ),
    (
        "space-home",
        r#"<path d="m1.8 7.5 6.2-5 6.2 5"/><path d="M3.5 6.5v6.8h9V6.5M6.5 13.3V9h3v4.3"/>"#,
    ),
    (
        "space-work",
        r#"<rect x="2" y="5" width="12" height="8" rx="1.5"/><path d="M6 5V3h4v2M2 8h12m-7 0v2h2V8"/>"#,
    ),
    (
        "space-code",
        r#"<path d="m5.5 4-4 4 4 4M10.5 4l4 4-4 4M9 2 7 14"/>"#,
    ),
    (
        "space-terminal",
        r#"<rect x="1.8" y="2.5" width="12.4" height="11" rx="1.5"/><path d="m4 6 2 2-2 2m4 0h3"/>"#,
    ),
    (
        "space-reading",
        r#"<path d="M8 4C6 2.5 4 2.2 2 3v9c2-.8 4-.5 6 1m0-9c2-1.5 4-1.8 6-1v9c-2-.8-4-.5-6 1m0-9v9"/>"#,
    ),
    (
        "space-music",
        r#"<path d="M10 11V3l4-1v8"/><circle cx="7" cy="11.5" r="2"/><circle cx="11" cy="10.5" r="2"/>"#,
    ),
    (
        "space-ideas",
        r#"<path d="M8 2.2a4.5 4.5 0 0 0-2.7 8.1c.7.5 1 1 1 1.7h3.4c0-.7.3-1.2 1-1.7A4.5 4.5 0 0 0 8 2.2zM6.5 14h3M7 12h2"/><path d="M8 0v1M1.5 3l1 .6m10-0.6-1 .6"/>"#,
    ),
    (
        "space-globe",
        r#"<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2a9 9 0 0 1 0 12M8 2a9 9 0 0 0 0 12"/>"#,
    ),
    (
        "space-heart",
        r#"<path d="M8 13S2 9.5 2 5.8a3 3 0 0 1 5.5-1.6L8 5l.5-.8A3 3 0 0 1 14 5.8C14 9.5 8 13 8 13z"/>"#,
    ),
    (
        "space-shopping",
        r#"<path d="M3 5h10l-.8 8H3.8zM5.5 5V4a2.5 2.5 0 0 1 5 0v1"/>"#,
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
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:gpa="https://www.gtk.org/grappa" gpa:state="0" gpa:version="1" width="16" height="16" viewBox="0 0 16 16">{svg_body}</svg>"##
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
    button.set_tooltip_text(Some(tooltip));
    button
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

            if *name == "pin-filled" {
                assert!(svg.contains(r##"class="foreground-fill" gpa:fill="foreground" fill="#bebebe" stroke="none""##));
                assert!(svg.contains(r#"class="transparent-fill foreground-stroke" gpa:stroke="foreground" fill="none""#));
            } else {
                assert!(svg.contains(r#"class="transparent-fill foreground-stroke" gpa:stroke="foreground" fill="none""#), "{name} lacks explicit symbolic stroke attributes");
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
