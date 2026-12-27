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

use crate::app_config::{self, FmAppConfig, GtkConfig, ViewMode};
use crate::bookmarks;
use crate::connect_server;
use crate::history::{HistoryManager, UndoAction};
use crate::kdeconnect;
use crate::tab_page::FmTabPage;
use crate::theme;
use crate::ui::breadcrumb::BreadcrumbBar;
use crate::ui::dialogs;
use crate::ui::file_pane::{FilePane, PaneCallbacks};
use crate::ui::info_panel::InfoPanel;
use crate::ui::sidebar::{Sidebar, SidebarCallbacks};
use crate::ui::terminal::TerminalDrawer;
use crate::vfs;

struct Clipboard {
    cut: bool,
    path: PathBuf,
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
    view_menu.append(Some("Side _Pane\tF9"), Some("win.toggle-sidebar"));
    view_menu.append(Some("_Split View\tF3"), Some("win.toggle-split"));
    view_menu.append(Some("_Info Panel\tF11"), Some("win.toggle-info"));
    view_menu.append(Some("Status _Bar\tCtrl+B"), Some("win.toggle-statusbar"));
    view_menu.append(Some("_Filter Bar\tCtrl+I"), Some("win.toggle-filter"));
    menubar.append_submenu(Some("_View"), &view_menu);

    let bookmarks_menu = Menu::new();
    bookmarks_menu.append(Some("_Add to Bookmarks\tCtrl+D"), Some("win.add-bookmark"));
    menubar.append_submenu(Some("_Bookmarks"), &bookmarks_menu);

    let go_menu = Menu::new();
    go_menu.append(Some("_Back\tAlt+Left"), Some("win.go-back"));
    go_menu.append(Some("_Forward\tAlt+Right"), Some("win.go-forward"));
    go_menu.append(Some("_Parent Folder\tAlt+Up"), Some("win.go-up"));
    go_menu.append(Some("_Home Folder\tAlt+Home"), Some("win.go-home"));
    go_menu.append(Some("_Connect to Server..."), Some("win.connect-server"));
    menubar.append_submenu(Some("_Go"), &go_menu);

    let tools_menu = Menu::new();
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

pub fn build_main_window(app: &Application) {
    build_main_window_with_paths(app, Vec::new());
}

pub fn build_main_window_with_paths(app: &Application, initial_paths: Vec<PathBuf>) {
    let app_cfg = Rc::new(RefCell::new(FmAppConfig::load_from_profile()));
    let gtk_cfg = Rc::new(RefCell::new(GtkConfig::load_system()));
    let system_dark = Rc::new(RefCell::new(app_config::query_system_prefers_dark()));
    let history = Rc::new(RefCell::new(HistoryManager::new(40)));
    let clipboard: Rc<RefCell<Option<Clipboard>>> = Rc::new(RefCell::new(None));

    let provider = Rc::new(CssProvider::new());
    theme::install_provider(&provider);
    {
        let cfg = app_cfg.borrow();
        let gtk = gtk_cfg.borrow();
        let is_dark = gtk.resolve_is_dark(cfg.theme_mode, *system_dark.borrow());
        theme::apply_theme(&provider, &gtk, cfg.theme_mode, is_dark, cfg.bg_alpha);
    }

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
    toolbar.append(&refresh_btn);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&view_group);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&toolbar_breadcrumb.root);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&split_btn);
    toolbar.append(&term_btn);
    toolbar.append(&prefs_btn);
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
        Rc::new(move || {
            let tab = at();
            let is_split = *tab.split_view.borrow();
            tab.left.set_breadcrumb_visible(is_split);
            tab.right.set_breadcrumb_visible(is_split);

            let pane = tab.active_pane();
            let (cur_path, show_hidden, cur_view) = {
                let st = pane.state.borrow();
                (st.path.clone(), st.show_hidden, st.view_mode)
            };
            tb_bc.set_path(&cur_path, true, tb_nav.clone());

            let folder_name = cur_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "/".to_string());
            win.set_title(Some(&format!("{} — PCManFM", folder_name)));

            let (mut visible_n, mut hidden_n) = (0usize, 0usize);
            if let Ok(iter) = std::fs::read_dir(&cur_path) {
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
                slbl.set_text(&format!("{} item(s) ({} hidden)", visible_n, hidden_n));
            } else {
                slbl.set_text(&format!("{} item(s)", visible_n));
            }

            let fs_text = gio::File::for_path(&cur_path)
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
                            vfs::format_bytes(free),
                            vfs::format_bytes(total)
                        ))
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            clbl.set_text(&fs_text);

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
            tab.left.refresh(is_left);
            tab.right.refresh(!is_left);
            sync();
        })
    };

    let do_drop_files: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)> = {
        let hist = history.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        let er = show_error.clone();
        Rc::new(move |sources, dest_dir, is_copy| {
            let mut moved_or_copied = 0usize;
            let mut first_err: Option<String> = None;
            for src in sources {
                let res = if is_copy {
                    vfs::copy_recursive(&src, &dest_dir)
                } else {
                    vfs::move_path(&src, &dest_dir)
                };
                match res {
                    Ok(to) => {
                        moved_or_copied += 1;
                        if is_copy {
                            hist.borrow_mut().push(UndoAction::Created { path: to });
                        } else {
                            hist.borrow_mut().push(UndoAction::Moved { from: src, to });
                        }
                    }
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(e.to_string());
                        }
                    }
                }
            }
            if moved_or_copied > 0 {
                rb();
                st(format!(
                    "{} {} item(s)",
                    if is_copy { "Copied" } else { "Moved" },
                    moved_or_copied
                ));
            }
            if let Some(msg) = first_err {
                er(
                    if is_copy { "Copy Failed" } else { "Move Failed" }.into(),
                    msg,
                );
            }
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

                let ip = ip_slot.clone();
                let status_sel = status_ref.clone();
                let err_sel = err_ref.clone();
                let hist_sel = hist_ref.clone();
                let rb_sel = rb_ref.clone();
                let hist_tr = hist_ref.clone();
                let rb_tr = rb_ref.clone();
                let status_tr = status_ref.clone();
                let err_tr = err_ref.clone();
                let rb_rs = rb_ref.clone();
                let status_rs = status_ref.clone();
                let err_rs = err_ref.clone();
                let rb_dp = rb_ref.clone();
                let status_dp = status_ref.clone();
                let err_dp = err_ref.clone();
                let win_ren = win_ref.clone();
                let hist_ren = hist_ref.clone();
                let rb_ren = rb_ref.clone();
                let status_ren = status_ref.clone();
                let err_ren = err_ref.clone();
                let clip_cp = clip_ref.clone();
                let status_cp = status_ref.clone();
                let clip_ct = clip_ref.clone();
                let status_ct = status_ref.clone();
                let clip_pa = clip_ref.clone();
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
                    on_selection_changed: Rc::new(move |entry_opt| {
                        if let Some(info) = ip.borrow().as_ref() {
                            if !info.root.is_visible() {
                                return;
                            }
                            match entry_opt {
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
                                    let trash_cb: Rc<dyn Fn(PathBuf)> = Rc::new(move |path| {
                                        match vfs::move_to_trash(&path) {
                                            Ok(tp) => {
                                                hist_info_t.borrow_mut().push(UndoAction::Trashed {
                                                    original: path,
                                                    trash_path: tp,
                                                });
                                                rb_info_t();
                                                if let Some(p) = ip_t.borrow().as_ref() {
                                                    p.show_empty();
                                                }
                                                status_t("Moved to Trash".into());
                                            }
                                            Err(e) => err_t("Trash Failed".into(), e.to_string()),
                                        }
                                    });
                                    info.show_entry(
                                        &entry,
                                        &devs,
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
                    on_trash: Rc::new(move |path| match vfs::move_to_trash(&path) {
                        Ok(tp) => {
                            hist_tr.borrow_mut().push(UndoAction::Trashed {
                                original: path,
                                trash_path: tp,
                            });
                            rb_tr();
                            status_tr("Moved to Trash".into());
                        }
                        Err(e) => err_tr("Move to Trash Failed".into(), e.to_string()),
                    }),
                    on_restore: Rc::new(move |path| match vfs::restore_from_trash(&path) {
                        Ok(_) => {
                            rb_rs();
                            status_rs("Restored from Trash".into());
                        }
                        Err(e) => err_rs("Restore Failed".into(), e.to_string()),
                    }),
                    on_delete_perm: Rc::new(move |path| match vfs::remove_permanent(&path) {
                        Ok(()) => {
                            rb_dp();
                            status_dp("Deleted permanently".into());
                        }
                        Err(e) => err_dp("Delete Failed".into(), e.to_string()),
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
                    on_copy: Rc::new(move |path| {
                        *clip_cp.borrow_mut() = Some(Clipboard { cut: false, path });
                        status_cp("Copied to clipboard".into());
                    }),
                    on_cut: Rc::new(move |path| {
                        *clip_ct.borrow_mut() = Some(Clipboard { cut: true, path });
                        status_ct("Cut to clipboard".into());
                    }),
                    on_paste: Rc::new(move |dest_dir| {
                        let maybe = clip_pa.borrow().as_ref().map(|c| (c.cut, c.path.clone()));
                        let Some((is_cut, src)) = maybe else { return };
                        let res = if is_cut {
                            vfs::move_path(&src, &dest_dir)
                        } else {
                            vfs::copy_recursive(&src, &dest_dir)
                        };
                        match res {
                            Ok(to) => {
                                if is_cut {
                                    *clip_pa.borrow_mut() = None;
                                    hist_pa.borrow_mut().push(UndoAction::Moved { from: src, to });
                                } else {
                                    hist_pa.borrow_mut().push(UndoAction::Created { path: to });
                                }
                                rb_pa();
                                status_pa(if is_cut { "Moved item" } else { "Copied item" }.into());
                            }
                            Err(e) => err_pa("Paste Failed".into(), e.to_string()),
                        }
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
                    on_status: status_ref.clone(),
                    on_error: err_ref.clone(),
                    get_devices: Rc::new(move || devs_ctx.borrow().clone()),
                }
            };

            let lp_slot: Rc<RefCell<Option<Rc<FilePane>>>> = Rc::new(RefCell::new(None));
            let rp_slot: Rc<RefCell<Option<Rc<FilePane>>>> = Rc::new(RefCell::new(None));
            let cfg_snap = cfg_ref.borrow().clone();

            let left_pane = FilePane::new(
                initial_path.clone(),
                cfg_snap.show_hidden,
                cfg_snap.dirs_first,
                cfg_snap.view_mode,
                make_pane_cbs(true, active_is_left.clone(), lp_slot.clone(), rp_slot.clone()),
            );
            let right_pane = FilePane::new(
                initial_path,
                cfg_snap.show_hidden,
                cfg_snap.dirs_first,
                cfg_snap.view_mode,
                make_pane_cbs(false, active_is_left.clone(), lp_slot.clone(), rp_slot.clone()),
            );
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
        on_navigate: {
            let ap = active_pane_fn.clone();
            let sync = sync_window_summary.clone();
            Rc::new(move |path| {
                ap().navigate_to(path);
                sync();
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
            Rc::new(move |devs| {
                *cd.borrow_mut() = devs;
            })
        },
        on_status: set_status.clone(),
        on_error: show_error.clone(),
    };
    let sidebar = Sidebar::new(app_cfg.borrow().side_pane_mode, sidebar_callbacks.clone());
    sidebar.root.set_width_request(150);
    sidebar.root.set_visible(app_cfg.borrow().show_side_pane);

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
    terminal.root.set_visible(false);
    *term_slot.borrow_mut() = Some(terminal.clone());

    // Create initial tab(s)
    if initial_paths.is_empty() {
        create_tab_at(default_home.clone());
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

    let do_toggle_info: Rc<dyn Fn()> = {
        let ip = info_panel.root.clone();
        let cfg = app_cfg.clone();
        Rc::new(move || {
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
        let cfg = app_cfg.clone();
        let gtk = gtk_cfg.clone();
        let sys_dark = system_dark.clone();
        let prov = provider.clone();
        let tabs_ref = tabs.clone();
        let ap_fn = active_pane_fn.clone();
        let sb_root = sidebar.root.clone();
        let ip_root = info_panel.root.clone();
        let stat_bar = status_bar.clone();
        let lpaned = left_paned.clone();
        let rb = refresh_active.clone();
        let st = set_status.clone();
        Rc::new(move || {
            let c_snap = cfg.borrow().clone();
            let g_snap = gtk.borrow().clone();
            let cur_path = ap_fn().state.borrow().path.to_string_lossy().to_string();
            let c_ref = cfg.clone();
            let g_ref = gtk.clone();
            let sd = sys_dark.clone();
            let pv = prov.clone();
            let tabs2 = tabs_ref.clone();
            let sb2 = sb_root.clone();
            let ip2 = ip_root.clone();
            let stat2 = stat_bar.clone();
            let lpaned2 = lpaned.clone();
            let rb2 = rb.clone();
            let st2 = st.clone();
            dialogs::show_preferences_dialog(
                &win,
                c_snap,
                g_snap,
                cur_path,
                Rc::new(move |new_cfg, new_gtk| {
                    let alpha = new_cfg.bg_alpha;
                    let dirs_first = new_cfg.dirs_first;
                    let show_hidden = new_cfg.show_hidden;
                    sb2.set_visible(new_cfg.show_side_pane);
                    ip2.set_visible(new_cfg.show_info_panel);
                    stat2.set_visible(new_cfg.show_statusbar);
                    lpaned2.set_position(new_cfg.splitter_pos);

                    *c_ref.borrow_mut() = new_cfg;
                    let _ = c_ref.borrow().save_profile();

                    *g_ref.borrow_mut() = new_gtk;

                    let theme_mode = c_ref.borrow().theme_mode;
                    let is_dark = g_ref
                        .borrow()
                        .resolve_is_dark(theme_mode, *sd.borrow());
                    theme::apply_theme(&pv, &g_ref.borrow(), theme_mode, is_dark, alpha);

                    for (_, tab) in tabs2.borrow().iter() {
                        tab.left.state.borrow_mut().dirs_first = dirs_first;
                        tab.right.state.borrow_mut().dirs_first = dirs_first;
                        tab.left.state.borrow_mut().show_hidden = show_hidden;
                        tab.right.state.borrow_mut().show_hidden = show_hidden;
                    }
                    rb2();
                    st2("Saved preferences".into());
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
    register_action("toggle-sidebar", do_toggle_sidebar.clone());
    register_action("toggle-split", do_toggle_split.clone());
    register_action("toggle-info", do_toggle_info.clone());
    register_action("toggle-statusbar", do_toggle_statusbar.clone());
    {
        let ap = active_pane_fn.clone();
        register_action("toggle-filter", Rc::new(move || ap().toggle_filter()));
    }
    {
        let ap = active_pane_fn.clone();
        let sb = sidebar.clone();
        let cbs = sidebar_callbacks.clone();
        let st = set_status.clone();
        register_action(
            "add-bookmark",
            Rc::new(move || {
                let cur = ap().state.borrow().path.clone();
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
    register_action("go-home", do_go_home.clone());
    register_action("connect-server", do_connect_server.clone());
    register_action("toggle-terminal", do_toggle_terminal.clone());
    {
        let sb = sidebar.clone();
        let cbs = sidebar_callbacks.clone();
        let st = set_status.clone();
        let cd = cached_devices.clone();
        register_action(
            "refresh-devices",
            Rc::new(move || {
                let sb2 = sb.clone();
                let cbs2 = cbs.clone();
                let st2 = st.clone();
                let cd2 = cd.clone();
                st("Refreshing devices…".into());
                kdeconnect::list_devices_async(move |devs| {
                    let n = devs.len();
                    *cd2.borrow_mut() = devs.clone();
                    sb2.populate_kde_devices(devs, &cbs2);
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

        global_keys.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk4::ModifierType::CONTROL_MASK);
            let alt = mods.contains(gdk4::ModifierType::ALT_MASK);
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
                gdk4::Key::BackSpace if !ctrl && !alt => {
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
                    let cur = ap().state.borrow().path.clone();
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
                gdk4::Key::z | gdk4::Key::Z if ctrl => {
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
                gdk4::Key::F2 if !ctrl && !alt => {
                    ap().rename_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Delete if !ctrl && !alt => {
                    ap().trash_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::c | gdk4::Key::C if ctrl => {
                    ap().copy_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::x | gdk4::Key::X if ctrl => {
                    ap().cut_selected();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::v | gdk4::Key::V if ctrl => {
                    ap().paste_here();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::slash if !ctrl && !alt => {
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

    {
        let cfg = app_cfg.clone();
        let lpaned = left_paned.clone();
        window.connect_close_request(move |w| {
            let mut c = cfg.borrow_mut();
            let (width, height) = (w.width(), w.height());
            if width >= 400 && height >= 300 {
                c.win_width = width;
                c.win_height = height;
            }
            let pos = lpaned.position();
            if (140..=480).contains(&pos) {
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
