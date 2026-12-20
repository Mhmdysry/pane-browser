mod core;
mod ui;

use gtk4::gio::ApplicationFlags;
use gtk4::glib;
use gtk4::prelude::*;

fn parse_webapp_url(args: &[std::ffi::OsString]) -> Option<String> {
    let mut iter = args.iter().skip(1).peekable();
    while let Some(arg) = iter.next() {
        let s = arg.to_string_lossy();
        if let Some(url) = s.strip_prefix("--app=") {
            return Some(url.to_string());
        }
        if s == "--app" {
            if let Some(next) = iter.next() {
                return Some(next.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn external_urls(args: &[std::ffi::OsString], cwd: &std::path::Path) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter_map(|arg| {
            let text = arg.to_str()?;
            if text.starts_with('-') || text.chars().any(char::is_control) {
                return None;
            }
            if let Some(link) = core::reading::web_address(text) {
                return Some(link);
            }
            let path = match url::Url::parse(text) {
                Ok(url) if url.scheme() == "file" => url.to_file_path().ok()?,
                Ok(_) => return None,
                Err(_) => cwd.join(arg),
            };
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            if !matches!(ext.as_str(), "html" | "htm" | "xhtml") || !path.is_file() {
                return None;
            }
            url::Url::from_file_path(path)
                .ok()
                .map(|url| url.to_string())
        })
        .take(64)
        .collect()
}

fn main() -> glib::ExitCode {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("Pane {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--mcp-stdio")
    {
        return match core::mcp_bridge::run_stdio_server() {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("pane --mcp-stdio error: {err}");
                glib::ExitCode::FAILURE
            }
        };
    }

    let app = gtk4::Application::builder()
        .application_id("app.pane.Browser")
        .flags(ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    app.connect_activate(|app| {
        ui::window::build_and_present(app);
    });

    app.connect_command_line(|app, cmd| {
        let args = cmd.arguments();
        if let Some(url) = parse_webapp_url(&args) {
            ui::window::build_webapp_and_present(app, url);
        } else {
            let urls = external_urls(&args, &cmd.cwd().unwrap_or_default());
            if args.iter().skip(1).any(|flag| flag == "--incognito") {
                ui::window::present_urls(app, urls, true);
            } else if urls.is_empty() {
                app.activate();
            } else {
                ui::window::present_urls(app, urls, false);
            }
        }
        glib::ExitCode::SUCCESS
    });

    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    #[test]
    fn desktop_links_and_local_html_use_the_callers_directory() {
        let parent = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&parent).unwrap();
        let html = parent.join("local page.html");
        std::fs::write(&html, "<title>Local</title>").unwrap();
        let args = [
            "pane",
            "https://example.org",
            "--incognito",
            "local page.html",
            "javascript:alert(1)",
            "pane://vault",
            "file:///etc/passwd",
            "https://user:pw@site.org",
            "http://127.0.0.1:8888/path",
        ]
        .map(OsString::from);
        let urls = external_urls(&args, &parent);
        assert_eq!(
            urls,
            vec![
                "https://example.org/".to_string(),
                url::Url::from_file_path(&html).unwrap().to_string(),
                "http://127.0.0.1:8888/path".to_string()
            ]
        );
        assert!(parse_webapp_url(&args).is_none());
        assert_eq!(
            parse_webapp_url(&["pane", "--app=https://example.com"].map(OsString::from)).as_deref(),
            Some("https://example.com")
        );
        std::fs::remove_dir_all(parent).unwrap();
    }
}
