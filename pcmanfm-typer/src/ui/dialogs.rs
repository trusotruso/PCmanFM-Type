use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, Entry, Grid, Label,
    Orientation, Scale, ScrolledWindow, TextView, Window,
};

use crate::config::{AppConfig, GtkConfig};
use crate::vfs::{self, FileEntry};

pub fn show_preferences_dialog(
    parent: &ApplicationWindow,
    app_cfg: AppConfig,
    gtk_cfg: GtkConfig,
    on_apply: Rc<dyn Fn(f64, bool, GtkConfig)>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Preferences & GTK Config")
        .default_width(520)
        .default_height(460)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);

    let alpha_row = GtkBox::new(Orientation::Horizontal, 10);
    let alpha_lbl = Label::new(Some("Background Opacity"));
    alpha_lbl.set_halign(Align::Start);
    alpha_lbl.set_hexpand(true);
    let alpha_scale = Scale::with_range(Orientation::Horizontal, 0.25, 1.0, 0.01);
    alpha_scale.set_value(app_cfg.bg_alpha);
    alpha_scale.set_width_request(180);
    alpha_row.append(&alpha_lbl);
    alpha_row.append(&alpha_scale);
    body.append(&alpha_row);

    let dirs_check = CheckButton::with_label("Sort folders before files");
    dirs_check.set_active(app_cfg.dirs_first);
    body.append(&dirs_check);

    let ini_hdr = Label::new(Some("System GTK Config (~/.config/gtk-4.0/settings.ini)"));
    ini_hdr.set_halign(Align::Start);
    ini_hdr.add_css_class("typer-muted");
    body.append(&ini_hdr);

    let tv = TextView::new();
    tv.set_monospace(true);
    tv.buffer().set_text(&gtk_cfg.raw_ini);
    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_child(Some(&tv));
    body.append(&scroller);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    let cancel_btn = Button::with_label("Close");
    let apply_btn = Button::with_label("Apply GTK Config");
    apply_btn.add_css_class("suggested-action");

    let w_close = win.clone();
    cancel_btn.connect_clicked(move |_| w_close.close());

    let tv_buf = tv.buffer();
    let w_apply = win.clone();
    apply_btn.connect_clicked(move |_| {
        let start = tv_buf.start_iter();
        let end = tv_buf.end_iter();
        let raw = tv_buf.text(&start, &end, false).to_string();
        let parsed = GtkConfig::parse_ini(&raw);
        on_apply(alpha_scale.value(), dirs_check.is_active(), parsed);
        w_apply.close();
    });

    btn_row.append(&cancel_btn);
    btn_row.append(&apply_btn);
    body.append(&btn_row);

    win.set_child(Some(&body));
    win.present();
}

pub fn show_properties_dialog(
    parent: &ApplicationWindow,
    entry: &FileEntry,
    on_saved: Rc<dyn Fn()>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(format!("Properties — {}", entry.name))
        .default_width(380)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);

    let info_grid = Grid::new();
    info_grid.set_row_spacing(6);
    info_grid.set_column_spacing(12);
    let rows = [
        ("Name", entry.name.clone()),
        ("Path", entry.path.to_string_lossy().to_string()),
        ("Type", entry.mime_label.clone()),
        ("Size", vfs::format_bytes(entry.size)),
        ("Modified", vfs::format_date(entry.modified_secs)),
        ("Mode", vfs::format_permissions(entry.mode, entry.is_dir)),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let kl = Label::new(Some(k));
        kl.set_halign(Align::Start);
        kl.add_css_class("typer-muted");
        let vl = Label::new(Some(v));
        vl.set_halign(Align::Start);
        vl.set_wrap(true);
        vl.add_css_class("typer-mono");
        info_grid.attach(&kl, 0, i as i32, 1, 1);
        info_grid.attach(&vl, 1, i as i32, 1, 1);
    }
    body.append(&info_grid);

    // Interactive POSIX rwx permission toggles
    let perm_grid = Grid::new();
    perm_grid.set_row_spacing(4);
    perm_grid.set_column_spacing(10);
    let mode_bits = [(6u32, "Owner"), (3, "Group"), (0, "Others")];
    let mut toggles: Vec<(u32, CheckButton)> = Vec::new();
    for (r, (shift, label)) in mode_bits.iter().enumerate() {
        let lbl = Label::new(Some(label));
        lbl.set_halign(Align::Start);
        lbl.add_css_class("typer-muted");
        perm_grid.attach(&lbl, 0, r as i32, 1, 1);
        for (c, (bit, name)) in [(4u32, "Read"), (2, "Write"), (1, "Exec")].iter().enumerate() {
            let mask = bit << shift;
            let cb = CheckButton::with_label(name);
            cb.set_active((entry.mode & mask) != 0);
            perm_grid.attach(&cb, (c + 1) as i32, r as i32, 1, 1);
            toggles.push((mask, cb));
        }
    }
    body.append(&perm_grid);

    let save_btn = Button::with_label("Apply Permissions");
    save_btn.add_css_class("suggested-action");
    let path = entry.path.clone();
    let base_mode = entry.mode & !0o777;
    let w_ref = win.clone();
    save_btn.connect_clicked(move |_| {
        let mut mode = base_mode;
        for (mask, cb) in &toggles {
            if cb.is_active() {
                mode |= *mask;
            }
        }
        let _ = vfs::set_mode(&path, mode);
        on_saved();
        w_ref.close();
    });
    body.append(&save_btn);

    win.set_child(Some(&body));
    win.present();
}

pub fn show_prompt_dialog(
    parent: &ApplicationWindow,
    title: &str,
    placeholder: &str,
    initial: &str,
    on_submit: Rc<dyn Fn(String)>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(title)
        .default_width(340)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(14);
    body.set_margin_end(14);
    body.set_margin_top(14);
    body.set_margin_bottom(14);

    let entry = Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.set_text(initial);
    body.append(&entry);

    let ok_btn = Button::with_label("OK");
    ok_btn.add_css_class("suggested-action");
    body.append(&ok_btn);

    let w1 = win.clone();
    let e1 = entry.clone();
    let cb1 = on_submit.clone();
    ok_btn.connect_clicked(move |_| {
        let text = e1.text().trim().to_string();
        if !text.is_empty() {
            cb1(text);
        }
        w1.close();
    });

    let w2 = win.clone();
    entry.connect_activate(move |e| {
        let text = e.text().trim().to_string();
        if !text.is_empty() {
            on_submit(text);
        }
        w2.close();
    });

    win.set_child(Some(&body));
    win.present();
    entry.grab_focus();
}
