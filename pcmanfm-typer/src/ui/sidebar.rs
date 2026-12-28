use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, GestureClick, Image, Label, Orientation, Popover,
    ScrolledWindow, Separator, Stack,
};

use crate::app_config::FmSidePaneMode;
use crate::bookmarks;
use crate::kdeconnect::{self, KdeDevice};
use crate::ui::icons::device_icon_name;
use crate::vfs;
use crate::volume_manager;

#[derive(Clone)]
pub struct SidebarCallbacks {
    pub on_open_home: Rc<dyn Fn()>,
    pub on_navigate: Rc<dyn Fn(PathBuf)>,
    pub on_open_bookmark: Rc<dyn Fn(PathBuf)>,
    pub on_open_trash: Rc<dyn Fn()>,
    pub on_drop_files: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)>,
    pub on_devices_updated: Rc<dyn Fn(Vec<KdeDevice>)>,
    pub on_user_toggle_compact: Rc<dyn Fn(bool)>,
    pub on_status: Rc<dyn Fn(String)>,
    pub on_error: Rc<dyn Fn(String, String)>,
}

pub struct Sidebar {
    pub root: GtkBox,
    places_box: GtkBox,
    kde_box: GtkBox,
    tree_box: GtkBox,
    mode_stack: Stack,
    mode_dropdown: DropDown,
    collapse_btn: Button,
    kde_title: Label,
    refresh_btn: Button,
    compact: Rc<Cell<bool>>,
    show_trash_count: Cell<bool>,
    places_collapsible: Rc<RefCell<Vec<gtk4::Widget>>>,
    kde_collapsible: Rc<RefCell<Vec<gtk4::Widget>>>,
    expanded_tree: Rc<RefCell<HashSet<PathBuf>>>,
    active_popover: Rc<RefCell<Option<Popover>>>,
}

impl Sidebar {
    pub fn new(initial_mode: FmSidePaneMode, callbacks: SidebarCallbacks) -> Rc<Self> {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_width_request(140);
        root.add_css_class("typer-sidebar");

        // PCManFM side-pane mode selector dropdown (Places / Directory Tree)
        let mode_bar = GtkBox::new(Orientation::Horizontal, 4);
        mode_bar.set_margin_start(6);
        mode_bar.set_margin_end(6);
        mode_bar.set_margin_top(4);
        mode_bar.set_margin_bottom(4);

        let mode_dropdown = DropDown::from_strings(&["Places", "Directory Tree"]);
        mode_dropdown.set_hexpand(true);
        mode_dropdown.set_selected(if initial_mode == FmSidePaneMode::DirTree { 1 } else { 0 });

        let collapse_btn = Button::from_icon_name("pan-start-symbolic");
        collapse_btn.add_css_class("flat");
        collapse_btn.set_tooltip_text(Some("Collapse sidebar to icons"));

        mode_bar.append(&mode_dropdown);
        mode_bar.append(&collapse_btn);
        root.append(&mode_bar);
        root.append(&Separator::new(Orientation::Horizontal));

        let mode_stack = Stack::new();
        mode_stack.set_vexpand(true);
        mode_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        mode_stack.set_transition_duration(130);

        // ── Places view (Places -> Volumes -> Bookmarks -> Devices) ─────────
        let places_scroller = ScrolledWindow::new();
        places_scroller.set_vexpand(true);
        places_scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let places_content = GtkBox::new(Orientation::Vertical, 2);
        places_content.set_margin_start(5);
        places_content.set_margin_end(5);
        places_content.set_margin_top(4);
        places_content.set_margin_bottom(6);

        let places_box = GtkBox::new(Orientation::Vertical, 1);
        places_content.append(&places_box);

        let kde_header = GtkBox::new(Orientation::Horizontal, 4);
        kde_header.set_margin_top(8);
        let kde_title = Label::new(Some("Devices"));
        kde_title.set_halign(Align::Start);
        kde_title.set_hexpand(true);
        kde_title.add_css_class("typer-muted");
        kde_title.set_margin_start(6);
        let refresh_btn = Button::from_icon_name("view-refresh-symbolic");
        refresh_btn.add_css_class("flat");
        refresh_btn.set_tooltip_text(Some("Refresh Valent / KDE Connect devices"));
        kde_header.append(&kde_title);
        kde_header.append(&refresh_btn);
        places_content.append(&kde_header);

        let kde_box = GtkBox::new(Orientation::Vertical, 2);
        places_content.append(&kde_box);

        places_scroller.set_child(Some(&places_content));
        mode_stack.add_named(&places_scroller, Some("places"));

        // ── Directory Tree view (classic PCManFM) ───────────────────────────
        let tree_scroller = ScrolledWindow::new();
        tree_scroller.set_vexpand(true);
        tree_scroller.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

        let tree_box = GtkBox::new(Orientation::Vertical, 1);
        tree_box.set_margin_start(4);
        tree_box.set_margin_end(4);
        tree_box.set_margin_top(4);
        tree_box.set_margin_bottom(8);
        tree_scroller.set_child(Some(&tree_box));
        mode_stack.add_named(&tree_scroller, Some("tree"));

        mode_stack.set_visible_child_name(if initial_mode == FmSidePaneMode::DirTree {
            "tree"
        } else {
            "places"
        });
        root.append(&mode_stack);

        let mut expanded_init = HashSet::new();
        if let Some(home) = dirs::home_dir() {
            expanded_init.insert(home);
        }

        let compact = Rc::new(Cell::new(false));
        let places_collapsible: Rc<RefCell<Vec<gtk4::Widget>>> = Rc::new(RefCell::new(Vec::new()));
        let kde_collapsible: Rc<RefCell<Vec<gtk4::Widget>>> = Rc::new(RefCell::new(Vec::new()));

        let sidebar = Rc::new(Self {
            root,
            places_box,
            kde_box,
            tree_box,
            mode_stack: mode_stack.clone(),
            mode_dropdown: mode_dropdown.clone(),
            collapse_btn: collapse_btn.clone(),
            kde_title,
            refresh_btn: refresh_btn.clone(),
            compact,
            show_trash_count: Cell::new(true),
            places_collapsible,
            kde_collapsible,
            expanded_tree: Rc::new(RefCell::new(expanded_init)),
            active_popover: Rc::new(RefCell::new(None)),
        });

        sidebar.populate_places(&callbacks);
        if initial_mode == FmSidePaneMode::DirTree {
            sidebar.populate_tree(&callbacks);
        }

        // Voluntary compact / icons-only toggle button in sidebar header
        {
            let sb_weak = Rc::downgrade(&sidebar);
            let on_toggle = callbacks.on_user_toggle_compact.clone();
            collapse_btn.connect_clicked(move |_| {
                if let Some(sb) = sb_weak.upgrade() {
                    let next = !sb.is_compact();
                    sb.set_compact(next);
                    on_toggle(next);
                }
            });
        }

        // Fetch Valent / KDE Connect devices asynchronously at startup
        {
            let kde_box_init = sidebar.kde_box.clone();
            let cbs_init = callbacks.clone();
            let col_init = sidebar.kde_collapsible.clone();
            let cmp_init = sidebar.compact.clone();
            kdeconnect::list_devices_async(move |devs| {
                (cbs_init.on_devices_updated)(devs.clone());
                render_kde_list(&kde_box_init, devs, cbs_init, col_init, cmp_init);
            });
        }

        {
            let st = mode_stack.clone();
            let sb_weak = Rc::downgrade(&sidebar);
            let cb_tree = callbacks.clone();
            mode_dropdown.connect_selected_notify(move |dd| {
                if dd.selected() == 1 {
                    if let Some(sb) = sb_weak.upgrade() {
                        if !sb.is_compact() {
                            st.set_visible_child_name("tree");
                            sb.populate_tree(&cb_tree);
                        }
                    }
                } else {
                    st.set_visible_child_name("places");
                }
            });
        }

        let kde_box_ref = sidebar.kde_box.clone();
        let cbs_refresh = callbacks.clone();
        let col_ref = sidebar.kde_collapsible.clone();
        let cmp_ref = sidebar.compact.clone();
        refresh_btn.connect_clicked(move |_| {
            let box_ref = kde_box_ref.clone();
            let cbs = cbs_refresh.clone();
            let col = col_ref.clone();
            let cmp = cmp_ref.clone();
            (cbs.on_status)("Refreshing devices…".into());
            kdeconnect::list_devices_async(move |devs| {
                let count = devs.len();
                let st_cb = cbs.on_status.clone();
                (cbs.on_devices_updated)(devs.clone());
                render_kde_list(&box_ref, devs, cbs, col, cmp);
                st_cb(format!("Found {} paired device(s)", count));
            });
        });

        sidebar
    }

    pub fn is_compact(&self) -> bool {
        self.compact.get()
    }

    pub fn set_show_trash_count(&self, show: bool) {
        self.show_trash_count.set(show);
    }

    pub fn set_compact(&self, compact: bool) {
        self.compact.set(compact);
        self.mode_dropdown.set_visible(!compact);
        self.kde_title.set_visible(!compact);
        self.refresh_btn.set_visible(!compact);
        self.collapse_btn.set_icon_name(if compact {
            "pan-end-symbolic"
        } else {
            "pan-start-symbolic"
        });
        self.collapse_btn.set_tooltip_text(Some(if compact {
            "Expand sidebar"
        } else {
            "Collapse sidebar to icons"
        }));
        self.collapse_btn
            .set_halign(if compact { Align::Center } else { Align::End });
        self.collapse_btn.set_hexpand(compact);

        for w in self.places_collapsible.borrow().iter() {
            w.set_visible(!compact);
        }
        for w in self.kde_collapsible.borrow().iter() {
            w.set_visible(!compact);
        }

        if compact {
            self.root.add_css_class("typer-sidebar-compact");
            self.root.set_width_request(50);
            self.mode_stack.set_visible_child_name("places");
        } else {
            self.root.remove_css_class("typer-sidebar-compact");
            self.root.set_width_request(140);
            self.mode_stack.set_visible_child_name(
                if self.mode_dropdown.selected() == 1 {
                    "tree"
                } else {
                    "places"
                },
            );
        }
    }

    pub fn populate_places(self: &Rc<Self>, callbacks: &SidebarCallbacks) {
        while let Some(c) = self.places_box.first_child() {
            self.places_box.remove(&c);
        }
        let mut collapsible = self.places_collapsible.borrow_mut();
        collapsible.clear();
        let is_compact = self.compact.get();

        let (fav_btn, fav_lbl) = place_button("Home", "go-home-symbolic");
        fav_btn.set_tooltip_text(Some("Home (Favorites)"));
        fav_lbl.set_visible(!is_compact);
        collapsible.push(fav_lbl.upcast());
        let open_home = callbacks.on_open_home.clone();
        fav_btn.connect_clicked(move |_| open_home());
        self.places_box.append(&fav_btn);

        let home_dir = dirs::home_dir();
        let home_name = home_dir
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Home".to_string());

        let entries: Vec<(&str, &str, Option<PathBuf>)> = vec![
            (&home_name, "user-home", home_dir),
            ("Desktop", "user-desktop", dirs::desktop_dir()),
        ];

        for (label, icon, path_opt) in entries {
            let Some(path) = path_opt else { continue };
            let (btn, lbl) = place_button(label, icon);
            lbl.set_visible(!is_compact);
            collapsible.push(lbl.upcast());
            attach_folder_drop(&btn, path.clone(), callbacks.on_drop_files.clone());
            let nav = callbacks.on_navigate.clone();
            btn.connect_clicked(move |_| nav(path.clone()));
            self.places_box.append(&btn);
        }

        let trash_label = if self.show_trash_count.get() {
            match vfs::trash_count() {
                0 => "Trash".to_string(),
                n => format!("Trash ({})", n),
            }
        } else {
            "Trash".to_string()
        };
        let (trash_btn, trash_lbl) = place_button(&trash_label, "user-trash");
        trash_lbl.set_visible(!is_compact);
        collapsible.push(trash_lbl.upcast());
        let trash_cb = callbacks.on_open_trash.clone();
        trash_btn.connect_clicked(move |_| trash_cb());
        self.places_box.append(&trash_btn);

        let (root_btn, root_lbl) = place_button("Computer", "computer");
        root_lbl.set_visible(!is_compact);
        collapsible.push(root_lbl.upcast());
        let nav_root = callbacks.on_navigate.clone();
        root_btn.connect_clicked(move |_| nav_root(PathBuf::from("/")));
        self.places_box.append(&root_btn);

        let extra: Vec<(&str, &str, Option<PathBuf>)> = vec![
            ("Documents", "folder-documents", dirs::document_dir()),
            ("Downloads", "folder-download", dirs::download_dir()),
            ("Pictures", "folder-pictures", dirs::picture_dir()),
            ("Music", "folder-music", dirs::audio_dir()),
            ("Videos", "folder-videos", dirs::video_dir()),
        ];
        for (label, icon, path_opt) in extra {
            let Some(path) = path_opt else { continue };
            let (btn, lbl) = place_button(label, icon);
            lbl.set_visible(!is_compact);
            collapsible.push(lbl.upcast());
            attach_folder_drop(&btn, path.clone(), callbacks.on_drop_files.clone());
            let nav = callbacks.on_navigate.clone();
            btn.connect_clicked(move |_| nav(path.clone()));
            self.places_box.append(&btn);
        }

        let volumes: Vec<_> = volume_manager::list_mounted_volumes()
            .into_iter()
            .filter(|v| v.root_path != Path::new("/"))
            .collect();
        if !volumes.is_empty() {
            let vol_hdr = Label::new(Some("Volumes"));
            vol_hdr.set_halign(Align::Start);
            vol_hdr.add_css_class("typer-muted");
            vol_hdr.set_margin_start(6);
            vol_hdr.set_margin_top(8);
            vol_hdr.set_visible(!is_compact);
            collapsible.push(vol_hdr.clone().upcast());
            self.places_box.append(&vol_hdr);
            for vol in volumes {
                let row = GtkBox::new(Orientation::Horizontal, 2);
                let (btn, lbl) = place_button(&vol.name, "drive-removable-media");
                btn.set_hexpand(true);
                lbl.set_visible(!is_compact);
                collapsible.push(lbl.upcast());
                let nav = callbacks.on_navigate.clone();
                let target = vol.root_path.clone();
                attach_folder_drop(&btn, target.clone(), callbacks.on_drop_files.clone());
                btn.connect_clicked(move |_| nav(target.clone()));
                row.append(&btn);

                if let Some(pct) = vol.used_percent {
                    let pct_lbl = Label::new(Some(&format!("{}%", pct)));
                    pct_lbl.add_css_class("typer-muted");
                    pct_lbl.add_css_class("typer-mono");
                    pct_lbl.set_margin_end(2);
                    if let Some(tip) = &vol.usage_tooltip {
                        pct_lbl.set_tooltip_text(Some(tip));
                        btn.set_tooltip_text(Some(tip));
                    }
                    pct_lbl.set_visible(!is_compact);
                    collapsible.push(pct_lbl.clone().upcast());
                    row.append(&pct_lbl);
                } else {
                    // Fetch remote/GVfs mount usage asynchronously so the sidebar never stalls.
                    let pct_lbl = Label::new(None);
                    pct_lbl.add_css_class("typer-muted");
                    pct_lbl.add_css_class("typer-mono");
                    pct_lbl.set_margin_end(2);
                    pct_lbl.set_visible(false);
                    let lbl_w = pct_lbl.downgrade();
                    let btn_w = btn.downgrade();
                    let path_q = vol.root_path.clone();
                    let col_w = Rc::downgrade(&self.places_collapsible);
                    let cmp_q = self.compact.clone();
                    kdeconnect::run_async(
                        move || volume_manager::query_storage_usage(&path_q),
                        move |usage| {
                            if let Some((used, total, pct)) = usage {
                                let tip = format!(
                                    "{} / {} used ({}%)",
                                    vfs::format_bytes(used),
                                    vfs::format_bytes(total),
                                    pct
                                );
                                if let Some(l) = lbl_w.upgrade() {
                                    l.set_text(&format!("{}%", pct));
                                    l.set_tooltip_text(Some(&tip));
                                    l.set_visible(!cmp_q.get());
                                    if let Some(cw) = col_w.upgrade() {
                                        cw.borrow_mut().push(l.upcast());
                                    }
                                }
                                if let Some(b) = btn_w.upgrade() {
                                    b.set_tooltip_text(Some(&tip));
                                }
                            }
                        },
                    );
                    row.append(&pct_lbl);
                }

                if vol.can_unmount {
                    let eject_btn = Button::from_icon_name("media-eject-symbolic");
                    eject_btn.add_css_class("flat");
                    eject_btn.set_tooltip_text(Some("Unmount volume"));
                    eject_btn.set_visible(!is_compact);
                    collapsible.push(eject_btn.clone().upcast());
                    let vpath = vol.root_path.clone();
                    let vname = vol.name.clone();
                    let st_cb = callbacks.on_status.clone();
                    let er_cb = callbacks.on_error.clone();
                    let sb_w = Rc::downgrade(self);
                    let cbs_u = callbacks.clone();
                    eject_btn.connect_clicked(move |_| {
                        let st2 = st_cb.clone();
                        let er2 = er_cb.clone();
                        let vn = vname.clone();
                        let sb_w2 = sb_w.clone();
                        let cbs_u2 = cbs_u.clone();
                        st_cb(format!("Unmounting {}…", vn));
                        volume_manager::unmount_volume_by_path(&vpath, move |res| match res {
                            Ok(()) => {
                                st2(format!("Unmounted {}", vn));
                                if let Some(sb) = sb_w2.upgrade() {
                                    sb.populate_places(&cbs_u2);
                                }
                            }
                            Err(e) => {
                                st2("Ready".into());
                                er2("Unmount Failed".into(), format!("{}: {}", vn, e));
                            }
                        });
                    });
                    row.append(&eject_btn);
                }

                self.places_box.append(&row);
            }
        }

        let user_bookmarks = bookmarks::load_gtk_bookmarks();
        if !user_bookmarks.is_empty() {
            let bm_hdr = Label::new(Some("Bookmarks"));
            bm_hdr.set_halign(Align::Start);
            bm_hdr.add_css_class("typer-muted");
            bm_hdr.set_margin_start(6);
            bm_hdr.set_margin_top(8);
            bm_hdr.set_visible(!is_compact);
            collapsible.push(bm_hdr.clone().upcast());
            self.places_box.append(&bm_hdr);
            for bm in user_bookmarks {
                let (btn, bm_lbl) = place_button(&bm.label, "folder");
                bm_lbl.set_visible(!is_compact);
                collapsible.push(bm_lbl.upcast());
                let nav = callbacks.on_open_bookmark.clone();
                let target = bm.path.clone();
                attach_folder_drop(&btn, target.clone(), callbacks.on_drop_files.clone());
                btn.connect_clicked(move |_| nav(target.clone()));

                let rclick = GestureClick::new();
                rclick.set_button(3);
                let bm_path = bm.path.clone();
                let bm_label = bm.label.clone();
                let root_weak = self.root.downgrade();
                let btn_weak = btn.downgrade();
                let active_pop = self.active_popover.clone();
                let sb_weak = Rc::downgrade(self);
                let cbs_bm = callbacks.clone();
                rclick.connect_pressed(move |gesture, _, x, y| {
                    let Some(root_box) = root_weak.upgrade() else { return };
                    let Some(b) = btn_weak.upgrade() else { return };
                    gesture.set_state(gtk4::EventSequenceState::Claimed);

                    if let Some(prev) = active_pop.borrow_mut().take() {
                        prev.popdown();
                        if prev.parent().is_some() {
                            prev.unparent();
                        }
                    }

                    let (rx, ry) = b
                        .compute_point(
                            &root_box,
                            &gtk4::graphene::Point::new(x as f32, y as f32),
                        )
                        .map(|p| (f64::from(p.x()), f64::from(p.y())))
                        .unwrap_or((x, y));

                    let pop = Popover::new();
                    pop.set_parent(&root_box);
                    pop.set_has_arrow(false);
                    pop.set_autohide(true);
                    pop.set_position(gtk4::PositionType::Bottom);
                    pop.set_halign(Align::Start);
                    pop.add_css_class("typer-context-menu");
                    pop.set_pointing_to(Some(&gdk4::Rectangle::new(
                        (rx.round() as i32) + 2,
                        (ry.round() as i32) + 2,
                        1,
                        1,
                    )));
                    let slot_cl = active_pop.clone();
                    pop.connect_closed(move |p| {
                        let is_current = slot_cl.borrow().as_ref() == Some(p);
                        if is_current {
                            slot_cl.borrow_mut().take();
                        }
                        if p.parent().is_some() {
                            p.unparent();
                        }
                    });
                    *active_pop.borrow_mut() = Some(pop.clone());

                    let menu = GtkBox::new(Orientation::Vertical, 1);
                    menu.set_width_request(180);

                    let rm_btn = Button::new();
                    rm_btn.add_css_class("flat");
                    let rm_lbl = Label::new(Some("Remove Bookmark"));
                    rm_lbl.set_halign(Align::Start);
                    rm_btn.set_child(Some(&rm_lbl));
                    let pop_cl = pop.clone();
                    let rm_path = bm_path.clone();
                    let rm_name = bm_label.clone();
                    let sb_w = sb_weak.clone();
                    let cbs_r = cbs_bm.clone();
                    rm_btn.connect_clicked(move |_| {
                        pop_cl.popdown();
                        match bookmarks::remove_bookmark(&rm_path) {
                            Ok(true) => {
                                if let Some(sb) = sb_w.upgrade() {
                                    sb.populate_places(&cbs_r);
                                }
                                (cbs_r.on_status)(format!("Removed bookmark {}", rm_name));
                            }
                            Ok(false) => {
                                (cbs_r.on_status)("Bookmark was already removed".into());
                            }
                            Err(e) => {
                                (cbs_r.on_error)("Remove Bookmark Failed".into(), e.to_string());
                            }
                        }
                    });
                    menu.append(&rm_btn);
                    pop.set_child(Some(&menu));
                    pop.popup();
                });
                btn.add_controller(rclick);

                self.places_box.append(&btn);
            }
        }
    }

    pub fn populate_kde_devices(&self, devices: Vec<KdeDevice>, callbacks: &SidebarCallbacks) {
        render_kde_list(
            &self.kde_box,
            devices,
            callbacks.clone(),
            self.kde_collapsible.clone(),
            self.compact.clone(),
        );
    }

    pub fn populate_tree(self: &Rc<Self>, callbacks: &SidebarCallbacks) {
        while let Some(c) = self.tree_box.first_child() {
            self.tree_box.remove(&c);
        }
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        self.append_tree_node(&home, 0, callbacks);
        if home != Path::new("/") {
            self.append_tree_node(Path::new("/"), 0, callbacks);
        }
    }

    fn append_tree_node(
        self: &Rc<Self>,
        dir: &Path,
        depth: usize,
        callbacks: &SidebarCallbacks,
    ) {
        if depth > 4 {
            return;
        }
        let is_expanded = self.expanded_tree.borrow().contains(dir);
        let row = GtkBox::new(Orientation::Horizontal, 3);
        row.set_margin_start((depth as i32) * 14);

        let exp_btn = Button::from_icon_name(if is_expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        });
        exp_btn.add_css_class("flat");
        let exp_set = self.expanded_tree.clone();
        let target_exp = dir.to_path_buf();
        let sb_weak = Rc::downgrade(self);
        let cb_exp = callbacks.clone();
        exp_btn.connect_clicked(move |_| {
            {
                let mut set = exp_set.borrow_mut();
                if !set.remove(&target_exp) {
                    set.insert(target_exp.clone());
                }
            }
            if let Some(sb) = sb_weak.upgrade() {
                sb.populate_tree(&cb_exp);
            }
        });

        let label_txt = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());
        let icon_name = if dirs::home_dir().as_deref() == Some(dir) {
            "user-home"
        } else {
            "folder"
        };
        let (nav_btn, _nav_lbl) = place_button(&label_txt, icon_name);
        nav_btn.set_hexpand(true);
        let nav_target = dir.to_path_buf();
        let nav_cb = callbacks.on_navigate.clone();
        nav_btn.connect_clicked(move |_| nav_cb(nav_target.clone()));

        row.append(&exp_btn);
        row.append(&nav_btn);
        self.tree_box.append(&row);

        if is_expanded {
            if let Ok(entries) = std::fs::read_dir(dir) {
                let mut dirs_list: Vec<PathBuf> = entries
                    .flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.starts_with('.') {
                            return None;
                        }
                        let p = e.path();
                        if p.is_dir() { Some(p) } else { None }
                    })
                    .collect();
                dirs_list.sort_by(|a, b| {
                    a.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .cmp(
                            &b.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_lowercase(),
                        )
                });
                for sub in dirs_list.into_iter().take(60) {
                    self.append_tree_node(&sub, depth + 1, callbacks);
                }
            }
        }
    }
}

fn attach_folder_drop(
    btn: &Button,
    dest_dir: PathBuf,
    on_drop: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)>,
) {
    let drop_target = gtk4::DropTarget::new(
        gdk4::FileList::static_type(),
        gdk4::DragAction::MOVE | gdk4::DragAction::COPY,
    );
    drop_target.set_types(&[gdk4::FileList::static_type(), gio::File::static_type()]);
    let btn_enter = btn.clone();
    drop_target.connect_enter(move |target, _, _| {
        btn_enter.add_css_class("typer-drop-hover");
        target
            .current_drop()
            .map(|d| {
                let acts = d.actions();
                if acts.contains(gdk4::DragAction::MOVE) {
                    gdk4::DragAction::MOVE
                } else if acts.contains(gdk4::DragAction::COPY) {
                    gdk4::DragAction::COPY
                } else {
                    gdk4::DragAction::empty()
                }
            })
            .unwrap_or(gdk4::DragAction::MOVE)
    });
    let btn_leave = btn.clone();
    drop_target.connect_leave(move |_| {
        btn_leave.remove_css_class("typer-drop-hover");
    });
    let btn_drop = btn.clone();
    drop_target.connect_drop(move |target, value, _, _| {
        btn_drop.remove_css_class("typer-drop-hover");
        let paths = extract_dropped_paths(value);
        if paths.is_empty() {
            return false;
        }
        let is_copy = target
            .current_drop()
            .map(|d| !d.actions().contains(gdk4::DragAction::MOVE))
            .unwrap_or(false);
        on_drop(paths, dest_dir.clone(), is_copy);
        true
    });
    btn.add_controller(drop_target);
}

fn extract_dropped_paths(value: &glib::Value) -> Vec<PathBuf> {
    if let Ok(list) = value.get::<gdk4::FileList>() {
        return list.files().into_iter().filter_map(|f| f.path()).collect();
    }
    if let Ok(file) = value.get::<gio::File>() {
        return file.path().into_iter().collect();
    }
    Vec::new()
}

fn place_button(label: &str, icon_name: &str) -> (Button, Label) {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    row.append(&img);
    row.append(&lbl);

    let btn = Button::new();
    btn.set_child(Some(&row));
    btn.set_tooltip_text(Some(label));
    btn.add_css_class("flat");
    (btn, lbl)
}

fn render_kde_list(
    container: &GtkBox,
    devices: Vec<KdeDevice>,
    callbacks: SidebarCallbacks,
    collapsible: Rc<RefCell<Vec<gtk4::Widget>>>,
    compact: Rc<Cell<bool>>,
) {
    while let Some(c) = container.first_child() {
        container.remove(&c);
    }
    let mut col_list = collapsible.borrow_mut();
    col_list.clear();
    let is_compact = compact.get();

    if devices.is_empty() {
        let empty = Label::new(Some("No Valent / KDE Connect devices"));
        empty.set_wrap(true);
        empty.set_halign(Align::Start);
        empty.set_margin_start(6);
        empty.add_css_class("typer-muted");
        empty.set_visible(!is_compact);
        col_list.push(empty.clone().upcast());
        container.append(&empty);
        return;
    }

    for dev in devices {
        let card = GtkBox::new(Orientation::Vertical, 1);
        card.set_margin_start(2);
        card.set_margin_end(2);

        let top = GtkBox::new(Orientation::Horizontal, 6);
        let img = Image::from_icon_name(device_icon_name(&dev.device_type));
        img.set_pixel_size(16);
        let name = Label::new(Some(&dev.name));
        name.set_halign(Align::Start);
        name.set_hexpand(true);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name.set_visible(!is_compact);
        col_list.push(name.clone().upcast());

        let bat_text = dev
            .battery
            .map(|b| if dev.charging { format!("{}%+", b) } else { format!("{}%", b) })
            .unwrap_or_default();
        let bat_lbl = Label::new(Some(&bat_text));
        bat_lbl.add_css_class("typer-muted");
        bat_lbl.add_css_class("typer-mono");
        bat_lbl.set_visible(!is_compact);
        col_list.push(bat_lbl.clone().upcast());

        top.append(&img);
        top.append(&name);
        top.append(&bat_lbl);

        let browse_btn = Button::new();
        browse_btn.add_css_class("flat");
        browse_btn.set_tooltip_text(Some(&dev.name));
        browse_btn.set_child(Some(&top));

        let dev_for_browse = dev.clone();
        let nav_cb = callbacks.on_navigate.clone();
        let status_cb = callbacks.on_status.clone();
        let err_cb = callbacks.on_error.clone();
        let box_reload = container.clone();
        let cbs_reload = callbacks.clone();
        let col_reload = collapsible.clone();
        let cmp_reload = compact.clone();
        browse_btn.connect_clicked(move |_| {
            if let Some(mp) = &dev_for_browse.mount_point {
                nav_cb(mp.clone());
                return;
            }
            let dev_clone = dev_for_browse.clone();
            let dname = dev_clone.name.clone();
            let nav = nav_cb.clone();
            let st = status_cb.clone();
            let err = err_cb.clone();
            let bx = box_reload.clone();
            let cbs_r = cbs_reload.clone();
            let col_r = col_reload.clone();
            let cmp_r = cmp_reload.clone();
            status_cb(format!("Mounting {}…", dname));
            kdeconnect::mount_sftp_async(dev_clone, move |res| match res {
                Ok(mp) => {
                    st(format!("Mounted {}", dname));
                    nav(mp);
                    kdeconnect::list_devices_async(move |devs| {
                        (cbs_r.on_devices_updated)(devs.clone());
                        render_kde_list(&bx, devs, cbs_r, col_r, cmp_r);
                    });
                }
                Err(e) => {
                    st("Ready".into());
                    err(format!("Cannot Mount {}", dname), e.to_string());
                }
            });
        });

        let sub = GtkBox::new(Orientation::Horizontal, 4);
        sub.set_margin_start(22);
        sub.set_visible(!is_compact);
        col_list.push(sub.clone().upcast());
        let state_lbl = Label::new(Some(if dev.reachable {
            if dev.mount_point.is_some() {
                "Mounted"
            } else {
                "Connected"
            }
        } else if dev.paired {
            "Offline"
        } else {
            "Unpaired"
        }));
        state_lbl.set_hexpand(true);
        state_lbl.set_halign(Align::Start);
        state_lbl.add_css_class("typer-muted");

        if let Some(mp) = dev.mount_point.clone() {
            let lbl_w = state_lbl.downgrade();
            kdeconnect::run_async(
                move || volume_manager::query_storage_usage(&mp),
                move |usage| {
                    if let Some((used, total, pct)) = usage {
                        if let Some(l) = lbl_w.upgrade() {
                            l.set_text(&format!("Mounted · {}%", pct));
                            l.set_tooltip_text(Some(&format!(
                                "{} / {} used ({}%)",
                                vfs::format_bytes(used),
                                vfs::format_bytes(total),
                                pct
                            )));
                        }
                    }
                },
            );
        }

        let ping_btn = Button::from_icon_name("network-transmit-symbolic");
        ping_btn.add_css_class("flat");
        ping_btn.set_tooltip_text(Some("Ping device"));
        let dev_ping = dev.clone();
        let pstatus = callbacks.on_status.clone();
        let perr = callbacks.on_error.clone();
        ping_btn.connect_clicked(move |_| {
            let dname = dev_ping.name.clone();
            let st = pstatus.clone();
            let er = perr.clone();
            kdeconnect::ping_device_async(dev_ping.clone(), move |res| match res {
                Ok(()) => st(format!("Ping sent to {}", dname)),
                Err(e) => er("Ping Failed".into(), format!("{}: {}", dname, e)),
            });
        });

        let ring_btn = Button::from_icon_name("alarm-symbolic");
        ring_btn.add_css_class("flat");
        ring_btn.set_tooltip_text(Some("Ring / Find device"));
        let dev_ring = dev.clone();
        let rstatus = callbacks.on_status.clone();
        let rerr = callbacks.on_error.clone();
        ring_btn.connect_clicked(move |_| {
            let dname = dev_ring.name.clone();
            let st = rstatus.clone();
            let er = rerr.clone();
            st(format!("Ringing {}…", dname));
            kdeconnect::ring_device_async(dev_ring.clone(), move |res| match res {
                Ok(()) => st(format!("Ringing {}", dname)),
                Err(e) => {
                    st("Ready".into());
                    er("Ring Failed".into(), format!("{}: {}", dname, e));
                }
            });
        });

        sub.append(&state_lbl);
        sub.append(&ping_btn);
        sub.append(&ring_btn);

        if dev.mount_point.is_some() {
            let unmount_btn = Button::from_icon_name("media-eject-symbolic");
            unmount_btn.add_css_class("flat");
            unmount_btn.set_tooltip_text(Some("Unmount SFTP"));
            let dev_unmount = dev.clone();
            let ustatus = callbacks.on_status.clone();
            let uerr = callbacks.on_error.clone();
            let bx = container.clone();
            let cbs_r = callbacks.clone();
            let col_u = collapsible.clone();
            let cmp_u = compact.clone();
            unmount_btn.connect_clicked(move |_| {
                let dname = dev_unmount.name.clone();
                let st = ustatus.clone();
                let er = uerr.clone();
                let bx2 = bx.clone();
                let cbs2 = cbs_r.clone();
                let col2 = col_u.clone();
                let cmp2 = cmp_u.clone();
                kdeconnect::unmount_sftp_async(dev_unmount.clone(), move |res| match res {
                    Ok(()) => {
                        st(format!("Unmounted {}", dname));
                        kdeconnect::list_devices_async(move |devs| {
                            (cbs2.on_devices_updated)(devs.clone());
                            render_kde_list(&bx2, devs, cbs2, col2, cmp2);
                        });
                    }
                    Err(e) => er("Unmount Failed".into(), format!("{}: {}", dname, e)),
                });
            });
            sub.append(&unmount_btn);
        }

        card.append(&browse_btn);
        card.append(&sub);
        container.append(&card);
    }
}
