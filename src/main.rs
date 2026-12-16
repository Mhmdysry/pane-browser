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

fn main() -> glib::ExitCode {
    if std::env::args_os().any(|arg| arg == "--mcp-stdio") {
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
            app.activate();
        }
        glib::ExitCode::SUCCESS
    });

    app.run()
}
