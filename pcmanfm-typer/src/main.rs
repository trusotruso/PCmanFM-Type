mod config;
mod error;
mod history;
mod kdeconnect;
mod theme;
mod typeahead;
mod ui;
mod vfs;

use gtk4::prelude::*;
use gtk4::Application;

const APP_ID: &str = "io.github.pcmanfm.TypeR";

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(ui::window::build_main_window);
    app.run()
}
