use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Image, Label, Orientation, ScrolledWindow, Separator, Stack,
    ToggleButton,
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
    pub on_status: Rc<dyn Fn(String)>,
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
        root.set_width_request(210);
        root.add_css_class("typer-sidebar");

        // Classic PCManFM side-pane mode switcher: Places | Tree
        let mode_bar = GtkBox::new(Orientation::Horizontal, 0);
        mode_bar.add_css_class("linked");
        mode_bar.set_margin_start(6);
        mode_bar.set_margin_end(6);
        mode_bar.set_margin_top(6);
        mode_bar.set_margin_bottom(4);

        let places_btn = ToggleButton::with_label("Places");
        places_btn.set_hexpand(true);
        let tree_btn = ToggleButton::with_label("Directory Tree");
        tree_btn.set_hexpand(true);
        tree_btn.set_group(Some(&places_btn));
        if initial_mode == FmSidePaneMode::DirTree {
            tree_btn.set_active(true);
        } else {
            places_btn.set_active(true);
        }
        mode_bar.append(&places_btn);
        mode_bar.append(&tree_btn);
        root.append(&mode_bar);
        root.append(&Separator::new(Orientation::Horizontal));

        let mode_stack = Stack::new();
        mode_stack.set_vexpand(true);

        // ── Places view ─────────────────────────────────────────────────────
        let places_scroller = ScrolledWindow::new();
        places_scroller.set_vexpand(true);
        places_scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let places_content = GtkBox::new(Orientation::Vertical, 6);
        places_content.set_margin_start(6);
        places_content.set_margin_end(6);
        places_content.set_margin_top(6);
        places_content.set_margin_bottom(8);

        let places_box = GtkBox::new(Orientation::Vertical, 1);
        places_content.append(&places_box);

        places_content.append(&Separator::new(Orientation::Horizontal));

        let kde_header = GtkBox::new(Orientation::Horizontal, 4);
        let kde_title = Label::new(Some("Devices (Valent / KDE)"));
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
        sidebar.populate_kde_devices(kdeconnect::list_devices(), &callbacks);
        sidebar.populate_tree(&callbacks);

        {
            let st = mode_stack.clone();
            places_btn.connect_toggled(move |b| {
                if b.is_active() {
                    st.set_visible_child_name("places");
                }
            });
        }
        {
            let st = mode_stack.clone();
            let sb_weak = Rc::downgrade(&sidebar);
            let cb_tree = callbacks.clone();
            tree_btn.connect_toggled(move |b| {
                if b.is_active() {
                    st.set_visible_child_name("tree");
                    if let Some(sb) = sb_weak.upgrade() {
                        sb.populate_tree(&cb_tree);
                    }
                }
            });
        }

        let kde_box_ref = sidebar.kde_box.clone();
        let cbs_refresh = callbacks.clone();
        refresh_btn.connect_clicked(move |_| {
            let devs = kdeconnect::list_devices();
            let count = devs.len();
            render_kde_list(&kde_box_ref, devs, cbs_refresh.clone());
            (cbs_refresh.on_status)(format!("Found {} paired device(s)", count));
        });

        sidebar
    }

    pub fn populate_places(&self, callbacks: &SidebarCallbacks) {
        while let Some(c) = self.places_box.first_child() {
            self.places_box.remove(&c);
        }

        let entries: Vec<(&str, &str, Option<PathBuf>)> = vec![
            ("Home", "user-home-symbolic", dirs::home_dir()),
            ("Desktop", "user-desktop-symbolic", dirs::desktop_dir()),
            ("Documents", "folder-documents-symbolic", dirs::document_dir()),
            ("Downloads", "folder-download-symbolic", dirs::download_dir()),
            ("Pictures", "folder-pictures-symbolic", dirs::picture_dir()),
            ("Music", "folder-music-symbolic", dirs::audio_dir()),
            ("Videos", "folder-videos-symbolic", dirs::video_dir()),
        ];

        for (label, icon, path_opt) in entries {
            let Some(path) = path_opt else { continue };
            let btn = place_button(label, icon);
            let nav = callbacks.on_navigate.clone();
            btn.connect_clicked(move |_| nav(path.clone()));
            self.places_box.append(&btn);
        }

        let root_btn = place_button("Filesystem", "drive-harddisk-symbolic");
        let nav_root = callbacks.on_navigate.clone();
        root_btn.connect_clicked(move |_| nav_root(PathBuf::from("/")));
        self.places_box.append(&root_btn);

        let trash_label = match vfs::trash_count() {
            0 => "Trash".to_string(),
            n => format!("Trash ({})", n),
        };
        let trash_btn = place_button(&trash_label, "user-trash-symbolic");
        let trash_cb = callbacks.on_open_trash.clone();
        trash_btn.connect_clicked(move |_| trash_cb());
        self.places_box.append(&trash_btn);

        let volumes: Vec<_> = volume_manager::list_mounted_volumes()
            .into_iter()
            .filter(|v| v.root_path != Path::new("/"))
            .collect();
        if !volumes.is_empty() {
            let sep = Separator::new(Orientation::Horizontal);
            sep.set_margin_top(4);
            sep.set_margin_bottom(2);
            self.places_box.append(&sep);
            for vol in volumes {
                let btn = place_button(&vol.name, "drive-removable-media-symbolic");
                let nav = callbacks.on_navigate.clone();
                let target = vol.root_path.clone();
                btn.connect_clicked(move |_| nav(target.clone()));
                self.places_box.append(&btn);
            }
        }

        let user_bookmarks = bookmarks::load_gtk_bookmarks();
        if !user_bookmarks.is_empty() {
            let sep = Separator::new(Orientation::Horizontal);
            sep.set_margin_top(4);
            sep.set_margin_bottom(2);
            self.places_box.append(&sep);
            for bm in user_bookmarks {
                let btn = place_button(&bm.label, "folder-bookmark-symbolic");
                let nav = callbacks.on_navigate.clone();
                let target = bm.path.clone();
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
            "user-home-symbolic"
        } else {
            "folder-symbolic"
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

fn place_button(label: &str, icon_name: &str) -> Button {
    let row = GtkBox::new(Orientation::Horizontal, 7);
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
        let empty = Label::new(Some(
            "No paired devices detected.\nStart Valent or kdeconnectd to browse.",
        ));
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
        browse_btn.connect_clicked(move |_| {
            if let Some(mp) = &dev_for_browse.mount_point {
                nav_cb(mp.clone());
                return;
            }
            match kdeconnect::mount_sftp(&dev_for_browse) {
                Ok(mp) => {
                    status_cb(format!("Mounted {} over SFTP", dev_for_browse.name));
                    nav_cb(mp);
                }
                Err(err) => status_cb(format!("{}: {}", dev_for_browse.name, err)),
            }
        });

        let sub = GtkBox::new(Orientation::Horizontal, 4);
        sub.set_margin_start(22);
        let state_lbl = Label::new(Some(if dev.reachable {
            if dev.mount_point.is_some() {
                "Mounted"
            } else {
                "Connected"
            }
        } else {
            "Offline"
        }));
        state_lbl.set_hexpand(true);
        state_lbl.set_halign(Align::Start);
        state_lbl.add_css_class("typer-muted");

        let ping_btn = Button::from_icon_name("network-transmit-symbolic");
        ping_btn.add_css_class("flat");
        ping_btn.set_tooltip_text(Some("Ping device"));
        let dev_ping = dev.clone();
        let pstatus = callbacks.on_status.clone();
        ping_btn.connect_clicked(move |_| match kdeconnect::ping_device(&dev_ping) {
            Ok(()) => pstatus(format!("Ping sent to {}", dev_ping.name)),
            Err(e) => pstatus(format!("Ping failed: {}", e)),
        });

        sub.append(&state_lbl);
        sub.append(&ping_btn);

        if dev.mount_point.is_some() {
            let unmount_btn = Button::from_icon_name("media-eject-symbolic");
            unmount_btn.add_css_class("flat");
            unmount_btn.set_tooltip_text(Some("Unmount SFTP"));
            let dev_unmount = dev.clone();
            let ustatus = callbacks.on_status.clone();
            unmount_btn.connect_clicked(move |_| match kdeconnect::unmount_sftp(&dev_unmount) {
                Ok(()) => ustatus(format!("Unmounted {}", dev_unmount.name)),
                Err(e) => ustatus(format!("Unmount failed: {}", e)),
            });
            sub.append(&unmount_btn);
        }

        card.append(&browse_btn);
        card.append(&sub);
        container.append(&card);
    }
}
