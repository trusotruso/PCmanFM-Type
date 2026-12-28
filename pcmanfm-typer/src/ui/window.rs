use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gio::prelude::*;
use gio::{Menu, SimpleAction};
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    GestureClick, Label, Orientation, Paned, PopoverMenuBar, Separator, Stack, ToggleButton,
};

use crate::app_config::{self, FmAppConfig, FmOpenMethod, GtkConfig, PanePrefs, ViewMode};
use crate::bookmarks;
use crate::connect_server;
use crate::history::{HistoryManager, UndoAction};
use crate::kdeconnect;
use crate::tab_page::FmTabPage;
use crate::theme;
use crate::ui::breadcrumb::BreadcrumbBar;
use crate::ui::bulk_rename_dialog;
use crate::ui::dialogs;
use crate::ui::file_pane::{FilePane, PaneCallbacks};
use crate::ui::info_panel::InfoPanel;
use crate::ui::search_dialog::{self, SearchDialogCallbacks};
use crate::ui::sidebar::{Sidebar, SidebarCallbacks};
use crate::ui::terminal::TerminalDrawer;
use crate::ui::transfer_dialog;
use crate::vfs;
use crate::volume_manager;

struct Clipboard {
    cut: bool,
    paths: Vec<PathBuf>,
}

fn set_system_file_clipboard(paths: &[PathBuf], cut: bool) {
    let Some(display) = gdk4::Display::default() else {
        return;
    };
    let uris: Vec<String> = paths
        .iter()
        .map(|p| gio::File::for_path(p).uri().to_string())
        .collect();
    if uris.is_empty() {
        return;
    }
    let gnome_payload = format!(
        "{}\n{}",
        if cut { "cut" } else { "copy" },
        uris.join("\n")
    );
    let uri_list_payload = format!("{}\r\n", uris.join("\r\n"));
    let p_gnome = gdk4::ContentProvider::for_bytes(
        "x-special/gnome-copied-files",
        &glib::Bytes::from_owned(gnome_payload.into_bytes()),
    );
    let p_uri = gdk4::ContentProvider::for_bytes(
        "text/uri-list",
        &glib::Bytes::from_owned(uri_list_payload.into_bytes()),
    );
    let union = gdk4::ContentProvider::new_union(&[p_gnome, p_uri]);
    let _ = display.clipboard().set_content(Some(&union));
}

fn sort_field_to_conf(field: vfs::SortField) -> &'static str {
    match field {
        vfs::SortField::Name => "name",
        vfs::SortField::Size => "size",
        vfs::SortField::Modified => "mtime",
        vfs::SortField::Type => "type",
    }
}

fn sort_dir_to_conf(dir: vfs::SortDir) -> &'static str {
    match dir {
        vfs::SortDir::Asc => "ascending",
        vfs::SortDir::Desc => "descending",
    }
}

pub struct SharedAppState {
    pub provider: CssProvider,
    pub app_cfg: Rc<RefCell<FmAppConfig>>,
    pub gtk_cfg: Rc<RefCell<GtkConfig>>,
    pub system_dark: Rc<RefCell<bool>>,
    pub portal_accent: Rc<RefCell<Option<String>>>,
    portal_queried: std::cell::Cell<bool>,
}

impl SharedAppState {
    pub fn init() -> Rc<Self> {
        let app_cfg = Rc::new(RefCell::new(FmAppConfig::load_from_profile()));
        let gtk_cfg = Rc::new(RefCell::new(GtkConfig::load_system()));
        let env_dark = std::env::var("GTK_THEME")
            .map(|t| t.to_lowercase().contains("dark"))
            .unwrap_or(false);
        let system_dark = Rc::new(RefCell::new(env_dark));
        let portal_accent: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let provider = CssProvider::new();
        theme::install_provider(&provider);
        {
            let cfg = app_cfg.borrow();
            let gtk = gtk_cfg.borrow();
            let is_dark = gtk.resolve_is_dark(cfg.theme_mode, env_dark);
            theme::apply_theme(&provider, &gtk, cfg.theme_mode, is_dark, cfg.bg_alpha, None);
        }

        let state = Rc::new(Self {
            provider,
            app_cfg,
            gtk_cfg,
            system_dark,
            portal_accent,
            portal_queried: std::cell::Cell::new(false),
        });
        state.refresh_portal_async();
        state
    }

    pub fn refresh_portal_async(self: &Rc<Self>) {
        if self.portal_queried.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        kdeconnect::run_async(app_config::query_system_portal_appearance, move |(dark, accent)| {
            if let Some(st) = weak.upgrade() {
                let prev_dark = *st.system_dark.borrow();
                let prev_accent = st.portal_accent.borrow().clone();
                *st.system_dark.borrow_mut() = dark;
                *st.portal_accent.borrow_mut() = accent.clone();
                if prev_dark != dark || prev_accent != accent {
                    st.apply_current_theme(None);
                }
            }
        });
    }

    pub fn apply_current_theme(&self, alpha_override: Option<f64>) {
        let cfg = self.app_cfg.borrow();
        let gtk = self.gtk_cfg.borrow();
        let alpha = alpha_override.unwrap_or(cfg.bg_alpha);
        let is_dark = gtk.resolve_is_dark(cfg.theme_mode, *self.system_dark.borrow());
        let accent = self.portal_accent.borrow();
        theme::apply_theme(
            &self.provider,
            &gtk,
            cfg.theme_mode,
            is_dark,
            alpha,
            accent.as_deref(),
        );
    }

    pub fn terminal_colors(
        &self,
        alpha_override: Option<f64>,
    ) -> (Option<gdk4::RGBA>, Option<gdk4::RGBA>) {
        let cfg = self.app_cfg.borrow();
        let gtk = self.gtk_cfg.borrow();
        let alpha = alpha_override.unwrap_or(cfg.bg_alpha);
        let is_dark = gtk.resolve_is_dark(cfg.theme_mode, *self.system_dark.borrow());
        let live_theme = gtk4::Settings::default()
            .and_then(|s| s.gtk_theme_name())
            .map(|s| s.to_string())
            .unwrap_or_default();
        theme::resolve_terminal_colors(&gtk, is_dark, alpha, &live_theme)
    }
}

fn parse_default_sort(cfg: &FmAppConfig) -> (vfs::SortField, vfs::SortDir) {
    let field = match cfg.sort_by.trim().to_lowercase().as_str() {
        "size" => vfs::SortField::Size,
        "mtime" => vfs::SortField::Modified,
        "type" | "ext" => vfs::SortField::Type,
        _ => vfs::SortField::Name,
    };
    let dir = if cfg.sort_type.eq_ignore_ascii_case("descending") {
        vfs::SortDir::Desc
    } else {
        vfs::SortDir::Asc
    };
    (field, dir)
}

fn format_selection_status(entries: &[vfs::FileEntry], use_si: bool) -> String {
    match entries.len() {
        0 => String::new(),
        1 => {
            let e = &entries[0];
            if e.is_dir {
                format!("\"{}\" Folder", e.name)
            } else {
                format!(
                    "\"{}\" ({}, {})",
                    e.name,
                    vfs::format_bytes_with(e.size, use_si),
                    e.mime_label
                )
            }
        }
        n => {
            let mut has_file = false;
            let mut total_size = 0u64;
            for e in entries {
                if !e.is_dir {
                    has_file = true;
                    total_size = total_size.saturating_add(e.size);
                }
            }
            if has_file {
                format!(
                    "{} items selected ({})",
                    n,
                    vfs::format_bytes_with(total_size, use_si)
                )
            } else {
                format!("{} folders selected", n)
            }
        }
    }
}

fn format_folder_status(cur_path: &std::path::Path, show_hidden: bool) -> String {
    let (mut visible_n, mut hidden_n) = (0usize, 0usize);
    if let Ok(iter) = std::fs::read_dir(cur_path) {
        for ent in iter.flatten() {
            let is_dot = ent.file_name().to_string_lossy().starts_with('.');
            if is_dot {
                hidden_n += 1;
                if show_hidden {
                    visible_n += 1;
                }
            } else {
                visible_n += 1;
            }
        }
    }
    if hidden_n > 0 && !show_hidden {
        format!("{} item(s) ({} hidden)", visible_n, hidden_n)
    } else {
        format!("{} item(s)", visible_n)
    }
}

fn is_text_input_focused(win: &ApplicationWindow) -> bool {
    gtk4::prelude::GtkWindowExt::focus(win)
        .map(|fw| fw.is::<gtk4::Editable>() || fw.is::<gtk4::TextView>())
        .unwrap_or(false)
}

fn build_menu_model() -> Menu {
    let menubar = Menu::new();

    let file_menu = Menu::new();
    file_menu.append(Some("New _Tab\tCtrl+T"), Some("win.new-tab"));
    file_menu.append(Some("New _Folder\tF10"), Some("win.new-folder"));
    file_menu.append(Some("Create Empty _File"), Some("win.new-file"));
    file_menu.append(Some("_Close Tab\tCtrl+W"), Some("win.close-tab"));
    file_menu.append(Some("_Quit\tCtrl+Q"), Some("win.quit"));
    menubar.append_submenu(Some("_File"), &file_menu);

    let edit_menu = Menu::new();
    edit_menu.append(Some("_Undo\tCtrl+Z"), Some("win.undo"));
    edit_menu.append(Some("_Redo\tCtrl+Shift+Z"), Some("win.redo"));
    edit_menu.append(Some("Cu_t\tCtrl+X"), Some("win.cut"));
    edit_menu.append(Some("_Copy\tCtrl+C"), Some("win.copy"));
    edit_menu.append(Some("_Paste\tCtrl+V"), Some("win.paste"));
    edit_menu.append(Some("Select _All\tCtrl+A"), Some("win.select-all"));
    edit_menu.append(Some("Re_name...\tF2"), Some("win.rename"));
    edit_menu.append(Some("Move to _Trash\tDel"), Some("win.trash"));
    edit_menu.append(Some("_Preferences"), Some("win.preferences"));
    menubar.append_submenu(Some("_Edit"), &edit_menu);

    let view_menu = Menu::new();
    view_menu.append(Some("_Reload\tF5"), Some("win.reload"));
    view_menu.append(Some("Show _Hidden\tCtrl+H"), Some("win.toggle-hidden"));
    view_menu.append(Some("_Icon View\tCtrl+1"), Some("win.view-icons"));
    view_menu.append(Some("_Compact View\tCtrl+2"), Some("win.view-compact"));
    view_menu.append(Some("_Detailed List View\tCtrl+3"), Some("win.view-details"));
    let sort_menu = Menu::new();
    sort_menu.append(Some("By _Name"), Some("win.sort-name"));
    sort_menu.append(Some("By _Size"), Some("win.sort-size"));
    sort_menu.append(Some("By _Modified"), Some("win.sort-modified"));
    sort_menu.append(Some("By _Type"), Some("win.sort-type"));
    sort_menu.append(Some("_Reverse Order"), Some("win.sort-reverse"));
    view_menu.append_submenu(Some("_Sort"), &sort_menu);
    view_menu.append(Some("Side _Pane\tF9"), Some("win.toggle-sidebar"));
    view_menu.append(Some("_Compact Side Pane"), Some("win.toggle-sidebar-compact"));
    view_menu.append(Some("_Split View\tF3"), Some("win.toggle-split"));
    view_menu.append(Some("_Info Panel\tF11"), Some("win.toggle-info"));
    view_menu.append(Some("Status _Bar\tCtrl+B"), Some("win.toggle-statusbar"));
    view_menu.append(Some("_Filter Bar\tCtrl+I"), Some("win.toggle-filter"));
    view_menu.append(
        Some("Save _View Properties for This Folder"),
        Some("win.save-folder-props"),
    );
    menubar.append_submenu(Some("_View"), &view_menu);

    let bookmarks_menu = Menu::new();
    bookmarks_menu.append(Some("_Add to Bookmarks\tCtrl+D"), Some("win.add-bookmark"));
    menubar.append_submenu(Some("_Bookmarks"), &bookmarks_menu);

    let go_menu = Menu::new();
    go_menu.append(Some("_Back\tAlt+Left"), Some("win.go-back"));
    go_menu.append(Some("_Forward\tAlt+Right"), Some("win.go-forward"));
    go_menu.append(Some("_Parent Folder\tAlt+Up"), Some("win.go-up"));
    go_menu.append(Some("_Favorites (Home)"), Some("win.go-favorites"));
    go_menu.append(Some("_Home Folder\tAlt+Home"), Some("win.go-home"));
    go_menu.append(Some("_Connect to Server..."), Some("win.connect-server"));
    menubar.append_submenu(Some("_Go"), &go_menu);

    let tools_menu = Menu::new();
    tools_menu.append(Some("_Search Files...\tCtrl+F"), Some("win.search"));
    tools_menu.append(Some("Open _Terminal Here\tF4"), Some("win.toggle-terminal"));
    tools_menu.append(
        Some("_Refresh Valent / KDE Connect Devices"),
        Some("win.refresh-devices"),
    );
    menubar.append_submenu(Some("_Tools"), &tools_menu);

    let help_menu = Menu::new();
    help_menu.append(Some("_About PCManFM-TypeR"), Some("win.about"));
    menubar.append_submenu(Some("_Help"), &help_menu);

    menubar
}

pub fn build_main_window_with_state(
    app: &Application,
    shared: &Rc<SharedAppState>,
    initial_paths: Vec<PathBuf>,
) {
    let app_cfg = shared.app_cfg.clone();
    let history = Rc::new(RefCell::new(HistoryManager::new(40)));
    let clipboard: Rc<RefCell<Option<Clipboard>>> = Rc::new(RefCell::new(None));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("PCManFM")
        .default_width(app_cfg.borrow().win_width)
        .default_height(app_cfg.borrow().win_height)
        .build();
    window.add_css_class("typer-window");

    let root = GtkBox::new(Orientation::Vertical, 0);

    // 1. Classic PCManFM Menu Bar
    let menubar_model = build_menu_model();
    let menubar = PopoverMenuBar::from_model(Some(&menubar_model));
    menubar.add_css_class("typer-menubar");
    root.append(&menubar);

    // Status bar declared early so callbacks can report clean PCManFM folder stats
    let status_bar = GtkBox::new(Orientation::Horizontal, 10);
    status_bar.add_css_class("typer-statusbar");
    status_bar.set_margin_start(10);
    status_bar.set_margin_end(10);
    status_bar.set_margin_top(4);
    status_bar.set_margin_bottom(4);
    let status_lbl = Label::new(Some("Ready"));
    status_lbl.set_halign(Align::Start);
    status_lbl.set_hexpand(true);
    let count_lbl = Label::new(Some(""));
    count_lbl.add_css_class("typer-muted");
    count_lbl.add_css_class("typer-mono");
    status_bar.append(&status_lbl);
    status_bar.append(&count_lbl);
    status_bar.set_visible(app_cfg.borrow().show_statusbar);

    let set_status: Rc<dyn Fn(String)> = {
        let lbl = status_lbl.clone();
        Rc::new(move |msg: String| lbl.set_text(&msg))
    };
    let show_error: Rc<dyn Fn(String, String)> = {
        let win = window.clone();
        Rc::new(move |title: String, msg: String| {
            dialogs::show_error_dialog(&win, &title, &msg);
        })
    };

    let toolbar_nav_slot: Rc<RefCell<Option<Rc<dyn Fn(PathBuf)>>>> = Rc::new(RefCell::new(None));
    let toolbar_nav_fn: Rc<dyn Fn(PathBuf)> = {
        let slot = toolbar_nav_slot.clone();
        Rc::new(move |p| {
            if let Some(cb) = slot.borrow().as_ref() {
                cb(p);
            }
        })
    };
    let toolbar_breadcrumb = Rc::new(BreadcrumbBar::new(toolbar_nav_fn.clone()));
    toolbar_breadcrumb.set_force_entry(!app_cfg.borrow().pathbar_mode_buttons);

    // 2. Classic PCManFM Toolbar with unified Path Bar
    let toolbar = GtkBox::new(Orientation::Horizontal, 4);
    toolbar.add_css_class("typer-chrome");
    toolbar.set_margin_start(6);
    toolbar.set_margin_end(6);
    toolbar.set_margin_top(3);
    toolbar.set_margin_bottom(3);

    let new_tab_btn = Button::from_icon_name("tab-new-symbolic");
    new_tab_btn.add_css_class("flat");
    new_tab_btn.set_tooltip_text(Some("New Tab (Ctrl+T)"));

    let back_btn = Button::from_icon_name("go-previous-symbolic");
    back_btn.add_css_class("flat");
    back_btn.set_tooltip_text(Some("Back (Alt+Left)"));
    let fwd_btn = Button::from_icon_name("go-next-symbolic");
    fwd_btn.add_css_class("flat");
    fwd_btn.set_tooltip_text(Some("Forward (Alt+Right)"));
    let up_btn = Button::from_icon_name("go-up-symbolic");
    up_btn.add_css_class("flat");
    up_btn.set_tooltip_text(Some("Parent Folder (Alt+Up)"));
    let home_btn = Button::from_icon_name("go-home-symbolic");
    home_btn.add_css_class("flat");
    home_btn.set_tooltip_text(Some("Home / Favorites"));
    let refresh_btn = Button::from_icon_name("view-refresh-symbolic");
    refresh_btn.add_css_class("flat");
    refresh_btn.set_tooltip_text(Some("Reload (F5)"));

    let view_group = GtkBox::new(Orientation::Horizontal, 0);
    view_group.add_css_class("linked");
    let icons_btn = ToggleButton::new();
    icons_btn.set_icon_name("view-grid-symbolic");
    icons_btn.set_tooltip_text(Some("Icon View (Ctrl+1)"));
    let compact_btn = ToggleButton::new();
    compact_btn.set_icon_name("view-list-bullet-symbolic");
    compact_btn.set_tooltip_text(Some("Compact View (Ctrl+2)"));
    compact_btn.set_group(Some(&icons_btn));
    let details_btn = ToggleButton::new();
    details_btn.set_icon_name("view-list-symbolic");
    details_btn.set_tooltip_text(Some("Detailed List View (Ctrl+3)"));
    details_btn.set_group(Some(&icons_btn));

    match app_cfg.borrow().view_mode {
        ViewMode::Icons => icons_btn.set_active(true),
        ViewMode::Compact => compact_btn.set_active(true),
        ViewMode::Details => details_btn.set_active(true),
    }

    view_group.append(&icons_btn);
    view_group.append(&compact_btn);
    view_group.append(&details_btn);

    let search_btn = Button::from_icon_name("system-search-symbolic");
    search_btn.add_css_class("flat");
    search_btn.set_tooltip_text(Some("Semantic & Exact File Search (Ctrl+F)"));

    let split_btn = Button::from_icon_name("view-dual-symbolic");
    split_btn.add_css_class("flat");
    split_btn.set_tooltip_text(Some("Split View (F3)"));

    let term_btn = Button::from_icon_name("utilities-terminal-symbolic");
    term_btn.add_css_class("flat");
    term_btn.set_tooltip_text(Some("Terminal Drawer (F4)"));

    let prefs_btn = Button::from_icon_name("preferences-system-symbolic");
    prefs_btn.add_css_class("flat");
    prefs_btn.set_tooltip_text(Some("Preferences"));

    toolbar.append(&new_tab_btn);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&back_btn);
    toolbar.append(&fwd_btn);
    toolbar.append(&up_btn);
    toolbar.append(&home_btn);
    toolbar.append(&refresh_btn);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&view_group);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&toolbar_breadcrumb.root);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&search_btn);
    toolbar.append(&split_btn);
    toolbar.append(&term_btn);
    toolbar.append(&prefs_btn);
    toolbar.set_visible(app_cfg.borrow().tb.visible);
    root.append(&toolbar);

    // Body layout: Sidebar | Center (TabBar + Panes + Terminal) | Info Panel
    let body = GtkBox::new(Orientation::Horizontal, 0);
    body.set_vexpand(true);

    let center_col = GtkBox::new(Orientation::Vertical, 0);
    center_col.set_hexpand(true);
    center_col.set_vexpand(true);

    let tab_bar = GtkBox::new(Orientation::Horizontal, 2);
    tab_bar.add_css_class("typer-tabbar");
    tab_bar.set_margin_start(4);
    tab_bar.set_margin_end(4);
    tab_bar.set_margin_top(2);
    tab_bar.set_margin_bottom(2);

    let tab_stack = Stack::new();
    tab_stack.set_hexpand(true);
    tab_stack.set_vexpand(true);
    tab_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    tab_stack.set_transition_duration(120);

    center_col.append(&tab_bar);
    center_col.append(&tab_stack);

    let default_home = app_cfg
        .borrow()
        .home_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));

    let tabs: Rc<RefCell<Vec<(String, Rc<FmTabPage>)>>> = Rc::new(RefCell::new(Vec::new()));
    let active_tab_idx: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
    let next_tab_seq: Rc<RefCell<u64>> = Rc::new(RefCell::new(0));

    let info_panel_slot: Rc<RefCell<Option<Rc<InfoPanel>>>> = Rc::new(RefCell::new(None));
    let term_slot: Rc<RefCell<Option<Rc<TerminalDrawer>>>> = Rc::new(RefCell::new(None));
    let rebuild_tabs_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let create_tab_slot: Rc<RefCell<Option<Rc<dyn Fn(PathBuf)>>>> = Rc::new(RefCell::new(None));
    let toggle_hidden_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let sidebar_slot: Rc<RefCell<Option<(Rc<Sidebar>, SidebarCallbacks)>>> =
        Rc::new(RefCell::new(None));
    let left_paned_slot: Rc<RefCell<Option<Paned>>> = Rc::new(RefCell::new(None));
    let sidebar_user_compact: Rc<std::cell::Cell<Option<bool>>> =
        Rc::new(std::cell::Cell::new(None));
    let snapping_sidebar: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));
    let info_auto_hidden: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));
    let cached_devices: Rc<RefCell<Vec<kdeconnect::KdeDevice>>> = Rc::new(RefCell::new(Vec::new()));

    let active_tab_fn: Rc<dyn Fn() -> Rc<FmTabPage>> = {
        let t = tabs.clone();
        let idx = active_tab_idx.clone();
        Rc::new(move || {
            let list = t.borrow();
            let i = (*idx.borrow()).min(list.len().saturating_sub(1));
            list[i].1.clone()
        })
    };

    let active_pane_fn: Rc<dyn Fn() -> Rc<FilePane>> = {
        let at = active_tab_fn.clone();
        Rc::new(move || at().active_pane())
    };

    let fs_cache: Rc<RefCell<(Option<PathBuf>, bool, String)>> =
        Rc::new(RefCell::new((None, false, String::new())));

    let sync_window_summary: Rc<dyn Fn()> = {
        let at = active_tab_fn.clone();
        let win = window.clone();
        let slbl = status_lbl.clone();
        let clbl = count_lbl.clone();
        let rb_tabs = rebuild_tabs_slot.clone();
        let term = term_slot.clone();
        let ibtn = icons_btn.clone();
        let cbtn = compact_btn.clone();
        let dbtn = details_btn.clone();
        let tb_bc = toolbar_breadcrumb.clone();
        let tb_nav = toolbar_nav_fn.clone();
        let cfg_sync = app_cfg.clone();
        let fs_cache_ref = fs_cache;
        Rc::new(move || {
            let tab = at();
            let is_split = *tab.split_view.borrow();
            let (force_entry, show_full_title, use_si) = {
                let c = cfg_sync.borrow();
                (
                    !c.pathbar_mode_buttons,
                    c.show_full_path_in_title,
                    c.use_si_units,
                )
            };
            tab.left.set_breadcrumb_visible(is_split);
            tab.right.set_breadcrumb_visible(is_split);
            tab.left.set_breadcrumb_force_entry(force_entry);
            tab.right.set_breadcrumb_force_entry(force_entry);

            let pane = tab.active_pane();
            let (cur_path, show_hidden, cur_view, is_home) = {
                let st = pane.state.borrow();
                (st.path.clone(), st.show_hidden, st.view_mode, st.is_home)
            };
            tb_bc.set_force_entry(force_entry);
            if is_home {
                tb_bc.set_home(true);
                win.set_title(Some("Home — PCManFM"));
                slbl.set_text("Quick Access — Home");
                clbl.set_text("");
            } else {
                tb_bc.set_path(&cur_path, true, tb_nav.clone());

                let title_part = if show_full_title {
                    cur_path.to_string_lossy().to_string()
                } else {
                    cur_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "/".to_string())
                };
                win.set_title(Some(&format!("{} — PCManFM", title_part)));

                let selected = pane.selected_entries();
                if !selected.is_empty() {
                    slbl.set_text(&format_selection_status(&selected, use_si));
                } else {
                    slbl.set_text(&format_folder_status(&cur_path, show_hidden));
                }

                let fs_text = {
                    let cache = fs_cache_ref.borrow();
                    if cache.0.as_deref() == Some(cur_path.as_path()) && cache.1 == use_si {
                        cache.2.clone()
                    } else {
                        drop(cache);
                        let queried = gio::File::for_path(&cur_path)
                            .query_filesystem_info(
                                "filesystem::free,filesystem::size",
                                gio::Cancellable::NONE,
                            )
                            .ok()
                            .and_then(|info| {
                                if info.has_attribute("filesystem::free")
                                    && info.has_attribute("filesystem::size")
                                {
                                    let free = info.attribute_uint64("filesystem::free");
                                    let total = info.attribute_uint64("filesystem::size");
                                    Some(format!(
                                        "Free space: {} (Total: {})",
                                        vfs::format_bytes_with(free, use_si),
                                        vfs::format_bytes_with(total, use_si)
                                    ))
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_default();
                        *fs_cache_ref.borrow_mut() =
                            (Some(cur_path.clone()), use_si, queried.clone());
                        queried
                    }
                };
                clbl.set_text(&fs_text);
            }

            match cur_view {
                ViewMode::Icons => ibtn.set_active(true),
                ViewMode::Compact => cbtn.set_active(true),
                ViewMode::Details => dbtn.set_active(true),
            }

            if let Some(t) = term.borrow().as_ref() {
                t.set_cwd(&cur_path);
            }
            if let Some(cb) = rb_tabs.borrow().as_ref() {
                cb();
            }
        })
    };

    *toolbar_nav_slot.borrow_mut() = Some({
        let ap = active_pane_fn.clone();
        let sync = sync_window_summary.clone();
        Rc::new(move |path| {
            ap().navigate_to(path);
            sync();
        })
    });

    let refresh_active: Rc<dyn Fn()> = {
        let at = active_tab_fn.clone();
        let sync = sync_window_summary.clone();
        Rc::new(move || {
            let tab = at();
            let is_left = *tab.active_is_left.borrow();
            let is_split = *tab.split_view.borrow();
            tab.left.refresh(is_left);
            if is_split {
                tab.right.refresh(!is_left);
            }
            sync();
        })
    };

    let do_drop_files: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)> = {
        let win_drop = window.clone();
        let cfg_drop = app_cfg.clone();
        let hist = history.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        Rc::new(move |sources, dest_dir, is_copy| {
            let use_si = cfg_drop.borrow().use_si_units;
            let hist_d = hist.clone();
            let rb_d = rb.clone();
            let st_d = st.clone();
            let er_d = er.clone();
            transfer_dialog::start_transfer(
                &win_drop,
                sources,
                dest_dir,
                is_copy,
                use_si,
                Rc::new(move |outcome| {
                    let count = outcome.completed.len();
                    for item in outcome.completed {
                        if is_copy {
                            hist_d
                                .borrow_mut()
                                .push(UndoAction::Created { path: item.dst });
                        } else {
                            hist_d.borrow_mut().push(UndoAction::Moved {
                                from: item.src,
                                to: item.dst,
                            });
                        }
                    }
                    if count > 0 {
                        rb_d();
                    }
                    if outcome.cancelled {
                        st_d(format!(
                            "Transfer cancelled ({} completed, {} skipped)",
                            count, outcome.skipped
                        ));
                    } else if count > 0 || outcome.skipped > 0 {
                        let verb = if is_copy { "Copied" } else { "Moved" };
                        if outcome.skipped > 0 {
                            st_d(format!(
                                "{} {} item(s), skipped {}",
                                verb, count, outcome.skipped
                            ));
                        } else {
                            st_d(format!("{} {} item(s)", verb, count));
                        }
                    }
                    if let Some(msg) = outcome.first_error {
                        er_d(
                            if is_copy { "Copy Failed" } else { "Move Failed" }.into(),
                            msg,
                        );
                    }
                }),
            );
        })
    };

    let create_tab_at: Rc<dyn Fn(PathBuf)> = {
        let tabs_ref = tabs.clone();
        let idx_ref = active_tab_idx.clone();
        let seq_ref = next_tab_seq.clone();
        let stack_ref = tab_stack.clone();
        let cfg_ref = app_cfg.clone();
        let ip_slot = info_panel_slot.clone();
        let hist_ref = history.clone();
        let clip_ref = clipboard.clone();
        let win_ref = window.clone();
        let status_ref = set_status.clone();
        let err_ref = show_error.clone();
        let rb_ref = refresh_active.clone();
        let drop_ref = do_drop_files.clone();
        let rb_tabs_slot = rebuild_tabs_slot.clone();
        let sync_ref = sync_window_summary.clone();
        let ct_slot = create_tab_slot.clone();
        let th_slot = toggle_hidden_slot.clone();
        let tm_slot = term_slot.clone();
        let cd_ref = cached_devices.clone();
        let sb_slot_ref = sidebar_slot.clone();

        Rc::new(move |initial_path: PathBuf| {
            let tab_num = {
                let mut s = seq_ref.borrow_mut();
                *s += 1;
                *s
            };
            let tab_id = format!("tab_{}", tab_num);
            let active_is_left: Rc<RefCell<bool>> = Rc::new(RefCell::new(true));

            let make_pane_cbs = |is_left: bool,
                                 active_left_flag: Rc<RefCell<bool>>,
                                 left_slot: Rc<RefCell<Option<Rc<FilePane>>>>,
                                 right_slot: Rc<RefCell<Option<Rc<FilePane>>>>|
             -> PaneCallbacks {
                let tp_lp = left_slot.clone();
                let tp_rp = right_slot.clone();
                let target_pane = move || -> Option<Rc<FilePane>> {
                    if is_left {
                        tp_lp.borrow().clone()
                    } else {
                        tp_rp.borrow().clone()
                    }
                };

                let al_focus = active_left_flag.clone();
                let lp_focus = left_slot.clone();
                let rp_focus = right_slot.clone();
                let sync_focus = sync_ref.clone();
                let al_open = active_left_flag.clone();
                let lp_open = left_slot.clone();
                let rp_open = right_slot.clone();

                let tp_nav = target_pane.clone();
                let rb_tabs_nav = rb_tabs_slot.clone();
                let sync_nav = sync_ref.clone();
                let ct_cb = ct_slot.clone();
                let th_cb = th_slot.clone();
                let tm_cb = tm_slot.clone();
                let devs_sel = cd_ref.clone();
                let devs_ctx = cd_ref.clone();
                let devs_upd = cd_ref.clone();
                let sb_slot_upd = sb_slot_ref.clone();

                let ip = ip_slot.clone();
                let slbl_sel = status_lbl.clone();
                let lp_sel = left_slot.clone();
                let rp_sel = right_slot.clone();
                let al_sel = active_left_flag.clone();
                let status_sel = status_ref.clone();
                let err_sel = err_ref.clone();
                let hist_sel = hist_ref.clone();
                let rb_sel = rb_ref.clone();
                let cfg_sel = cfg_ref.clone();
                let cfg_it = cfg_ref.clone();
                let win_it = win_ref.clone();
                let hist_tr = hist_ref.clone();
                let rb_tr = rb_ref.clone();
                let status_tr = status_ref.clone();
                let err_tr = err_ref.clone();
                let cfg_tr = cfg_ref.clone();
                let win_tr = win_ref.clone();
                let rb_rs = rb_ref.clone();
                let status_rs = status_ref.clone();
                let err_rs = err_ref.clone();
                let rb_dp = rb_ref.clone();
                let status_dp = status_ref.clone();
                let err_dp = err_ref.clone();
                let cfg_dp = cfg_ref.clone();
                let win_dp = win_ref.clone();
                let win_ren = win_ref.clone();
                let hist_ren = hist_ref.clone();
                let rb_ren = rb_ref.clone();
                let status_ren = status_ref.clone();
                let err_ren = err_ref.clone();
                let win_br = win_ref.clone();
                let hist_br = hist_ref.clone();
                let rb_br = rb_ref.clone();
                let status_br = status_ref.clone();
                let err_br = err_ref.clone();
                let clip_cp = clip_ref.clone();
                let status_cp = status_ref.clone();
                let clip_ct = clip_ref.clone();
                let status_ct = status_ref.clone();
                let clip_pa = clip_ref.clone();
                let win_pa = win_ref.clone();
                let cfg_pa = cfg_ref.clone();
                let hist_pa = hist_ref.clone();
                let rb_pa = rb_ref.clone();
                let status_pa = status_ref.clone();
                let err_pa = err_ref.clone();
                let drop_cb = drop_ref.clone();
                let win_pr = win_ref.clone();
                let rb_pr = rb_ref.clone();
                let win_nf = win_ref.clone();
                let hist_nf = hist_ref.clone();
                let rb_nf = rb_ref.clone();
                let status_nf = status_ref.clone();
                let err_nf = err_ref.clone();
                let win_nfi = win_ref.clone();
                let hist_nfi = hist_ref.clone();
                let rb_nfi = rb_ref.clone();
                let status_nfi = status_ref.clone();
                let err_nfi = err_ref.clone();
                let status_sfp = status_ref.clone();
                let err_sfp = err_ref.clone();
                let hist_arc = hist_ref.clone();
                let err_open = err_ref.clone();

                PaneCallbacks {
                    on_focus: Rc::new(move || {
                        if *al_focus.borrow() != is_left {
                            *al_focus.borrow_mut() = is_left;
                            if let Some(lp) = lp_focus.borrow().as_ref() {
                                lp.set_active_visual(is_left);
                            }
                            if let Some(rp) = rp_focus.borrow().as_ref() {
                                rp.set_active_visual(!is_left);
                            }
                            sync_focus();
                        }
                    }),
                    on_navigate: Rc::new(move |path| {
                        if let Some(p) = tp_nav() {
                            p.navigate_to(path);
                        }
                        sync_nav();
                        if let Some(cb) = rb_tabs_nav.borrow().as_ref() {
                            cb();
                        }
                    }),
                    on_open_new_tab: Rc::new(move |path| {
                        if let Some(cb) = ct_cb.borrow().as_ref() {
                            cb(path);
                        }
                    }),
                    on_selection_changed: Rc::new(move |entries| {
                        let is_active_pane = *al_sel.borrow() == is_left;
                        if is_active_pane {
                            if entries.is_empty() {
                                let pane_opt = if is_left {
                                    lp_sel.borrow().clone()
                                } else {
                                    rp_sel.borrow().clone()
                                };
                                if let Some(p) = pane_opt {
                                    let (cur_path, show_hidden, is_home) = {
                                        let st = p.state.borrow();
                                        (st.path.clone(), st.show_hidden, st.is_home)
                                    };
                                    if is_home {
                                        slbl_sel.set_text("Quick Access — Home");
                                    } else {
                                        slbl_sel.set_text(&format_folder_status(&cur_path, show_hidden));
                                    }
                                }
                            } else {
                                let use_si = cfg_sel.borrow().use_si_units;
                                slbl_sel.set_text(&format_selection_status(&entries, use_si));
                            }
                        }

                        if let Some(info) = ip.borrow().as_ref() {
                            if !info.root.is_visible() {
                                return;
                            }
                            match entries.last() {
                                Some(entry) => {
                                    let devs = devs_sel.borrow().clone();
                                    let lp_r = lp_open.clone();
                                    let rp_r = rp_open.clone();
                                    let al_r = al_open.clone();
                                    let err_o = err_sel.clone();
                                    let open_cb: Rc<dyn Fn(PathBuf)> = Rc::new(move |path| {
                                        if path.is_dir() {
                                            let active = if *al_r.borrow() {
                                                lp_r.borrow().clone()
                                            } else {
                                                rp_r.borrow().clone()
                                            };
                                            if let Some(p) = active {
                                                p.navigate_to(path);
                                            }
                                        } else if let Err(e) =
                                            std::process::Command::new("xdg-open").arg(&path).spawn()
                                        {
                                            err_o("Open File Failed".into(), e.to_string());
                                        }
                                    });
                                    let status_t = status_sel.clone();
                                    let err_t = err_sel.clone();
                                    let hist_info_t = hist_sel.clone();
                                    let rb_info_t = rb_sel.clone();
                                    let ip_t = ip.clone();
                                    let win_t = win_it.clone();
                                    let cfg_t = cfg_it.clone();
                                    let trash_cb: Rc<dyn Fn(PathBuf)> = Rc::new(move |path| {
                                        let exec: Rc<dyn Fn()> = {
                                            let p = path.clone();
                                            let h = hist_info_t.clone();
                                            let rb = rb_info_t.clone();
                                            let ip_r = ip_t.clone();
                                            let st = status_t.clone();
                                            let er = err_t.clone();
                                            Rc::new(move || match vfs::move_to_trash(&p) {
                                                Ok(tp) => {
                                                    h.borrow_mut().push(UndoAction::Trashed {
                                                        original: p.clone(),
                                                        trash_path: tp,
                                                    });
                                                    rb();
                                                    if let Some(panel) = ip_r.borrow().as_ref() {
                                                        panel.show_empty();
                                                    }
                                                    st("Moved to Trash".into());
                                                }
                                                Err(e) => er("Trash Failed".into(), e.to_string()),
                                            })
                                        };
                                        if cfg_t.borrow().confirm_trash {
                                            let name = path
                                                .file_name()
                                                .map(|n| n.to_string_lossy().to_string())
                                                .unwrap_or_else(|| {
                                                    path.to_string_lossy().to_string()
                                                });
                                            dialogs::show_confirm_dialog(
                                                &win_t,
                                                "Move to Trash",
                                                &format!("Move \"{}\" to Trash?", name),
                                                "Move to Trash",
                                                false,
                                                exec,
                                            );
                                        } else {
                                            exec();
                                        }
                                    });
                                    let (prev_img, prev_txt, use_si, date_fmt) = {
                                        let c = cfg_sel.borrow();
                                        (
                                            c.preview_images_in_info,
                                            c.preview_text_in_info,
                                            c.use_si_units,
                                            c.date_format,
                                        )
                                    };
                                    info.show_entry(
                                        entry,
                                        &devs,
                                        prev_img,
                                        prev_txt,
                                        use_si,
                                        date_fmt,
                                        open_cb,
                                        trash_cb,
                                        status_sel.clone(),
                                        err_sel.clone(),
                                    );
                                }
                                None => info.show_empty(),
                            }
                        }
                    }),
                    on_open_file: Rc::new(move |path| {
                        if let Err(e) = std::process::Command::new("xdg-open").arg(&path).spawn() {
                            err_open("Open File Failed".into(), e.to_string());
                        }
                    }),
                    on_trash: Rc::new(move |paths| {
                        if paths.is_empty() {
                            return;
                        }
                        let exec: Rc<dyn Fn()> = {
                            let paths = paths.clone();
                            let h = hist_tr.clone();
                            let r = rb_tr.clone();
                            let s = status_tr.clone();
                            let er = err_tr.clone();
                            Rc::new(move || {
                                let mut count = 0usize;
                                let mut first_err: Option<String> = None;
                                for path in &paths {
                                    match vfs::move_to_trash(path) {
                                        Ok(tp) => {
                                            count += 1;
                                            h.borrow_mut().push(UndoAction::Trashed {
                                                original: path.clone(),
                                                trash_path: tp,
                                            });
                                        }
                                        Err(e) => {
                                            if first_err.is_none() {
                                                first_err = Some(e.to_string());
                                            }
                                        }
                                    }
                                }
                                if count > 0 {
                                    r();
                                    s(if count == 1 {
                                        "Moved to Trash".into()
                                    } else {
                                        format!("Moved {} items to Trash", count)
                                    });
                                }
                                if let Some(msg) = first_err {
                                    er("Move to Trash Failed".into(), msg);
                                }
                            })
                        };
                        if cfg_tr.borrow().confirm_trash {
                            let msg = if paths.len() == 1 {
                                let name = paths[0]
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| paths[0].to_string_lossy().to_string());
                                format!("Move \"{}\" to Trash?", name)
                            } else {
                                format!("Move {} selected items to Trash?", paths.len())
                            };
                            dialogs::show_confirm_dialog(
                                &win_tr,
                                "Move to Trash",
                                &msg,
                                "Move to Trash",
                                false,
                                exec,
                            );
                        } else {
                            exec();
                        }
                    }),
                    on_restore: Rc::new(move |paths| {
                        let mut count = 0usize;
                        let mut first_err: Option<String> = None;
                        for path in paths {
                            match vfs::restore_from_trash(&path) {
                                Ok(_) => count += 1,
                                Err(e) => {
                                    if first_err.is_none() {
                                        first_err = Some(e.to_string());
                                    }
                                }
                            }
                        }
                        if count > 0 {
                            rb_rs();
                            status_rs(if count == 1 {
                                "Restored from Trash".into()
                            } else {
                                format!("Restored {} items from Trash", count)
                            });
                        }
                        if let Some(msg) = first_err {
                            err_rs("Restore Failed".into(), msg);
                        }
                    }),
                    on_delete_perm: Rc::new(move |paths| {
                        if paths.is_empty() {
                            return;
                        }
                        let exec: Rc<dyn Fn()> = {
                            let paths = paths.clone();
                            let r = rb_dp.clone();
                            let s = status_dp.clone();
                            let er = err_dp.clone();
                            Rc::new(move || {
                                let mut count = 0usize;
                                let mut first_err: Option<String> = None;
                                for path in &paths {
                                    match vfs::remove_permanent(path) {
                                        Ok(()) => count += 1,
                                        Err(e) => {
                                            if first_err.is_none() {
                                                first_err = Some(e.to_string());
                                            }
                                        }
                                    }
                                }
                                if count > 0 {
                                    r();
                                    s(if count == 1 {
                                        "Deleted permanently".into()
                                    } else {
                                        format!("Deleted {} items permanently", count)
                                    });
                                }
                                if let Some(msg) = first_err {
                                    er("Delete Failed".into(), msg);
                                }
                            })
                        };
                        if cfg_dp.borrow().confirm_delete {
                            let msg = if paths.len() == 1 {
                                let name = paths[0]
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| paths[0].to_string_lossy().to_string());
                                format!(
                                    "Permanently delete \"{}\"?\nThis bypasses the Trash and cannot be undone.",
                                    name
                                )
                            } else {
                                format!(
                                    "Permanently delete {} selected items?\nThis bypasses the Trash and cannot be undone.",
                                    paths.len()
                                )
                            };
                            dialogs::show_confirm_dialog(
                                &win_dp,
                                "Delete Permanently",
                                &msg,
                                "Delete Permanently",
                                true,
                                exec,
                            );
                        } else {
                            exec();
                        }
                    }),
                    on_rename: Rc::new(move |path| {
                        let current = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let p_clone = path.clone();
                        let h = hist_ren.clone();
                        let r = rb_ren.clone();
                        let s = status_ren.clone();
                        let er = err_ren.clone();
                        dialogs::show_prompt_dialog(
                            &win_ren,
                            "Rename",
                            "New name",
                            &current,
                            Rc::new(move |new_name| match vfs::rename_path(&p_clone, &new_name) {
                                Ok(to) => {
                                    h.borrow_mut().push(UndoAction::Renamed {
                                        from: p_clone.clone(),
                                        to,
                                    });
                                    r();
                                    s(format!("Renamed to {}", new_name));
                                }
                                Err(e) => er("Rename Failed".into(), e.to_string()),
                            }),
                        );
                    }),
                    on_bulk_rename: Rc::new(move |paths| {
                        let h = hist_br.clone();
                        let r = rb_br.clone();
                        let s = status_br.clone();
                        let er = err_br.clone();
                        bulk_rename_dialog::show_bulk_rename_dialog(
                            &win_br,
                            paths,
                            Rc::new(move |renamed, first_err| {
                                let n = renamed.len();
                                for (from, to) in renamed {
                                    h.borrow_mut().push(UndoAction::Renamed { from, to });
                                }
                                if n > 0 {
                                    r();
                                    s(format!("Renamed {} item(s)", n));
                                }
                                if let Some(msg) = first_err {
                                    er("Bulk Rename Warning".into(), msg);
                                }
                            }),
                        );
                    }),
                    on_copy: Rc::new(move |paths| {
                        let n = paths.len();
                        set_system_file_clipboard(&paths, false);
                        *clip_cp.borrow_mut() = Some(Clipboard { cut: false, paths });
                        status_cp(if n == 1 {
                            "Copied to clipboard".into()
                        } else {
                            format!("Copied {} items to clipboard", n)
                        });
                    }),
                    on_cut: Rc::new(move |paths| {
                        let n = paths.len();
                        set_system_file_clipboard(&paths, true);
                        *clip_ct.borrow_mut() = Some(Clipboard { cut: true, paths });
                        status_ct(if n == 1 {
                            "Cut to clipboard".into()
                        } else {
                            format!("Cut {} items to clipboard", n)
                        });
                    }),
                    on_paste: Rc::new(move |dest_dir| {
                        let use_si = cfg_pa.borrow().use_si_units;
                        let maybe = clip_pa.borrow().as_ref().map(|c| (c.cut, c.paths.clone()));
                        if let Some((is_cut, srcs)) = maybe {
                            let clip_done = clip_pa.clone();
                            let hist_done = hist_pa.clone();
                            let rb_done = rb_pa.clone();
                            let st_done = status_pa.clone();
                            let er_done = err_pa.clone();
                            transfer_dialog::start_transfer(
                                &win_pa,
                                srcs,
                                dest_dir,
                                !is_cut,
                                use_si,
                                Rc::new(move |outcome| {
                                    let count = outcome.completed.len();
                                    for item in outcome.completed {
                                        if is_cut {
                                            hist_done.borrow_mut().push(UndoAction::Moved {
                                                from: item.src,
                                                to: item.dst,
                                            });
                                        } else {
                                            hist_done
                                                .borrow_mut()
                                                .push(UndoAction::Created { path: item.dst });
                                        }
                                    }
                                    if is_cut && count > 0 {
                                        *clip_done.borrow_mut() = None;
                                    }
                                    if count > 0 {
                                        rb_done();
                                    }
                                    if outcome.cancelled {
                                        st_done(format!(
                                            "Paste cancelled ({} completed, {} skipped)",
                                            count, outcome.skipped
                                        ));
                                    } else if count > 0 || outcome.skipped > 0 {
                                        let verb = if is_cut { "Moved" } else { "Copied" };
                                        if outcome.skipped > 0 {
                                            st_done(format!(
                                                "{} {} item(s), skipped {}",
                                                verb, count, outcome.skipped
                                            ));
                                        } else if count == 1 {
                                            st_done(format!("{} item", verb));
                                        } else {
                                            st_done(format!("{} {} items", verb, count));
                                        }
                                    }
                                    if let Some(msg) = outcome.first_error {
                                        er_done("Paste Failed".into(), msg);
                                    }
                                }),
                            );
                            return;
                        }
                        // Fallback: read external file list from system clipboard (Firefox, Nautilus, Dolphin, etc.)
                        let Some(display) = gdk4::Display::default() else {
                            return;
                        };
                        let win_ext = win_pa.clone();
                        let hist_ext = hist_pa.clone();
                        let rb_ext = rb_pa.clone();
                        let st_ext = status_pa.clone();
                        let er_ext = err_pa.clone();
                        display.clipboard().read_value_async(
                            gdk4::FileList::static_type(),
                            glib::Priority::DEFAULT,
                            gio::Cancellable::NONE,
                            move |res| {
                                let Ok(val) = res else { return };
                                let Ok(file_list) = val.get::<gdk4::FileList>() else {
                                    return;
                                };
                                let srcs: Vec<PathBuf> = file_list
                                    .files()
                                    .into_iter()
                                    .filter_map(|f| f.path())
                                    .collect();
                                if srcs.is_empty() {
                                    return;
                                }
                                let h2 = hist_ext.clone();
                                let r2 = rb_ext.clone();
                                let s2 = st_ext.clone();
                                let e2 = er_ext.clone();
                                transfer_dialog::start_transfer(
                                    &win_ext,
                                    srcs,
                                    dest_dir,
                                    true,
                                    use_si,
                                    Rc::new(move |outcome| {
                                        let count = outcome.completed.len();
                                        for item in outcome.completed {
                                            h2.borrow_mut()
                                                .push(UndoAction::Created { path: item.dst });
                                        }
                                        if count > 0 {
                                            r2();
                                            s2(format!("Copied {} item(s) from clipboard", count));
                                        } else if outcome.cancelled {
                                            s2("Paste cancelled".into());
                                        }
                                        if let Some(msg) = outcome.first_error {
                                            e2("Paste Failed".into(), msg);
                                        }
                                    }),
                                );
                            },
                        );
                    }),
                    on_drop_files: drop_cb,
                    on_properties: Rc::new(move |path| {
                        if let Ok(entry) = vfs::FileEntry::from_path(&path) {
                            let r = rb_pr.clone();
                            dialogs::show_properties_dialog(&win_pr, &entry, r);
                        }
                    }),
                    on_new_folder: Rc::new(move |dir| {
                        let h = hist_nf.clone();
                        let r = rb_nf.clone();
                        let s = status_nf.clone();
                        let er = err_nf.clone();
                        dialogs::show_prompt_dialog(
                            &win_nf,
                            "New Folder",
                            "Folder name",
                            "New Folder",
                            Rc::new(move |name| match vfs::create_dir(&dir, &name) {
                                Ok(created) => {
                                    h.borrow_mut().push(UndoAction::Created { path: created });
                                    r();
                                    s(format!("Created {}", name));
                                }
                                Err(e) => er("Create Folder Failed".into(), e.to_string()),
                            }),
                        );
                    }),
                    on_new_file: Rc::new(move |dir| {
                        let h = hist_nfi.clone();
                        let r = rb_nfi.clone();
                        let s = status_nfi.clone();
                        let er = err_nfi.clone();
                        dialogs::show_prompt_dialog(
                            &win_nfi,
                            "Create Empty File",
                            "File name",
                            "untitled.txt",
                            Rc::new(move |name| match vfs::create_file(&dir, &name, "") {
                                Ok(created) => {
                                    h.borrow_mut().push(UndoAction::Created { path: created });
                                    r();
                                    s(format!("Created {}", name));
                                }
                                Err(e) => er("Create File Failed".into(), e.to_string()),
                            }),
                        );
                    }),
                    on_open_terminal: Rc::new(move |dir| {
                        if let Some(t) = tm_cb.borrow().as_ref() {
                            t.set_cwd(&dir);
                            t.root.set_visible(true);
                            #[cfg(not(feature = "vte-terminal"))]
                            t.focus_input();
                        }
                    }),
                    on_toggle_hidden: Rc::new(move || {
                        if let Some(cb) = th_cb.borrow().as_ref() {
                            cb();
                        }
                    }),
                    on_save_folder_props: Rc::new(
                        move |dir, view_mode, show_hidden, sort_field, sort_dir| {
                            match FmAppConfig::save_config_for_path(
                                &dir,
                                view_mode,
                                show_hidden,
                                sort_field_to_conf(sort_field),
                                sort_dir_to_conf(sort_dir),
                            ) {
                                Ok(()) => status_sfp(format!(
                                    "Saved view properties to {}",
                                    dir.join(".directory").display()
                                )),
                                Err(e) => err_sfp(
                                    "Save Folder Properties Failed".into(),
                                    e.to_string(),
                                ),
                            }
                        },
                    ),
                    on_archive_created: Rc::new(move |path| {
                        hist_arc.borrow_mut().push(UndoAction::Created { path });
                    }),
                    on_status: status_ref.clone(),
                    on_error: err_ref.clone(),
                    get_devices: Rc::new(move || devs_ctx.borrow().clone()),
                    on_devices_updated: Rc::new(move |devs| {
                        *devs_upd.borrow_mut() = devs.clone();
                        if let Some((sb, cbs)) = sb_slot_upd.borrow().as_ref() {
                            sb.populate_kde_devices(devs, cbs);
                        }
                    }),
                }
            };

            let lp_slot: Rc<RefCell<Option<Rc<FilePane>>>> = Rc::new(RefCell::new(None));
            let rp_slot: Rc<RefCell<Option<Rc<FilePane>>>> = Rc::new(RefCell::new(None));
            let cfg_snap = cfg_ref.borrow().clone();
            let pane_prefs = PanePrefs::from(&cfg_snap);
            let (def_sort_field, def_sort_dir) = parse_default_sort(&cfg_snap);

            let left_pane = FilePane::new(
                initial_path.clone(),
                cfg_snap.show_hidden,
                cfg_snap.dirs_first,
                cfg_snap.focus_previous,
                cfg_snap.view_mode,
                pane_prefs,
                true,
                make_pane_cbs(true, active_is_left.clone(), lp_slot.clone(), rp_slot.clone()),
            );
            let right_pane = FilePane::new(
                initial_path,
                cfg_snap.show_hidden,
                cfg_snap.dirs_first,
                cfg_snap.focus_previous,
                cfg_snap.view_mode,
                pane_prefs,
                false,
                make_pane_cbs(false, active_is_left.clone(), lp_slot.clone(), rp_slot.clone()),
            );
            {
                let mut st = left_pane.state.borrow_mut();
                st.sort_field = def_sort_field;
                st.sort_dir = def_sort_dir;
            }
            {
                let mut st = right_pane.state.borrow_mut();
                st.sort_field = def_sort_field;
                st.sort_dir = def_sort_dir;
            }
            if def_sort_field != vfs::SortField::Name || def_sort_dir != vfs::SortDir::Asc {
                left_pane.refresh(false);
            }
            *lp_slot.borrow_mut() = Some(left_pane.clone());
            *rp_slot.borrow_mut() = Some(right_pane.clone());

            let tab_page = FmTabPage::new(left_pane, right_pane, active_is_left);
            let page_clone = tab_page.clone();
            stack_ref.add_named(&page_clone.paned, Some(&tab_id));

            let new_idx = {
                let mut list = tabs_ref.borrow_mut();
                list.push((tab_id.clone(), tab_page));
                list.len() - 1
            };
            *idx_ref.borrow_mut() = new_idx;
            stack_ref.set_visible_child_name(&tab_id);
            sync_ref();
        })
    };
    *create_tab_slot.borrow_mut() = Some(create_tab_at.clone());

    let rebuild_tabs_ui: Rc<dyn Fn()> = {
        let bar = tab_bar.clone();
        let tabs_ref = tabs.clone();
        let idx_ref = active_tab_idx.clone();
        let stack_ref = tab_stack.clone();
        let cfg_ref = app_cfg.clone();
        let slot_self = rebuild_tabs_slot.clone();
        let sync_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        *sync_slot.borrow_mut() = Some(sync_window_summary.clone());
        let create_tab = create_tab_at.clone();
        let ap_ref = active_pane_fn.clone();

        Rc::new(move || {
            while let Some(c) = bar.first_child() {
                bar.remove(&c);
            }
            let list = tabs_ref.borrow().clone();
            let active_i = *idx_ref.borrow();
            let always_show = cfg_ref.borrow().always_show_tabs;
            let max_chars = cfg_ref.borrow().max_tab_chars as usize;
            bar.set_visible(always_show || list.len() > 1);

            for (i, (tid, page)) in list.iter().enumerate() {
                let pill = GtkBox::new(Orientation::Horizontal, 4);
                pill.set_margin_start(2);
                pill.set_margin_end(2);
                if i == active_i {
                    pill.add_css_class("typer-tab-active");
                }

                let btn = Button::with_label(&page.title(max_chars));
                btn.add_css_class("flat");
                let tid_sel = tid.clone();
                let idx_sel = idx_ref.clone();
                let stack_sel = stack_ref.clone();
                let sync_sel = sync_slot.clone();
                btn.connect_clicked(move |_| {
                    *idx_sel.borrow_mut() = i;
                    stack_sel.set_visible_child_name(&tid_sel);
                    if let Some(s) = sync_sel.borrow().as_ref() {
                        s();
                    }
                });
                if i != active_i && cfg_ref.borrow().change_tab_on_drop {
                    let drop_sw = gtk4::DropTarget::new(
                        gdk4::FileList::static_type(),
                        gdk4::DragAction::MOVE | gdk4::DragAction::COPY,
                    );
                    drop_sw.set_types(&[gdk4::FileList::static_type(), gio::File::static_type()]);
                    let tid_sw = tid.clone();
                    let idx_sw = idx_ref.clone();
                    let stack_sw = stack_ref.clone();
                    let sync_sw = sync_slot.clone();
                    drop_sw.connect_enter(move |_, _, _| {
                        *idx_sw.borrow_mut() = i;
                        stack_sw.set_visible_child_name(&tid_sw);
                        if let Some(s) = sync_sw.borrow().as_ref() {
                            s();
                        }
                        gdk4::DragAction::MOVE
                    });
                    drop_sw.connect_drop(|_, _, _, _| false);
                    btn.add_controller(drop_sw);
                }
                pill.append(&btn);

                if list.len() > 1 {
                    let close_btn = Button::from_icon_name("window-close-symbolic");
                    close_btn.add_css_class("flat");
                    let tabs_cl = tabs_ref.clone();
                    let idx_cl = idx_ref.clone();
                    let stack_cl = stack_ref.clone();
                    let tid_cl = tid.clone();
                    let self_cl = slot_self.clone();
                    let sync_cl = sync_slot.clone();
                    close_btn.connect_clicked(move |_| {
                        let next_visible_id = {
                            let mut l = tabs_cl.borrow_mut();
                            if l.len() <= 1 {
                                return;
                            }
                            if let Some(pos) = l.iter().position(|(id, _)| id == &tid_cl) {
                                let (_, removed_page) = l.remove(pos);
                                stack_cl.remove(&removed_page.paned);
                                let cur = *idx_cl.borrow();
                                let new_i = cur.min(l.len() - 1);
                                *idx_cl.borrow_mut() = new_i;
                                Some(l[new_i].0.clone())
                            } else {
                                None
                            }
                        };
                        if let Some(nv) = next_visible_id {
                            stack_cl.set_visible_child_name(&nv);
                        }
                        if let Some(cb) = self_cl.borrow().as_ref() {
                            cb();
                        }
                        if let Some(s) = sync_cl.borrow().as_ref() {
                            s();
                        }
                    });
                    pill.append(&close_btn);
                }

                bar.append(&pill);
            }

            let plus = Button::from_icon_name("list-add-symbolic");
            plus.add_css_class("flat");
            plus.set_tooltip_text(Some("New Tab (Ctrl+T)"));
            let ct = create_tab.clone();
            let ap = ap_ref.clone();
            plus.connect_clicked(move |_| {
                let p = ap().state.borrow().path.clone();
                ct(p);
            });
            bar.append(&plus);
        })
    };
    *rebuild_tabs_slot.borrow_mut() = Some(rebuild_tabs_ui.clone());

    let sidebar_callbacks = SidebarCallbacks {
        on_open_home: {
            let ap = active_pane_fn.clone();
            let sync = sync_window_summary.clone();
            Rc::new(move || {
                ap().open_home();
                sync();
            })
        },
        on_navigate: {
            let ap = active_pane_fn.clone();
            let sync = sync_window_summary.clone();
            Rc::new(move |path| {
                ap().navigate_to(path);
                sync();
            })
        },
        on_open_bookmark: {
            let ap = active_pane_fn.clone();
            let sync = sync_window_summary.clone();
            let ct = create_tab_at.clone();
            let cfg_bm = app_cfg.clone();
            let app_bm = app.clone();
            let sh_bm = shared.clone();
            Rc::new(move |path| {
                let method = cfg_bm.borrow().bm_open_method;
                match method {
                    FmOpenMethod::NewTab => ct(path),
                    FmOpenMethod::NewWindow => {
                        build_main_window_with_state(&app_bm, &sh_bm, vec![path]);
                    }
                    FmOpenMethod::CurrentTab | FmOpenMethod::LastActiveWindow => {
                        ap().navigate_to(path);
                        sync();
                    }
                }
            })
        },
        on_open_trash: {
            let ap = active_pane_fn.clone();
            let sync = sync_window_summary.clone();
            Rc::new(move || {
                ap().open_trash();
                sync();
            })
        },
        on_drop_files: do_drop_files.clone(),
        on_devices_updated: {
            let cd = cached_devices.clone();
            let tabs_du = tabs.clone();
            Rc::new(move |devs| {
                *cd.borrow_mut() = devs;
                for (_, tab) in tabs_du.borrow().iter() {
                    tab.left.refresh_home();
                    tab.right.refresh_home();
                }
            })
        },
        on_user_toggle_compact: {
            let user_cmp = sidebar_user_compact.clone();
            let lp_slot_c = left_paned_slot.clone();
            let snap_c = snapping_sidebar.clone();
            let cfg_c = app_cfg.clone();
            Rc::new(move |compact| {
                user_cmp.set(Some(compact));
                if let Some(lp) = lp_slot_c.borrow().as_ref() {
                    let target = if compact {
                        50
                    } else {
                        cfg_c.borrow().splitter_pos.max(180)
                    };
                    snap_c.set(true);
                    lp.set_position(target);
                    snap_c.set(false);
                }
            })
        },
        on_status: set_status.clone(),
        on_error: show_error.clone(),
    };
    let sidebar = Sidebar::new(app_cfg.borrow().side_pane_mode, sidebar_callbacks.clone());
    sidebar.set_show_trash_count(app_cfg.borrow().show_trash_count_in_sidebar);
    sidebar.populate_places(&sidebar_callbacks);
    sidebar.root.set_visible(app_cfg.borrow().show_side_pane);
    *sidebar_slot.borrow_mut() = Some((sidebar.clone(), sidebar_callbacks.clone()));

    let info_panel = Rc::new(InfoPanel::new({
        let slot = info_panel_slot.clone();
        let cfg = app_cfg.clone();
        Rc::new(move || {
            if let Some(panel) = slot.borrow().as_ref() {
                panel.root.set_visible(false);
            }
            cfg.borrow_mut().show_info_panel = false;
            let _ = cfg.borrow().save_profile();
        })
    }));
    info_panel.root.set_visible(app_cfg.borrow().show_info_panel);
    *info_panel_slot.borrow_mut() = Some(info_panel.clone());

    let terminal = Rc::new(TerminalDrawer::new(
        default_home.clone(),
        {
            let slot = term_slot.clone();
            Rc::new(move || {
                if let Some(t) = slot.borrow().as_ref() {
                    t.root.set_visible(false);
                }
            })
        },
        {
            let ap = active_pane_fn.clone();
            let sync = sync_window_summary.clone();
            Rc::new(move |path| {
                ap().navigate_to(path);
                sync();
            })
        },
    ));
    {
        let (fg, bg) = shared.terminal_colors(None);
        terminal.apply_theme(fg.as_ref(), bg.as_ref());
    }
    terminal.root.set_height_request(app_cfg.borrow().terminal_height_px);
    terminal.root.set_visible(false);
    *term_slot.borrow_mut() = Some(terminal.clone());

    // Create initial tab(s): launch into Favorites Home if enabled and no CLI paths are passed
    if initial_paths.is_empty() {
        create_tab_at(default_home.clone());
        if app_cfg.borrow().start_on_home {
            active_pane_fn().open_home();
        }
        sync_window_summary();
    } else {
        for p in initial_paths {
            create_tab_at(p);
        }
    }
    rebuild_tabs_ui();

    let center_paned = Paned::new(Orientation::Vertical);
    center_paned.set_vexpand(true);
    center_paned.set_hexpand(true);
    center_paned.set_start_child(Some(&center_col));
    center_paned.set_end_child(Some(&terminal.root));
    center_paned.set_resize_start_child(true);
    center_paned.set_resize_end_child(false);

    let left_paned = Paned::new(Orientation::Horizontal);
    left_paned.set_vexpand(true);
    left_paned.set_hexpand(true);
    left_paned.set_position(app_cfg.borrow().splitter_pos);
    left_paned.set_start_child(Some(&sidebar.root));
    left_paned.set_end_child(Some(&center_paned));
    left_paned.set_resize_start_child(false);
    left_paned.set_resize_end_child(true);
    if app_cfg.borrow().sidebar_compact_default {
        sidebar_user_compact.set(Some(true));
        sidebar.set_compact(true);
        snapping_sidebar.set(true);
        left_paned.set_position(50);
        snapping_sidebar.set(false);
    }
    *left_paned_slot.borrow_mut() = Some(left_paned.clone());

    // Dragging sidebar splitter narrow auto-collapses to icons; dragging wider expands
    {
        let sb_w = Rc::downgrade(&sidebar);
        let user_cmp = sidebar_user_compact.clone();
        let snap_flag = snapping_sidebar.clone();
        left_paned.connect_position_notify(move |p| {
            if snap_flag.get() {
                return;
            }
            let Some(sb) = sb_w.upgrade() else { return };
            if !sb.root.is_visible() {
                return;
            }
            let pos = p.position();
            if pos < 110 && !sb.is_compact() {
                user_cmp.set(Some(true));
                sb.set_compact(true);
            } else if pos >= 155 && sb.is_compact() {
                user_cmp.set(Some(false));
                sb.set_compact(false);
            }
        });
    }

    let outer_paned = Paned::new(Orientation::Horizontal);
    outer_paned.set_vexpand(true);
    outer_paned.set_hexpand(true);
    outer_paned.set_start_child(Some(&left_paned));
    outer_paned.set_end_child(Some(&info_panel.root));
    outer_paned.set_resize_start_child(true);
    outer_paned.set_resize_end_child(false);

    body.append(&outer_paned);
    root.append(&body);
    root.append(&status_bar);

    // Common action handlers reused across Menu Bar, Toolbar, and Keybindings
    let do_new_tab: Rc<dyn Fn()> = {
        let ct = create_tab_at.clone();
        let ap = active_pane_fn.clone();
        Rc::new(move || {
            let p = ap().state.borrow().path.clone();
            ct(p);
        })
    };

    let do_close_tab: Rc<dyn Fn()> = {
        let tabs_cl = tabs.clone();
        let idx_cl = active_tab_idx.clone();
        let stack_cl = tab_stack.clone();
        let sync_cl = sync_window_summary.clone();
        Rc::new(move || {
            let next_visible_id = {
                let mut l = tabs_cl.borrow_mut();
                if l.len() <= 1 {
                    return;
                }
                let pos = (*idx_cl.borrow()).min(l.len() - 1);
                let (_, removed_page) = l.remove(pos);
                stack_cl.remove(&removed_page.paned);
                let new_i = pos.min(l.len() - 1);
                *idx_cl.borrow_mut() = new_i;
                Some(l[new_i].0.clone())
            };
            if let Some(nv) = next_visible_id {
                stack_cl.set_visible_child_name(&nv);
            }
            sync_cl();
        })
    };

    let do_new_folder: Rc<dyn Fn()> = {
        let ap = active_pane_fn.clone();
        let win = window.clone();
        let hist = history.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        Rc::new(move || {
            let dir = ap().state.borrow().path.clone();
            let h = hist.clone();
            let r = rb.clone();
            let s = st.clone();
            let e_cb = er.clone();
            dialogs::show_prompt_dialog(
                &win,
                "New Folder",
                "Folder name",
                "New Folder",
                Rc::new(move |name| match vfs::create_dir(&dir, &name) {
                    Ok(created) => {
                        h.borrow_mut().push(UndoAction::Created { path: created });
                        r();
                        s(format!("Created {}", name));
                    }
                    Err(e) => e_cb("Create Folder Failed".into(), e.to_string()),
                }),
            );
        })
    };

    let do_new_file: Rc<dyn Fn()> = {
        let ap = active_pane_fn.clone();
        let win = window.clone();
        let hist = history.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        Rc::new(move || {
            let dir = ap().state.borrow().path.clone();
            let h = hist.clone();
            let r = rb.clone();
            let s = st.clone();
            let e_cb = er.clone();
            dialogs::show_prompt_dialog(
                &win,
                "Create Empty File",
                "File name",
                "untitled.txt",
                Rc::new(move |name| match vfs::create_file(&dir, &name, "") {
                    Ok(created) => {
                        h.borrow_mut().push(UndoAction::Created { path: created });
                        r();
                        s(format!("Created {}", name));
                    }
                    Err(e) => e_cb("Create File Failed".into(), e.to_string()),
                }),
            );
        })
    };

    let do_toggle_hidden: Rc<dyn Fn()> = {
        let cfg = app_cfg.clone();
        let at = active_tab_fn.clone();
        let rb = refresh_active.clone();
        Rc::new(move || {
            let next = !cfg.borrow().show_hidden;
            cfg.borrow_mut().show_hidden = next;
            let tab = at();
            tab.left.state.borrow_mut().show_hidden = next;
            tab.right.state.borrow_mut().show_hidden = next;
            let _ = cfg.borrow().save_profile();
            rb();
        })
    };
    *toggle_hidden_slot.borrow_mut() = Some(do_toggle_hidden.clone());

    let do_set_view: Rc<dyn Fn(ViewMode)> = {
        let ap = active_pane_fn.clone();
        let sync = sync_window_summary.clone();
        Rc::new(move |mode| {
            let p = ap();
            if p.state.borrow().view_mode == mode {
                return;
            }
            p.state.borrow_mut().view_mode = mode;
            p.refresh(true);
            sync();
        })
    };

    let do_save_folder_props: Rc<dyn Fn()> = {
        let ap = active_pane_fn.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        Rc::new(move || {
            let (dir, is_home, view_mode, show_hidden, sort_field, sort_dir) = {
                let p = ap();
                let s = p.state.borrow();
                (
                    s.path.clone(),
                    s.is_home,
                    s.view_mode,
                    s.show_hidden,
                    s.sort_field,
                    s.sort_dir,
                )
            };
            if is_home {
                st("Navigate to a folder to save its view properties".into());
                return;
            }
            match FmAppConfig::save_config_for_path(
                &dir,
                view_mode,
                show_hidden,
                sort_field_to_conf(sort_field),
                sort_dir_to_conf(sort_dir),
            ) {
                Ok(()) => st(format!(
                    "Saved view properties to {}",
                    dir.join(".directory").display()
                )),
                Err(e) => er("Save Folder Properties Failed".into(), e.to_string()),
            }
        })
    };

    let do_search: Rc<dyn Fn()> = {
        let win = window.clone();
        let ap = active_pane_fn.clone();
        let cfg = app_cfg.clone();
        let home = default_home.clone();
        let ct = create_tab_at.clone();
        let sync = sync_window_summary.clone();
        let er = show_error.clone();
        Rc::new(move || {
            let (root_dir, show_hidden) = {
                let p = ap();
                let s = p.state.borrow();
                let dir = if s.is_home {
                    home.clone()
                } else {
                    s.path.clone()
                };
                (dir, s.show_hidden)
            };
            let (use_si, date_fmt) = {
                let c = cfg.borrow();
                (c.use_si_units, c.date_format)
            };
            let er_open = er.clone();
            let ap_rev = ap.clone();
            let sync_rev = sync.clone();
            let ct_tab = ct.clone();
            search_dialog::show_search_dialog(
                &win,
                root_dir,
                show_hidden,
                use_si,
                date_fmt,
                SearchDialogCallbacks {
                    on_open_file: Rc::new(move |path| {
                        if let Err(e) = std::process::Command::new("xdg-open").arg(&path).spawn() {
                            er_open("Open Failed".into(), e.to_string());
                        }
                    }),
                    on_reveal: Rc::new(move |path| {
                        ap_rev().reveal_path(&path);
                        sync_rev();
                    }),
                    on_open_parent_new_tab: Rc::new(move |dir| {
                        ct_tab(dir);
                    }),
                },
            );
        })
    };

    let do_toggle_split: Rc<dyn Fn()> = {
        let at = active_tab_fn.clone();
        let rb = refresh_active.clone();
        Rc::new(move || {
            at().toggle_split();
            rb();
        })
    };

    let do_toggle_sidebar: Rc<dyn Fn()> = {
        let sb = sidebar.root.clone();
        let cfg = app_cfg.clone();
        Rc::new(move || {
            let next = !sb.is_visible();
            sb.set_visible(next);
            cfg.borrow_mut().show_side_pane = next;
            let _ = cfg.borrow().save_profile();
        })
    };

    let do_toggle_sidebar_compact: Rc<dyn Fn()> = {
        let sb = sidebar.clone();
        let user_cmp = sidebar_user_compact.clone();
        let lp = left_paned.clone();
        let snap = snapping_sidebar.clone();
        let cfg = app_cfg.clone();
        Rc::new(move || {
            let next = !sb.is_compact();
            user_cmp.set(Some(next));
            sb.set_compact(next);
            let target = if next {
                50
            } else {
                cfg.borrow().splitter_pos.max(180)
            };
            snap.set(true);
            lp.set_position(target);
            snap.set(false);
        })
    };

    let do_toggle_info: Rc<dyn Fn()> = {
        let ip = info_panel.root.clone();
        let cfg = app_cfg.clone();
        let auto_h = info_auto_hidden.clone();
        Rc::new(move || {
            auto_h.set(false);
            let next = !ip.is_visible();
            ip.set_visible(next);
            cfg.borrow_mut().show_info_panel = next;
            let _ = cfg.borrow().save_profile();
        })
    };

    let do_toggle_terminal: Rc<dyn Fn()> = {
        let t = terminal.clone();
        Rc::new(move || {
            let next = !t.root.is_visible();
            t.root.set_visible(next);
            #[cfg(not(feature = "vte-terminal"))]
            if next {
                t.focus_input();
            }
        })
    };

    let do_toggle_statusbar: Rc<dyn Fn()> = {
        let sb = status_bar.clone();
        let cfg = app_cfg.clone();
        Rc::new(move || {
            let next = !sb.is_visible();
            sb.set_visible(next);
            cfg.borrow_mut().show_statusbar = next;
            let _ = cfg.borrow().save_profile();
        })
    };

    let do_go_favorites: Rc<dyn Fn()> = {
        let ap = active_pane_fn.clone();
        let sync = sync_window_summary.clone();
        Rc::new(move || {
            ap().open_home();
            sync();
        })
    };

    let do_go_home: Rc<dyn Fn()> = {
        let cfg = app_cfg.clone();
        let ap = active_pane_fn.clone();
        let sync = sync_window_summary.clone();
        let fallback_home = default_home.clone();
        Rc::new(move || {
            let target = cfg
                .borrow()
                .home_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| fallback_home.clone());
            ap().navigate_to(target);
            sync();
        })
    };

    let do_connect_server: Rc<dyn Fn()> = {
        let win = window.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        Rc::new(move || {
            let st_cb = st.clone();
            let er_cb = er.clone();
            connect_server::open_connect_dialog(
                &win,
                Rc::new(move |uri| {
                    match std::process::Command::new("xdg-open").arg(&uri).spawn() {
                        Ok(_) => st_cb(format!("Connecting to {}", uri)),
                        Err(e) => er_cb(
                            "Connect to Server Failed".into(),
                            format!("{}: {}", uri, e),
                        ),
                    }
                }),
            );
        })
    };

    let do_preferences: Rc<dyn Fn()> = {
        let win = window.clone();
        let sh = shared.clone();
        let tabs_ref = tabs.clone();
        let ap_fn = active_pane_fn.clone();
        let sb_root = sidebar.root.clone();
        let sb_obj_pref = sidebar.clone();
        let sb_cbs_outer = sidebar_callbacks.clone();
        let snap_outer = snapping_sidebar.clone();
        let ip_root = info_panel.root.clone();
        let stat_bar = status_bar.clone();
        let toolbar_outer = toolbar.clone();
        let lpaned = left_paned.clone();
        let term_ref = terminal.clone();
        let tb_bc_pref = toolbar_breadcrumb.clone();
        let rb_tabs_pref = rebuild_tabs_ui.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        Rc::new(move || {
            let c_snap = sh.app_cfg.borrow().clone();
            let g_snap = sh.gtk_cfg.borrow().clone();
            let prev_raw_ini = g_snap.raw_ini.clone();
            let cur_path = ap_fn().state.borrow().path.to_string_lossy().to_string();
            let sh_preview = sh.clone();
            let term_preview = term_ref.clone();
            let on_preview_alpha: Rc<dyn Fn(f64)> = Rc::new(move |alpha| {
                sh_preview.apply_current_theme(Some(alpha));
                let (fg, bg) = sh_preview.terminal_colors(Some(alpha));
                term_preview.apply_theme(fg.as_ref(), bg.as_ref());
            });

            let sh_apply = sh.clone();
            let tabs2 = tabs_ref.clone();
            let sb2 = sb_root.clone();
            let sb_pref = sb_obj_pref.clone();
            let sb_cbs2 = sb_cbs_outer.clone();
            let snap_pref = snap_outer.clone();
            let ip2 = ip_root.clone();
            let stat2 = stat_bar.clone();
            let toolbar2 = toolbar_outer.clone();
            let lpaned2 = lpaned.clone();
            let term_apply = term_ref.clone();
            let tb_bc2 = tb_bc_pref.clone();
            let rb_tabs2 = rb_tabs_pref.clone();
            let rb2 = rb.clone();
            let st2 = st.clone();
            dialogs::show_preferences_dialog(
                &win,
                c_snap,
                g_snap,
                cur_path,
                on_preview_alpha,
                Rc::new(move |new_cfg, new_gtk| {
                    let dirs_first = new_cfg.dirs_first;
                    let show_hidden = new_cfg.show_hidden;
                    let focus_previous = new_cfg.focus_previous;
                    let force_entry = !new_cfg.pathbar_mode_buttons;
                    let pane_prefs = PanePrefs::from(&new_cfg);
                    sb2.set_visible(new_cfg.show_side_pane);
                    sb_pref.set_show_trash_count(new_cfg.show_trash_count_in_sidebar);
                    sb_pref.populate_places(&sb_cbs2);
                    ip2.set_visible(new_cfg.show_info_panel);
                    toolbar2.set_visible(new_cfg.tb.visible);
                    stat2.set_visible(new_cfg.show_statusbar);
                    term_apply.root.set_height_request(new_cfg.terminal_height_px);
                    if !sb_pref.is_compact() {
                        snap_pref.set(true);
                        lpaned2.set_position(new_cfg.splitter_pos);
                        snap_pref.set(false);
                    }
                    tb_bc2.set_force_entry(force_entry);

                    *sh_apply.app_cfg.borrow_mut() = new_cfg;
                    let _ = sh_apply.app_cfg.borrow().save_profile();
                    let ini_changed = new_gtk.raw_ini != prev_raw_ini;
                    *sh_apply.gtk_cfg.borrow_mut() = new_gtk;
                    if ini_changed {
                        let _ = sh_apply.gtk_cfg.borrow().save_to_file();
                    }

                    sh_apply.apply_current_theme(None);
                    let (fg, bg) = sh_apply.terminal_colors(None);
                    term_apply.apply_theme(fg.as_ref(), bg.as_ref());

                    for (_, tab) in tabs2.borrow().iter() {
                        {
                            let mut st = tab.left.state.borrow_mut();
                            st.dirs_first = dirs_first;
                            st.show_hidden = show_hidden;
                            st.focus_previous = focus_previous;
                        }
                        {
                            let mut st = tab.right.state.borrow_mut();
                            st.dirs_first = dirs_first;
                            st.show_hidden = show_hidden;
                            st.focus_previous = focus_previous;
                        }
                        tab.left.apply_prefs(pane_prefs);
                        tab.right.apply_prefs(pane_prefs);
                        tab.left.set_breadcrumb_force_entry(force_entry);
                        tab.right.set_breadcrumb_force_entry(force_entry);
                    }
                    rb_tabs2();
                    rb2();
                    st2(if ini_changed {
                        "Saved preferences & GTK settings.ini".into()
                    } else {
                        "Saved preferences".into()
                    });
                }),
            );
        })
    };

    // Wire Menu Bar actions (`win.*`)
    let register_action = |name: &str, handler: Rc<dyn Fn()>| {
        let act = SimpleAction::new(name, None);
        act.connect_activate(move |_, _| handler());
        window.add_action(&act);
    };

    register_action("new-tab", do_new_tab.clone());
    register_action("close-tab", do_close_tab.clone());
    register_action("new-folder", do_new_folder.clone());
    register_action("new-file", do_new_file.clone());
    {
        let w = window.clone();
        register_action("quit", Rc::new(move || w.close()));
    }
    {
        let h = history.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        register_action(
            "undo",
            Rc::new(move || match h.borrow_mut().undo() {
                Ok(Some(msg)) => {
                    rb();
                    st(msg);
                }
                Ok(None) => st("Nothing to undo".into()),
                Err(e) => er("Undo Failed".into(), e.to_string()),
            }),
        );
    }
    {
        let h = history.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        register_action(
            "redo",
            Rc::new(move || match h.borrow_mut().redo() {
                Ok(Some(msg)) => {
                    rb();
                    st(msg);
                }
                Ok(None) => st("Nothing to redo".into()),
                Err(e) => er("Redo Failed".into(), e.to_string()),
            }),
        );
    }
    {
        let ap = active_pane_fn.clone();
        register_action("cut", Rc::new(move || ap().cut_selected()));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("copy", Rc::new(move || ap().copy_selected()));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("paste", Rc::new(move || ap().paste_here()));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("select-all", Rc::new(move || ap().select_all()));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("rename", Rc::new(move || ap().rename_selected()));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("trash", Rc::new(move || ap().trash_selected()));
    }
    register_action("preferences", do_preferences.clone());
    register_action("reload", refresh_active.clone());
    register_action("toggle-hidden", do_toggle_hidden.clone());
    {
        let sv = do_set_view.clone();
        register_action("view-icons", Rc::new(move || sv(ViewMode::Icons)));
    }
    {
        let sv = do_set_view.clone();
        register_action("view-compact", Rc::new(move || sv(ViewMode::Compact)));
    }
    {
        let sv = do_set_view.clone();
        register_action("view-details", Rc::new(move || sv(ViewMode::Details)));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("sort-name", Rc::new(move || ap().set_sort(vfs::SortField::Name)));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("sort-size", Rc::new(move || ap().set_sort(vfs::SortField::Size)));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("sort-modified", Rc::new(move || ap().set_sort(vfs::SortField::Modified)));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("sort-type", Rc::new(move || ap().set_sort(vfs::SortField::Type)));
    }
    {
        let ap = active_pane_fn.clone();
        register_action("sort-reverse", Rc::new(move || ap().reverse_sort()));
    }
    register_action("toggle-sidebar", do_toggle_sidebar.clone());
    register_action("toggle-sidebar-compact", do_toggle_sidebar_compact.clone());
    register_action("toggle-split", do_toggle_split.clone());
    register_action("toggle-info", do_toggle_info.clone());
    register_action("toggle-statusbar", do_toggle_statusbar.clone());
    {
        let ap = active_pane_fn.clone();
        register_action("toggle-filter", Rc::new(move || ap().toggle_filter()));
    }
    register_action("save-folder-props", do_save_folder_props.clone());
    register_action("search", do_search.clone());
    {
        let ap = active_pane_fn.clone();
        let sb = sidebar.clone();
        let cbs = sidebar_callbacks.clone();
        let st = set_status.clone();
        register_action(
            "add-bookmark",
            Rc::new(move || {
                let (cur, is_home) = {
                    let p = ap();
                    let s = p.state.borrow();
                    (s.path.clone(), s.is_home)
                };
                if is_home {
                    st("Navigate to a folder to bookmark it".into());
                    return;
                }
                match bookmarks::add_bookmark(&cur) {
                    Ok(true) => {
                        sb.populate_places(&cbs);
                        st(format!("Bookmarked {}", cur.display()));
                    }
                    Ok(false) => st("Folder is already bookmarked".into()),
                    Err(e) => st(format!("Bookmark failed: {}", e)),
                }
            }),
        );
    }
    {
        let ap = active_pane_fn.clone();
        let s = sync_window_summary.clone();
        register_action("go-back", Rc::new(move || { ap().go_back(); s(); }));
    }
    {
        let ap = active_pane_fn.clone();
        let s = sync_window_summary.clone();
        register_action("go-forward", Rc::new(move || { ap().go_forward(); s(); }));
    }
    {
        let ap = active_pane_fn.clone();
        let s = sync_window_summary.clone();
        register_action("go-up", Rc::new(move || { ap().go_up(); s(); }));
    }
    register_action("go-favorites", do_go_favorites.clone());
    register_action("go-home", do_go_home.clone());
    register_action("connect-server", do_connect_server.clone());
    register_action("toggle-terminal", do_toggle_terminal.clone());
    {
        let sb = sidebar.clone();
        let cbs = sidebar_callbacks.clone();
        let st = set_status.clone();
        let cd = cached_devices.clone();
        let tabs_rd = tabs.clone();
        register_action(
            "refresh-devices",
            Rc::new(move || {
                let sb2 = sb.clone();
                let cbs2 = cbs.clone();
                let st2 = st.clone();
                let cd2 = cd.clone();
                let tabs2 = tabs_rd.clone();
                st("Refreshing devices…".into());
                kdeconnect::list_devices_async(move |devs| {
                    let n = devs.len();
                    *cd2.borrow_mut() = devs.clone();
                    sb2.populate_kde_devices(devs, &cbs2);
                    for (_, tab) in tabs2.borrow().iter() {
                        tab.left.refresh_home();
                        tab.right.refresh_home();
                    }
                    st2(format!("Found {} paired device(s)", n));
                });
            }),
        );
    }
    {
        let st = set_status.clone();
        register_action(
            "about",
            Rc::new(move || {
                st("PCManFM-TypeR — GTK4 Rust port of PCManFM with Valent/KDE Connect & Split View".into());
            }),
        );
    }

    // Wire Toolbar Buttons
    {
        let f = do_new_tab.clone();
        new_tab_btn.connect_clicked(move |_| f());
    }
    {
        let ap = active_pane_fn.clone();
        let s = sync_window_summary.clone();
        back_btn.connect_clicked(move |_| { ap().go_back(); s(); });
    }
    {
        let ap = active_pane_fn.clone();
        let s = sync_window_summary.clone();
        fwd_btn.connect_clicked(move |_| { ap().go_forward(); s(); });
    }
    {
        let ap = active_pane_fn.clone();
        let s = sync_window_summary.clone();
        up_btn.connect_clicked(move |_| { ap().go_up(); s(); });
    }
    {
        let f = do_go_favorites.clone();
        home_btn.connect_clicked(move |_| f());
    }
    {
        let rb = refresh_active.clone();
        refresh_btn.connect_clicked(move |_| rb());
    }
    for (btn, mode) in [
        (icons_btn, ViewMode::Icons),
        (compact_btn, ViewMode::Compact),
        (details_btn, ViewMode::Details),
    ] {
        let sv = do_set_view.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                sv(mode);
            }
        });
    }
    {
        let f = do_search.clone();
        search_btn.connect_clicked(move |_| f());
    }
    {
        let f = do_toggle_split.clone();
        split_btn.connect_clicked(move |_| f());
    }
    {
        let f = do_toggle_terminal.clone();
        term_btn.connect_clicked(move |_| f());
    }
    {
        let f = do_preferences.clone();
        prefs_btn.connect_clicked(move |_| f());
    }

    // Window-wide keyboard shortcuts (PCManFM + Dolphin)
    let global_keys = EventControllerKey::new();
    {
        let ap = active_pane_fn.clone();
        let at_loc = active_tab_fn.clone();
        let tb_bc = toolbar_breadcrumb.clone();
        let srch = do_search.clone();
        let ts = do_toggle_split.clone();
        let tt = do_toggle_terminal.clone();
        let tsb = do_toggle_sidebar.clone();
        let ti = do_toggle_info.clone();
        let tst = do_toggle_statusbar.clone();
        let th = do_toggle_hidden.clone();
        let nf = do_new_folder.clone();
        let nt = do_new_tab.clone();
        let ct = do_close_tab.clone();
        let gh = do_go_home.clone();
        let sv = do_set_view.clone();
        let rb = refresh_active.clone();
        let h = history.clone();
        let st = set_status.clone();
        let sb_obj = sidebar.clone();
        let sb_cbs = sidebar_callbacks.clone();
        let sync = sync_window_summary.clone();
        let win_q = window.clone();
        let win_focus = window.clone();

        global_keys.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk4::ModifierType::CONTROL_MASK);
            let alt = mods.contains(gdk4::ModifierType::ALT_MASK);
            let typing = is_text_input_focused(&win_focus);
            match key {
                gdk4::Key::F3 => {
                    ts();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F4 => {
                    tt();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F5 => {
                    rb();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F9 => {
                    tsb();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F10 => {
                    nf();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F11 => {
                    ti();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Back => {
                    ap().go_back();
                    sync();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Forward => {
                    ap().go_forward();
                    sync();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Left if alt => {
                    ap().go_back();
                    sync();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Right if alt => {
                    ap().go_forward();
                    sync();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Up if alt => {
                    ap().go_up();
                    sync();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Home if alt => {
                    gh();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::BackSpace if !ctrl && !alt && !typing => {
                    ap().go_up();
                    sync();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::t | gdk4::Key::T if ctrl => {
                    nt();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::w | gdk4::Key::W if ctrl => {
                    ct();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::q | gdk4::Key::Q if ctrl => {
                    win_q.close();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::r | gdk4::Key::R if ctrl => {
                    rb();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::l | gdk4::Key::L if ctrl => {
                    if *at_loc().split_view.borrow() {
                        ap().edit_location();
                    } else {
                        tb_bc.start_edit();
                    }
                    return glib::Propagation::Stop;
                }
                gdk4::Key::d | gdk4::Key::D if alt => {
                    if *at_loc().split_view.borrow() {
                        ap().edit_location();
                    } else {
                        tb_bc.start_edit();
                    }
                    return glib::Propagation::Stop;
                }
                gdk4::Key::d | gdk4::Key::D if ctrl => {
                    let (cur, is_home) = {
                        let p = ap();
                        let s = p.state.borrow();
                        (s.path.clone(), s.is_home)
                    };
                    if is_home {
                        st("Navigate to a folder to bookmark it".into());
                        return glib::Propagation::Stop;
                    }
                    match bookmarks::add_bookmark(&cur) {
                        Ok(true) => {
                            sb_obj.populate_places(&sb_cbs);
                            st(format!("Bookmarked {}", cur.display()));
                        }
                        Ok(false) => st("Folder is already bookmarked".into()),
                        Err(e) => st(format!("Bookmark failed: {}", e)),
                    }
                    return glib::Propagation::Stop;
                }
                gdk4::Key::b | gdk4::Key::B if ctrl => {
                    tst();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::h | gdk4::Key::H if ctrl => {
                    th();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::f | gdk4::Key::F if ctrl => {
                    srch();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::i | gdk4::Key::I if ctrl => {
                    ap().toggle_filter();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::e | gdk4::Key::E if ctrl => {
                    ap().toggle_filter();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::_1 if ctrl => {
                    sv(ViewMode::Icons);
                    return glib::Propagation::Stop;
                }
                gdk4::Key::_2 if ctrl => {
                    sv(ViewMode::Compact);
                    return glib::Propagation::Stop;
                }
                gdk4::Key::_3 if ctrl => {
                    sv(ViewMode::Details);
                    return glib::Propagation::Stop;
                }
                gdk4::Key::z | gdk4::Key::Z if ctrl && !typing => {
                    let shift = mods.contains(gdk4::ModifierType::SHIFT_MASK);
                    let res = if shift {
                        h.borrow_mut().redo()
                    } else {
                        h.borrow_mut().undo()
                    };
                    match res {
                        Ok(Some(msg)) => {
                            rb();
                            st(msg);
                        }
                        Ok(None) => st("Nothing to undo".into()),
                        Err(e) => st(e.to_string()),
                    }
                    return glib::Propagation::Stop;
                }
                gdk4::Key::a | gdk4::Key::A if ctrl && !typing => {
                    ap().select_all();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F2 if !ctrl && !alt && !typing => {
                    ap().rename_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Delete if !ctrl && !alt && !typing => {
                    ap().trash_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::c | gdk4::Key::C if ctrl && !typing => {
                    ap().copy_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::x | gdk4::Key::X if ctrl && !typing => {
                    ap().cut_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::v | gdk4::Key::V if ctrl && !typing => {
                    ap().paste_here();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::slash if !ctrl && !alt && !typing => {
                    ap().toggle_filter();
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(global_keys);

    // Mouse 4 (Back, button 8) and Mouse 5 (Forward, button 9) navigation
    let mouse_nav = GestureClick::new();
    mouse_nav.set_button(0);
    mouse_nav.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let ap = active_pane_fn.clone();
        let sync = sync_window_summary.clone();
        mouse_nav.connect_pressed(move |gesture, _, _, _| {
            match gesture.current_button() {
                8 => {
                    gesture.set_state(gtk4::EventSequenceState::Claimed);
                    ap().go_back();
                    sync();
                }
                9 => {
                    gesture.set_state(gtk4::EventSequenceState::Claimed);
                    ap().go_forward();
                    sync();
                }
                _ => {}
            }
        });
    }
    window.add_controller(mouse_nav);

    // Live gio::VolumeMonitor watcher respecting Volume Management preferences
    let vol_monitor = gio::VolumeMonitor::get();
    let vm_ready = Rc::new(std::cell::Cell::new(false));
    {
        let flag = vm_ready.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
            flag.set(true);
        });
    }
    let vm_ids: Rc<RefCell<Vec<glib::SignalHandlerId>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let sb_w = Rc::downgrade(&sidebar);
        let cbs_vm = sidebar_callbacks.clone();
        let cfg_vm = app_cfg.clone();
        let ct_vm = create_tab_at.clone();
        let ap_vm = active_pane_fn.clone();
        let term_vm = terminal.clone();
        let sync_vm = sync_window_summary.clone();
        let win_vm = window.clone();
        let st_vm = set_status.clone();
        let ready_vm = vm_ready.clone();
        let tabs_vm_add = tabs.clone();
        let id = vol_monitor.connect_mount_added(move |_, mount| {
            if let Some(sb) = sb_w.upgrade() {
                sb.populate_places(&cbs_vm);
            }
            for (_, tab) in tabs_vm_add.borrow().iter() {
                tab.left.refresh_home();
                tab.right.refresh_home();
            }
            if !ready_vm.get() {
                return;
            }
            let name = mount.name().to_string();
            let Some(path) = mount.root().path() else { return };
            let (open_tab, autorun) = {
                let c = cfg_vm.borrow();
                (c.media_in_new_tab, c.autorun)
            };
            if open_tab {
                ct_vm(path.clone());
                st_vm(format!("Opened mounted volume {}", name));
            } else if autorun {
                let p_act = path.clone();
                let n_act = name.clone();
                let ct_a = ct_vm.clone();
                let ap_a = ap_vm.clone();
                let term_a = term_vm.clone();
                let sync_a = sync_vm.clone();
                let st_a = st_vm.clone();
                dialogs::show_autorun_dialog(
                    &win_vm,
                    &name,
                    &path.to_string_lossy(),
                    Rc::new(move |choice| match choice {
                        dialogs::AutorunAction::CurrentTab => {
                            ap_a().navigate_to(p_act.clone());
                            sync_a();
                            st_a(format!("Opened {}", n_act));
                        }
                        dialogs::AutorunAction::NewTab => {
                            ct_a(p_act.clone());
                            st_a(format!("Opened {} in new tab", n_act));
                        }
                        dialogs::AutorunAction::OpenTerminal => {
                            term_a.set_cwd(&p_act);
                            term_a.root.set_visible(true);
                            #[cfg(not(feature = "vte-terminal"))]
                            term_a.focus_input();
                            st_a(format!("Opened terminal in {}", n_act));
                        }
                        dialogs::AutorunAction::Ignore => {
                            st_a(format!("Mounted {}", n_act));
                        }
                    }),
                );
            }
        });
        vm_ids.borrow_mut().push(id);
    }
    {
        let sb_w = Rc::downgrade(&sidebar);
        let cbs_vm = sidebar_callbacks.clone();
        let cfg_vm = app_cfg.clone();
        let tabs_vm = tabs.clone();
        let home_vm = default_home.clone();
        let st_vm = set_status.clone();
        let id = vol_monitor.connect_mount_removed(move |_, mount| {
            if let Some(sb) = sb_w.upgrade() {
                sb.populate_places(&cbs_vm);
            }
            for (_, tab) in tabs_vm.borrow().iter() {
                tab.left.refresh_home();
                tab.right.refresh_home();
            }
            if cfg_vm.borrow().close_on_unmount {
                if let Some(mp) = mount.root().path() {
                    let mut left_mount = false;
                    for (_, tab) in tabs_vm.borrow().iter() {
                        if tab.left.state.borrow().path.starts_with(&mp) {
                            tab.left.navigate_to(home_vm.clone());
                            left_mount = true;
                        }
                        if tab.right.state.borrow().path.starts_with(&mp) {
                            tab.right.navigate_to(home_vm.clone());
                            left_mount = true;
                        }
                    }
                    if left_mount {
                        st_vm(format!("Volume {} unmounted — returned Home", mount.name()));
                    }
                }
            }
        });
        vm_ids.borrow_mut().push(id);
    }
    {
        let cfg_vm = app_cfg.clone();
        let sb_w = Rc::downgrade(&sidebar);
        let cbs_vm = sidebar_callbacks.clone();
        let st_vm = set_status.clone();
        let id = vol_monitor.connect_volume_added(move |_, vol| {
            if cfg_vm.borrow().mount_removable && vol.get_mount().is_none() && vol.can_mount() {
                let name = vol.name().to_string();
                let sb_w2 = sb_w.clone();
                let cbs2 = cbs_vm.clone();
                let st2 = st_vm.clone();
                volume_manager::mount_volume(vol, move |res| {
                    if res.is_ok() {
                        if let Some(sb) = sb_w2.upgrade() {
                            sb.populate_places(&cbs2);
                        }
                        st2(format!("Auto-mounted {}", name));
                    }
                });
            }
        });
        vm_ids.borrow_mut().push(id);
    }
    if app_cfg.borrow().mount_on_startup {
        let sb_w = Rc::downgrade(&sidebar);
        let cbs_vm = sidebar_callbacks.clone();
        let st_vm = set_status.clone();
        glib::idle_add_local_once(move || {
            volume_manager::mount_unmounted_volumes(move |name, _| {
                if let Some(sb) = sb_w.upgrade() {
                    sb.populate_places(&cbs_vm);
                }
                st_vm(format!("Mounted {}", name));
            });
        });
    }

    // Responsive auto-collapse: narrow windows shrink sidebar to icons & hide Info Panel
    {
        let last_state = std::cell::Cell::new((0i32, 0i32, 0i32));
        let sb_w = Rc::downgrade(&sidebar);
        let lp_w = left_paned.downgrade();
        let ip_w = info_panel.root.downgrade();
        let user_cmp = sidebar_user_compact.clone();
        let snap_flag = snapping_sidebar.clone();
        let auto_h = info_auto_hidden.clone();
        let cfg_resp = app_cfg.clone();
        window.add_tick_callback(move |w, _| {
            let width = w.width();
            let (side_thresh, info_thresh, show_info, split_pos) = {
                let c = cfg_resp.borrow();
                (
                    c.sidebar_auto_collapse_width,
                    c.info_auto_hide_width,
                    c.show_info_panel,
                    c.splitter_pos,
                )
            };
            if width <= 0 || (width, side_thresh, info_thresh) == last_state.get() {
                return glib::ControlFlow::Continue;
            }
            last_state.set((width, side_thresh, info_thresh));

            if user_cmp.get().is_none() {
                if let (Some(sb), Some(lp)) = (sb_w.upgrade(), lp_w.upgrade()) {
                    if sb.root.is_visible() && side_thresh > 0 {
                        if width < side_thresh && !sb.is_compact() {
                            sb.set_compact(true);
                            snap_flag.set(true);
                            lp.set_position(50);
                            snap_flag.set(false);
                        } else if width >= side_thresh + 60 && sb.is_compact() {
                            sb.set_compact(false);
                            snap_flag.set(true);
                            lp.set_position(split_pos.max(180));
                            snap_flag.set(false);
                        }
                    }
                }
            }

            if let Some(ip_root) = ip_w.upgrade() {
                if info_thresh > 0 && width < info_thresh && ip_root.is_visible() {
                    ip_root.set_visible(false);
                    auto_h.set(true);
                } else if (info_thresh == 0 || width >= info_thresh + 160)
                    && auto_h.get()
                    && show_info
                {
                    ip_root.set_visible(true);
                    auto_h.set(false);
                }
            }

            glib::ControlFlow::Continue
        });
    }

    {
        let cfg = app_cfg.clone();
        let lpaned = left_paned.clone();
        let sb_for_close = sidebar.clone();
        let vm_for_close = vol_monitor.clone();
        let ids_for_close = vm_ids.clone();
        let tabs_for_close = tabs.clone();
        let force_close = Rc::new(std::cell::Cell::new(false));
        window.connect_close_request(move |w| {
            let tab_count = tabs_for_close.borrow().len();
            if !force_close.get() && tab_count > 1 && cfg.borrow().confirm_close_multi_tabs {
                let w_ok = w.clone();
                let fc = force_close.clone();
                dialogs::show_confirm_dialog(
                    w,
                    "Close Window",
                    &format!("This window has {} open tabs. Close all tabs?", tab_count),
                    "Close Window",
                    false,
                    Rc::new(move || {
                        fc.set(true);
                        w_ok.close();
                    }),
                );
                return glib::Propagation::Stop;
            }
            for id in ids_for_close.borrow_mut().drain(..) {
                vm_for_close.disconnect(id);
            }
            let mut c = cfg.borrow_mut();
            let (width, height) = (w.width(), w.height());
            if width >= 400 && height >= 300 {
                c.win_width = width;
                c.win_height = height;
            }
            let pos = lpaned.position();
            if !sb_for_close.is_compact() && (140..=480).contains(&pos) {
                c.splitter_pos = pos;
            }
            let _ = c.save_profile();
            glib::Propagation::Proceed
        });
    }

    window.set_child(Some(&root));
    window.present();
    active_pane_fn().root.grab_focus();
}
