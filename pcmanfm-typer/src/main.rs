mod app_config;
mod bookmarks;
mod connect_server;
mod error;
mod history;
mod kdeconnect;
mod tab_page;
mod theme;
mod typeahead;
mod ui;
mod vfs;
mod volume_manager;

use std::path::PathBuf;

use gio::prelude::*;
use gtk4::prelude::*;
use gtk4::Application;

const APP_ID: &str = "io.github.pcmanfm.TypeR";

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_activate(ui::window::build_main_window);
    app.connect_open(|app, files, _| {
        let mut paths: Vec<PathBuf> = Vec::new();
        for file in files {
            if let Some(p) = file.path() {
                if p.is_file() {
                    if let Some(parent) = p.parent() {
                        paths.push(parent.to_path_buf());
                        continue;
                    }
                }
                paths.push(p);
            }
        }
        ui::window::build_main_window_with_paths(app, paths);
    });
    app.run()
}
