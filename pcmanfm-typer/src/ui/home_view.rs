//! Windows Favorites / Quick Access-style Home view displaying real
//! bookmarks, recent directories, mounted drives & Valent/KDE Connect devices,
//! and recent files in a responsive reflowing layout.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, FlowBox, FlowBoxChild, GestureClick, Image, Label,
    Orientation, ScrolledWindow, SelectionMode,
};

use crate::app_config::DateFormat;
use crate::bookmarks;
use crate::kdeconnect::{self, KdeDevice};
use crate::recents;
use crate::ui::icons::{device_icon_name, icon_name_for};
use crate::vfs;
use crate::volume_manager;

#[derive(Clone)]
pub struct HomeCallbacks {
    pub on_navigate: Rc<dyn Fn(PathBuf)>,
    pub on_open_new_tab: Rc<dyn Fn(PathBuf)>,
    pub on_open_file: Rc<dyn Fn(PathBuf)>,
    pub get_devices: Rc<dyn Fn() -> Vec<KdeDevice>>,
    pub on_devices_updated: Rc<dyn Fn(Vec<KdeDevice>)>,
    pub on_status: Rc<dyn Fn(String)>,
    pub on_error: Rc<dyn Fn(String, String)>,
}

pub struct HomeView {
    pub root: GtkBox,
    content: GtkBox,
    show_recent_dirs: Cell<bool>,
    show_recent_files: Cell<bool>,
    max_recent_files: Cell<u32>,
    date_format: Cell<DateFormat>,
    use_si_units: Cell<bool>,
    callbacks: HomeCallbacks,
}

impl HomeView {
    pub fn new(
        show_recent_dirs: bool,
        show_recent_files: bool,
        max_recent_files: u32,
        date_format: DateFormat,
        use_si_units: bool,
        callbacks: HomeCallbacks,
    ) -> Rc<Self> {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.add_css_class("typer-surface");

        let scroller = ScrolledWindow::new();
        scroller.set_vexpand(true);
        scroller.set_hexpand(true);
        scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let content = GtkBox::new(Orientation::Vertical, 14);
        content.set_margin_start(18);
        content.set_margin_end(18);
        content.set_margin_top(14);
        content.set_margin_bottom(22);
        scroller.set_child(Some(&content));
        root.append(&scroller);

        let view = Rc::new(Self {
            root,
            content,
            show_recent_dirs: Cell::new(show_recent_dirs),
            show_recent_files: Cell::new(show_recent_files),
            max_recent_files: Cell::new(max_recent_files.clamp(5, 30)),
            date_format: Cell::new(date_format),
            use_si_units: Cell::new(use_si_units),
            callbacks,
        });
        view.refresh();
        view
    }

    pub fn set_prefs(
        self: &Rc<Self>,
        show_recent_dirs: bool,
        show_recent_files: bool,
        max_recent_files: u32,
        date_format: DateFormat,
        use_si_units: bool,
    ) {
        self.show_recent_dirs.set(show_recent_dirs);
        self.show_recent_files.set(show_recent_files);
        self.max_recent_files.set(max_recent_files.clamp(5, 30));
        self.date_format.set(date_format);
        self.use_si_units.set(use_si_units);
    }

    pub fn refresh(self: &Rc<Self>) {
        while let Some(c) = self.content.first_child() {
            self.content.remove(&c);
        }

        // Compact header bar
        let header = GtkBox::new(Orientation::Horizontal, 8);
        let title_box = GtkBox::new(Orientation::Horizontal, 8);
        title_box.set_hexpand(true);
        let home_icon = Image::from_icon_name("go-home-symbolic");
        home_icon.set_pixel_size(20);
        let title = Label::new(Some("Home"));
        title.add_css_class("typer-home-title");
        title.set_halign(Align::Start);
        title_box.append(&home_icon);
        title_box.append(&title);

        let refresh_btn = Button::from_icon_name("view-refresh-symbolic");
        refresh_btn.add_css_class("flat");
        refresh_btn.set_tooltip_text(Some("Refresh Home"));
        let weak_r = Rc::downgrade(self);
        refresh_btn.connect_clicked(move |_| {
            if let Some(v) = weak_r.upgrade() {
                v.refresh();
            }
        });
        header.append(&title_box);
        header.append(&refresh_btn);
        self.content.append(&header);

        // 1. Bookmarks / Quick Access
        self.build_bookmarks_section();

        // 2. Devices & Volumes
        self.build_devices_section();

        // 3. Recent Directories
        if self.show_recent_dirs.get() {
            self.build_recent_dirs_section();
        }

        // 4. Recent Files
        if self.show_recent_files.get() {
            self.build_recent_files_section();
        }
    }

    fn build_bookmarks_section(self: &Rc<Self>) {
        let mut tiles: Vec<(String, &'static str, PathBuf)> = Vec::new();
        for (lbl, icon, p_opt) in [
            ("Desktop", "user-desktop", dirs::desktop_dir()),
            ("Downloads", "folder-download", dirs::download_dir()),
            ("Documents", "folder-documents", dirs::document_dir()),
            ("Pictures", "folder-pictures", dirs::picture_dir()),
            ("Music", "folder-music", dirs::audio_dir()),
            ("Videos", "folder-videos", dirs::video_dir()),
        ] {
            if let Some(p) = p_opt {
                if p.is_dir() {
                    tiles.push((lbl.to_string(), icon, p));
                }
            }
        }
        for bm in bookmarks::load_gtk_bookmarks() {
            if !tiles.iter().any(|(_, _, existing)| existing == &bm.path) {
                tiles.push((bm.label, "folder-bookmark", bm.path));
            }
        }

        if tiles.is_empty() {
            return;
        }

        self.content
            .append(&section_header("Bookmarks", "starred-symbolic", None));
        let flow = make_tile_flow();
        for (label, icon, path) in tiles {
            let sub = short_parent(&path);
            let card = make_folder_card(&label, &sub, icon, &path, &self.callbacks);
            let child = FlowBoxChild::new();
            child.set_focusable(false);
            child.set_child(Some(&card));
            flow.insert(&child, -1);
        }
        self.content.append(&flow);
    }

    fn build_devices_section(self: &Rc<Self>) {
        let volumes: Vec<_> = volume_manager::list_mounted_volumes()
            .into_iter()
            .filter(|v| v.root_path != Path::new("/"))
            .collect();
        let devices = (self.callbacks.get_devices)();

        if volumes.is_empty() && devices.is_empty() {
            return;
        }

        self.content
            .append(&section_header("Devices & Volumes", "drive-harddisk-symbolic", None));
        let flow = make_tile_flow();

        for vol in volumes {
            let card = GtkBox::new(Orientation::Vertical, 4);
            card.add_css_class("typer-home-card");
            card.set_width_request(210);

            let top = GtkBox::new(Orientation::Horizontal, 8);
            let img = Image::from_icon_name("drive-removable-media");
            img.set_pixel_size(22);

            let text_col = GtkBox::new(Orientation::Vertical, 1);
            text_col.set_hexpand(true);
            let name = Label::new(Some(&vol.name));
            name.set_halign(Align::Start);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let sub_text = if let Some(pct) = vol.used_percent {
                format!("{}% used", pct)
            } else {
                vol.root_path.to_string_lossy().to_string()
            };
            let sub = Label::new(Some(&sub_text));
            sub.set_halign(Align::Start);
            sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            sub.add_css_class("typer-muted");
            sub.add_css_class("typer-mono");
            text_col.append(&name);
            text_col.append(&sub);

            top.append(&img);
            top.append(&text_col);

            let open_btn = Button::new();
            open_btn.add_css_class("flat");
            open_btn.set_hexpand(true);
            open_btn.set_child(Some(&top));
            if let Some(tip) = &vol.usage_tooltip {
                open_btn.set_tooltip_text(Some(tip));
            }
            let target = vol.root_path.clone();
            let nav = self.callbacks.on_navigate.clone();
            open_btn.connect_clicked(move |_| nav(target.clone()));
            attach_middle_click_new_tab(&open_btn, vol.root_path.clone(), &self.callbacks.on_open_new_tab);

            let row = GtkBox::new(Orientation::Horizontal, 2);
            row.append(&open_btn);
            if vol.can_unmount {
                let eject = Button::from_icon_name("media-eject-symbolic");
                eject.add_css_class("flat");
                eject.set_tooltip_text(Some("Unmount volume"));
                let vpath = vol.root_path.clone();
                let vname = vol.name.clone();
                let st = self.callbacks.on_status.clone();
                let er = self.callbacks.on_error.clone();
                let weak_v = Rc::downgrade(self);
                eject.connect_clicked(move |_| {
                    let st2 = st.clone();
                    let er2 = er.clone();
                    let vn = vname.clone();
                    let wv = weak_v.clone();
                    st(format!("Unmounting {}…", vn));
                    volume_manager::unmount_volume_by_path(&vpath, move |res| match res {
                        Ok(()) => {
                            st2(format!("Unmounted {}", vn));
                            if let Some(v) = wv.upgrade() {
                                v.refresh();
                            }
                        }
                        Err(e) => {
                            st2("Ready".into());
                            er2("Unmount Failed".into(), format!("{}: {}", vn, e));
                        }
                    });
                });
                row.append(&eject);
            }
            card.append(&row);

            if let Some(pct) = vol.used_percent {
                card.append(&make_usage_bar(pct));
            }

            let child = FlowBoxChild::new();
            child.set_focusable(false);
            child.set_child(Some(&card));
            flow.insert(&child, -1);
        }

        for dev in devices {
            let card = GtkBox::new(Orientation::Vertical, 4);
            card.add_css_class("typer-home-card");
            card.set_width_request(210);

            let top = GtkBox::new(Orientation::Horizontal, 8);
            let img = Image::from_icon_name(device_icon_name(&dev.device_type));
            img.set_pixel_size(22);

            let text_col = GtkBox::new(Orientation::Vertical, 1);
            text_col.set_hexpand(true);
            let name = Label::new(Some(&dev.name));
            name.set_halign(Align::Start);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            let mut meta = if dev.mount_point.is_some() {
                "Mounted".to_string()
            } else if dev.reachable {
                "Connected".to_string()
            } else {
                "Offline".to_string()
            };
            if let Some(b) = dev.battery {
                meta.push_str(&format!(" · {}%{}", b, if dev.charging { "+" } else { "" }));
            }
            let sub = Label::new(Some(&meta));
            sub.set_halign(Align::Start);
            sub.add_css_class("typer-muted");
            sub.add_css_class("typer-mono");
            text_col.append(&name);
            text_col.append(&sub);

            top.append(&img);
            top.append(&text_col);

            let browse_btn = Button::new();
            browse_btn.add_css_class("flat");
            browse_btn.set_child(Some(&top));
            let dev_b = dev.clone();
            let nav_b = self.callbacks.on_navigate.clone();
            let st_b = self.callbacks.on_status.clone();
            let er_b = self.callbacks.on_error.clone();
            let dev_upd = self.callbacks.on_devices_updated.clone();
            let weak_v = Rc::downgrade(self);
            browse_btn.connect_clicked(move |_| {
                if let Some(mp) = &dev_b.mount_point {
                    nav_b(mp.clone());
                    return;
                }
                let dname = dev_b.name.clone();
                let st2 = st_b.clone();
                let er2 = er_b.clone();
                let nav2 = nav_b.clone();
                let upd2 = dev_upd.clone();
                let wv = weak_v.clone();
                st_b(format!("Mounting {}…", dname));
                kdeconnect::mount_sftp_async(dev_b.clone(), move |res| match res {
                    Ok(mp) => {
                        st2(format!("Mounted {}", dname));
                        nav2(mp);
                        kdeconnect::list_devices_async(move |devs| {
                            upd2(devs);
                            if let Some(v) = wv.upgrade() {
                                v.refresh();
                            }
                        });
                    }
                    Err(e) => {
                        st2("Ready".into());
                        er2(format!("Cannot Mount {}", dname), e.to_string());
                    }
                });
            });
            card.append(&browse_btn);

            if let Some(mp) = dev.mount_point.clone() {
                let sub_w = sub.downgrade();
                let meta_base = meta.clone();
                let card_w = card.downgrade();
                let use_si = self.use_si_units.get();
                kdeconnect::run_async(
                    move || volume_manager::query_storage_usage(&mp),
                    move |usage| {
                        if let Some((used, total, pct)) = usage {
                            let tip = format!(
                                "{} / {} used ({}%)",
                                vfs::format_bytes_with(used, use_si),
                                vfs::format_bytes_with(total, use_si),
                                pct
                            );
                            if let Some(l) = sub_w.upgrade() {
                                l.set_text(&format!("{} · {}% used", meta_base, pct));
                                l.set_tooltip_text(Some(&tip));
                            }
                            if let Some(c) = card_w.upgrade() {
                                c.append(&make_usage_bar(pct));
                            }
                        }
                    },
                );
            }

            let actions = GtkBox::new(Orientation::Horizontal, 2);
            let ping = Button::from_icon_name("network-transmit-symbolic");
            ping.add_css_class("flat");
            ping.set_tooltip_text(Some("Ping device"));
            let d_ping = dev.clone();
            let st_p = self.callbacks.on_status.clone();
            let er_p = self.callbacks.on_error.clone();
            ping.connect_clicked(move |_| {
                let dname = d_ping.name.clone();
                let st2 = st_p.clone();
                let er2 = er_p.clone();
                kdeconnect::ping_device_async(d_ping.clone(), move |res| match res {
                    Ok(()) => st2(format!("Ping sent to {}", dname)),
                    Err(e) => er2("Ping Failed".into(), format!("{}: {}", dname, e)),
                });
            });
            let ring = Button::from_icon_name("alarm-symbolic");
            ring.add_css_class("flat");
            ring.set_tooltip_text(Some("Ring / Find device"));
            let d_ring = dev.clone();
            let st_r = self.callbacks.on_status.clone();
            let er_r = self.callbacks.on_error.clone();
            ring.connect_clicked(move |_| {
                let dname = d_ring.name.clone();
                let st2 = st_r.clone();
                let er2 = er_r.clone();
                st_r(format!("Ringing {}…", dname));
                kdeconnect::ring_device_async(d_ring.clone(), move |res| match res {
                    Ok(()) => st2(format!("Ringing {}", dname)),
                    Err(e) => {
                        st2("Ready".into());
                        er2("Ring Failed".into(), format!("{}: {}", dname, e));
                    }
                });
            });
            actions.append(&ping);
            actions.append(&ring);
            if dev.mount_point.is_some() {
                let unm = Button::from_icon_name("media-eject-symbolic");
                unm.add_css_class("flat");
                unm.set_tooltip_text(Some("Unmount SFTP"));
                let d_u = dev.clone();
                let st_u = self.callbacks.on_status.clone();
                let er_u = self.callbacks.on_error.clone();
                let upd_u = self.callbacks.on_devices_updated.clone();
                let weak_u = Rc::downgrade(self);
                unm.connect_clicked(move |_| {
                    let dname = d_u.name.clone();
                    let st2 = st_u.clone();
                    let er2 = er_u.clone();
                    let upd2 = upd_u.clone();
                    let wv = weak_u.clone();
                    kdeconnect::unmount_sftp_async(d_u.clone(), move |res| match res {
                        Ok(()) => {
                            st2(format!("Unmounted {}", dname));
                            kdeconnect::list_devices_async(move |devs| {
                                upd2(devs);
                                if let Some(v) = wv.upgrade() {
                                    v.refresh();
                                }
                            });
                        }
                        Err(e) => er2("Unmount Failed".into(), format!("{}: {}", dname, e)),
                    });
                });
                actions.append(&unm);
            }
            card.append(&actions);

            let child = FlowBoxChild::new();
            child.set_focusable(false);
            child.set_child(Some(&card));
            flow.insert(&child, -1);
        }

        self.content.append(&flow);
    }

    fn build_recent_dirs_section(self: &Rc<Self>) {
        let dirs_list = recents::load_recent_dirs();
        if dirs_list.is_empty() {
            return;
        }

        let clear_btn = Button::with_label("Clear");
        clear_btn.add_css_class("flat");
        clear_btn.add_css_class("typer-muted");
        let weak_c = Rc::downgrade(self);
        clear_btn.connect_clicked(move |_| {
            recents::clear_recent_dirs();
            if let Some(v) = weak_c.upgrade() {
                v.refresh();
            }
        });

        self.content.append(&section_header(
            "Recent Directories",
            "document-open-recent-symbolic",
            Some(&clear_btn),
        ));

        let flow = make_tile_flow();
        for path in dirs_list.into_iter().take(10) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "/".to_string());
            let sub = short_parent(&path);
            let card = make_folder_card(&name, &sub, "folder", &path, &self.callbacks);
            let child = FlowBoxChild::new();
            child.set_focusable(false);
            child.set_child(Some(&card));
            flow.insert(&child, -1);
        }
        self.content.append(&flow);
    }

    fn build_recent_files_section(self: &Rc<Self>) {
        let limit = self.max_recent_files.get() as usize;
        let files = recents::load_recent_files(limit);
        let use_si = self.use_si_units.get();
        let rel_date = self.date_format.get() == DateFormat::Relative;
        self.content.append(&section_header(
            "Recent Files",
            "text-x-generic-symbolic",
            None,
        ));

        if files.is_empty() {
            let empty = Label::new(Some("No recent files found yet."));
            empty.set_halign(Align::Start);
            empty.add_css_class("typer-muted");
            empty.set_margin_start(4);
            self.content.append(&empty);
            return;
        }

        let list = GtkBox::new(Orientation::Vertical, 2);
        for entry in files {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("typer-home-file-row");

            let open_btn = Button::new();
            open_btn.add_css_class("flat");
            open_btn.set_hexpand(true);

            let inner = GtkBox::new(Orientation::Horizontal, 10);
            let icon = Image::from_icon_name(icon_name_for(&entry));
            icon.set_pixel_size(18);

            let text_col = GtkBox::new(Orientation::Vertical, 1);
            text_col.set_hexpand(true);
            let name = Label::new(Some(&entry.name));
            name.set_halign(Align::Start);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let parent_lbl = Label::new(Some(&short_parent(&entry.path)));
            parent_lbl.set_halign(Align::Start);
            parent_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            parent_lbl.add_css_class("typer-muted");
            text_col.append(&name);
            text_col.append(&parent_lbl);

            let size_lbl = Label::new(Some(&vfs::format_bytes_with(entry.size, use_si)));
            size_lbl.add_css_class("typer-muted");
            size_lbl.add_css_class("typer-mono");
            size_lbl.set_width_request(72);
            size_lbl.set_xalign(1.0);

            let date_lbl = Label::new(Some(&vfs::format_date_with(entry.modified_secs, rel_date)));
            date_lbl.add_css_class("typer-muted");
            date_lbl.add_css_class("typer-mono");
            date_lbl.set_width_request(126);
            date_lbl.set_xalign(1.0);

            inner.append(&icon);
            inner.append(&text_col);
            inner.append(&size_lbl);
            inner.append(&date_lbl);
            open_btn.set_child(Some(&inner));

            let fp = entry.path.clone();
            let open_cb = self.callbacks.on_open_file.clone();
            open_btn.connect_clicked(move |_| open_cb(fp.clone()));
            row.append(&open_btn);

            if let Some(parent) = entry.path.parent().map(|p| p.to_path_buf()) {
                let reveal = Button::from_icon_name("folder-open-symbolic");
                reveal.add_css_class("flat");
                reveal.set_tooltip_text(Some("Open containing folder"));
                let nav = self.callbacks.on_navigate.clone();
                let p_cl = parent.clone();
                reveal.connect_clicked(move |_| nav(p_cl.clone()));
                attach_middle_click_new_tab(&reveal, parent, &self.callbacks.on_open_new_tab);
                row.append(&reveal);
            }

            list.append(&row);
        }
        self.content.append(&list);
    }
}

fn section_header(title: &str, icon_name: &str, right_widget: Option<&Button>) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_margin_top(4);
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(14);
    icon.add_css_class("typer-muted");
    let lbl = Label::new(Some(title));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    lbl.add_css_class("typer-home-section");
    row.append(&icon);
    row.append(&lbl);
    if let Some(w) = right_widget {
        row.append(w);
    }
    row
}

fn make_tile_flow() -> FlowBox {
    let flow = FlowBox::new();
    flow.set_selection_mode(SelectionMode::None);
    flow.set_homogeneous(false);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(8);
    flow.set_column_spacing(8);
    flow.set_row_spacing(8);
    flow.set_valign(Align::Start);
    flow
}

fn make_folder_card(
    label: &str,
    sub: &str,
    icon_name: &str,
    path: &Path,
    callbacks: &HomeCallbacks,
) -> Button {
    let inner = GtkBox::new(Orientation::Horizontal, 10);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(22);

    let text_col = GtkBox::new(Orientation::Vertical, 1);
    text_col.set_hexpand(true);
    let name_lbl = Label::new(Some(label));
    name_lbl.set_halign(Align::Start);
    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let sub_lbl = Label::new(Some(sub));
    sub_lbl.set_halign(Align::Start);
    sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    sub_lbl.add_css_class("typer-muted");
    text_col.append(&name_lbl);
    text_col.append(&sub_lbl);

    inner.append(&img);
    inner.append(&text_col);

    let btn = Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("typer-home-card");
    btn.set_width_request(195);
    btn.set_tooltip_text(Some(&path.to_string_lossy()));
    btn.set_child(Some(&inner));

    let target = path.to_path_buf();
    let nav = callbacks.on_navigate.clone();
    btn.connect_clicked(move |_| nav(target.clone()));
    attach_middle_click_new_tab(&btn, path.to_path_buf(), &callbacks.on_open_new_tab);
    btn
}

fn attach_middle_click_new_tab(
    btn: &Button,
    path: PathBuf,
    on_open_new_tab: &Rc<dyn Fn(PathBuf)>,
) {
    let mclick = GestureClick::new();
    mclick.set_button(2);
    let cb = on_open_new_tab.clone();
    mclick.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk4::EventSequenceState::Claimed);
        cb(path.clone());
    });
    btn.add_controller(mclick);
}

fn make_usage_bar(pct: u8) -> GtkBox {
    let track = GtkBox::new(Orientation::Horizontal, 0);
    track.add_css_class("typer-usage-track");
    let fill = GtkBox::new(Orientation::Horizontal, 0);
    fill.add_css_class("typer-usage-fill");
    let w = ((pct as f64 / 100.0) * 180.0).round().clamp(4.0, 180.0) as i32;
    fill.set_width_request(w);
    track.append(&fill);
    track
}

fn short_parent(path: &Path) -> String {
    let parent = path.parent().unwrap_or(path);
    if let Some(home) = dirs::home_dir() {
        if parent == home {
            return "~".to_string();
        }
        if let Ok(rel) = parent.strip_prefix(&home) {
            return format!("~/{}", rel.display());
        }
    }
    parent.to_string_lossy().to_string()
}
