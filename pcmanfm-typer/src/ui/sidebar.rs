use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Image, Label, Orientation, ScrolledWindow, Separator,
};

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
}

impl Sidebar {
    pub fn new(callbacks: SidebarCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_width_request(220);
        root.add_css_class("typer-sidebar");

        let scroller = ScrolledWindow::new();
        scroller.set_vexpand(true);
        scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let content = GtkBox::new(Orientation::Vertical, 8);
        content.set_margin_start(8);
        content.set_margin_end(8);
        content.set_margin_top(10);
        content.set_margin_bottom(10);

        let places_header = Label::new(Some("Places"));
        places_header.set_halign(Align::Start);
        places_header.add_css_class("typer-muted");
        places_header.set_margin_start(6);
        content.append(&places_header);

        let places_box = GtkBox::new(Orientation::Vertical, 2);
        content.append(&places_box);

        content.append(&Separator::new(Orientation::Horizontal));

        let kde_header = GtkBox::new(Orientation::Horizontal, 4);
        let kde_title = Label::new(Some("KDE Connect"));
        kde_title.set_halign(Align::Start);
        kde_title.set_hexpand(true);
        kde_title.add_css_class("typer-muted");
        kde_title.set_margin_start(6);
        let refresh_btn = Button::from_icon_name("view-refresh-symbolic");
        refresh_btn.add_css_class("flat");
        refresh_btn.set_tooltip_text(Some("Refresh paired KDE Connect devices"));
        kde_header.append(&kde_title);
        kde_header.append(&refresh_btn);
        content.append(&kde_header);

        let kde_box = GtkBox::new(Orientation::Vertical, 4);
        content.append(&kde_box);

        scroller.set_child(Some(&content));
        root.append(&scroller);

        let sidebar = Self {
            root,
            places_box,
            kde_box,
        };

        sidebar.populate_places(&callbacks);
        sidebar.populate_kde_devices(kdeconnect::list_devices(), &callbacks);

        let kde_box_ref = sidebar.kde_box.clone();
        let nav_cb = callbacks.on_navigate.clone();
        let trash_cb = callbacks.on_open_trash.clone();
        let status_cb = callbacks.on_status.clone();
        refresh_btn.connect_clicked(move |_| {
            let devs = kdeconnect::list_devices();
            let count = devs.len();
            render_kde_list(
                &kde_box_ref,
                devs,
                SidebarCallbacks {
                    on_navigate: nav_cb.clone(),
                    on_open_trash: trash_cb.clone(),
                    on_status: status_cb.clone(),
                },
            );
            status_cb(format!("KDE Connect: found {} paired device(s)", count));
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
            .filter(|v| v.root_path != std::path::Path::new("/"))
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
        render_kde_list(
            &self.kde_box,
            devices,
            SidebarCallbacks {
                on_navigate: callbacks.on_navigate.clone(),
                on_open_trash: callbacks.on_open_trash.clone(),
                on_status: callbacks.on_status.clone(),
            },
        );
    }
}

fn place_button(label: &str, icon_name: &str) -> Button {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let img = Image::from_icon_name(icon_name);
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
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
        let empty = Label::new(Some("No paired devices detected.\nStart kdeconnectd to browse."));
        empty.set_wrap(true);
        empty.set_halign(Align::Start);
        empty.set_margin_start(6);
        empty.add_css_class("typer-muted");
        container.append(&empty);
        return;
    }

    for dev in devices {
        let card = GtkBox::new(Orientation::Vertical, 2);
        card.set_margin_start(4);
        card.set_margin_end(4);

        let top = GtkBox::new(Orientation::Horizontal, 6);
        let img = Image::from_icon_name(device_icon_name(&dev.device_type));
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

        let dev_id = dev.id.clone();
        let dev_name = dev.name.clone();
        let dev_mount = dev.mount_point.clone();
        let nav_cb = callbacks.on_navigate.clone();
        let status_cb = callbacks.on_status.clone();
        browse_btn.connect_clicked(move |_| {
            if let Some(mp) = &dev_mount {
                nav_cb(mp.clone());
                return;
            }
            match kdeconnect::mount_sftp(&dev_id) {
                Ok(mp) => {
                    status_cb(format!("Mounted {} over SFTP", dev_name));
                    nav_cb(mp);
                }
                Err(err) => status_cb(format!("{}: {}", dev_name, err)),
            }
        });

        let sub = GtkBox::new(Orientation::Horizontal, 6);
        sub.set_margin_start(22);
        let state_lbl = Label::new(Some(if dev.reachable {
            if dev.mount_point.is_some() {
                "Mounted"
            } else {
                "Online"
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
        let pid = dev.id.clone();
        let pname = dev.name.clone();
        let pstatus = callbacks.on_status.clone();
        ping_btn.connect_clicked(move |_| match kdeconnect::ping_device(&pid) {
            Ok(()) => pstatus(format!("Ping sent to {}", pname)),
            Err(e) => pstatus(format!("Ping failed: {}", e)),
        });

        sub.append(&state_lbl);
        sub.append(&ping_btn);

        if dev.mount_point.is_some() {
            let unmount_btn = Button::from_icon_name("media-eject-symbolic");
            unmount_btn.add_css_class("flat");
            unmount_btn.set_tooltip_text(Some("Unmount SFTP"));
            let uid = dev.id.clone();
            let uname = dev.name.clone();
            let ustatus = callbacks.on_status.clone();
            unmount_btn.connect_clicked(move |_| match kdeconnect::unmount_sftp(&uid) {
                Ok(()) => ustatus(format!("Unmounted {}", uname)),
                Err(e) => ustatus(format!("Unmount failed: {}", e)),
            });
            sub.append(&unmount_btn);
        }

        card.append(&browse_btn);
        card.append(&sub);
        container.append(&card);
    }
}
