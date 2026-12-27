use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Image, Label, Orientation, ScrolledWindow, Separator,
    Stack,
};

use crate::app_config::FmSidePaneMode;
use crate::bookmarks;
use crate::kdeconnect::{self, KdeDevice};
use crate::ui::icons::device_icon_name;
use crate::vfs;
use crate::volume_manager;

#[derive(Clone)]
pub struct SidebarCallbacks {
    pub on_navigate: Rc<dyn Fn(PathBuf)>,
    pub on_open_trash: Rc<dyn Fn()>,
    pub on_drop_files: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)>,
    pub on_devices_updated: Rc<dyn Fn(Vec<KdeDevice>)>,
    pub on_status: Rc<dyn Fn(String)>,
    pub on_error: Rc<dyn Fn(String, String)>,
}

pub struct Sidebar {
    pub root: GtkBox,
    places_box: GtkBox,
    kde_box: GtkBox,
    tree_box: GtkBox,
    expanded_tree: Rc<RefCell<HashSet<PathBuf>>>,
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
        mode_bar.append(&mode_dropdown);
        root.append(&mode_bar);
        root.append(&Separator::new(Orientation::Horizontal));

        let mode_stack = Stack::new();
        mode_stack.set_vexpand(true);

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

        let sidebar = Rc::new(Self {
            root,
            places_box,
            kde_box,
            tree_box,
            expanded_tree: Rc::new(RefCell::new(expanded_init)),
        });

        sidebar.populate_places(&callbacks);
        sidebar.populate_tree(&callbacks);

        // Fetch Valent / KDE Connect devices asynchronously at startup
        {
            let kde_box_init = sidebar.kde_box.clone();
            let cbs_init = callbacks.clone();
            kdeconnect::list_devices_async(move |devs| {
                (cbs_init.on_devices_updated)(devs.clone());
                render_kde_list(&kde_box_init, devs, cbs_init);
            });
        }

        {
            let st = mode_stack.clone();
            let sb_weak = Rc::downgrade(&sidebar);
            let cb_tree = callbacks.clone();
            mode_dropdown.connect_selected_notify(move |dd| {
                if dd.selected() == 1 {
                    st.set_visible_child_name("tree");
                    if let Some(sb) = sb_weak.upgrade() {
                        sb.populate_tree(&cb_tree);
                    }
                } else {
                    st.set_visible_child_name("places");
                }
            });
        }

        let kde_box_ref = sidebar.kde_box.clone();
        let cbs_refresh = callbacks.clone();
        refresh_btn.connect_clicked(move |_| {
            let box_ref = kde_box_ref.clone();
            let cbs = cbs_refresh.clone();
            (cbs.on_status)("Refreshing devices…".into());
            kdeconnect::list_devices_async(move |devs| {
                let count = devs.len();
                let st_cb = cbs.on_status.clone();
                (cbs.on_devices_updated)(devs.clone());
                render_kde_list(&box_ref, devs, cbs);
                st_cb(format!("Found {} paired device(s)", count));
            });
        });

        sidebar
    }

    pub fn populate_places(&self, callbacks: &SidebarCallbacks) {
        while let Some(c) = self.places_box.first_child() {
            self.places_box.remove(&c);
        }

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
            let btn = place_button(label, icon);
            attach_folder_drop(&btn, path.clone(), callbacks.on_drop_files.clone());
            let nav = callbacks.on_navigate.clone();
            btn.connect_clicked(move |_| nav(path.clone()));
            self.places_box.append(&btn);
        }

        let trash_label = match vfs::trash_count() {
            0 => "Trash".to_string(),
            n => format!("Trash ({})", n),
        };
        let trash_btn = place_button(&trash_label, "user-trash");
        let trash_cb = callbacks.on_open_trash.clone();
        trash_btn.connect_clicked(move |_| trash_cb());
        self.places_box.append(&trash_btn);

        let root_btn = place_button("Computer", "computer");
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
            let btn = place_button(label, icon);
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
            self.places_box.append(&vol_hdr);
            for vol in volumes {
                let btn = place_button(&vol.name, "drive-removable-media");
                let nav = callbacks.on_navigate.clone();
                let target = vol.root_path.clone();
                attach_folder_drop(&btn, target.clone(), callbacks.on_drop_files.clone());
                btn.connect_clicked(move |_| nav(target.clone()));
                self.places_box.append(&btn);
            }
        }

        let user_bookmarks = bookmarks::load_gtk_bookmarks();
        if !user_bookmarks.is_empty() {
            let bm_hdr = Label::new(Some("Bookmarks"));
            bm_hdr.set_halign(Align::Start);
            bm_hdr.add_css_class("typer-muted");
            bm_hdr.set_margin_start(6);
            bm_hdr.set_margin_top(8);
            self.places_box.append(&bm_hdr);
            for bm in user_bookmarks {
                let btn = place_button(&bm.label, "folder");
                let nav = callbacks.on_navigate.clone();
                let target = bm.path.clone();
                attach_folder_drop(&btn, target.clone(), callbacks.on_drop_files.clone());
                btn.connect_clicked(move |_| nav(target.clone()));
                self.places_box.append(&btn);
            }
        }
    }

    pub fn populate_kde_devices(&self, devices: Vec<KdeDevice>, callbacks: &SidebarCallbacks) {
        render_kde_list(&self.kde_box, devices, callbacks.clone());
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
        let nav_btn = place_button(&label_txt, icon_name);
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

fn place_button(label: &str, icon_name: &str) -> Button {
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
    btn.add_css_class("flat");
    btn
}

fn render_kde_list(container: &GtkBox, devices: Vec<KdeDevice>, callbacks: SidebarCallbacks) {
    while let Some(c) = container.first_child() {
        container.remove(&c);
    }

    if devices.is_empty() {
        let empty = Label::new(Some("No Valent / KDE Connect devices"));
        empty.set_wrap(true);
        empty.set_halign(Align::Start);
        empty.set_margin_start(6);
        empty.add_css_class("typer-muted");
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

        let bat_text = dev
            .battery
            .map(|b| if dev.charging { format!("{}%+", b) } else { format!("{}%", b) })
            .unwrap_or_default();
        let bat_lbl = Label::new(Some(&bat_text));
        bat_lbl.add_css_class("typer-muted");
        bat_lbl.add_css_class("typer-mono");

        top.append(&img);
        top.append(&name);
        top.append(&bat_lbl);

        let browse_btn = Button::new();
        browse_btn.add_css_class("flat");
        browse_btn.set_child(Some(&top));

        let dev_for_browse = dev.clone();
        let nav_cb = callbacks.on_navigate.clone();
        let status_cb = callbacks.on_status.clone();
        let err_cb = callbacks.on_error.clone();
        let box_reload = container.clone();
        let cbs_reload = callbacks.clone();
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
            status_cb(format!("Mounting {}…", dname));
            kdeconnect::mount_sftp_async(dev_clone, move |res| match res {
                Ok(mp) => {
                    st(format!("Mounted {}", dname));
                    nav(mp);
                    kdeconnect::list_devices_async(move |devs| {
                        (cbs_r.on_devices_updated)(devs.clone());
                        render_kde_list(&bx, devs, cbs_r);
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

        sub.append(&state_lbl);
        sub.append(&ping_btn);

        if dev.mount_point.is_some() {
            let unmount_btn = Button::from_icon_name("media-eject-symbolic");
            unmount_btn.add_css_class("flat");
            unmount_btn.set_tooltip_text(Some("Unmount SFTP"));
            let dev_unmount = dev.clone();
            let ustatus = callbacks.on_status.clone();
            let uerr = callbacks.on_error.clone();
            let bx = container.clone();
            let cbs_r = callbacks.clone();
            unmount_btn.connect_clicked(move |_| {
                let dname = dev_unmount.name.clone();
                let st = ustatus.clone();
                let er = uerr.clone();
                let bx2 = bx.clone();
                let cbs2 = cbs_r.clone();
                kdeconnect::unmount_sftp_async(dev_unmount.clone(), move |res| match res {
                    Ok(()) => {
                        st(format!("Unmounted {}", dname));
                        kdeconnect::list_devices_async(move |devs| {
                            (cbs2.on_devices_updated)(devs.clone());
                            render_kde_list(&bx2, devs, cbs2);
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
