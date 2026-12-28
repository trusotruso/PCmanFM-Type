use std::path::PathBuf;
use std::rc::Rc;

use gio::prelude::*;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, Label, Orientation, ScrolledWindow, Separator};

use crate::app_config::DateFormat;
use crate::kdeconnect::{self, KdeDevice};
use crate::ui::icons::icon_name_for;
use crate::vfs::{self, FileEntry};

pub struct InfoPanel {
    pub root: GtkBox,
    body: GtkBox,
}

impl InfoPanel {
    pub fn new(on_close: Rc<dyn Fn()>) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_width_request(260);
        root.add_css_class("typer-info-panel");

        let header = GtkBox::new(Orientation::Horizontal, 6);
        header.set_margin_start(10);
        header.set_margin_end(6);
        header.set_margin_top(6);
        header.set_margin_bottom(6);

        let title = Label::new(Some("Information"));
        title.set_hexpand(true);
        title.set_halign(Align::Start);
        let close_btn = Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("flat");
        close_btn.connect_clicked(move |_| on_close());

        header.append(&title);
        header.append(&close_btn);
        root.append(&header);
        root.append(&Separator::new(Orientation::Horizontal));

        let scroller = ScrolledWindow::new();
        scroller.set_vexpand(true);
        let body = GtkBox::new(Orientation::Vertical, 10);
        body.set_margin_start(12);
        body.set_margin_end(12);
        body.set_margin_top(12);
        body.set_margin_bottom(12);
        scroller.set_child(Some(&body));
        root.append(&scroller);

        let panel = Self { root, body };
        panel.show_empty();
        panel
    }

    pub fn show_empty(&self) {
        self.clear();
        let lbl = Label::new(Some(
            "Select a file or folder.\n\nType inside any focused pane to jump straight to matching names.",
        ));
        lbl.set_wrap(true);
        lbl.add_css_class("typer-muted");
        lbl.set_margin_top(24);
        self.body.append(&lbl);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show_entry(
        &self,
        entry: &FileEntry,
        devices: &[KdeDevice],
        preview_images: bool,
        preview_text: bool,
        use_si_units: bool,
        date_format: DateFormat,
        on_open: Rc<dyn Fn(PathBuf)>,
        on_trash: Rc<dyn Fn(PathBuf)>,
        on_status: Rc<dyn Fn(String)>,
        on_error: Rc<dyn Fn(String, String)>,
    ) {
        self.clear();

        if preview_images && entry.is_image() && entry.size > 0 && entry.size <= 15 * 1024 * 1024 {
            let img = Image::from_icon_name(icon_name_for(entry));
            img.set_pixel_size(140);
            img.set_margin_top(8);
            img.set_margin_bottom(8);
            self.body.append(&img);

            let img_weak = img.downgrade();
            let file = gio::File::for_path(&entry.path);
            file.read_async(glib::Priority::LOW, gio::Cancellable::NONE, move |res| {
                let Ok(stream) = res else { return };
                gdk4::gdk_pixbuf::Pixbuf::from_stream_at_scale_async(
                    &stream,
                    280,
                    280,
                    true,
                    gio::Cancellable::NONE,
                    move |pb_res| {
                        if let Ok(pixbuf) = pb_res {
                            if let Some(target) = img_weak.upgrade() {
                                let tex = gdk4::Texture::for_pixbuf(&pixbuf);
                                target.set_from_paintable(Some(&tex));
                            }
                        }
                    },
                );
            });
        } else if preview_text {
            if let Some(preview) = vfs::read_preview_text(&entry.path, 600) {
                let pre = Label::new(Some(&preview));
                pre.set_wrap(true);
                pre.set_halign(Align::Start);
                pre.add_css_class("typer-mono");
                pre.set_max_width_chars(32);
                self.body.append(&pre);
            } else {
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(56);
                img.set_margin_top(12);
                img.set_margin_bottom(8);
                self.body.append(&img);
            }
        } else {
            let img = Image::from_icon_name(icon_name_for(entry));
            img.set_pixel_size(56);
            img.set_margin_top(12);
            img.set_margin_bottom(8);
            self.body.append(&img);
        }

        let name = Label::new(Some(&entry.name));
        name.set_wrap(true);
        name.set_halign(Align::Start);
        self.body.append(&name);

        let kind = Label::new(Some(&entry.mime_label));
        kind.set_halign(Align::Start);
        kind.add_css_class("typer-muted");
        self.body.append(&kind);

        self.body.append(&Separator::new(Orientation::Horizontal));

        if entry.is_dir {
            let size_lbl = self.add_meta_row("Size", "Calculating…");
            let lbl_weak = size_lbl.downgrade();
            let dir_path = entry.path.clone();
            kdeconnect::run_async(
                move || vfs::compute_folder_stats(&dir_path),
                move |(count, total)| {
                    if let Some(lbl) = lbl_weak.upgrade() {
                        lbl.set_text(&format!(
                            "{} items · {}",
                            count,
                            vfs::format_bytes_with(total, use_si_units)
                        ));
                    }
                },
            );
        } else {
            let size_val = vfs::format_bytes_with(entry.size, use_si_units);
            self.add_meta_row("Size", &size_val);
        }
        let rel_date = date_format == DateFormat::Relative;
        self.add_meta_row("Modified", &vfs::format_date_with(entry.modified_secs, rel_date));
        self.add_meta_row(
            "Permissions",
            &vfs::format_permissions(entry.mode, entry.is_dir),
        );

        let open_btn = Button::with_label(if entry.is_dir {
            "Open Folder"
        } else {
            "Open File"
        });
        let open_path = entry.path.clone();
        open_btn.connect_clicked(move |_| on_open(open_path.clone()));
        self.body.append(&open_btn);

        if !entry.is_dir {
            let reachable: Vec<&KdeDevice> = devices.iter().filter(|d| d.reachable).collect();
            if !reachable.is_empty() {
                let hdr = Label::new(Some("Send to Device"));
                hdr.set_halign(Align::Start);
                hdr.add_css_class("typer-muted");
                hdr.set_margin_top(6);
                self.body.append(&hdr);

                for dev in reachable {
                    let btn = Button::with_label(&dev.name);
                    btn.add_css_class("flat");
                    let dev_clone = (*dev).clone();
                    let path = entry.path.clone();
                    let status = on_status.clone();
                    let err_cb = on_error.clone();
                    btn.connect_clicked(move |_| {
                        let dname = dev_clone.name.clone();
                        let st = status.clone();
                        let er = err_cb.clone();
                        st(format!("Sending to {}…", dname));
                        kdeconnect::share_file_async(dev_clone.clone(), path.clone(), move |res| {
                            match res {
                                Ok(()) => st(format!("Sent to {}", dname)),
                                Err(e) => {
                                    st("Ready".into());
                                    er("Send Failed".into(), format!("{}: {}", dname, e));
                                }
                            }
                        });
                    });
                    self.body.append(&btn);
                }
            }
        }

        let trash_btn = Button::with_label("Move to Trash");
        trash_btn.add_css_class("destructive-action");
        let trash_path = entry.path.clone();
        trash_btn.connect_clicked(move |_| on_trash(trash_path.clone()));
        self.body.append(&trash_btn);
    }

    fn add_meta_row(&self, key: &str, val: &str) -> Label {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let k = Label::new(Some(key));
        k.set_halign(Align::Start);
        k.add_css_class("typer-muted");
        let v = Label::new(Some(val));
        v.set_halign(Align::End);
        v.set_hexpand(true);
        v.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        v.add_css_class("typer-mono");
        row.append(&k);
        row.append(&v);
        self.body.append(&row);
        v
    }

    fn clear(&self) {
        while let Some(c) = self.body.first_child() {
            self.body.remove(&c);
        }
    }
}
