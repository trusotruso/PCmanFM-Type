mod app_config;
mod bookmarks;
mod connect_server;
mod error;
mod history;
mod kdeconnect;
mod recents;
mod search;
mod tab_page;
mod theme;
mod typeahead;
mod ui;
mod vfs;
mod volume_manager;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gio::prelude::*;
use gtk4::prelude::*;
use gtk4::Application;

const APP_ID: &str = "io.github.pcmanfm.TypeR";

fn file_to_open_path(file: &gio::File) -> Option<PathBuf> {
    let p = file.path()?;
    if p.is_file() {
        if let Some(parent) = p.parent() {
            return Some(parent.to_path_buf());
        }
    }
    Some(p)
}

fn ensure_shared_state(
    slot: &Rc<RefCell<Option<Rc<ui::window::SharedAppState>>>>,
) -> Rc<ui::window::SharedAppState> {
    let existing = slot.borrow().clone();
    if let Some(st) = existing {
        return st;
    }
    let st = ui::window::SharedAppState::init();
    *slot.borrow_mut() = Some(st.clone());
    st
}

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    let shared_slot: Rc<RefCell<Option<Rc<ui::window::SharedAppState>>>> =
        Rc::new(RefCell::new(None));
    let hold_guard: Rc<RefCell<Option<gio::ApplicationHoldGuard>>> = Rc::new(RefCell::new(None));

    {
        let slot = shared_slot.clone();
        app.connect_startup(move |_| {
            let _ = ensure_shared_state(&slot);
        });
    }

    {
        let slot = shared_slot.clone();
        app.connect_activate(move |app| {
            let shared = ensure_shared_state(&slot);
            ui::window::build_main_window_with_state(app, &shared, Vec::new());
        });
    }

    {
        let slot = shared_slot.clone();
        app.connect_open(move |app, files, _| {
            let paths: Vec<PathBuf> = files.iter().filter_map(file_to_open_path).collect();
            let shared = ensure_shared_state(&slot);
            ui::window::build_main_window_with_state(app, &shared, paths);
        });
    }

    {
        let slot = shared_slot;
        let hold = hold_guard;
        app.connect_command_line(move |app, cmdline| {
            let args = cmdline.arguments();
            let mut daemon_mode = false;
            let mut quit_mode = false;
            let mut paths: Vec<PathBuf> = Vec::new();

            for arg in args.into_iter().skip(1) {
                let s = arg.to_string_lossy();
                match s.as_ref() {
                    "--daemon" | "-d" | "--daemon-mode" => daemon_mode = true,
                    "--quit" | "-q" => quit_mode = true,
                    other if other.starts_with('-') => {}
                    _ => {
                        let file = cmdline.create_file_for_arg(&arg);
                        if let Some(p) = file_to_open_path(&file) {
                            paths.push(p);
                        }
                    }
                }
            }

            if quit_mode {
                hold.borrow_mut().take();
                app.quit();
                return glib::ExitCode::SUCCESS;
            }

            let shared = ensure_shared_state(&slot);
            if daemon_mode {
                if hold.borrow().is_none() {
                    *hold.borrow_mut() = Some(app.hold());
                }
                return glib::ExitCode::SUCCESS;
            }

            ui::window::build_main_window_with_state(app, &shared, paths);
            glib::ExitCode::SUCCESS
        });
    }

    app.run()
}

