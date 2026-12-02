#![allow(dead_code)]

mod core;
mod ui;

use gtk4::glib;
use gtk4::prelude::*;

fn main() -> glib::ExitCode {
    let app = gtk4::Application::builder()
        .application_id("app.pane.Browser")
        .build();

    app.connect_activate(|app| {
        ui::window::build_and_present(app);
    });

    app.run()
}
