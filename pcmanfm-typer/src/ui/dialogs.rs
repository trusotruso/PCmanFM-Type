use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, Entry, Grid, Label,
    Notebook, Orientation, Scale, ScrolledWindow, SpinButton, TextView, Window,
};

use crate::app_config::{FmAppConfig, FmOpenMethod, GtkConfig, ViewMode};
use crate::vfs::{self, FileEntry};

fn make_tab_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 10);
    page.set_margin_start(14);
    page.set_margin_end(14);
    page.set_margin_top(14);
    page.set_margin_bottom(14);
    page
}

fn add_section_header(container: &GtkBox, title: &str) {
    let lbl = Label::new(Some(title));
    lbl.set_halign(Align::Start);
    lbl.add_css_class("typer-muted");
    lbl.add_css_class("heading");
    container.append(&lbl);
}

fn add_labeled_row<W: IsA<gtk4::Widget>>(container: &GtkBox, label: &str, widget: &W) {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    row.append(&lbl);
    row.append(widget);
    container.append(&row);
}

/// Port of upstream `lxde/pcmanfm` `data/ui/pref.glade` 6-tab Preferences notebook:
/// General, Display, Layout, Volume Management, Advanced, Modules.
pub fn show_preferences_dialog(
    parent: &ApplicationWindow,
    app_cfg: FmAppConfig,
    gtk_cfg: GtkConfig,
    current_path: String,
    on_apply: Rc<dyn Fn(FmAppConfig, GtkConfig)>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Preferences")
        .default_width(580)
        .default_height(500)
        .build();

    let root = GtkBox::new(Orientation::Vertical, 10);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);

    let notebook = Notebook::new();
    notebook.set_vexpand(true);
    notebook.set_hexpand(true);

    // ── 1. General ──────────────────────────────────────────────────────────
    let general = make_tab_page();
    add_section_header(&general, "Behavior");

    let bm_open = DropDown::from_strings(&[
        "Open in current tab",
        "Open in new tab",
        "Open in new window",
        "Open in last active window",
    ]);
    bm_open.set_selected(app_cfg.bm_open_method as u32);
    add_labeled_row(&general, "Open bookmarks with:", &bm_open);

    let default_view = DropDown::from_strings(&["Icon View", "Compact View", "Detailed List View"]);
    default_view.set_selected(match app_cfg.view_mode {
        ViewMode::Icons => 0,
        ViewMode::Compact => 1,
        ViewMode::Details => 2,
    });
    add_labeled_row(&general, "Default view mode:", &default_view);

    let dirs_check = CheckButton::with_label("Sort folders before files");
    dirs_check.set_active(app_cfg.dirs_first);
    general.append(&dirs_check);

    let focus_prev_check = CheckButton::with_label("Focus previous folder when going up");
    focus_prev_check.set_active(app_cfg.focus_previous);
    general.append(&focus_prev_check);

    let drop_tab_check = CheckButton::with_label("Switch to tab when dragging files over tab label");
    drop_tab_check.set_active(app_cfg.change_tab_on_drop);
    general.append(&drop_tab_check);

    let desktop_new_win_check = CheckButton::with_label("Open desktop folders in a new window");
    desktop_new_win_check.set_active(app_cfg.desktop_folder_new_win);
    general.append(&desktop_new_win_check);

    notebook.append_page(&general, Some(&Label::new(Some("General"))));

    // ── 2. Display ──────────────────────────────────────────────────────────
    let display = make_tab_page();
    add_section_header(&display, "Appearance & Window Opacity");

    let alpha_scale = Scale::with_range(Orientation::Horizontal, 0.25, 1.0, 0.01);
    alpha_scale.set_value(app_cfg.bg_alpha);
    alpha_scale.set_width_request(200);
    alpha_scale.set_draw_value(true);
    add_labeled_row(&display, "Background Opacity (keeps text crisp):", &alpha_scale);

    add_section_header(&display, "Visibility & Panels");

    let show_hidden_check = CheckButton::with_label("Show hidden files by default");
    show_hidden_check.set_active(app_cfg.show_hidden);
    display.append(&show_hidden_check);

    let show_statusbar_check = CheckButton::with_label("Show status bar");
    show_statusbar_check.set_active(app_cfg.show_statusbar);
    display.append(&show_statusbar_check);

    let show_side_pane_check = CheckButton::with_label("Show side pane");
    show_side_pane_check.set_active(app_cfg.show_side_pane);
    display.append(&show_side_pane_check);

    let show_info_panel_check = CheckButton::with_label("Show info & KDE Connect panel");
    show_info_panel_check.set_active(app_cfg.show_info_panel);
    display.append(&show_info_panel_check);

    let pathbar_mode_check = CheckButton::with_label("Use breadcrumb buttons in location bar");
    pathbar_mode_check.set_active(app_cfg.pathbar_mode_buttons);
    display.append(&pathbar_mode_check);

    notebook.append_page(&display, Some(&Label::new(Some("Display"))));

    // ── 3. Layout ───────────────────────────────────────────────────────────
    let layout = make_tab_page();
    add_section_header(&layout, "Tabs");

    let always_tabs_check = CheckButton::with_label("Always show the tab bar");
    always_tabs_check.set_active(app_cfg.always_show_tabs);
    layout.append(&always_tabs_check);

    let max_tab_spin = SpinButton::with_range(12.0, 80.0, 1.0);
    max_tab_spin.set_value(app_cfg.max_tab_chars as f64);
    add_labeled_row(&layout, "Max width of tab label (characters):", &max_tab_spin);

    add_section_header(&layout, "Panes");

    let splitter_spin = SpinButton::with_range(140.0, 480.0, 8.0);
    splitter_spin.set_value(app_cfg.splitter_pos as f64);
    add_labeled_row(&layout, "Side pane width (px):", &splitter_spin);

    notebook.append_page(&layout, Some(&Label::new(Some("Layout"))));

    // ── 4. Volume Management ────────────────────────────────────────────────
    let volume = make_tab_page();
    add_section_header(&volume, "Removable Media");

    let mount_startup_check =
        CheckButton::with_label("Mount mountable volumes automatically on program startup");
    mount_startup_check.set_active(app_cfg.mount_on_startup);
    volume.append(&mount_startup_check);

    let mount_removable_check =
        CheckButton::with_label("Mount removable media automatically when they are inserted");
    mount_removable_check.set_active(app_cfg.mount_removable);
    volume.append(&mount_removable_check);

    let autorun_check =
        CheckButton::with_label("Show available options for removable media when inserted");
    autorun_check.set_active(app_cfg.autorun);
    volume.append(&autorun_check);

    let media_new_tab_check = CheckButton::with_label("Open mounted media in a new tab");
    media_new_tab_check.set_active(app_cfg.media_in_new_tab);
    volume.append(&media_new_tab_check);

    let close_unmount_check = CheckButton::with_label("Close tab when volume is unmounted");
    close_unmount_check.set_active(app_cfg.close_on_unmount);
    volume.append(&close_unmount_check);

    notebook.append_page(&volume, Some(&Label::new(Some("Volume Management"))));

    // ── 5. Advanced ─────────────────────────────────────────────────────────
    let advanced = make_tab_page();
    add_section_header(&advanced, "Home Directory");

    let home_row = GtkBox::new(Orientation::Horizontal, 6);
    let home_entry = Entry::new();
    home_entry.set_hexpand(true);
    home_entry.set_placeholder_text(Some("Default system home directory"));
    if let Some(h) = &app_cfg.home_path {
        home_entry.set_text(h);
    }
    let use_cur_btn = Button::with_label("Use Current");
    {
        let entry_ref = home_entry.clone();
        let cur = current_path;
        use_cur_btn.connect_clicked(move |_| entry_ref.set_text(&cur));
    }
    home_row.append(&home_entry);
    home_row.append(&use_cur_btn);
    advanced.append(&home_row);

    add_section_header(
        &advanced,
        "System GTK Config (~/.config/gtk-4.0/settings.ini)",
    );

    let tv = TextView::new();
    tv.set_monospace(true);
    tv.buffer().set_text(&gtk_cfg.raw_ini);
    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_min_content_height(180);
    scroller.set_child(Some(&tv));
    advanced.append(&scroller);

    notebook.append_page(&advanced, Some(&Label::new(Some("Advanced"))));

    // ── 6. Modules ──────────────────────────────────────────────────────────
    let modules = make_tab_page();
    add_section_header(&modules, "Built-in Integrations & Optional Features");

    let mod_grid = Grid::new();
    mod_grid.set_row_spacing(8);
    mod_grid.set_column_spacing(16);

    #[cfg(feature = "vte-terminal")]
    let vte_state = "Enabled (vte-terminal feature)";
    #[cfg(not(feature = "vte-terminal"))]
    let vte_state = "Built-in fallback shell (rebuild with --features vte-terminal for VTE)";

    let mod_rows = [
        ("Phone / Device Integration", "Active (Valent ca.andyholmes.Valent + KDE Connect)"),
        ("Embedded Terminal", vte_state),
        ("GTK Theme Engine", "Active (settings.ini + system @define-color gtk.css)"),
        ("Config Profile", "~/.config/pcmanfm/default/pcmanfm.conf"),
    ];
    for (idx, (k, v)) in mod_rows.iter().enumerate() {
        let kl = Label::new(Some(k));
        kl.set_halign(Align::Start);
        kl.add_css_class("typer-muted");
        let vl = Label::new(Some(v));
        vl.set_halign(Align::Start);
        vl.set_wrap(true);
        mod_grid.attach(&kl, 0, idx as i32, 1, 1);
        mod_grid.attach(&vl, 1, idx as i32, 1, 1);
    }
    modules.append(&mod_grid);

    let mod_note = Label::new(Some(
        "TypeR compiles modules directly via Cargo features instead of dynamic libfm .so plugins.",
    ));
    mod_note.set_halign(Align::Start);
    mod_note.set_wrap(true);
    mod_note.add_css_class("typer-muted");
    modules.append(&mod_note);

    notebook.append_page(&modules, Some(&Label::new(Some("Modules"))));

    root.append(&notebook);

    // ── Dialog Buttons ──────────────────────────────────────────────────────
    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    let cancel_btn = Button::with_label("Close");
    let apply_btn = Button::with_label("Apply");
    apply_btn.add_css_class("suggested-action");

    let w_close = win.clone();
    cancel_btn.connect_clicked(move |_| w_close.close());

    let tv_buf = tv.buffer();
    let w_apply = win.clone();
    apply_btn.connect_clicked(move |_| {
        let mut next_cfg = app_cfg.clone();

        next_cfg.bm_open_method = match bm_open.selected() {
            1 => FmOpenMethod::NewTab,
            2 => FmOpenMethod::NewWindow,
            3 => FmOpenMethod::LastActiveWindow,
            _ => FmOpenMethod::CurrentTab,
        };
        next_cfg.view_mode = match default_view.selected() {
            0 => ViewMode::Icons,
            1 => ViewMode::Compact,
            _ => ViewMode::Details,
        };
        next_cfg.dirs_first = dirs_check.is_active();
        next_cfg.focus_previous = focus_prev_check.is_active();
        next_cfg.change_tab_on_drop = drop_tab_check.is_active();
        next_cfg.desktop_folder_new_win = desktop_new_win_check.is_active();

        next_cfg.bg_alpha = alpha_scale.value().clamp(0.25, 1.0);
        next_cfg.show_hidden = show_hidden_check.is_active();
        next_cfg.show_statusbar = show_statusbar_check.is_active();
        next_cfg.show_side_pane = show_side_pane_check.is_active();
        next_cfg.show_info_panel = show_info_panel_check.is_active();
        next_cfg.pathbar_mode_buttons = pathbar_mode_check.is_active();

        next_cfg.always_show_tabs = always_tabs_check.is_active();
        next_cfg.max_tab_chars = max_tab_spin.value().round().clamp(12.0, 80.0) as u32;
        next_cfg.splitter_pos = splitter_spin.value().round().clamp(140.0, 480.0) as i32;

        next_cfg.mount_on_startup = mount_startup_check.is_active();
        next_cfg.mount_removable = mount_removable_check.is_active();
        next_cfg.autorun = autorun_check.is_active();
        next_cfg.media_in_new_tab = media_new_tab_check.is_active();
        next_cfg.close_on_unmount = close_unmount_check.is_active();

        let custom_home = home_entry.text().trim().to_string();
        next_cfg.home_path = if custom_home.is_empty() {
            None
        } else {
            Some(custom_home)
        };

        let start = tv_buf.start_iter();
        let end = tv_buf.end_iter();
        let raw = tv_buf.text(&start, &end, false).to_string();
        let parsed = GtkConfig::parse_ini(&raw);

        on_apply(next_cfg, parsed);
        w_apply.close();
    });

    btn_row.append(&cancel_btn);
    btn_row.append(&apply_btn);
    root.append(&btn_row);

    win.set_child(Some(&root));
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
        (
            "Type",
            if entry.is_symlink {
                format!("{} (Symlink)", entry.mime_label)
            } else {
                entry.mime_label.clone()
            },
        ),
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

pub fn show_error_dialog(parent: &ApplicationWindow, title: &str, message: &str) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(title)
        .default_width(400)
        .resizable(false)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(14);

    let row = GtkBox::new(Orientation::Horizontal, 12);
    let icon = gtk4::Image::from_icon_name("dialog-error");
    icon.set_pixel_size(32);
    icon.set_valign(Align::Start);

    let msg = Label::new(Some(message));
    msg.set_wrap(true);
    msg.set_selectable(true);
    msg.set_halign(Align::Start);
    msg.set_hexpand(true);

    row.append(&icon);
    row.append(&msg);
    body.append(&row);

    let ok_btn = Button::with_label("OK");
    ok_btn.set_halign(Align::End);
    ok_btn.add_css_class("suggested-action");
    let w_close = win.clone();
    ok_btn.connect_clicked(move |_| w_close.close());
    body.append(&ok_btn);

    let keys = gtk4::EventControllerKey::new();
    let w_esc = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk4::Key::Escape || key == gdk4::Key::Return || key == gdk4::Key::KP_Enter {
            w_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);

    win.set_child(Some(&body));
    win.present();
    ok_btn.grab_focus();
}
