use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, Entry, Grid, Label,
    Notebook, Orientation, PolicyType, Scale, ScrolledWindow, SpinButton, TextView, Window,
};

use crate::app_config::{DateFormat, FmAppConfig, FmOpenMethod, GtkConfig, ThemeMode, ViewMode};
use crate::vfs::{self, FileEntry};

fn make_tab_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 10);
    page.set_margin_start(14);
    page.set_margin_end(14);
    page.set_margin_top(14);
    page.set_margin_bottom(14);
    page
}

fn wrap_scroll(page: &GtkBox) -> ScrolledWindow {
    let scroller = ScrolledWindow::new();
    scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    scroller.set_child(Some(page));
    scroller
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

/// Expanded Dolphin-inspired 7-tab Preferences notebook:
/// General, Display, Layout, Confirmations, Volume Management, Advanced, Modules.
pub fn show_preferences_dialog(
    parent: &ApplicationWindow,
    app_cfg: FmAppConfig,
    gtk_cfg: GtkConfig,
    current_path: String,
    on_preview_alpha: Rc<dyn Fn(f64)>,
    on_apply: Rc<dyn Fn(FmAppConfig, GtkConfig)>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Preferences")
        .default_width(620)
        .default_height(560)
        .build();
    win.add_css_class("typer-window");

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
    add_section_header(&general, "Startup & Navigation");

    let bm_open = DropDown::from_strings(&[
        "Open in current tab",
        "Open in new tab",
        "Open in new window",
        "Open in last active window",
    ]);
    bm_open.set_selected(app_cfg.bm_open_method as u32);
    add_labeled_row(&general, "Open bookmarks with:", &bm_open);

    let start_home_check =
        CheckButton::with_label("Start on Home (Favorites) view when opened without a path");
    start_home_check.set_active(app_cfg.start_on_home);
    general.append(&start_home_check);

    let single_click_check = CheckButton::with_label("Open files and folders with a single click");
    single_click_check.set_active(app_cfg.single_click_open);
    general.append(&single_click_check);

    let focus_prev_check = CheckButton::with_label("Focus previous folder when going up");
    focus_prev_check.set_active(app_cfg.focus_previous);
    general.append(&focus_prev_check);

    let drop_tab_check = CheckButton::with_label("Switch to tab when dragging files over tab label");
    drop_tab_check.set_active(app_cfg.change_tab_on_drop);
    general.append(&drop_tab_check);

    let desktop_new_win_check = CheckButton::with_label(
        "Open desktop folders in a new window (pcmanfm.conf compat; desktop icons not built)",
    );
    desktop_new_win_check.set_active(app_cfg.desktop_folder_new_win);
    general.append(&desktop_new_win_check);

    add_section_header(&general, "View & Sorting Defaults");

    let default_view = DropDown::from_strings(&["Icon View", "Compact View", "Detailed List View"]);
    default_view.set_selected(match app_cfg.view_mode {
        ViewMode::Icons => 0,
        ViewMode::Compact => 1,
        ViewMode::Details => 2,
    });
    add_labeled_row(&general, "Default view mode:", &default_view);

    let default_sort_field = DropDown::from_strings(&["Name", "Size", "Modified", "Type"]);
    default_sort_field.set_selected(match app_cfg.sort_by.trim().to_lowercase().as_str() {
        "size" => 1,
        "mtime" => 2,
        "type" | "ext" => 3,
        _ => 0,
    });
    add_labeled_row(&general, "Default sort field:", &default_sort_field);

    let default_sort_desc_check = CheckButton::with_label("Reverse default sort order (descending)");
    default_sort_desc_check.set_active(app_cfg.sort_type.eq_ignore_ascii_case("descending"));
    general.append(&default_sort_desc_check);

    let dirs_check = CheckButton::with_label("Sort folders before files");
    dirs_check.set_active(app_cfg.dirs_first);
    general.append(&dirs_check);

    let natural_sort_check = CheckButton::with_label("Natural sorting (file2 before file10)");
    natural_sort_check.set_active(app_cfg.natural_sort);
    general.append(&natural_sort_check);

    let case_sensitive_sort_check = CheckButton::with_label("Case-sensitive sorting");
    case_sensitive_sort_check.set_active(app_cfg.case_sensitive_sort);
    general.append(&case_sensitive_sort_check);

    let expandable_folders_check =
        CheckButton::with_label("Allow expandable folder rows in Details view");
    expandable_folders_check.set_active(app_cfg.expandable_folders);
    general.append(&expandable_folders_check);

    let remember_view_props_check =
        CheckButton::with_label("Remember per-folder view properties (.directory)");
    remember_view_props_check.set_active(app_cfg.remember_view_props);
    general.append(&remember_view_props_check);

    notebook.append_page(&wrap_scroll(&general), Some(&Label::new(Some("General"))));

    // ── 2. Display ──────────────────────────────────────────────────────────
    let display = make_tab_page();
    add_section_header(&display, "Appearance & Window Opacity");

    let theme_mode_dd = DropDown::from_strings(&["System default", "Light", "Dark"]);
    theme_mode_dd.set_selected(match app_cfg.theme_mode {
        ThemeMode::System => 0,
        ThemeMode::Light => 1,
        ThemeMode::Dark => 2,
    });
    add_labeled_row(&display, "Color scheme:", &theme_mode_dd);

    let alpha_scale = Scale::with_range(Orientation::Horizontal, 0.25, 1.0, 0.01);
    alpha_scale.set_value(app_cfg.bg_alpha);
    alpha_scale.set_width_request(200);
    alpha_scale.set_draw_value(true);
    {
        let preview = on_preview_alpha.clone();
        alpha_scale.connect_value_changed(move |s| {
            preview(s.value().clamp(0.25, 1.0));
        });
    }
    add_labeled_row(&display, "Background Opacity (keeps text crisp):", &alpha_scale);

    add_section_header(&display, "Icon Sizes");

    let icon_size_spin = SpinButton::with_range(24.0, 96.0, 4.0);
    icon_size_spin.set_value(app_cfg.icon_size_px as f64);
    add_labeled_row(&display, "Icon view size (px):", &icon_size_spin);

    let compact_icon_spin = SpinButton::with_range(16.0, 48.0, 2.0);
    compact_icon_spin.set_value(app_cfg.compact_icon_size_px as f64);
    add_labeled_row(
        &display,
        "Details & Compact icon size (px):",
        &compact_icon_spin,
    );

    let icon_thumbnails_check =
        CheckButton::with_label("Show image thumbnails in Icon view");
    icon_thumbnails_check.set_active(app_cfg.show_icon_thumbnails);
    display.append(&icon_thumbnails_check);

    add_section_header(&display, "Details Columns & Formatting");

    let col_size_check = CheckButton::with_label("Show Size column");
    col_size_check.set_active(app_cfg.show_col_size);
    display.append(&col_size_check);

    let col_type_check = CheckButton::with_label("Show Type column");
    col_type_check.set_active(app_cfg.show_col_type);
    display.append(&col_type_check);

    let col_modified_check = CheckButton::with_label("Show Modified column");
    col_modified_check.set_active(app_cfg.show_col_modified);
    display.append(&col_modified_check);

    let col_perms_check = CheckButton::with_label("Show Permissions column (rwxr-xr-x)");
    col_perms_check.set_active(app_cfg.show_col_permissions);
    display.append(&col_perms_check);

    let date_format_dd =
        DropDown::from_strings(&["ISO (YYYY-MM-DD HH:MM)", "Relative (Today, 5m ago)"]);
    date_format_dd.set_selected(match app_cfg.date_format {
        DateFormat::Iso => 0,
        DateFormat::Relative => 1,
    });
    add_labeled_row(&display, "Date format:", &date_format_dd);

    let si_units_check =
        CheckButton::with_label("Use decimal SI units (KB, MB, GB) instead of binary (KiB, MiB)");
    si_units_check.set_active(app_cfg.use_si_units);
    display.append(&si_units_check);

    let full_path_title_check = CheckButton::with_label("Show full folder path in window title");
    full_path_title_check.set_active(app_cfg.show_full_path_in_title);
    display.append(&full_path_title_check);

    add_section_header(&display, "Visibility & Previews");

    let show_hidden_check = CheckButton::with_label("Show hidden files by default");
    show_hidden_check.set_active(app_cfg.show_hidden);
    display.append(&show_hidden_check);

    let pathbar_mode_check = CheckButton::with_label("Use breadcrumb buttons in location bar");
    pathbar_mode_check.set_active(app_cfg.pathbar_mode_buttons);
    display.append(&pathbar_mode_check);

    let preview_images_check = CheckButton::with_label("Show image thumbnails in Info panel");
    preview_images_check.set_active(app_cfg.preview_images_in_info);
    display.append(&preview_images_check);

    let preview_text_check = CheckButton::with_label("Show text file previews in Info panel");
    preview_text_check.set_active(app_cfg.preview_text_in_info);
    display.append(&preview_text_check);

    notebook.append_page(&wrap_scroll(&display), Some(&Label::new(Some("Display"))));

    // ── 3. Layout ───────────────────────────────────────────────────────────
    let layout = make_tab_page();
    add_section_header(&layout, "Tabs & Chrome");

    let always_tabs_check = CheckButton::with_label("Always show the tab bar");
    always_tabs_check.set_active(app_cfg.always_show_tabs);
    layout.append(&always_tabs_check);

    let max_tab_spin = SpinButton::with_range(12.0, 80.0, 1.0);
    max_tab_spin.set_value(app_cfg.max_tab_chars as f64);
    add_labeled_row(&layout, "Max width of tab label (characters):", &max_tab_spin);

    let show_toolbar_check =
        CheckButton::with_label("Show main toolbar (use Edit \u{2192} Preferences if hidden)");
    show_toolbar_check.set_active(app_cfg.tb.visible);
    layout.append(&show_toolbar_check);

    let show_statusbar_check = CheckButton::with_label("Show status bar");
    show_statusbar_check.set_active(app_cfg.show_statusbar);
    layout.append(&show_statusbar_check);

    add_section_header(&layout, "Side Pane, Info Panel & Terminal");

    let show_side_pane_check = CheckButton::with_label("Show side pane");
    show_side_pane_check.set_active(app_cfg.show_side_pane);
    layout.append(&show_side_pane_check);

    let splitter_spin = SpinButton::with_range(140.0, 480.0, 8.0);
    splitter_spin.set_value(app_cfg.splitter_pos as f64);
    add_labeled_row(&layout, "Side pane width (px):", &splitter_spin);

    let sidebar_compact_check =
        CheckButton::with_label("Start with side pane collapsed to icons only");
    sidebar_compact_check.set_active(app_cfg.sidebar_compact_default);
    layout.append(&sidebar_compact_check);

    let sidebar_auto_collapse_spin = SpinButton::with_range(0.0, 1400.0, 20.0);
    sidebar_auto_collapse_spin.set_value(app_cfg.sidebar_auto_collapse_width as f64);
    add_labeled_row(
        &layout,
        "Auto-collapse side pane below width (px, 0 = off):",
        &sidebar_auto_collapse_spin,
    );

    let show_info_panel_check = CheckButton::with_label("Show info & KDE Connect panel");
    show_info_panel_check.set_active(app_cfg.show_info_panel);
    layout.append(&show_info_panel_check);

    let info_auto_hide_spin = SpinButton::with_range(0.0, 1300.0, 20.0);
    info_auto_hide_spin.set_value(app_cfg.info_auto_hide_width as f64);
    add_labeled_row(
        &layout,
        "Auto-hide info panel below width (px, 0 = off):",
        &info_auto_hide_spin,
    );

    let terminal_height_spin = SpinButton::with_range(120.0, 450.0, 5.0);
    terminal_height_spin.set_value(app_cfg.terminal_height_px as f64);
    add_labeled_row(
        &layout,
        "Embedded terminal drawer height (px):",
        &terminal_height_spin,
    );

    let trash_count_check =
        CheckButton::with_label("Show item count next to Trash in side pane");
    trash_count_check.set_active(app_cfg.show_trash_count_in_sidebar);
    layout.append(&trash_count_check);

    add_section_header(&layout, "Home / Favorites View");

    let home_recent_dirs_check = CheckButton::with_label("Show Recent Folders on Home");
    home_recent_dirs_check.set_active(app_cfg.show_home_recent_dirs);
    layout.append(&home_recent_dirs_check);

    let home_recent_files_check = CheckButton::with_label("Show Recent Files on Home");
    home_recent_files_check.set_active(app_cfg.show_home_recent_files);
    layout.append(&home_recent_files_check);

    let max_recent_spin = SpinButton::with_range(5.0, 30.0, 1.0);
    max_recent_spin.set_value(app_cfg.max_recent_files as f64);
    add_labeled_row(&layout, "Maximum recent files shown:", &max_recent_spin);

    notebook.append_page(&wrap_scroll(&layout), Some(&Label::new(Some("Layout"))));

    // ── 4. Confirmations ────────────────────────────────────────────────────
    let confirmations = make_tab_page();
    add_section_header(&confirmations, "Ask for Confirmation Before");

    let confirm_trash_check = CheckButton::with_label("Moving items to Trash");
    confirm_trash_check.set_active(app_cfg.confirm_trash);
    confirmations.append(&confirm_trash_check);

    let confirm_delete_check = CheckButton::with_label("Permanently deleting items");
    confirm_delete_check.set_active(app_cfg.confirm_delete);
    confirmations.append(&confirm_delete_check);

    let confirm_close_tabs_check =
        CheckButton::with_label("Closing a window with multiple tabs open");
    confirm_close_tabs_check.set_active(app_cfg.confirm_close_multi_tabs);
    confirmations.append(&confirm_close_tabs_check);

    let confirm_note = Label::new(Some(
        "Permanent deletion bypasses the Trash and cannot be undone.",
    ));
    confirm_note.set_halign(Align::Start);
    confirm_note.set_wrap(true);
    confirm_note.add_css_class("typer-muted");
    confirmations.append(&confirm_note);

    notebook.append_page(
        &wrap_scroll(&confirmations),
        Some(&Label::new(Some("Confirmations"))),
    );

    // ── 5. Volume Management ────────────────────────────────────────────────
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

    let close_unmount_check =
        CheckButton::with_label("Return tab to Home when volume is unmounted");
    close_unmount_check.set_active(app_cfg.close_on_unmount);
    volume.append(&close_unmount_check);

    notebook.append_page(
        &wrap_scroll(&volume),
        Some(&Label::new(Some("Volume Management"))),
    );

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

    notebook.append_page(&wrap_scroll(&advanced), Some(&Label::new(Some("Advanced"))));

    // ── 7. Modules ──────────────────────────────────────────────────────────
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

    notebook.append_page(&wrap_scroll(&modules), Some(&Label::new(Some("Modules"))));

    root.append(&notebook);

    // ── Dialog Buttons ──────────────────────────────────────────────────────
    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    let cancel_btn = Button::with_label("Close");
    let apply_btn = Button::with_label("Apply");
    apply_btn.add_css_class("suggested-action");

    let applied = Rc::new(std::cell::Cell::new(false));
    let saved_alpha = app_cfg.bg_alpha;

    let w_close = win.clone();
    cancel_btn.connect_clicked(move |_| w_close.close());

    {
        let applied_chk = applied.clone();
        let revert = on_preview_alpha;
        win.connect_close_request(move |_| {
            if !applied_chk.get() {
                revert(saved_alpha);
            }
            glib::Propagation::Proceed
        });
    }

    let tv_buf = tv.buffer();
    let w_apply = win.clone();
    let applied_set = applied;
    apply_btn.connect_clicked(move |_| {
        let mut next_cfg = app_cfg.clone();

        next_cfg.bm_open_method = match bm_open.selected() {
            1 => FmOpenMethod::NewTab,
            2 => FmOpenMethod::NewWindow,
            3 => FmOpenMethod::LastActiveWindow,
            _ => FmOpenMethod::CurrentTab,
        };
        next_cfg.start_on_home = start_home_check.is_active();
        next_cfg.single_click_open = single_click_check.is_active();
        next_cfg.focus_previous = focus_prev_check.is_active();
        next_cfg.change_tab_on_drop = drop_tab_check.is_active();
        next_cfg.desktop_folder_new_win = desktop_new_win_check.is_active();

        next_cfg.view_mode = match default_view.selected() {
            0 => ViewMode::Icons,
            1 => ViewMode::Compact,
            _ => ViewMode::Details,
        };
        next_cfg.sort_by = match default_sort_field.selected() {
            1 => "size",
            2 => "mtime",
            3 => "type",
            _ => "name",
        }
        .to_string();
        next_cfg.sort_type = if default_sort_desc_check.is_active() {
            "descending"
        } else {
            "ascending"
        }
        .to_string();
        next_cfg.dirs_first = dirs_check.is_active();
        next_cfg.natural_sort = natural_sort_check.is_active();
        next_cfg.case_sensitive_sort = case_sensitive_sort_check.is_active();
        next_cfg.expandable_folders = expandable_folders_check.is_active();
        next_cfg.remember_view_props = remember_view_props_check.is_active();

        next_cfg.theme_mode = match theme_mode_dd.selected() {
            1 => ThemeMode::Light,
            2 => ThemeMode::Dark,
            _ => ThemeMode::System,
        };
        next_cfg.bg_alpha = alpha_scale.value().clamp(0.25, 1.0);
        next_cfg.icon_size_px = icon_size_spin.value().round().clamp(24.0, 96.0) as u32;
        next_cfg.compact_icon_size_px = compact_icon_spin.value().round().clamp(16.0, 48.0) as u32;
        next_cfg.show_icon_thumbnails = icon_thumbnails_check.is_active();
        next_cfg.show_col_size = col_size_check.is_active();
        next_cfg.show_col_type = col_type_check.is_active();
        next_cfg.show_col_modified = col_modified_check.is_active();
        next_cfg.show_col_permissions = col_perms_check.is_active();
        next_cfg.date_format = match date_format_dd.selected() {
            1 => DateFormat::Relative,
            _ => DateFormat::Iso,
        };
        next_cfg.use_si_units = si_units_check.is_active();
        next_cfg.show_full_path_in_title = full_path_title_check.is_active();
        next_cfg.show_hidden = show_hidden_check.is_active();
        next_cfg.pathbar_mode_buttons = pathbar_mode_check.is_active();
        next_cfg.preview_images_in_info = preview_images_check.is_active();
        next_cfg.preview_text_in_info = preview_text_check.is_active();

        next_cfg.always_show_tabs = always_tabs_check.is_active();
        next_cfg.max_tab_chars = max_tab_spin.value().round().clamp(12.0, 80.0) as u32;
        next_cfg.tb.visible = show_toolbar_check.is_active();
        next_cfg.show_statusbar = show_statusbar_check.is_active();
        next_cfg.show_side_pane = show_side_pane_check.is_active();
        next_cfg.splitter_pos = splitter_spin.value().round().clamp(140.0, 480.0) as i32;
        next_cfg.sidebar_compact_default = sidebar_compact_check.is_active();
        let sac = sidebar_auto_collapse_spin.value().round() as i32;
        next_cfg.sidebar_auto_collapse_width = if sac <= 0 { 0 } else { sac.clamp(600, 1400) };
        next_cfg.show_info_panel = show_info_panel_check.is_active();
        let iah = info_auto_hide_spin.value().round() as i32;
        next_cfg.info_auto_hide_width = if iah <= 0 { 0 } else { iah.clamp(500, 1300) };
        next_cfg.terminal_height_px = terminal_height_spin.value().round().clamp(120.0, 450.0) as i32;
        next_cfg.show_trash_count_in_sidebar = trash_count_check.is_active();
        next_cfg.show_home_recent_dirs = home_recent_dirs_check.is_active();
        next_cfg.show_home_recent_files = home_recent_files_check.is_active();
        next_cfg.max_recent_files = max_recent_spin.value().round().clamp(5.0, 30.0) as u32;

        next_cfg.confirm_trash = confirm_trash_check.is_active();
        next_cfg.confirm_delete = confirm_delete_check.is_active();
        next_cfg.confirm_close_multi_tabs = confirm_close_tabs_check.is_active();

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

        applied_set.set(true);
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
    win.add_css_class("typer-window");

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
    win.add_css_class("typer-window");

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
    win.add_css_class("typer-window");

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

pub fn show_confirm_dialog(
    parent: &ApplicationWindow,
    title: &str,
    message: &str,
    confirm_label: &str,
    destructive: bool,
    on_confirm: Rc<dyn Fn()>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(title)
        .default_width(400)
        .resizable(false)
        .build();
    win.add_css_class("typer-window");

    let body = GtkBox::new(Orientation::Vertical, 12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(14);

    let row = GtkBox::new(Orientation::Horizontal, 12);
    let icon = gtk4::Image::from_icon_name(if destructive {
        "dialog-warning"
    } else {
        "dialog-question"
    });
    icon.set_pixel_size(32);
    icon.set_valign(Align::Start);

    let msg = Label::new(Some(message));
    msg.set_wrap(true);
    msg.set_halign(Align::Start);
    msg.set_hexpand(true);

    row.append(&icon);
    row.append(&msg);
    body.append(&row);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);

    let cancel_btn = Button::with_label("Cancel");
    let w_cancel = win.clone();
    cancel_btn.connect_clicked(move |_| w_cancel.close());

    let confirm_btn = Button::with_label(confirm_label);
    confirm_btn.add_css_class(if destructive {
        "destructive-action"
    } else {
        "suggested-action"
    });
    let w_ok = win.clone();
    confirm_btn.connect_clicked(move |_| {
        w_ok.close();
        on_confirm();
    });

    btn_row.append(&cancel_btn);
    btn_row.append(&confirm_btn);
    body.append(&btn_row);

    let keys = gtk4::EventControllerKey::new();
    let w_esc = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk4::Key::Escape {
            w_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);

    win.set_child(Some(&body));
    win.present();
    if destructive {
        cancel_btn.grab_focus();
    } else {
        confirm_btn.grab_focus();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutorunAction {
    CurrentTab,
    NewTab,
    OpenTerminal,
    Ignore,
}

pub fn show_autorun_dialog(
    parent: &ApplicationWindow,
    volume_name: &str,
    mount_path: &str,
    on_choice: Rc<dyn Fn(AutorunAction)>,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(false)
        .title(format!("Removable Media — {}", volume_name))
        .default_width(420)
        .resizable(false)
        .build();
    win.add_css_class("typer-window");

    let body = GtkBox::new(Orientation::Vertical, 12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(14);

    let row = GtkBox::new(Orientation::Horizontal, 12);
    let icon = gtk4::Image::from_icon_name("drive-removable-media-usb");
    icon.set_pixel_size(32);
    icon.set_valign(Align::Start);
    let lbl = Label::new(Some(&format!(
        "\"{}\" was mounted at {}.\nChoose an action:",
        volume_name, mount_path
    )));
    lbl.set_wrap(true);
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    row.append(&icon);
    row.append(&lbl);
    body.append(&row);

    let actions = GtkBox::new(Orientation::Horizontal, 6);
    actions.set_halign(Align::End);

    for (label, action, suggested) in [
        ("Open Here", AutorunAction::CurrentTab, false),
        ("New Tab", AutorunAction::NewTab, true),
        ("Terminal", AutorunAction::OpenTerminal, false),
        ("Ignore", AutorunAction::Ignore, false),
    ] {
        let btn = Button::with_label(label);
        if suggested {
            btn.add_css_class("suggested-action");
        }
        let w = win.clone();
        let cb = on_choice.clone();
        btn.connect_clicked(move |_| {
            w.close();
            cb(action);
        });
        actions.append(&btn);
    }
    body.append(&actions);

    let keys = gtk4::EventControllerKey::new();
    let w_esc = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk4::Key::Escape {
            w_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);

    win.set_child(Some(&body));
    win.present();
}


