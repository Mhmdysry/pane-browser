use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use url::Url;

pub fn sanitize_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "webapp".to_string()
    } else {
        slug
    }
}

pub fn validate_webapp_url(raw: &str) -> Result<String, &'static str> {
    let parsed = Url::parse(raw.trim()).map_err(|_| "Enter a valid http:// or https:// URL.")?;
    match parsed.scheme() {
        "http" | "https" if parsed.host_str().is_some() => Ok(parsed.to_string()),
        _ => Err("Web Apps only support http:// and https:// URLs."),
    }
}

pub fn build_desktop_entry(exec_path: &str, name: &str, url: &str, icon_name: &str) -> String {
    let clean_name = name.replace(['\r', '\n'], " ").trim().to_string();
    let escaped_exec = exec_path.replace('"', "\\\"");
    let escaped_url = url.replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Version=1.0\n\
         Type=Application\n\
         Name={clean_name}\n\
         Comment=Pane Web App for {clean_name}\n\
         Exec=\"{escaped_exec}\" --app=\"{escaped_url}\"\n\
         Icon={icon_name}\n\
         Terminal=false\n\
         Categories=Network;WebBrowser;\n\
         StartupNotify=true\n\
         StartupWMClass=app.pane.Browser\n"
    )
}

pub fn install_desktop_shortcut(name: &str, url: &str) -> Result<PathBuf, String> {
    let valid_url = validate_webapp_url(url).map_err(str::to_string)?;
    let display_name = {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            Url::parse(&valid_url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_else(|| "Pane App".to_string())
        } else {
            trimmed.to_string()
        }
    };
    let apps_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("applications");
    fs::create_dir_all(&apps_dir)
        .map_err(|err| format!("Could not create applications directory: {err}"))?;

    let slug = sanitize_slug(&display_name);
    let desktop_path = apps_dir.join(format!("pane-webapp-{slug}.desktop"));
    let exec_path = env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(str::to_string))
        .unwrap_or_else(|| "pane".to_string());
    let contents = build_desktop_entry(&exec_path, &display_name, &valid_url, "app.pane.Browser");
    fs::write(&desktop_path, contents)
        .map_err(|err| format!("Could not write desktop entry: {err}"))?;

    let _ = Command::new("update-desktop-database")
        .arg(&apps_dir)
        .status();

    Ok(desktop_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_slugs_and_validates_urls() {
        assert_eq!(sanitize_slug("YouTube Music!"), "youtube-music");
        assert_eq!(sanitize_slug("   ---   "), "webapp");
        assert!(validate_webapp_url("https://music.youtube.com").is_ok());
        assert!(validate_webapp_url("pane://settings").is_err());
        assert!(validate_webapp_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn builds_valid_xdg_desktop_entry() {
        let entry = build_desktop_entry(
            "/home/user/.local/bin/pane",
            "My App",
            "https://example.com/app",
            "app.pane.Browser",
        );
        assert!(entry.contains("Type=Application"));
        assert!(entry.contains("Name=My App"));
        assert!(
            entry.contains("Exec=\"/home/user/.local/bin/pane\" --app=\"https://example.com/app\"")
        );
        assert!(entry.contains("Icon=app.pane.Browser"));
    }
}
