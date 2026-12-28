use std::cell::Cell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Entry, Image, Orientation, ScrolledWindow, Stack};

pub struct BreadcrumbBar {
    pub root: GtkBox,
    stack: Stack,
    segments_box: GtkBox,
    entry: Entry,
    edit_btn: Button,
    force_entry: Rc<Cell<bool>>,
}

impl BreadcrumbBar {
    pub fn new(on_navigate: Rc<dyn Fn(PathBuf)>) -> Self {
        let root = GtkBox::new(Orientation::Horizontal, 2);
        root.set_hexpand(true);
        root.add_css_class("typer-breadcrumb");
        root.set_margin_start(2);
        root.set_margin_end(2);
        root.set_margin_top(0);
        root.set_margin_bottom(0);

        let stack = Stack::new();
        stack.set_hexpand(true);

        let segments_box = GtkBox::new(Orientation::Horizontal, 2);
        let scroller = ScrolledWindow::new();
        scroller.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
        scroller.set_propagate_natural_height(true);
        scroller.set_min_content_height(20);
        scroller.set_child(Some(&segments_box));
        scroller.set_hexpand(true);
        stack.add_named(&scroller, Some("crumbs"));

        let entry = Entry::new();
        entry.set_hexpand(true);
        entry.add_css_class("typer-mono");
        stack.add_named(&entry, Some("edit"));

        stack.set_visible_child_name("crumbs");

        let edit_btn = Button::from_icon_name("document-edit-symbolic");
        edit_btn.add_css_class("flat");
        edit_btn.set_tooltip_text(Some("Edit Path (Ctrl+L)"));

        let force_entry = Rc::new(Cell::new(false));

        let stack_for_btn = stack.clone();
        let entry_for_btn = entry.clone();
        edit_btn.connect_clicked(move |_| {
            stack_for_btn.set_visible_child_name("edit");
            entry_for_btn.grab_focus();
            entry_for_btn.select_region(0, -1);
        });

        let stack_for_act = stack.clone();
        let force_for_act = force_entry.clone();
        let nav_cb = on_navigate.clone();
        entry.connect_activate(move |e| {
            let text = e.text().to_string();
            let expanded = expand_tilde(&text);
            if !force_for_act.get() {
                stack_for_act.set_visible_child_name("crumbs");
            }
            nav_cb(expanded);
        });

        let key_ctrl = gtk4::EventControllerKey::new();
        let stack_for_esc = stack.clone();
        let force_for_esc = force_entry.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gdk4::Key::Escape {
                if !force_for_esc.get() {
                    stack_for_esc.set_visible_child_name("crumbs");
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        entry.add_controller(key_ctrl);

        root.append(&stack);
        root.append(&edit_btn);

        Self {
            root,
            stack,
            segments_box,
            entry,
            edit_btn,
            force_entry,
        }
    }

    pub fn set_force_entry(&self, force: bool) {
        self.force_entry.set(force);
        self.edit_btn.set_visible(!force);
        self.stack
            .set_visible_child_name(if force { "edit" } else { "crumbs" });
    }

    pub fn set_home(&self, is_active: bool) {
        if is_active {
            self.root.add_css_class("typer-breadcrumb-active");
        } else {
            self.root.remove_css_class("typer-breadcrumb-active");
        }
        self.entry.set_text("");
        while let Some(child) = self.segments_box.first_child() {
            self.segments_box.remove(&child);
        }
        let icon = Image::from_icon_name("go-home-symbolic");
        icon.set_margin_end(4);
        self.segments_box.append(&icon);
        let btn = Button::with_label("Home");
        btn.add_css_class("flat");
        btn.add_css_class("typer-crumb-current");
        self.segments_box.append(&btn);
    }

    pub fn set_path(&self, path: &Path, is_active: bool, on_navigate: Rc<dyn Fn(PathBuf)>) {
        if is_active {
            self.root.add_css_class("typer-breadcrumb-active");
        } else {
            self.root.remove_css_class("typer-breadcrumb-active");
        }

        self.entry.set_text(&path.to_string_lossy());

        while let Some(child) = self.segments_box.first_child() {
            self.segments_box.remove(&child);
        }

        let icon = Image::from_icon_name("drive-harddisk-symbolic");
        icon.set_margin_end(4);
        self.segments_box.append(&icon);

        let mut acc = PathBuf::new();
        let components: Vec<Component<'_>> = path.components().collect();
        let last_idx = components.len().saturating_sub(1);
        for (i, comp) in components.iter().enumerate() {
            acc.push(comp.as_os_str());
            let label = match comp {
                Component::RootDir => "/".to_string(),
                other => other.as_os_str().to_string_lossy().to_string(),
            };
            let btn = Button::with_label(&label);
            btn.add_css_class("flat");
            if i == last_idx {
                btn.add_css_class("typer-crumb-current");
            }
            let target = acc.clone();
            let nav = on_navigate.clone();
            btn.connect_clicked(move |_| nav(target.clone()));
            self.segments_box.append(&btn);
        }
    }

    pub fn start_edit(&self) {
        self.stack.set_visible_child_name("edit");
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
    }
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}
