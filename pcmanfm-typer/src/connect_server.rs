//! Direct Rust translation of upstream `lxde/pcmanfm` `src/connect-server.c` (`ConnectDlg`).
//! Builds `sftp://`, `ftp://`, `dav://`, or `davs://` URIs matching upstream port defaults
//! (22, 21, 80, 443) and anonymous vs user login validation.

use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, Entry, Grid, Label,
    Orientation, SpinButton, Window,
};

const SCHEMES: &[(&str, &str, f64)] = &[
    ("SSH (SFTP)", "sftp", 22.0),
    ("FTP", "ftp", 21.0),
    ("WebDAV (HTTP/HTTPS)", "dav", 80.0),
];

/// Equivalent to upstream `open_connect_dialog(GtkWindow *parent)`.
pub fn open_connect_dialog(parent: &ApplicationWindow, on_connect_uri: Rc<dyn Fn(String)>) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Connect to Server")
        .default_width(400)
        .build();
    win.add_css_class("typer-window");

    let body = GtkBox::new(Orientation::Vertical, 12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);

    let grid = Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(12);

    let labels: Vec<&str> = SCHEMES.iter().map(|(l, _, _)| *l).collect();
    let server_type = DropDown::from_strings(&labels);
    server_type.set_selected(0);

    let server_host = Entry::new();
    server_host.set_hexpand(true);
    server_host.set_placeholder_text(Some("example.org"));

    let server_port = SpinButton::with_range(1.0, 65535.0, 1.0);
    server_port.set_value(22.0);

    let server_path = Entry::new();
    server_path.set_text("/");

    let user_anonymous = CheckButton::with_label("Anonymous");
    let user_user = CheckButton::with_label("Registered user");
    user_user.set_group(Some(&user_anonymous));
    user_user.set_active(true);
    user_anonymous.set_sensitive(false); // SFTP disables anonymous (upstream behavior)

    let login_entry = Entry::new();
    let username = std::env::var("USER").unwrap_or_default();
    login_entry.set_text(&username);

    fn add_grid_row(grid: &Grid, row: i32, text: &str, widget: &impl IsA<gtk4::Widget>) {
        let lbl = Label::new(Some(text));
        lbl.set_halign(Align::Start);
        lbl.add_css_class("typer-muted");
        grid.attach(&lbl, 0, row, 1, 1);
        grid.attach(widget, 1, row, 1, 1);
    }

    add_grid_row(&grid, 0, "Type:", &server_type);
    add_grid_row(&grid, 1, "Server:", &server_host);
    add_grid_row(&grid, 2, "Port:", &server_port);
    add_grid_row(&grid, 3, "Path:", &server_path);
    grid.attach(&user_anonymous, 0, 4, 2, 1);
    grid.attach(&user_user, 0, 5, 2, 1);
    add_grid_row(&grid, 6, "User name:", &login_entry);
    body.append(&grid);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    let cancel_btn = Button::with_label("Cancel");
    let ok_btn = Button::with_label("Connect");
    ok_btn.add_css_class("suggested-action");
    ok_btn.set_sensitive(false);
    btn_row.append(&cancel_btn);
    btn_row.append(&ok_btn);
    body.append(&btn_row);

    // Upstream `on_server_type`
    {
        let anon = user_anonymous.clone();
        let user_rad = user_user.clone();
        let login = login_entry.clone();
        let port = server_port.clone();
        server_type.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            let Some(&(_, scheme, def_port)) = SCHEMES.get(idx) else { return };
            match scheme {
                "sftp" => {
                    anon.set_sensitive(false);
                    user_rad.set_active(true);
                    if login.text().is_empty() {
                        login.set_text(&std::env::var("USER").unwrap_or_default());
                    }
                    port.set_value(def_port);
                }
                "ftp" => {
                    anon.set_sensitive(true);
                    anon.set_active(true);
                    port.set_value(def_port);
                }
                "dav" => {
                    anon.set_sensitive(true);
                    port.set_value(def_port);
                }
                _ => {}
            }
        });
    }

    // Upstream readiness validation (`on_server_host` / `on_user_type` / `on_login_entry`)
    let update_ok: Rc<dyn Fn()> = {
        let host = server_host.clone();
        let anon = user_anonymous.clone();
        let login = login_entry.clone();
        let ok = ok_btn.clone();
        Rc::new(move || {
            let host_ok = !host.text().trim().is_empty();
            let auth_ok = anon.is_active() || !login.text().trim().is_empty();
            ok.set_sensitive(host_ok && auth_ok);
        })
    };
    {
        let u = update_ok.clone();
        server_host.connect_changed(move |_| u());
    }
    {
        let u = update_ok.clone();
        login_entry.connect_changed(move |_| u());
    }
    {
        let u = update_ok.clone();
        let login = login_entry.clone();
        user_anonymous.connect_toggled(move |b| {
            login.set_sensitive(!b.is_active());
            u();
        });
    }

    let w_cancel = win.clone();
    cancel_btn.connect_clicked(move |_| w_cancel.close());

    // Upstream `on_response` URI builder
    let w_ok = win.clone();
    let host_focus = server_host.clone();
    ok_btn.connect_clicked(move |_| {
        let idx = server_type.selected() as usize;
        let Some(&(_, base_scheme, def_port_f)) = SCHEMES.get(idx) else {
            w_ok.close();
            return;
        };
        let mut scheme = base_scheme.to_string();
        let mut def_port = def_port_f as i32;
        let used_port = server_port.value() as i32;

        let raw_host = server_host.text().to_string();
        let host = if let Some(pos) = raw_host.find("://") {
            if def_port == 80 && (raw_host.starts_with("https:") || raw_host.starts_with("davs:")) {
                if used_port != 80 {
                    def_port = 443;
                }
                scheme = "davs".to_string();
            }
            &raw_host[pos + 3..]
        } else {
            raw_host.as_str()
        };

        let mut uri = format!("{}://", scheme);
        let host_clean = host.trim();
        if user_user.is_active() && !host_clean.contains('@') {
            uri.push_str(login_entry.text().trim());
            uri.push('@');
        }
        uri.push_str(host_clean);
        if def_port != used_port {
            uri.push_str(&format!(":{}", used_port));
        }
        let path_txt = server_path.text().to_string();
        let path_trimmed = path_txt.trim();
        if !path_trimmed.starts_with('/') {
            uri.push('/');
        }
        uri.push_str(path_trimmed);

        on_connect_uri(uri);
        w_ok.close();
    });

    win.set_child(Some(&body));
    win.present();
    host_focus.grab_focus();
}
