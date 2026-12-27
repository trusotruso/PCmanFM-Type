use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, EventControllerKey, FlowBox, FlowBoxChild, GestureClick, Image,
    Label, ListBox, ListBoxRow, Orientation, Overlay, Popover, ScrolledWindow, SearchEntry,
    Separator,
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
    pub on_open_new_tab: Rc<dyn Fn(PathBuf)>,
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
    pub on_new_file: Rc<dyn Fn(PathBuf)>,
    pub on_open_terminal: Rc<dyn Fn(PathBuf)>,
    pub on_toggle_hidden: Rc<dyn Fn()>,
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
enum SelectionContainer {
    Flow(FlowBox, Vec<(PathBuf, FlowBoxChild)>),
    List(ListBox, Vec<(PathBuf, ListBoxRow)>),
    None,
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
    pub last_item_rclick: Option<Instant>,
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
    selection_container: Rc<RefCell<SelectionContainer>>,
    active_popover: Rc<RefCell<Option<Popover>>>,
    callbacks: PaneCallbacks,
}

impl FilePane {
    pub fn new(
        initial_path: PathBuf,
        show_hidden: bool,
        dirs_first: bool,
        view_mode: ViewMode,
        callbacks: PaneCallbacks,
    ) -> Rc<Self> {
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
            last_item_rclick: None,
            typeahead: TypeAheadState::default(),
            visible_rows: Vec::new(),
        }));

        let breadcrumb = BreadcrumbBar::new(callbacks.on_navigate.clone());
        breadcrumb.root.set_visible(false);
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
        filter_bar.set_margin_top(3);
        filter_bar.set_margin_bottom(3);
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
            selection_container: Rc::new(RefCell::new(SelectionContainer::None)),
            active_popover: Rc::new(RefCell::new(None)),
            callbacks,
        });

        // Pane focus tracking (keeps FlowBox/ListBox child focus intact for native double-click)
        let click_focus = GestureClick::new();
        click_focus.set_button(1);
        let pane_for_focus = Rc::downgrade(&pane);
        click_focus.connect_pressed(move |_, _, _, _| {
            if let Some(p) = pane_for_focus.upgrade() {
                (p.callbacks.on_focus)();
                let child_has_focus = p
                    .root
                    .root()
                    .and_then(|r| r.downcast::<gtk4::Window>().ok())
                    .and_then(|w| gtk4::prelude::GtkWindowExt::focus(&w))
                    .map(|fw| &fw == p.root.upcast_ref::<gtk4::Widget>() || fw.is_ancestor(&p.root))
                    .unwrap_or(false);
                if !child_has_focus {
                    p.root.grab_focus();
                }
            }
        });
        pane.root.add_controller(click_focus);

        // Empty-space right-click menu on folder background
        let bg_rclick = GestureClick::new();
        bg_rclick.set_button(3);
        let pane_for_bg = Rc::downgrade(&pane);
        bg_rclick.connect_pressed(move |gesture, _, x, y| {
            let Some(p) = pane_for_bg.upgrade() else { return };
            if p.state
                .borrow()
                .last_item_rclick
                .map(|t| t.elapsed() < Duration::from_millis(80))
                .unwrap_or(false)
            {
                return;
            }
            (p.callbacks.on_focus)();
            p.state.borrow_mut().selected_path = None;
            p.update_selection_visuals(None);
            (p.callbacks.on_selection_changed)(None);
            let dir_path = p.state.borrow().path.clone();
            let is_trash = p.state.borrow().is_trash;
            let show_hidden = p.state.borrow().show_hidden;
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            let (rx, ry) = map_point_to_root(&p.scroller, &p.root, x, y);
            show_bg_context_popover(
                &p.root,
                &p.active_popover,
                rx,
                ry,
                &dir_path,
                is_trash,
                show_hidden,
                &p.callbacks,
                Rc::downgrade(&p),
            );
        });
        pane.scroller.add_controller(bg_rclick);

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
                            (p.callbacks.on_navigate)(entry.path);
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
                            let target =
                                p.state.borrow().visible_rows.get(idx).map(|r| r.entry.clone());
                            if let Some(entry) = target {
                                p.state.borrow_mut().selected_path = Some(entry.path.clone());
                                p.update_selection_visuals(Some(&entry.path));
                                (p.callbacks.on_selection_changed)(Some(entry));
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

    pub fn set_breadcrumb_visible(&self, vis: bool) {
        self.breadcrumb.root.set_visible(vis);
    }

    pub fn set_active_visual(&self, active: bool) {
        if active {
            self.breadcrumb.root.add_css_class("typer-breadcrumb-active");
        } else {
            self.breadcrumb.root.remove_css_class("typer-breadcrumb-active");
        }
    }

    pub fn update_selection_visuals(&self, selected: Option<&Path>) {
        match &*self.selection_container.borrow() {
            SelectionContainer::Flow(fb, items) => match selected {
                Some(path) => {
                    if let Some((_, child)) = items.iter().find(|(p, _)| p.as_path() == path) {
                        fb.select_child(child);
                    }
                }
                None => fb.unselect_all(),
            },
            SelectionContainer::List(lb, items) => match selected {
                Some(path) => {
                    if let Some((_, row)) = items.iter().find(|(p, _)| p.as_path() == path) {
                        lb.select_row(Some(row));
                    }
                }
                None => lb.unselect_all(),
            },
            SelectionContainer::None => {}
        }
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
            match vfs::list_dir(&path, show_hidden, &filter_text, sort_field, sort_dir, dirs_first)
            {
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

        *self.selection_container.borrow_mut() = SelectionContainer::None;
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
        self.state.borrow_mut().visible_rows = rows.clone();

        match view_mode {
            ViewMode::Details => self.render_details(&rows, selected_opt, is_trash),
            ViewMode::Icons | ViewMode::Compact => {
                self.render_flow(&rows, selected_opt, view_mode == ViewMode::Icons)
            }
        }
    }

    fn render_details(&self, rows: &[FlatRow], selected_opt: Option<PathBuf>, is_trash: bool) {
        let cur_field = self.state.borrow().sort_field;
        let cur_dir = self.state.borrow().sort_dir;

        let make_col_header =
            |title: &str, field: SortField, width_px: i32, hexpand: bool, right_align: bool| {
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
                let cur_p = self.state.borrow().path.clone();
                let nav_cb = self.callbacks.on_navigate.clone();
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
                    nav_cb(cur_p.clone());
                });
                btn
            };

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
        list.add_css_class("typer-list");
        list.set_selection_mode(gtk4::SelectionMode::Single);
        list.set_activate_on_single_click(false);

        {
            let st_sel = self.state.clone();
            let cb_sel = self.callbacks.clone();
            list.connect_row_selected(move |_, row_opt| {
                let entry_opt = row_opt.and_then(|r| {
                    let idx = r.index();
                    if idx >= 0 {
                        st_sel
                            .borrow()
                            .visible_rows
                            .get(idx as usize)
                            .map(|row| row.entry.clone())
                    } else {
                        None
                    }
                });
                if let Some(entry) = entry_opt {
                    st_sel.borrow_mut().selected_path = Some(entry.path.clone());
                    (cb_sel.on_focus)();
                    (cb_sel.on_selection_changed)(Some(entry));
                } else {
                    st_sel.borrow_mut().selected_path = None;
                    (cb_sel.on_selection_changed)(None);
                }
            });
        }

        {
            let st_act = self.state.clone();
            let cb_act = self.callbacks.clone();
            list.connect_row_activated(move |_, row| {
                let idx = row.index();
                if idx >= 0 {
                    let entry_opt = st_act
                        .borrow()
                        .visible_rows
                        .get(idx as usize)
                        .map(|r| r.entry.clone());
                    if let Some(entry) = entry_opt {
                        if entry.is_dir {
                            (cb_act.on_navigate)(entry.path);
                        } else {
                            (cb_act.on_open_file)(entry.path);
                        }
                    }
                }
            });
        }

        let mut list_rows: Vec<(PathBuf, ListBoxRow)> = Vec::with_capacity(rows.len());
        let mut to_select: Option<ListBoxRow> = None;

        for row_data in rows {
            let entry = &row_data.entry;
            let row_box = GtkBox::new(Orientation::Horizontal, 6);
            row_box.add_css_class("typer-row");
            row_box.set_margin_start((row_data.depth as i32) * 16);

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
                let cur_p = self.state.borrow().path.clone();
                let nav_cb = self.callbacks.on_navigate.clone();
                exp_btn.connect_clicked(move |_| {
                    let mut st = st_exp.borrow_mut();
                    if !st.expanded.remove(&exp_path) {
                        st.expanded.insert(exp_path.clone());
                    }
                    drop(st);
                    nav_cb(cur_p.clone());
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

            let lrow = ListBoxRow::new();
            lrow.set_selectable(true);
            lrow.set_activatable(true);
            lrow.set_child(Some(&row_box));
            self.attach_item_rclick(&lrow, entry, is_trash, {
                let lb_sel = list.clone();
                let r_sel = lrow.clone();
                Box::new(move || lb_sel.select_row(Some(&r_sel)))
            });
            if selected_opt.as_deref() == Some(entry.path.as_path()) {
                to_select = Some(lrow.clone());
            }
            list_rows.push((entry.path.clone(), lrow.clone()));
            list.append(&lrow);
        }

        if let Some(r) = to_select {
            list.select_row(Some(&r));
        }
        *self.selection_container.borrow_mut() = SelectionContainer::List(list.clone(), list_rows);
        self.content_box.append(&list);
    }

    fn render_flow(&self, rows: &[FlatRow], selected_opt: Option<PathBuf>, is_icons: bool) {
        let flow = FlowBox::new();
        flow.set_selection_mode(gtk4::SelectionMode::Single);
        flow.set_activate_on_single_click(false);
        flow.set_homogeneous(true);
        flow.set_valign(Align::Start);
        flow.set_max_children_per_line(16);
        flow.set_row_spacing(2);
        flow.set_column_spacing(4);
        flow.set_margin_start(4);
        flow.set_margin_end(4);
        flow.set_margin_top(4);
        flow.set_margin_bottom(4);

        {
            let st_sel = self.state.clone();
            let cb_sel = self.callbacks.clone();
            flow.connect_selected_children_changed(move |fb| {
                let entry_opt = fb.selected_children().first().and_then(|c| {
                    let idx = c.index();
                    if idx >= 0 {
                        st_sel
                            .borrow()
                            .visible_rows
                            .get(idx as usize)
                            .map(|r| r.entry.clone())
                    } else {
                        None
                    }
                });
                if let Some(entry) = entry_opt {
                    st_sel.borrow_mut().selected_path = Some(entry.path.clone());
                    (cb_sel.on_focus)();
                    (cb_sel.on_selection_changed)(Some(entry));
                } else {
                    st_sel.borrow_mut().selected_path = None;
                    (cb_sel.on_selection_changed)(None);
                }
            });
        }

        {
            let st_act = self.state.clone();
            let cb_act = self.callbacks.clone();
            flow.connect_child_activated(move |_, child| {
                let idx = child.index();
                if idx >= 0 {
                    let entry_opt = st_act
                        .borrow()
                        .visible_rows
                        .get(idx as usize)
                        .map(|r| r.entry.clone());
                    if let Some(entry) = entry_opt {
                        if entry.is_dir {
                            (cb_act.on_navigate)(entry.path);
                        } else {
                            (cb_act.on_open_file)(entry.path);
                        }
                    }
                }
            });
        }

        let is_trash = self.state.borrow().is_trash;
        let mut flow_items: Vec<(PathBuf, FlowBoxChild)> = Vec::with_capacity(rows.len());
        let mut to_select: Option<FlowBoxChild> = None;

        for row_data in rows {
            let entry = &row_data.entry;
            let cell = if is_icons {
                let b = GtkBox::new(Orientation::Vertical, 2);
                b.add_css_class("typer-icon-cell");
                b.set_width_request(76);
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(38);
                img.set_halign(Align::Center);
                let lbl = Label::new(Some(&entry.name));
                lbl.set_max_width_chars(11);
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
                let b = GtkBox::new(Orientation::Horizontal, 5);
                b.add_css_class("typer-row");
                b.set_width_request(152);
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(16);
                let lbl = Label::new(Some(&entry.name));
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                lbl.set_halign(Align::Start);
                b.append(&img);
                b.append(&lbl);
                b
            };

            let fchild = FlowBoxChild::new();
            fchild.set_child(Some(&cell));
            self.attach_item_rclick(&fchild, entry, is_trash, {
                let fb_sel = flow.clone();
                let c_sel = fchild.clone();
                Box::new(move || fb_sel.select_child(&c_sel))
            });
            if selected_opt.as_deref() == Some(entry.path.as_path()) {
                to_select = Some(fchild.clone());
            }
            flow_items.push((entry.path.clone(), fchild.clone()));
            flow.insert(&fchild, -1);
        }

        if let Some(c) = to_select {
            flow.select_child(&c);
        }
        *self.selection_container.borrow_mut() = SelectionContainer::Flow(flow.clone(), flow_items);
        self.content_box.append(&flow);
    }

    fn attach_item_rclick<W: IsA<gtk4::Widget>>(
        &self,
        widget: &W,
        entry: &FileEntry,
        is_trash: bool,
        select_item: Box<dyn Fn()>,
    ) {
        let rclick = GestureClick::new();
        rclick.set_button(3);
        let entry_r = entry.clone();
        let st_r = self.state.clone();
        let cb_r = self.callbacks.clone();
        let widget_weak = widget.downgrade();
        let root_weak = self.root.downgrade();
        let active_pop = self.active_popover.clone();
        let dir_path = self.state.borrow().path.clone();
        rclick.connect_pressed(move |gesture, _, x, y| {
            let Some(w) = widget_weak.upgrade() else { return };
            let Some(root_box) = root_weak.upgrade() else { return };
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            {
                let mut st = st_r.borrow_mut();
                st.last_item_rclick = Some(Instant::now());
                st.selected_path = Some(entry_r.path.clone());
            }
            (cb_r.on_focus)();
            select_item();
            (cb_r.on_selection_changed)(Some(entry_r.clone()));
            let (rx, ry) = map_point_to_root(&w, &root_box, x, y);
            show_item_context_popover(
                &root_box,
                &active_pop,
                rx,
                ry,
                &entry_r,
                &dir_path,
                is_trash,
                &cb_r,
            );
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
        if let Ok(children) =
            vfs::list_dir(&path, show_hidden, filter_text, sort_field, sort_dir, dirs_first)
        {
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

fn map_point_to_root(
    source: &impl IsA<gtk4::Widget>,
    root_box: &GtkBox,
    x: f64,
    y: f64,
) -> (f64, f64) {
    source
        .compute_point(
            root_box,
            &gtk4::graphene::Point::new(x as f32, y as f32),
        )
        .map(|p| (f64::from(p.x()), f64::from(p.y())))
        .unwrap_or((x, y))
}

fn new_rect_popover(
    parent: &GtkBox,
    active_slot: &Rc<RefCell<Option<Popover>>>,
    x: f64,
    y: f64,
) -> (Popover, GtkBox) {
    if let Some(prev) = active_slot.borrow_mut().take() {
        prev.popdown();
        if prev.parent().is_some() {
            prev.unparent();
        }
    }

    let pop = Popover::new();
    pop.set_parent(parent);
    pop.set_has_arrow(false);
    pop.set_autohide(true);
    pop.add_css_class("typer-context-menu");
    pop.set_pointing_to(Some(&gdk4::Rectangle::new(x.round() as i32, y.round() as i32, 1, 1)));
    let slot_cl = active_slot.clone();
    pop.connect_closed(move |p| {
        let is_current = slot_cl.borrow().as_ref() == Some(p);
        if is_current {
            slot_cl.borrow_mut().take();
        }
        if p.parent().is_some() {
            p.unparent();
        }
    });
    *active_slot.borrow_mut() = Some(pop.clone());

    let menu = GtkBox::new(Orientation::Vertical, 1);
    menu.set_width_request(210);
    (pop, menu)
}

fn append_menu_row(pop: &Popover, menu: &GtkBox, label: &str, accel: Option<&str>, action: Box<dyn Fn()>) {
    let row = GtkBox::new(Orientation::Horizontal, 16);
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    row.append(&lbl);

    if let Some(a) = accel {
        let acc = Label::new(Some(a));
        acc.set_halign(Align::End);
        acc.add_css_class("typer-muted");
        row.append(&acc);
    }

    let btn = Button::new();
    btn.set_child(Some(&row));
    btn.add_css_class("flat");
    let p = pop.clone();
    btn.connect_clicked(move |_| {
        p.popdown();
        action();
    });
    menu.append(&btn);
}

#[allow(clippy::too_many_arguments)]
fn show_item_context_popover(
    parent: &GtkBox,
    active_slot: &Rc<RefCell<Option<Popover>>>,
    x: f64,
    y: f64,
    entry: &FileEntry,
    current_dir: &Path,
    is_trash: bool,
    cb: &PaneCallbacks,
) {
    let (pop, menu) = new_rect_popover(parent, active_slot, x, y);

    if is_trash {
        let rp = entry.path.clone();
        let rcb = cb.on_restore.clone();
        append_menu_row(&pop, &menu, "Restore", None, Box::new(move || rcb(rp.clone())));

        let dp = entry.path.clone();
        let dcb = cb.on_delete_perm.clone();
        append_menu_row(
            &pop,
            &menu,
            "Delete Permanently",
            Some("Del"),
            Box::new(move || dcb(dp.clone())),
        );
    } else {
        let op = entry.path.clone();
        let is_dir = entry.is_dir;
        let nav = cb.on_navigate.clone();
        let open = cb.on_open_file.clone();
        append_menu_row(
            &pop,
            &menu,
            "Open",
            Some("Enter"),
            Box::new(move || if is_dir { nav(op.clone()) } else { open(op.clone()) }),
        );

        if entry.is_dir {
            let ntp = entry.path.clone();
            let nt_cb = cb.on_open_new_tab.clone();
            append_menu_row(
                &pop,
                &menu,
                "Open in New Tab",
                None,
                Box::new(move || nt_cb(ntp.clone())),
            );
        }

        menu.append(&Separator::new(Orientation::Horizontal));

        let xp = entry.path.clone();
        let xcb = cb.on_cut.clone();
        append_menu_row(
            &pop,
            &menu,
            "Cut",
            Some("Ctrl+X"),
            Box::new(move || xcb(xp.clone())),
        );

        let cp = entry.path.clone();
        let ccb = cb.on_copy.clone();
        append_menu_row(
            &pop,
            &menu,
            "Copy",
            Some("Ctrl+C"),
            Box::new(move || ccb(cp.clone())),
        );

        let pp = current_dir.to_path_buf();
        let pcb = cb.on_paste.clone();
        append_menu_row(
            &pop,
            &menu,
            "Paste",
            Some("Ctrl+V"),
            Box::new(move || pcb(pp.clone())),
        );

        menu.append(&Separator::new(Orientation::Horizontal));

        let rnp = entry.path.clone();
        let rncb = cb.on_rename.clone();
        append_menu_row(
            &pop,
            &menu,
            "Rename...",
            Some("F2"),
            Box::new(move || rncb(rnp.clone())),
        );

        let tp = entry.path.clone();
        let tcb = cb.on_trash.clone();
        append_menu_row(
            &pop,
            &menu,
            "Move to Trash",
            Some("Del"),
            Box::new(move || tcb(tp.clone())),
        );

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
                lbl.set_margin_start(10);
                lbl.set_margin_top(2);
                lbl.set_margin_bottom(2);
                menu.append(&lbl);

                for dev in devices {
                    let dev_clone = dev.clone();
                    let fpath = entry.path.clone();
                    let status = cb.on_status.clone();
                    let err_cb = cb.on_error.clone();
                    append_menu_row(
                        &pop,
                        &menu,
                        &dev.name,
                        None,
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
    }

    menu.append(&Separator::new(Orientation::Horizontal));
    let prop_p = entry.path.clone();
    let prop_cb = cb.on_properties.clone();
    append_menu_row(
        &pop,
        &menu,
        "Properties",
        None,
        Box::new(move || prop_cb(prop_p.clone())),
    );

    pop.set_child(Some(&menu));
    pop.popup();
}

#[allow(clippy::too_many_arguments)]
fn show_bg_context_popover(
    parent: &GtkBox,
    active_slot: &Rc<RefCell<Option<Popover>>>,
    x: f64,
    y: f64,
    current_dir: &Path,
    is_trash: bool,
    show_hidden: bool,
    cb: &PaneCallbacks,
    pane_weak: std::rc::Weak<FilePane>,
) {
    let (pop, menu) = new_rect_popover(parent, active_slot, x, y);

    if !is_trash {
        let nf_dir = current_dir.to_path_buf();
        let nf_cb = cb.on_new_folder.clone();
        append_menu_row(
            &pop,
            &menu,
            "New Folder...",
            Some("F10"),
            Box::new(move || nf_cb(nf_dir.clone())),
        );

        let nfi_dir = current_dir.to_path_buf();
        let nfi_cb = cb.on_new_file.clone();
        append_menu_row(
            &pop,
            &menu,
            "Create Empty File...",
            None,
            Box::new(move || nfi_cb(nfi_dir.clone())),
        );

        menu.append(&Separator::new(Orientation::Horizontal));

        let pp = current_dir.to_path_buf();
        let pcb = cb.on_paste.clone();
        append_menu_row(
            &pop,
            &menu,
            "Paste",
            Some("Ctrl+V"),
            Box::new(move || pcb(pp.clone())),
        );

        let term_dir = current_dir.to_path_buf();
        let term_cb = cb.on_open_terminal.clone();
        append_menu_row(
            &pop,
            &menu,
            "Open Terminal Here",
            Some("F4"),
            Box::new(move || term_cb(term_dir.clone())),
        );

        menu.append(&Separator::new(Orientation::Horizontal));
    } else {
        let pw_empty = pane_weak.clone();
        let st_empty = cb.on_status.clone();
        let err_empty = cb.on_error.clone();
        append_menu_row(
            &pop,
            &menu,
            "Empty Trash",
            None,
            Box::new(move || match vfs::empty_trash() {
                Ok(()) => {
                    if let Some(p) = pw_empty.upgrade() {
                        p.refresh(true);
                    }
                    st_empty("Trash emptied".into());
                }
                Err(e) => err_empty("Empty Trash Failed".into(), e.to_string()),
            }),
        );
        menu.append(&Separator::new(Orientation::Horizontal));
    }

    let hidden_label = if show_hidden {
        "Hide Hidden Files"
    } else {
        "Show Hidden Files"
    };
    let th_cb = cb.on_toggle_hidden.clone();
    append_menu_row(
        &pop,
        &menu,
        hidden_label,
        Some("Ctrl+H"),
        Box::new(move || th_cb()),
    );

    let pw = pane_weak;
    append_menu_row(
        &pop,
        &menu,
        "Reload",
        Some("F5"),
        Box::new(move || {
            if let Some(p) = pw.upgrade() {
                p.refresh(true);
            }
        }),
    );

    menu.append(&Separator::new(Orientation::Horizontal));

    let prop_p = current_dir.to_path_buf();
    let prop_cb = cb.on_properties.clone();
    append_menu_row(
        &pop,
        &menu,
        "Folder Properties",
        None,
        Box::new(move || prop_cb(prop_p.clone())),
    );

    pop.set_child(Some(&menu));
    pop.popup();
}
