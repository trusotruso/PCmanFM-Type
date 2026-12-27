use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, EventControllerKey, FlowBox, GestureClick, Image, Label,
    ListBox, ListBoxRow, Orientation, Overlay, Popover, ScrolledWindow, SearchEntry, Separator,
};

use crate::app_config::ViewMode;
use crate::kdeconnect::{self, KdeDevice};
use crate::typeahead::TypeAheadState;
use crate::ui::breadcrumb::BreadcrumbBar;
use crate::ui::icons::icon_name_for;
use crate::vfs::{self, FileEntry, SortDir, SortField};

#[derive(Clone)]
pub struct PaneCallbacks {
    pub on_focus: Rc<dyn Fn()>,
    pub on_navigate: Rc<dyn Fn(PathBuf)>,
    pub on_selection_changed: Rc<dyn Fn(Option<FileEntry>)>,
    pub on_open_file: Rc<dyn Fn(PathBuf)>,
    pub on_trash: Rc<dyn Fn(PathBuf)>,
    pub on_restore: Rc<dyn Fn(PathBuf)>,
    pub on_delete_perm: Rc<dyn Fn(PathBuf)>,
    pub on_rename: Rc<dyn Fn(PathBuf)>,
    pub on_copy: Rc<dyn Fn(PathBuf)>,
    pub on_cut: Rc<dyn Fn(PathBuf)>,
    pub on_paste: Rc<dyn Fn(PathBuf)>,
    pub on_properties: Rc<dyn Fn(PathBuf)>,
    pub on_new_folder: Rc<dyn Fn(PathBuf)>,
    pub on_status: Rc<dyn Fn(String)>,
    pub on_error: Rc<dyn Fn(String, String)>,
    pub get_devices: Rc<dyn Fn() -> Vec<KdeDevice>>,
}

#[derive(Clone)]
struct FlatRow {
    entry: FileEntry,
    depth: usize,
}

#[derive(Clone)]
pub struct FilePaneState {
    pub path: PathBuf,
    pub is_trash: bool,
    pub history: Vec<PathBuf>,
    pub history_idx: usize,
    pub view_mode: ViewMode,
    pub sort_field: SortField,
    pub sort_dir: SortDir,
    pub show_hidden: bool,
    pub dirs_first: bool,
    pub filter_text: String,
    pub expanded: HashSet<PathBuf>,
    pub selected_path: Option<PathBuf>,
    pub typeahead: TypeAheadState,
    visible_rows: Vec<FlatRow>,
}

pub struct FilePane {
    pub root: GtkBox,
    pub state: Rc<RefCell<FilePaneState>>,
    breadcrumb: BreadcrumbBar,
    content_box: GtkBox,
    scroller: ScrolledWindow,
    filter_bar: GtkBox,
    filter_entry: SearchEntry,
    jump_badge: Label,
    callbacks: PaneCallbacks,
}

impl FilePane {
    pub fn new(initial_path: PathBuf, show_hidden: bool, dirs_first: bool, view_mode: ViewMode, callbacks: PaneCallbacks) -> Rc<Self> {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_focusable(true);
        root.add_css_class("typer-surface");

        let state = Rc::new(RefCell::new(FilePaneState {
            path: initial_path.clone(),
            is_trash: false,
            history: vec![initial_path],
            history_idx: 0,
            view_mode,
            sort_field: SortField::Name,
            sort_dir: SortDir::Asc,
            show_hidden,
            dirs_first,
            filter_text: String::new(),
            expanded: HashSet::new(),
            selected_path: None,
            typeahead: TypeAheadState::default(),
            visible_rows: Vec::new(),
        }));

        let breadcrumb = BreadcrumbBar::new(callbacks.on_navigate.clone());
        root.append(&breadcrumb.root);

        let overlay = Overlay::new();
        overlay.set_vexpand(true);
        overlay.set_hexpand(true);

        let scroller = ScrolledWindow::new();
        scroller.set_vexpand(true);
        scroller.set_hexpand(true);
        let content_box = GtkBox::new(Orientation::Vertical, 0);
        scroller.set_child(Some(&content_box));
        overlay.set_child(Some(&scroller));

        // Subtle Windows-style type-ahead jump indicator
        let jump_badge = Label::new(None);
        jump_badge.add_css_class("typer-jump-badge");
        jump_badge.set_halign(Align::End);
        jump_badge.set_valign(Align::End);
        jump_badge.set_margin_end(14);
        jump_badge.set_margin_bottom(14);
        jump_badge.set_visible(false);
        overlay.add_overlay(&jump_badge);

        root.append(&overlay);

        // Dolphin-style collapsible bottom Filter Bar (Ctrl+I or /)
        let filter_bar = GtkBox::new(Orientation::Horizontal, 6);
        filter_bar.set_margin_start(8);
        filter_bar.set_margin_end(8);
        filter_bar.set_margin_top(4);
        filter_bar.set_margin_bottom(4);
        filter_bar.set_visible(false);

        let filter_lbl = Label::new(Some("Filter:"));
        filter_lbl.add_css_class("typer-muted");
        let filter_entry = SearchEntry::new();
        filter_entry.set_hexpand(true);
        let close_filter_btn = Button::from_icon_name("window-close-symbolic");
        close_filter_btn.add_css_class("flat");
        filter_bar.append(&filter_lbl);
        filter_bar.append(&filter_entry);
        filter_bar.append(&close_filter_btn);
        root.append(&filter_bar);

        let pane = Rc::new(Self {
            root,
            state,
            breadcrumb,
            content_box,
            scroller,
            filter_bar,
            filter_entry,
            jump_badge,
            callbacks,
        });

        // Focus tracking
        let click_focus = GestureClick::new();
        let pane_for_focus = Rc::downgrade(&pane);
        click_focus.connect_pressed(move |_, _, _, _| {
            if let Some(p) = pane_for_focus.upgrade() {
                (p.callbacks.on_focus)();
                p.root.grab_focus();
            }
        });
        pane.root.add_controller(click_focus);

        // Filter bar events
        let pane_for_filter = Rc::downgrade(&pane);
        pane.filter_entry.connect_search_changed(move |entry| {
            if let Some(p) = pane_for_filter.upgrade() {
                p.state.borrow_mut().filter_text = entry.text().to_string();
                p.refresh(false);
            }
        });
        let pane_for_close = Rc::downgrade(&pane);
        close_filter_btn.connect_clicked(move |_| {
            if let Some(p) = pane_for_close.upgrade() {
                p.filter_entry.set_text("");
                p.filter_bar.set_visible(false);
                p.root.grab_focus();
            }
        });

        // Windows-style type-ahead jump key handler (never opens search!)
        let key_ctrl = EventControllerKey::new();
        let pane_for_key = Rc::downgrade(&pane);
        key_ctrl.connect_key_pressed(move |_, key, _, modifier| {
            let Some(p) = pane_for_key.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if p.filter_entry.has_focus() {
                if key == gdk4::Key::Escape {
                    p.filter_entry.set_text("");
                    p.filter_bar.set_visible(false);
                    p.root.grab_focus();
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }

            let has_mod = modifier.contains(gdk4::ModifierType::CONTROL_MASK)
                || modifier.contains(gdk4::ModifierType::ALT_MASK)
                || modifier.contains(gdk4::ModifierType::SUPER_MASK);

            if !has_mod {
                if key == gdk4::Key::Return || key == gdk4::Key::KP_Enter {
                    let sel = p.selected_entry();
                    if let Some(entry) = sel {
                        if entry.is_dir {
                            p.navigate_to(entry.path);
                        } else {
                            (p.callbacks.on_open_file)(entry.path);
                        }
                        return glib::Propagation::Stop;
                    }
                }

                if let Some(ch) = key.to_unicode() {
                    if !ch.is_control() && ch != '/' && ch != ' ' {
                        let (names, current_idx) = {
                            let st = p.state.borrow();
                            let names: Vec<String> =
                                st.visible_rows.iter().map(|r| r.entry.name.clone()).collect();
                            let idx = st.selected_path.as_ref().and_then(|sp| {
                                st.visible_rows.iter().position(|r| &r.entry.path == sp)
                            });
                            (names, idx)
                        };

                        let (hit, prefix) = {
                            let mut st = p.state.borrow_mut();
                            let hit = st.typeahead.handle_key(ch, &names, current_idx, Instant::now());
                            (hit, st.typeahead.active_prefix().to_string())
                        };

                        if !prefix.is_empty() {
                            p.jump_badge.set_text(&format!("Jump: {}", prefix));
                            p.jump_badge.set_visible(true);
                            let badge = p.jump_badge.clone();
                            let st_weak = Rc::downgrade(&p.state);
                            glib::timeout_add_local_once(Duration::from_millis(850), move || {
                                if let Some(st) = st_weak.upgrade() {
                                    if st.borrow().typeahead.active_prefix() == prefix {
                                        st.borrow_mut().typeahead.clear();
                                        badge.set_visible(false);
                                    }
                                }
                            });
                        }

                        if let Some(idx) = hit {
                            let target = p.state.borrow().visible_rows.get(idx).map(|r| r.entry.clone());
                            if let Some(entry) = target {
                                p.state.borrow_mut().selected_path = Some(entry.path.clone());
                                (p.callbacks.on_selection_changed)(Some(entry));
                                p.refresh(false);
                            }
                        }
                        return glib::Propagation::Stop;
                    }
                }
            }
            glib::Propagation::Proceed
        });
        pane.root.add_controller(key_ctrl);

        pane.refresh(true);
        pane
    }

    pub fn navigate_to(&self, path: PathBuf) {
        let folder_cfg = crate::app_config::FmAppConfig::get_config_for_path(&path);
        let mut st = self.state.borrow_mut();
        st.is_trash = false;
        if st.path != path {
            let idx = st.history_idx + 1;
            st.history.truncate(idx);
            st.history.push(path.clone());
            st.history_idx = idx;
        }
        st.path = path;
        if let Some(fc) = folder_cfg {
            if let Some(vm) = fc.view_mode {
                st.view_mode = vm;
            }
            if let Some(sh) = fc.show_hidden {
                st.show_hidden = sh;
            }
            if let Some(sb) = fc.sort_by.as_deref() {
                st.sort_field = match sb.trim().to_lowercase().as_str() {
                    "size" => SortField::Size,
                    "mtime" | "modified" => SortField::Modified,
                    "type" | "ext" => SortField::Type,
                    _ => SortField::Name,
                };
            }
            if let Some(sd) = fc.sort_type.as_deref() {
                st.sort_dir = match sd.trim().to_lowercase().as_str() {
                    "descending" | "desc" => SortDir::Desc,
                    _ => SortDir::Asc,
                };
            }
        }
        st.selected_path = None;
        st.filter_text.clear();
        drop(st);
        self.filter_entry.set_text("");
        self.refresh(true);
    }

    pub fn open_trash(&self) {
        if let Ok(dir) = vfs::trash_files_dir() {
            let mut st = self.state.borrow_mut();
            st.is_trash = true;
            st.path = dir;
            st.selected_path = None;
            st.filter_text.clear();
            drop(st);
            self.refresh(true);
        }
    }

    pub fn go_back(&self) {
        let mut st = self.state.borrow_mut();
        if st.history_idx > 0 {
            st.history_idx -= 1;
            st.path = st.history[st.history_idx].clone();
            st.is_trash = false;
            st.selected_path = None;
            drop(st);
            self.refresh(true);
        }
    }

    pub fn go_forward(&self) {
        let mut st = self.state.borrow_mut();
        if st.history_idx + 1 < st.history.len() {
            st.history_idx += 1;
            st.path = st.history[st.history_idx].clone();
            st.is_trash = false;
            st.selected_path = None;
            drop(st);
            self.refresh(true);
        }
    }

    pub fn go_up(&self) {
        let parent = self.state.borrow().path.parent().map(|p| p.to_path_buf());
        if let Some(p) = parent {
            self.navigate_to(p);
        }
    }

    pub fn edit_location(&self) {
        self.breadcrumb.start_edit();
    }

    pub fn toggle_filter(&self) {
        let vis = !self.filter_bar.is_visible();
        self.filter_bar.set_visible(vis);
        if vis {
            self.filter_entry.grab_focus();
        } else {
            self.filter_entry.set_text("");
            self.root.grab_focus();
        }
    }

    pub fn selected_entry(&self) -> Option<FileEntry> {
        let st = self.state.borrow();
        let sp = st.selected_path.as_ref()?;
        st.visible_rows
            .iter()
            .find(|r| &r.entry.path == sp)
            .map(|r| r.entry.clone())
    }

    pub fn copy_selected(&self) {
        if let Some(e) = self.selected_entry() {
            (self.callbacks.on_copy)(e.path);
        }
    }

    pub fn cut_selected(&self) {
        if let Some(e) = self.selected_entry() {
            (self.callbacks.on_cut)(e.path);
        }
    }

    pub fn paste_here(&self) {
        let dir = self.state.borrow().path.clone();
        (self.callbacks.on_paste)(dir);
    }

    pub fn rename_selected(&self) {
        if let Some(e) = self.selected_entry() {
            (self.callbacks.on_rename)(e.path);
        }
    }

    pub fn trash_selected(&self) {
        let is_trash = self.state.borrow().is_trash;
        if let Some(e) = self.selected_entry() {
            if is_trash {
                (self.callbacks.on_delete_perm)(e.path);
            } else {
                (self.callbacks.on_trash)(e.path);
            }
        }
    }

    pub fn refresh(&self, is_active: bool) {
        let (path, is_trash, show_hidden, dirs_first, filter_text, sort_field, sort_dir, view_mode, expanded) = {
            let st = self.state.borrow();
            (
                st.path.clone(),
                st.is_trash,
                st.show_hidden,
                st.dirs_first,
                st.filter_text.clone(),
                st.sort_field,
                st.sort_dir,
                st.view_mode,
                st.expanded.clone(),
            )
        };

        self.breadcrumb
            .set_path(&path, is_active, self.callbacks.on_navigate.clone());

        let base_entries = if is_trash {
            vfs::list_trash_entries().unwrap_or_default()
        } else {
            match vfs::list_dir(&path, show_hidden, &filter_text, sort_field, sort_dir, dirs_first) {
                Ok(entries) => entries,
                Err(e) => {
                    (self.callbacks.on_error)(
                        "Cannot Open Folder".into(),
                        format!("{}: {}", path.display(), e),
                    );
                    Vec::new()
                }
            }
        };

        let mut rows: Vec<FlatRow> = Vec::new();
        if view_mode == ViewMode::Details && !is_trash {
            for e in base_entries {
                flatten_rows(
                    e,
                    0,
                    &expanded,
                    show_hidden,
                    &filter_text,
                    sort_field,
                    sort_dir,
                    dirs_first,
                    &mut rows,
                );
            }
        } else {
            for e in base_entries {
                rows.push(FlatRow { entry: e, depth: 0 });
            }
        }

        while let Some(c) = self.content_box.first_child() {
            self.content_box.remove(&c);
        }

        if rows.is_empty() {
            let empty = Label::new(Some(if is_trash {
                "Trash is empty"
            } else if !filter_text.is_empty() {
                "No items match the active filter"
            } else {
                "This folder is empty"
            }));
            empty.add_css_class("typer-muted");
            empty.set_margin_top(60);
            self.content_box.append(&empty);
            self.state.borrow_mut().visible_rows = Vec::new();
            return;
        }

        let selected_opt = self.state.borrow().selected_path.clone();

        match view_mode {
            ViewMode::Details => self.render_details(&rows, selected_opt, is_trash),
            ViewMode::Icons | ViewMode::Compact => {
                self.render_flow(&rows, selected_opt, view_mode == ViewMode::Icons)
            }
        }

        let _ = &self.scroller;
        self.state.borrow_mut().visible_rows = rows;
    }

    fn render_details(&self, rows: &[FlatRow], selected_opt: Option<PathBuf>, is_trash: bool) {
        let cur_field = self.state.borrow().sort_field;
        let cur_dir = self.state.borrow().sort_dir;

        let make_col_header = |title: &str, field: SortField, width_px: i32, hexpand: bool, right_align: bool| {
            let arrow = if cur_field == field {
                if cur_dir == SortDir::Asc { " ▲" } else { " ▼" }
            } else {
                ""
            };
            let btn = Button::with_label(&format!("{}{}", title, arrow));
            btn.add_css_class("flat");
            btn.set_hexpand(hexpand);
            if width_px > 0 {
                btn.set_width_request(width_px);
            }
            if let Some(child) = btn.child() {
                child.set_halign(if right_align { Align::End } else { Align::Start });
            }
            let st_sort = self.state.clone();
            let focus_cb = self.callbacks.on_focus.clone();
            btn.connect_clicked(move |_| {
                {
                    let mut st = st_sort.borrow_mut();
                    if st.sort_field == field {
                        st.sort_dir = match st.sort_dir {
                            SortDir::Asc => SortDir::Desc,
                            SortDir::Desc => SortDir::Asc,
                        };
                    } else {
                        st.sort_field = field;
                        st.sort_dir = SortDir::Asc;
                    }
                }
                focus_cb();
            });
            btn
        };

        // Classic PCManFM column header strip with matched column widths
        let header_row = GtkBox::new(Orientation::Horizontal, 6);
        header_row.add_css_class("typer-col-header");
        header_row.set_margin_start(6);
        header_row.set_margin_end(6);
        let exp_hdr_pad = GtkBox::new(Orientation::Horizontal, 0);
        exp_hdr_pad.set_width_request(24);
        header_row.append(&exp_hdr_pad);
        header_row.append(&make_col_header("Name", SortField::Name, 0, true, false));
        header_row.append(&make_col_header("Size", SortField::Size, 84, false, true));
        header_row.append(&make_col_header("Description", SortField::Type, 136, false, false));
        header_row.append(&make_col_header("Modified", SortField::Modified, 144, false, true));
        self.content_box.append(&header_row);

        let list = ListBox::new();
        list.set_selection_mode(gtk4::SelectionMode::None);

        for row_data in rows {
            let entry = &row_data.entry;
            let row_box = GtkBox::new(Orientation::Horizontal, 6);
            row_box.add_css_class("typer-row");
            row_box.set_margin_start((row_data.depth as i32) * 16);

            let is_selected = selected_opt.as_deref() == Some(entry.path.as_path());
            if is_selected {
                row_box.add_css_class("typer-row-selected");
            }

            // Fixed-width expander slot so file and folder icons align cleanly
            if entry.is_dir && !is_trash {
                let expanded = self.state.borrow().expanded.contains(&entry.path);
                let exp_btn = Button::from_icon_name(if expanded {
                    "pan-down-symbolic"
                } else {
                    "pan-end-symbolic"
                });
                exp_btn.add_css_class("flat");
                exp_btn.set_width_request(24);
                let st_exp = self.state.clone();
                let exp_path = entry.path.clone();
                let refresh_cb = self.callbacks.on_focus.clone();
                exp_btn.connect_clicked(move |_| {
                    let mut st = st_exp.borrow_mut();
                    if !st.expanded.remove(&exp_path) {
                        st.expanded.insert(exp_path.clone());
                    }
                    drop(st);
                    refresh_cb();
                });
                row_box.append(&exp_btn);
            } else {
                let pad = GtkBox::new(Orientation::Horizontal, 0);
                pad.set_width_request(24);
                row_box.append(&pad);
            }

            let icon = Image::from_icon_name(icon_name_for(entry));
            icon.set_pixel_size(16);
            let name = Label::new(Some(&entry.name));
            name.set_hexpand(true);
            name.set_halign(Align::Start);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            let size = Label::new(Some(&if entry.is_dir {
                String::new()
            } else {
                vfs::format_bytes(entry.size)
            }));
            size.add_css_class("typer-muted");
            size.add_css_class("typer-mono");
            size.set_width_request(84);
            size.set_xalign(1.0);

            let kind = Label::new(Some(&entry.mime_label));
            kind.add_css_class("typer-muted");
            kind.set_width_request(136);
            kind.set_xalign(0.0);
            kind.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            let date = Label::new(Some(&vfs::format_date(entry.modified_secs)));
            date.add_css_class("typer-muted");
            date.add_css_class("typer-mono");
            date.set_width_request(144);
            date.set_xalign(1.0);

            row_box.append(&icon);
            row_box.append(&name);
            row_box.append(&size);
            row_box.append(&kind);
            row_box.append(&date);

            self.attach_item_gestures(&row_box, entry, is_trash);

            let lrow = ListBoxRow::new();
            lrow.set_selectable(false);
            lrow.set_activatable(false);
            lrow.set_child(Some(&row_box));
            list.append(&lrow);
        }

        self.content_box.append(&list);
    }

    fn render_flow(&self, rows: &[FlatRow], selected_opt: Option<PathBuf>, is_icons: bool) {
        let flow = FlowBox::new();
        flow.set_selection_mode(gtk4::SelectionMode::None);
        flow.set_row_spacing(6);
        flow.set_column_spacing(6);
        flow.set_margin_start(10);
        flow.set_margin_end(10);
        flow.set_margin_top(10);
        flow.set_margin_bottom(10);

        for row_data in rows {
            let entry = &row_data.entry;
            let cell = if is_icons {
                let b = GtkBox::new(Orientation::Vertical, 4);
                b.set_width_request(104);
                b.set_halign(Align::Center);
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(48);
                img.set_halign(Align::Center);
                let lbl = Label::new(Some(&entry.name));
                lbl.set_max_width_chars(14);
                lbl.set_width_chars(12);
                lbl.set_wrap(true);
                lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                lbl.set_lines(2);
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                lbl.set_justify(gtk4::Justification::Center);
                lbl.set_halign(Align::Center);
                b.append(&img);
                b.append(&lbl);
                b
            } else {
                let b = GtkBox::new(Orientation::Horizontal, 6);
                b.set_width_request(180);
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(16);
                let lbl = Label::new(Some(&entry.name));
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                lbl.set_halign(Align::Start);
                b.append(&img);
                b.append(&lbl);
                b
            };
            cell.add_css_class("typer-row");
            if selected_opt.as_deref() == Some(entry.path.as_path()) {
                cell.add_css_class("typer-row-selected");
            }
            self.attach_item_gestures(&cell, entry, self.state.borrow().is_trash);
            flow.insert(&cell, -1);
        }

        self.content_box.append(&flow);
    }

    fn attach_item_gestures(&self, widget: &GtkBox, entry: &FileEntry, is_trash: bool) {
        let click = GestureClick::new();
        let entry_c = entry.clone();
        let st_c = self.state.clone();
        let sel_cb = self.callbacks.on_selection_changed.clone();
        let nav_cb = self.callbacks.on_navigate.clone();
        let open_cb = self.callbacks.on_open_file.clone();
        let focus_cb = self.callbacks.on_focus.clone();

        click.connect_pressed(move |_, n_press, _, _| {
            focus_cb();
            st_c.borrow_mut().selected_path = Some(entry_c.path.clone());
            sel_cb(Some(entry_c.clone()));
            if n_press == 2 {
                if entry_c.is_dir {
                    nav_cb(entry_c.path.clone());
                } else {
                    open_cb(entry_c.path.clone());
                }
            }
        });
        widget.add_controller(click);

        // Right-click popover context menu with Send via KDE Connect
        let rclick = GestureClick::new();
        rclick.set_button(3);
        let entry_r = entry.clone();
        let cb_r = self.callbacks.clone();
        let widget_weak = widget.downgrade();
        let dir_path = self.state.borrow().path.clone();
        rclick.connect_pressed(move |_, _, x, y| {
            let Some(w) = widget_weak.upgrade() else { return };
            show_context_popover(&w, x, y, &entry_r, &dir_path, is_trash, &cb_r);
        });
        widget.add_controller(rclick);
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_rows(
    entry: FileEntry,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    show_hidden: bool,
    filter_text: &str,
    sort_field: SortField,
    sort_dir: SortDir,
    dirs_first: bool,
    out: &mut Vec<FlatRow>,
) {
    let should_walk = entry.is_dir && depth < 5 && expanded.contains(&entry.path);
    let path = entry.path.clone();
    out.push(FlatRow { entry, depth });
    if should_walk {
        if let Ok(children) = vfs::list_dir(&path, show_hidden, filter_text, sort_field, sort_dir, dirs_first) {
            for child in children {
                flatten_rows(
                    child,
                    depth + 1,
                    expanded,
                    show_hidden,
                    filter_text,
                    sort_field,
                    sort_dir,
                    dirs_first,
                    out,
                );
            }
        }
    }
}

fn show_context_popover(
    parent: &GtkBox,
    x: f64,
    y: f64,
    entry: &FileEntry,
    current_dir: &Path,
    is_trash: bool,
    cb: &PaneCallbacks,
) {
    let pop = Popover::new();
    pop.set_parent(parent);
    pop.set_pointing_to(Some(&gdk4::Rectangle::new(x as i32, y as i32, 1, 1)));

    let menu = GtkBox::new(Orientation::Vertical, 2);
    menu.set_margin_start(4);
    menu.set_margin_end(4);
    menu.set_margin_top(4);
    menu.set_margin_bottom(4);

    let add_action = |label: &str, action: Box<dyn Fn()>| {
        let btn = Button::with_label(label);
        btn.add_css_class("flat");
        let p = pop.clone();
        btn.connect_clicked(move |_| {
            p.popdown();
            action();
        });
        menu.append(&btn);
    };

    if is_trash {
        let rp = entry.path.clone();
        let rcb = cb.on_restore.clone();
        add_action("Restore", Box::new(move || rcb(rp.clone())));

        let dp = entry.path.clone();
        let dcb = cb.on_delete_perm.clone();
        add_action("Delete Permanently", Box::new(move || dcb(dp.clone())));
    } else {
        let op = entry.path.clone();
        let is_dir = entry.is_dir;
        let nav = cb.on_navigate.clone();
        let open = cb.on_open_file.clone();
        add_action("Open", Box::new(move || {
            if is_dir { nav(op.clone()) } else { open(op.clone()) }
        }));

        let rnp = entry.path.clone();
        let rncb = cb.on_rename.clone();
        add_action("Rename (F2)", Box::new(move || rncb(rnp.clone())));

        let cp = entry.path.clone();
        let ccb = cb.on_copy.clone();
        add_action("Copy (Ctrl+C)", Box::new(move || ccb(cp.clone())));

        let xp = entry.path.clone();
        let xcb = cb.on_cut.clone();
        add_action("Cut (Ctrl+X)", Box::new(move || xcb(xp.clone())));

        let pp = current_dir.to_path_buf();
        let pcb = cb.on_paste.clone();
        add_action("Paste (Ctrl+V)", Box::new(move || pcb(pp.clone())));

        let nf_dir = current_dir.to_path_buf();
        let nf_cb = cb.on_new_folder.clone();
        add_action("New Folder (F10)", Box::new(move || nf_cb(nf_dir.clone())));

        // Valent / KDE Connect share targets
        if !entry.is_dir {
            let devices: Vec<KdeDevice> = (cb.get_devices)()
                .into_iter()
                .filter(|d| d.reachable)
                .collect();
            if !devices.is_empty() {
                menu.append(&Separator::new(Orientation::Horizontal));
                let lbl = Label::new(Some("Send to Device"));
                lbl.add_css_class("typer-muted");
                lbl.set_halign(Align::Start);
                lbl.set_margin_start(8);
                menu.append(&lbl);

                for dev in devices {
                    let dev_clone = dev.clone();
                    let fpath = entry.path.clone();
                    let status = cb.on_status.clone();
                    let err_cb = cb.on_error.clone();
                    add_action(
                        &dev.name,
                        Box::new(move || {
                            let dname = dev_clone.name.clone();
                            let st = status.clone();
                            let er = err_cb.clone();
                            st(format!("Sending to {}…", dname));
                            kdeconnect::share_file_async(
                                dev_clone.clone(),
                                fpath.clone(),
                                move |res| match res {
                                    Ok(()) => st(format!("Sent to {}", dname)),
                                    Err(e) => {
                                        st("Ready".into());
                                        er("Send Failed".into(), format!("{}: {}", dname, e));
                                    }
                                },
                            );
                        }),
                    );
                }
            }
        }

        menu.append(&Separator::new(Orientation::Horizontal));
        let tp = entry.path.clone();
        let tcb = cb.on_trash.clone();
        add_action("Move to Trash (Del)", Box::new(move || tcb(tp.clone())));
    }

    let prop_p = entry.path.clone();
    let prop_cb = cb.on_properties.clone();
    add_action("Properties", Box::new(move || prop_cb(prop_p.clone())));

    pop.set_child(Some(&menu));
    pop.popup();
}
