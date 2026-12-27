use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider,
    EventControllerKey, Label, Orientation, Paned, Separator,
};

use crate::app_config::{self, FmAppConfig, GtkConfig, ThemeMode, ViewMode};
use crate::bookmarks;
use crate::connect_server;
use crate::history::{HistoryManager, UndoAction};
use crate::kdeconnect;
use crate::tab_page::{FmStatusTextType, FmTabPage};
use crate::theme;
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

pub fn build_main_window(app: &Application) {
    let app_cfg = Rc::new(RefCell::new(FmAppConfig::load_from_profile()));
    let gtk_cfg = Rc::new(RefCell::new(GtkConfig::load_system()));
    let system_dark = Rc::new(RefCell::new(app_config::query_system_prefers_dark()));
    let history = Rc::new(RefCell::new(HistoryManager::new(40)));
    let clipboard: Rc<RefCell<Option<Clipboard>>> = Rc::new(RefCell::new(None));
    let active_left = Rc::new(RefCell::new(true));

    let provider = Rc::new(CssProvider::new());
    theme::install_provider(&provider);
    {
        let cfg = app_cfg.borrow();
        let gtk = gtk_cfg.borrow();
        let is_dark = gtk.resolve_is_dark(cfg.theme_mode, *system_dark.borrow());
        theme::apply_theme(&provider, &gtk, is_dark, cfg.bg_alpha);
    }

    let window = ApplicationWindow::builder()
        .application(app)
        .title("PCmanFM-TypeR")
        .default_width(app_cfg.borrow().win_width)
        .default_height(app_cfg.borrow().win_height)
        .build();
    window.add_css_class("typer-window");

    let root = GtkBox::new(Orientation::Vertical, 0);

    // Status bar declared early so callbacks can report feedback
    let status_bar = GtkBox::new(Orientation::Horizontal, 10);
    status_bar.add_css_class("typer-statusbar");
    status_bar.set_margin_start(10);
    status_bar.set_margin_end(10);
    status_bar.set_margin_top(3);
    status_bar.set_margin_bottom(3);
    let status_lbl = Label::new(Some("Ready"));
    status_lbl.set_halign(Align::Start);
    status_lbl.set_hexpand(true);
    let theme_lbl = Label::new(Some(&format!(
        "{} · BG {}%",
        gtk_cfg.borrow().theme_name,
        (app_cfg.borrow().bg_alpha * 100.0).round() as i32
    )));
    theme_lbl.add_css_class("typer-mono");
    status_bar.append(&status_lbl);
    status_bar.append(&theme_lbl);
    status_bar.set_visible(app_cfg.borrow().show_statusbar);

    let set_status: Rc<dyn Fn(String)> = {
        let lbl = status_lbl.clone();
        Rc::new(move |msg: String| lbl.set_text(&msg))
    };

    let update_theme_badge: Rc<dyn Fn()> = {
        let lbl = theme_lbl.clone();
        let gtk = gtk_cfg.clone();
        let cfg = app_cfg.clone();
        Rc::new(move || {
            lbl.set_text(&format!(
                "{} · BG {}%",
                gtk.borrow().theme_name,
                (cfg.borrow().bg_alpha * 100.0).round() as i32
            ));
        })
    };

    // Toolbar with background-only Opacity slider
    let toolbar = GtkBox::new(Orientation::Horizontal, 4);
    toolbar.add_css_class("typer-chrome");
    toolbar.set_margin_start(8);
    toolbar.set_margin_end(8);
    toolbar.set_margin_top(6);
    toolbar.set_margin_bottom(6);

    let sidebar_btn = Button::from_icon_name("sidebar-show-symbolic");
    sidebar_btn.add_css_class("flat");
    sidebar_btn.set_tooltip_text(Some("Toggle Sidebar (F9)"));

    let back_btn = Button::from_icon_name("go-previous-symbolic");
    back_btn.add_css_class("flat");
    let fwd_btn = Button::from_icon_name("go-next-symbolic");
    fwd_btn.add_css_class("flat");
    let up_btn = Button::from_icon_name("go-up-symbolic");
    up_btn.add_css_class("flat");
    let refresh_btn = Button::from_icon_name("view-refresh-symbolic");
    refresh_btn.add_css_class("flat");

    let icons_btn = Button::from_icon_name("view-grid-symbolic");
    icons_btn.add_css_class("flat");
    icons_btn.set_tooltip_text(Some("Icons View (Ctrl+1)"));
    let compact_btn = Button::from_icon_name("view-list-bullet-symbolic");
    compact_btn.add_css_class("flat");
    compact_btn.set_tooltip_text(Some("Compact View (Ctrl+2)"));
    let details_btn = Button::from_icon_name("view-list-symbolic");
    details_btn.add_css_class("flat");
    details_btn.set_tooltip_text(Some("Details View (Ctrl+3)"));

    let new_folder_btn = Button::from_icon_name("folder-new-symbolic");
    new_folder_btn.add_css_class("flat");
    new_folder_btn.set_tooltip_text(Some("New Folder (F10)"));

    let hidden_btn = Button::from_icon_name("view-reveal-symbolic");
    hidden_btn.add_css_class("flat");
    hidden_btn.set_tooltip_text(Some("Toggle Hidden Files (Ctrl+H)"));

    let filter_btn = Button::from_icon_name("edit-find-symbolic");
    filter_btn.add_css_class("flat");
    filter_btn.set_tooltip_text(Some("Filter Bar (Ctrl+I or /)"));

    let split_btn = Button::from_icon_name("view-dual-symbolic");
    split_btn.add_css_class("flat");
    split_btn.set_tooltip_text(Some("Toggle Split View (F3)"));

    let term_btn = Button::from_icon_name("utilities-terminal-symbolic");
    term_btn.add_css_class("flat");
    term_btn.set_tooltip_text(Some("Toggle Terminal (F4)"));

    let info_btn = Button::from_icon_name("dialog-information-symbolic");
    info_btn.add_css_class("flat");
    info_btn.set_tooltip_text(Some("Toggle Information Panel (F11)"));

    let connect_btn = Button::from_icon_name("network-server-symbolic");
    connect_btn.add_css_class("flat");
    connect_btn.set_tooltip_text(Some("Connect to Server (SFTP / FTP / WebDAV)"));

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let prefs_btn = Button::from_icon_name("preferences-system-symbolic");
    prefs_btn.add_css_class("flat");
    prefs_btn.set_tooltip_text(Some("Preferences & GTK Config"));

    toolbar.append(&sidebar_btn);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&back_btn);
    toolbar.append(&fwd_btn);
    toolbar.append(&up_btn);
    toolbar.append(&refresh_btn);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&icons_btn);
    toolbar.append(&compact_btn);
    toolbar.append(&details_btn);
    toolbar.append(&spacer);
    toolbar.append(&new_folder_btn);
    toolbar.append(&hidden_btn);
    toolbar.append(&filter_btn);
    toolbar.append(&split_btn);
    toolbar.append(&term_btn);
    toolbar.append(&info_btn);
    toolbar.append(&connect_btn);
    toolbar.append(&Separator::new(Orientation::Vertical));
    toolbar.append(&prefs_btn);
    root.append(&toolbar);

    // Body layout: Sidebar | Center (Panes + Terminal) | Info Panel
    let body = GtkBox::new(Orientation::Horizontal, 0);
    body.set_vexpand(true);

    let center_col = GtkBox::new(Orientation::Vertical, 0);
    center_col.set_hexpand(true);
    center_col.set_vexpand(true);

    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));

    let left_pane_slot: Rc<RefCell<Option<Rc<FilePane>>>> = Rc::new(RefCell::new(None));
    let right_pane_slot: Rc<RefCell<Option<Rc<FilePane>>>> = Rc::new(RefCell::new(None));
    let info_panel_slot: Rc<RefCell<Option<Rc<InfoPanel>>>> = Rc::new(RefCell::new(None));
    let term_slot: Rc<RefCell<Option<Rc<TerminalDrawer>>>> = Rc::new(RefCell::new(None));

    let refresh_both: Rc<dyn Fn()> = {
        let lp = left_pane_slot.clone();
        let rp = right_pane_slot.clone();
        let al = active_left.clone();
        let term = term_slot.clone();
        Rc::new(move || {
            let is_left = *al.borrow();
            if let Some(p) = lp.borrow().as_ref() {
                p.refresh(is_left);
                if is_left {
                    if let Some(t) = term.borrow().as_ref() {
                        t.set_cwd(&p.state.borrow().path);
                    }
                }
            }
            if let Some(p) = rp.borrow().as_ref() {
                p.refresh(!is_left);
                if !is_left {
                    if let Some(t) = term.borrow().as_ref() {
                        t.set_cwd(&p.state.borrow().path);
                    }
                }
            }
        })
    };

    let make_callbacks = |is_left: bool| -> PaneCallbacks {
        let al = active_left.clone();
        let lp = left_pane_slot.clone();
        let rp = right_pane_slot.clone();
        let ip = info_panel_slot.clone();
        let hist = history.clone();
        let clip = clipboard.clone();
        let win = window.clone();
        let status = set_status.clone();
        let rb = refresh_both.clone();

        let tp_lp = lp.clone();
        let tp_rp = rp.clone();
        let target_pane = move || -> Option<Rc<FilePane>> {
            if is_left {
                tp_lp.borrow().clone()
            } else {
                tp_rp.borrow().clone()
            }
        };

        let target_pane_nav = target_pane.clone();
        let rb_sel = rb.clone();
        let status_sel = status.clone();
        let win_ren = win.clone();
        let hist_ren = hist.clone();
        let rb_ren = rb.clone();
        let status_ren = status.clone();

        let win_nf = win.clone();
        let hist_nf = hist.clone();
        let rb_nf = rb.clone();
        let status_nf = status.clone();

        let hist_tr = hist.clone();
        let rb_tr = rb.clone();
        let status_tr = status.clone();

        let rb_rs = rb.clone();
        let status_rs = status.clone();

        let rb_dp = rb.clone();
        let status_dp = status.clone();

        let hist_pa = hist.clone();
        let rb_pa = rb.clone();
        let status_pa = status.clone();

        let win_pr = win.clone();
        let rb_pr = rb.clone();

        let focus_al = al.clone();
        PaneCallbacks {
            on_focus: Rc::new(move || {
                *focus_al.borrow_mut() = is_left;
                rb_sel();
            }),
            on_navigate: Rc::new(move |path| {
                if let Some(p) = target_pane_nav() {
                    p.navigate_to(path);
                }
            }),
            on_selection_changed: Rc::new(move |entry_opt| {
                if let Some(info) = ip.borrow().as_ref() {
                    match entry_opt {
                        Some(entry) => {
                            let devs = kdeconnect::list_devices();
                            let lp_ref = lp.clone();
                            let rp_ref = rp.clone();
                            let al_ref = al.clone();
                            let open_cb: Rc<dyn Fn(PathBuf)> = Rc::new(move |path| {
                                if path.is_dir() {
                                    let active = if *al_ref.borrow() { lp_ref.borrow().clone() } else { rp_ref.borrow().clone() };
                                    if let Some(p) = active {
                                        p.navigate_to(path);
                                    }
                                } else {
                                    let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
                                }
                            });
                            let status_t = status_sel.clone();
                            let trash_cb: Rc<dyn Fn(PathBuf)> = Rc::new(move |path| {
                                match vfs::move_to_trash(&path) {
                                    Ok(_) => status_t("Moved to Trash".into()),
                                    Err(e) => status_t(e.to_string()),
                                }
                            });
                            info.show_entry(&entry, &devs, open_cb, trash_cb, status_sel.clone());
                        }
                        None => info.show_empty(),
                    }
                }
            }),
            on_open_file: Rc::new(|path| {
                let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
            }),
            on_trash: Rc::new(move |path| {
                match vfs::move_to_trash(&path) {
                    Ok(tp) => {
                        hist_tr.borrow_mut().push(UndoAction::Trashed {
                            original: path,
                            trash_path: tp,
                        });
                        rb_tr();
                        status_tr("Moved to Trash".into());
                    }
                    Err(e) => status_tr(e.to_string()),
                }
            }),
            on_restore: Rc::new(move |path| {
                match vfs::restore_from_trash(&path) {
                    Ok(_) => {
                        rb_rs();
                        status_rs("Restored from Trash".into());
                    }
                    Err(e) => status_rs(e.to_string()),
                }
            }),
            on_delete_perm: Rc::new(move |path| {
                match vfs::remove_permanent(&path) {
                    Ok(()) => {
                        rb_dp();
                        status_dp("Deleted permanently".into());
                    }
                    Err(e) => status_dp(e.to_string()),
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
                        Err(e) => s(e.to_string()),
                    }),
                );
            }),
            on_copy: {
                let c = clip.clone();
                let s = status.clone();
                Rc::new(move |path| {
                    *c.borrow_mut() = Some(Clipboard { cut: false, path });
                    s("Copied to clipboard".into());
                })
            },
            on_cut: {
                let c = clip.clone();
                let s = status.clone();
                Rc::new(move |path| {
                    *c.borrow_mut() = Some(Clipboard { cut: true, path });
                    s("Cut to clipboard".into());
                })
            },
            on_paste: Rc::new(move |dest_dir| {
                let maybe = clip.borrow().as_ref().map(|c| (c.cut, c.path.clone()));
                let Some((is_cut, src)) = maybe else { return };
                let res = if is_cut {
                    vfs::move_path(&src, &dest_dir)
                } else {
                    vfs::copy_recursive(&src, &dest_dir)
                };
                match res {
                    Ok(to) => {
                        if is_cut {
                            *clip.borrow_mut() = None;
                            hist_pa.borrow_mut().push(UndoAction::Moved { from: src, to });
                        } else {
                            hist_pa.borrow_mut().push(UndoAction::Created { path: to });
                        }
                        rb_pa();
                        status_pa(if is_cut { "Moved item" } else { "Copied item" }.into());
                    }
                    Err(e) => status_pa(e.to_string()),
                }
            }),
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
                        Err(e) => s(e.to_string()),
                    }),
                );
            }),
            on_status: status,
            get_devices: Rc::new(kdeconnect::list_devices),
        }
    };

    let left_pane = FilePane::new(
        home.clone(),
        app_cfg.borrow().show_hidden,
        app_cfg.borrow().dirs_first,
        app_cfg.borrow().view_mode,
        make_callbacks(true),
    );
    let right_pane = FilePane::new(
        home.clone(),
        app_cfg.borrow().show_hidden,
        app_cfg.borrow().dirs_first,
        app_cfg.borrow().view_mode,
        make_callbacks(false),
    );
    let tab_page = FmTabPage::new(left_pane.clone(), right_pane.clone());
    *left_pane_slot.borrow_mut() = Some(left_pane.clone());
    *right_pane_slot.borrow_mut() = Some(right_pane.clone());
    tab_page.set_status_text(FmStatusTextType::Normal, "Ready".to_string());

    center_col.append(&tab_page.paned);

    let active_pane_fn: Rc<dyn Fn() -> Rc<FilePane>> = {
        let lp = left_pane.clone();
        let rp = right_pane.clone();
        let al = active_left.clone();
        Rc::new(move || if *al.borrow() { lp.clone() } else { rp.clone() })
    };

    let sidebar_callbacks = SidebarCallbacks {
        on_navigate: {
            let ap = active_pane_fn.clone();
            Rc::new(move |path| ap().navigate_to(path))
        },
        on_open_trash: {
            let ap = active_pane_fn.clone();
            Rc::new(move || ap().open_trash())
        },
        on_status: set_status.clone(),
    };
    let sidebar = Rc::new(Sidebar::new(sidebar_callbacks.clone()));
    sidebar.root.set_width_request(140);
    sidebar.root.set_visible(app_cfg.borrow().show_side_pane);

    let info_panel = Rc::new(InfoPanel::new({
        let slot = info_panel_slot.clone();
        Rc::new(move || {
            if let Some(panel) = slot.borrow().as_ref() {
                panel.root.set_visible(false);
            }
        })
    }));
    info_panel.root.set_visible(app_cfg.borrow().show_info_panel);
    *info_panel_slot.borrow_mut() = Some(info_panel.clone());

    let terminal = Rc::new(TerminalDrawer::new(
        home.clone(),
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
            Rc::new(move |path| ap().navigate_to(path))
        },
    ));
    terminal.root.set_visible(false);
    *term_slot.borrow_mut() = Some(terminal.clone());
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

    // Wire toolbar controls
    {
        let sb = sidebar.root.clone();
        let cfg = app_cfg.clone();
        sidebar_btn.connect_clicked(move |_| {
            let next = !sb.is_visible();
            sb.set_visible(next);
            cfg.borrow_mut().show_side_pane = next;
            let _ = cfg.borrow().save_profile();
        });
    }
    {
        let ap = active_pane_fn.clone();
        back_btn.connect_clicked(move |_| ap().go_back());
    }
    {
        let ap = active_pane_fn.clone();
        fwd_btn.connect_clicked(move |_| ap().go_forward());
    }
    {
        let ap = active_pane_fn.clone();
        up_btn.connect_clicked(move |_| ap().go_up());
    }
    {
        let rb = refresh_both.clone();
        refresh_btn.connect_clicked(move |_| rb());
    }

    for (btn, mode) in [
        (icons_btn, ViewMode::Icons),
        (compact_btn, ViewMode::Compact),
        (details_btn, ViewMode::Details),
    ] {
        let ap = active_pane_fn.clone();
        btn.connect_clicked(move |_| {
            let p = ap();
            p.state.borrow_mut().view_mode = mode;
            p.refresh(true);
        });
    }

    {
        let ap = active_pane_fn.clone();
        let rb = refresh_both.clone();
        let win = window.clone();
        let hist = history.clone();
        let s = set_status.clone();
        new_folder_btn.connect_clicked(move |_| {
            let dir = ap().state.borrow().path.clone();
            let h = hist.clone();
            let r = rb.clone();
            let st = s.clone();
            dialogs::show_prompt_dialog(
                &win,
                "New Folder",
                "Folder name",
                "New Folder",
                Rc::new(move |name| match vfs::create_dir(&dir, &name) {
                    Ok(created) => {
                        h.borrow_mut().push(UndoAction::Created { path: created });
                        r();
                        st(format!("Created {}", name));
                    }
                    Err(e) => st(e.to_string()),
                }),
            );
        });
    }

    {
        let lp = left_pane.clone();
        let rp = right_pane.clone();
        let cfg = app_cfg.clone();
        let rb = refresh_both.clone();
        hidden_btn.connect_clicked(move |_| {
            let next = !cfg.borrow().show_hidden;
            cfg.borrow_mut().show_hidden = next;
            lp.state.borrow_mut().show_hidden = next;
            rp.state.borrow_mut().show_hidden = next;
            let _ = cfg.borrow().save_profile();
            rb();
        });
    }

    {
        let ap = active_pane_fn.clone();
        filter_btn.connect_clicked(move |_| ap().toggle_filter());
    }

    let toggle_split: Rc<dyn Fn()> = {
        let tp = tab_page.clone();
        let al = active_left.clone();
        Rc::new(move || {
            tp.toggle_split();
            if !*tp.split_view.borrow() {
                *al.borrow_mut() = true;
            }
        })
    };
    {
        let ts = toggle_split.clone();
        split_btn.connect_clicked(move |_| ts());
    }

    {
        let t = terminal.clone();
        term_btn.connect_clicked(move |_| {
            let next = !t.root.is_visible();
            t.root.set_visible(next);
            #[cfg(not(feature = "vte-terminal"))]
            if next {
                t.focus_input();
            }
        });
    }

    {
        let ip = info_panel.root.clone();
        let cfg = app_cfg.clone();
        info_btn.connect_clicked(move |_| {
            let next = !ip.is_visible();
            ip.set_visible(next);
            cfg.borrow_mut().show_info_panel = next;
            let _ = cfg.borrow().save_profile();
        });
    }

    {
        let win = window.clone();
        let st = set_status.clone();
        connect_btn.connect_clicked(move |_| {
            let st_cb = st.clone();
            connect_server::open_connect_dialog(
                &win,
                Rc::new(move |uri| {
                    match std::process::Command::new("xdg-open").arg(&uri).spawn() {
                        Ok(_) => st_cb(format!("Connecting to {}", uri)),
                        Err(e) => st_cb(format!("Connect failed ({}): {}", uri, e)),
                    }
                }),
            );
        });
    }

    // Preferences (6-tab PCManFM notebook: opacity, layout, volumes, GTK config)
    {
        let win = window.clone();
        let cfg = app_cfg.clone();
        let gtk = gtk_cfg.clone();
        let sys_dark = system_dark.clone();
        let prov = provider.clone();
        let lp = left_pane.clone();
        let rp = right_pane.clone();
        let ap_fn = active_pane_fn.clone();
        let sb_root = sidebar.root.clone();
        let ip_root = info_panel.root.clone();
        let stat_bar = status_bar.clone();
        let lpaned = left_paned.clone();
        let rb = refresh_both.clone();
        let badge = update_theme_badge.clone();
        let st = set_status.clone();
        prefs_btn.connect_clicked(move |_| {
            let c_snap = cfg.borrow().clone();
            let g_snap = gtk.borrow().clone();
            let cur_path = ap_fn().state.borrow().path.to_string_lossy().to_string();
            let c_ref = cfg.clone();
            let g_ref = gtk.clone();
            let sd = sys_dark.clone();
            let pv = prov.clone();
            let lp2 = lp.clone();
            let rp2 = rp.clone();
            let sb2 = sb_root.clone();
            let ip2 = ip_root.clone();
            let stat2 = stat_bar.clone();
            let lpaned2 = lpaned.clone();
            let rb2 = rb.clone();
            let b2 = badge.clone();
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

                    let theme_name = new_gtk.theme_name.clone();
                    *g_ref.borrow_mut() = new_gtk;

                    let is_dark = g_ref
                        .borrow()
                        .resolve_is_dark(ThemeMode::System, *sd.borrow());
                    theme::apply_theme(&pv, &g_ref.borrow(), is_dark, alpha);

                    lp2.state.borrow_mut().dirs_first = dirs_first;
                    rp2.state.borrow_mut().dirs_first = dirs_first;
                    lp2.state.borrow_mut().show_hidden = show_hidden;
                    rp2.state.borrow_mut().show_hidden = show_hidden;
                    rb2();
                    b2();
                    st2(format!(
                        "Saved preferences & applied GTK theme \"{}\"",
                        theme_name
                    ));
                }),
            );
        });
    }

    // Window-wide keyboard shortcuts (Dolphin + upstream `main-win-ui.c` accelerators)
    let global_keys = EventControllerKey::new();
    {
        let ap = active_pane_fn.clone();
        let ts = toggle_split.clone();
        let sb = sidebar.root.clone();
        let sb_obj = sidebar.clone();
        let sb_cbs = sidebar_callbacks.clone();
        let ip = info_panel.root.clone();
        let stat_bar = status_bar.clone();
        let t = terminal.clone();
        let h = history.clone();
        let rb = refresh_both.clone();
        let st = set_status.clone();
        let cfg = app_cfg.clone();
        let lp = left_pane.clone();
        let rp = right_pane.clone();
        let win_nf = window.clone();
        let home_dir = home.clone();
        global_keys.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk4::ModifierType::CONTROL_MASK);
            let alt = mods.contains(gdk4::ModifierType::ALT_MASK);
            match key {
                gdk4::Key::F3 => {
                    ts();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F4 => {
                    let next = !t.root.is_visible();
                    t.root.set_visible(next);
                    #[cfg(not(feature = "vte-terminal"))]
                    if next {
                        t.focus_input();
                    }
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F5 => {
                    rb();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F9 => {
                    let next = !sb.is_visible();
                    sb.set_visible(next);
                    cfg.borrow_mut().show_side_pane = next;
                    let _ = cfg.borrow().save_profile();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F10 => {
                    let dir = ap().state.borrow().path.clone();
                    let h2 = h.clone();
                    let r2 = rb.clone();
                    let st2 = st.clone();
                    dialogs::show_prompt_dialog(
                        &win_nf,
                        "New Folder",
                        "Folder name",
                        "New Folder",
                        Rc::new(move |name| match vfs::create_dir(&dir, &name) {
                            Ok(created) => {
                                h2.borrow_mut().push(UndoAction::Created { path: created });
                                r2();
                                st2(format!("Created {}", name));
                            }
                            Err(e) => st2(e.to_string()),
                        }),
                    );
                    return glib::Propagation::Stop;
                }
                gdk4::Key::F11 => {
                    let next = !ip.is_visible();
                    ip.set_visible(next);
                    cfg.borrow_mut().show_info_panel = next;
                    let _ = cfg.borrow().save_profile();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Back => {
                    ap().go_back();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Forward => {
                    ap().go_forward();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Left if alt => {
                    ap().go_back();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Right if alt => {
                    ap().go_forward();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Up if alt => {
                    ap().go_up();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::Home if alt => {
                    let target = cfg
                        .borrow()
                        .home_path
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| home_dir.clone());
                    ap().navigate_to(target);
                    return glib::Propagation::Stop;
                }
                gdk4::Key::BackSpace if !ctrl && !alt => {
                    ap().go_up();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::r | gdk4::Key::R if ctrl => {
                    rb();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::l | gdk4::Key::L if ctrl => {
                    ap().edit_location();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::d | gdk4::Key::D if alt => {
                    ap().edit_location();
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
                    let next = !stat_bar.is_visible();
                    stat_bar.set_visible(next);
                    cfg.borrow_mut().show_statusbar = next;
                    let _ = cfg.borrow().save_profile();
                    return glib::Propagation::Stop;
                }
                gdk4::Key::h | gdk4::Key::H if ctrl => {
                    let next = !cfg.borrow().show_hidden;
                    cfg.borrow_mut().show_hidden = next;
                    lp.state.borrow_mut().show_hidden = next;
                    rp.state.borrow_mut().show_hidden = next;
                    let _ = cfg.borrow().save_profile();
                    rb();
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
                    let p = ap();
                    p.state.borrow_mut().view_mode = ViewMode::Icons;
                    p.refresh(true);
                    return glib::Propagation::Stop;
                }
                gdk4::Key::_2 if ctrl => {
                    let p = ap();
                    p.state.borrow_mut().view_mode = ViewMode::Compact;
                    p.refresh(true);
                    return glib::Propagation::Stop;
                }
                gdk4::Key::_3 if ctrl => {
                    let p = ap();
                    p.state.borrow_mut().view_mode = ViewMode::Details;
                    p.refresh(true);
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

    window.set_child(Some(&root));
    window.present();
    left_pane.root.grab_focus();
}
