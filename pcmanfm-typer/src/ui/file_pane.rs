use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use gio::prelude::*;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DragSource, DropTarget, EventControllerKey, FlowBox,
    FlowBoxChild, GestureClick, GestureDrag, Image, Label, ListBox, ListBoxRow, Orientation,
    Overlay, PolicyType, Popover, ScrolledWindow, SearchEntry, Separator, Stack, WidgetPaintable,
};

use crate::app_config::{DateFormat, PanePrefs, ViewMode};
use crate::kdeconnect::{self, KdeDevice};
use crate::recents;
use crate::typeahead::TypeAheadState;
use crate::ui::breadcrumb::BreadcrumbBar;
use crate::ui::home_view::{HomeCallbacks, HomeView};
use crate::ui::icons::icon_name_for;
use crate::vfs::{self, FileEntry, SortDir, SortField};

#[derive(Clone)]
pub struct PaneCallbacks {
    pub on_focus: Rc<dyn Fn()>,
    pub on_navigate: Rc<dyn Fn(PathBuf)>,
    pub on_open_new_tab: Rc<dyn Fn(PathBuf)>,
    pub on_selection_changed: Rc<dyn Fn(Vec<FileEntry>)>,
    pub on_open_file: Rc<dyn Fn(PathBuf)>,
    pub on_trash: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_restore: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_delete_perm: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_rename: Rc<dyn Fn(PathBuf)>,
    pub on_bulk_rename: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_copy: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_cut: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_paste: Rc<dyn Fn(PathBuf)>,
    pub on_drop_files: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)>,
    pub on_properties: Rc<dyn Fn(PathBuf)>,
    pub on_new_folder: Rc<dyn Fn(PathBuf)>,
    pub on_new_file: Rc<dyn Fn(PathBuf)>,
    pub on_open_terminal: Rc<dyn Fn(PathBuf)>,
    pub on_toggle_hidden: Rc<dyn Fn()>,
    pub on_save_folder_props: Rc<dyn Fn(PathBuf, ViewMode, bool, SortField, SortDir)>,
    pub on_archive_created: Rc<dyn Fn(PathBuf)>,
    pub on_status: Rc<dyn Fn(String)>,
    pub on_error: Rc<dyn Fn(String, String)>,
    pub get_devices: Rc<dyn Fn() -> Vec<KdeDevice>>,
    pub on_devices_updated: Rc<dyn Fn(Vec<KdeDevice>)>,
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

type ThumbKey = (PathBuf, u64, i64, i32);

struct ThumbTask {
    path: PathBuf,
    size: u64,
    modified_secs: i64,
    px: i32,
    gen: u64,
    img_weak: glib::WeakRef<Image>,
    anchor_weak: glib::WeakRef<gtk4::Widget>,
    idx: usize,
}

const MAX_THUMB_BYTES: u64 = 15 * 1024 * 1024;
const MAX_CONCURRENT_THUMBS: usize = 3;
const MAX_THUMB_CACHE: usize = 256;
const FIRST_FLOW_BATCH: usize = 80;
const FIRST_DETAILS_BATCH: usize = 60;
const NEXT_CHUNK_BATCH: usize = 48;

#[derive(Clone)]
pub struct FilePaneState {
    pub path: PathBuf,
    pub is_trash: bool,
    pub is_home: bool,
    pub history: Vec<PathBuf>,
    pub history_idx: usize,
    pub view_mode: ViewMode,
    pub sort_field: SortField,
    pub sort_dir: SortDir,
    pub show_hidden: bool,
    pub dirs_first: bool,
    pub focus_previous: bool,
    pub prefs: PanePrefs,
    pub filter_text: String,
    pub expanded: HashSet<PathBuf>,
    pub selected_path: Option<PathBuf>,
    pub selected_paths: Vec<PathBuf>,
    pub last_item_rclick: Option<Instant>,
    pub typeahead: TypeAheadState,
    show_all_override: Option<PathBuf>,
    pending_reveal: Option<PathBuf>,
    visible_rows: Vec<FlatRow>,
}

pub struct FilePane {
    pub root: GtkBox,
    pub state: Rc<RefCell<FilePaneState>>,
    breadcrumb: BreadcrumbBar,
    content_stack: Stack,
    home_view: Rc<HomeView>,
    content_box: GtkBox,
    scroller: ScrolledWindow,
    filter_bar: GtkBox,
    filter_entry: SearchEntry,
    jump_badge: Label,
    selection_container: Rc<RefCell<SelectionContainer>>,
    active_popover: Rc<RefCell<Option<Popover>>>,
    rubberband_box: GtkBox,
    rubberband_active: Rc<Cell<bool>>,
    file_monitor: RefCell<Option<gio::FileMonitor>>,
    monitored_path: RefCell<Option<PathBuf>>,
    monitor_refresh_queued: Rc<Cell<bool>>,
    load_gen: Rc<Cell<u64>>,
    thumb_queue: Rc<RefCell<Vec<ThumbTask>>>,
    thumb_in_flight: Rc<Cell<usize>>,
    thumb_cache: Rc<RefCell<HashMap<ThumbKey, gdk4::Texture>>>,
    thumb_pump_queued: Rc<Cell<bool>>,
    self_weak: RefCell<std::rc::Weak<FilePane>>,
    callbacks: PaneCallbacks,
}

impl FilePane {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        initial_path: PathBuf,
        show_hidden: bool,
        dirs_first: bool,
        focus_previous: bool,
        view_mode: ViewMode,
        prefs: PanePrefs,
        refresh_initial: bool,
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
            is_home: false,
            history: vec![initial_path],
            history_idx: 0,
            view_mode,
            sort_field: SortField::Name,
            sort_dir: SortDir::Asc,
            show_hidden,
            dirs_first,
            focus_previous,
            prefs,
            filter_text: String::new(),
            expanded: HashSet::new(),
            selected_path: None,
            selected_paths: Vec::new(),
            last_item_rclick: None,
            typeahead: TypeAheadState::default(),
            show_all_override: None,
            pending_reveal: None,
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
        scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
        let content_box = GtkBox::new(Orientation::Vertical, 0);
        content_box.set_hexpand(true);
        content_box.set_halign(Align::Fill);
        scroller.set_child(Some(&content_box));
        overlay.set_child(Some(&scroller));

        // Rubber-band drag selection rectangle overlay
        let rubberband_box = GtkBox::new(Orientation::Vertical, 0);
        rubberband_box.add_css_class("typer-rubberband");
        rubberband_box.set_can_target(false);
        rubberband_box.set_halign(Align::Start);
        rubberband_box.set_valign(Align::Start);
        rubberband_box.set_visible(false);
        overlay.add_overlay(&rubberband_box);

        // Subtle Windows-style type-ahead jump indicator
        let jump_badge = Label::new(None);
        jump_badge.add_css_class("typer-jump-badge");
        jump_badge.set_halign(Align::End);
        jump_badge.set_valign(Align::End);
        jump_badge.set_margin_end(14);
        jump_badge.set_margin_bottom(14);
        jump_badge.set_visible(false);
        overlay.add_overlay(&jump_badge);

        let home_view = HomeView::new(
            prefs.show_home_recent_dirs,
            prefs.show_home_recent_files,
            prefs.max_recent_files,
            prefs.date_format,
            prefs.use_si_units,
            HomeCallbacks {
                on_navigate: callbacks.on_navigate.clone(),
                on_open_new_tab: callbacks.on_open_new_tab.clone(),
                on_open_file: callbacks.on_open_file.clone(),
                get_devices: callbacks.get_devices.clone(),
                on_devices_updated: callbacks.on_devices_updated.clone(),
                on_status: callbacks.on_status.clone(),
                on_error: callbacks.on_error.clone(),
            },
        );

        let content_stack = Stack::new();
        content_stack.set_vexpand(true);
        content_stack.set_hexpand(true);
        content_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        content_stack.set_transition_duration(140);
        content_stack.add_named(&overlay, Some("files"));
        content_stack.add_named(&home_view.root, Some("home"));
        content_stack.set_visible_child_name("files");

        root.append(&content_stack);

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
            content_stack,
            home_view,
            content_box,
            scroller,
            filter_bar,
            filter_entry,
            jump_badge,
            selection_container: Rc::new(RefCell::new(SelectionContainer::None)),
            active_popover: Rc::new(RefCell::new(None)),
            rubberband_box,
            rubberband_active: Rc::new(Cell::new(false)),
            file_monitor: RefCell::new(None),
            monitored_path: RefCell::new(None),
            monitor_refresh_queued: Rc::new(Cell::new(false)),
            load_gen: Rc::new(Cell::new(0)),
            thumb_queue: Rc::new(RefCell::new(Vec::new())),
            thumb_in_flight: Rc::new(Cell::new(0)),
            thumb_cache: Rc::new(RefCell::new(HashMap::new())),
            thumb_pump_queued: Rc::new(Cell::new(false)),
            self_weak: RefCell::new(std::rc::Weak::new()),
            callbacks,
        });
        *pane.self_weak.borrow_mut() = Rc::downgrade(&pane);

        // Pump visible lazy thumbnails as the user scrolls or resizes the viewport
        {
            let sw = Rc::downgrade(&pane);
            pane.scroller.vadjustment().connect_value_changed(move |_| {
                if let Some(p) = sw.upgrade() {
                    p.schedule_thumb_pump();
                }
            });
        }
        {
            let sw = Rc::downgrade(&pane);
            pane.scroller.vadjustment().connect_page_size_notify(move |_| {
                if let Some(p) = sw.upgrade() {
                    p.schedule_thumb_pump();
                }
            });
        }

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

        // Rubber-band marquee drag selection on empty background space
        let rb_drag = GestureDrag::new();
        rb_drag.set_button(1);
        let rb_base_selected: Rc<RefCell<HashSet<PathBuf>>> =
            Rc::new(RefCell::new(HashSet::new()));
        let rb_start_content: Rc<RefCell<(f64, f64)>> = Rc::new(RefCell::new((0.0, 0.0)));
        let rb_start_overlay: Rc<RefCell<(f64, f64)>> = Rc::new(RefCell::new((0.0, 0.0)));
        let rb_additive: Rc<Cell<bool>> = Rc::new(Cell::new(false));
        {
            let pane_w = Rc::downgrade(&pane);
            let base_sel = rb_base_selected.clone();
            let start_c = rb_start_content.clone();
            let start_o = rb_start_overlay.clone();
            let add_flag = rb_additive.clone();
            rb_drag.connect_drag_begin(move |gesture, x, y| {
                let Some(p) = pane_w.upgrade() else { return };
                // Do not intercept drags starting on an existing item row/child or scrollbar
                let hit_item = p
                    .scroller
                    .pick(x, y, gtk4::PickFlags::DEFAULT)
                    .map(|w| {
                        w.is::<FlowBoxChild>()
                            || w.is::<ListBoxRow>()
                            || w.ancestor(FlowBoxChild::static_type()).is_some()
                            || w.ancestor(ListBoxRow::static_type()).is_some()
                            || w.is::<Button>()
                            || w.ancestor(Button::static_type()).is_some()
                            || w.is::<gtk4::Scrollbar>()
                            || w.ancestor(gtk4::Scrollbar::static_type()).is_some()
                    })
                    .unwrap_or(false);
                if hit_item {
                    p.rubberband_active.set(false);
                    return;
                }
                let mods = gesture.current_event_state();
                let additive = mods.contains(gdk4::ModifierType::CONTROL_MASK)
                    || mods.contains(gdk4::ModifierType::SHIFT_MASK);
                add_flag.set(additive);
                {
                    let mut base = base_sel.borrow_mut();
                    base.clear();
                    if additive {
                        for sp in &p.state.borrow().selected_paths {
                            base.insert(sp.clone());
                        }
                    }
                }
                let hadj = p.scroller.hadjustment().value();
                let vadj = p.scroller.vadjustment().value();
                *start_o.borrow_mut() = (x, y);
                *start_c.borrow_mut() = (x + hadj, y + vadj);
                p.rubberband_active.set(true);
                p.rubberband_box.set_margin_start(x.max(0.0).round() as i32);
                p.rubberband_box.set_margin_top(y.max(0.0).round() as i32);
                p.rubberband_box.set_size_request(0, 0);
                p.rubberband_box.set_visible(false);
                (p.callbacks.on_focus)();
                p.root.grab_focus();
            });
        }
        {
            let pane_w = Rc::downgrade(&pane);
            let base_sel = rb_base_selected.clone();
            let start_c = rb_start_content.clone();
            let start_o = rb_start_overlay.clone();
            let add_flag = rb_additive.clone();
            rb_drag.connect_drag_update(move |_, off_x, off_y| {
                let Some(p) = pane_w.upgrade() else { return };
                if !p.rubberband_active.get() {
                    return;
                }
                if off_x.abs() < 4.0 && off_y.abs() < 4.0 && !p.rubberband_box.is_visible() {
                    return;
                }
                let (sox, soy) = *start_o.borrow();
                let (scx, scy) = *start_c.borrow();
                let max_w = f64::from(p.scroller.width().max(1));
                let max_h = f64::from(p.scroller.height().max(1));
                let cur_ox = (sox + off_x).clamp(0.0, max_w);
                let cur_oy = (soy + off_y).clamp(0.0, max_h);
                let rx = sox.min(cur_ox);
                let ry = soy.min(cur_oy);
                let rw = (cur_ox - sox).abs();
                let rh = (cur_oy - soy).abs();
                p.rubberband_box.set_margin_start(rx.round() as i32);
                p.rubberband_box.set_margin_top(ry.round() as i32);
                p.rubberband_box
                    .set_size_request(rw.round() as i32, rh.round() as i32);
                p.rubberband_box.set_visible(true);

                let hadj = p.scroller.hadjustment().value();
                let vadj = p.scroller.vadjustment().value();
                let cur_cx = cur_ox + hadj;
                let cur_cy = cur_oy + vadj;
                let rect_x1 = scx.min(cur_cx) as f32;
                let rect_y1 = scy.min(cur_cy) as f32;
                let rect_x2 = scx.max(cur_cx) as f32;
                let rect_y2 = scy.max(cur_cy) as f32;
                let base = base_sel.borrow();
                let additive = add_flag.get();

                match &*p.selection_container.borrow() {
                    SelectionContainer::Flow(fb, items) => {
                        for (path, child) in items {
                            let intersects = child
                                .compute_bounds(&p.content_box)
                                .map(|b| {
                                    b.x() < rect_x2
                                        && b.x() + b.width() > rect_x1
                                        && b.y() < rect_y2
                                        && b.y() + b.height() > rect_y1
                                })
                                .unwrap_or(false);
                            let keep = intersects || (additive && base.contains(path));
                            if keep {
                                if !child.is_selected() {
                                    fb.select_child(child);
                                }
                            } else if child.is_selected() {
                                fb.unselect_child(child);
                            }
                        }
                    }
                    SelectionContainer::List(lb, items) => {
                        for (path, row) in items {
                            let intersects = row
                                .compute_bounds(&p.content_box)
                                .map(|b| {
                                    b.x() < rect_x2
                                        && b.x() + b.width() > rect_x1
                                        && b.y() < rect_y2
                                        && b.y() + b.height() > rect_y1
                                })
                                .unwrap_or(false);
                            let keep = intersects || (additive && base.contains(path));
                            if keep {
                                if !row.is_selected() {
                                    lb.select_row(Some(row));
                                }
                            } else if row.is_selected() {
                                lb.unselect_row(row);
                            }
                        }
                    }
                    SelectionContainer::None => {}
                };
            });
        }
        {
            let pane_w = Rc::downgrade(&pane);
            rb_drag.connect_drag_end(move |_, off_x, off_y| {
                let Some(p) = pane_w.upgrade() else { return };
                let was_active = p.rubberband_active.replace(false);
                p.rubberband_box.set_visible(false);
                if was_active && off_x.abs() < 4.0 && off_y.abs() < 4.0 && !rb_additive.get() {
                    p.clear_selection();
                }
            });
        }
        pane.scroller.add_controller(rb_drag);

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
            {
                let mut st = p.state.borrow_mut();
                st.selected_path = None;
                st.selected_paths.clear();
            }
            p.update_selection_visuals(None);
            (p.callbacks.on_selection_changed)(Vec::new());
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

        // Background drop target (allows dragging between split panes / external apps)
        let bg_drop = DropTarget::new(
            gdk4::FileList::static_type(),
            gdk4::DragAction::MOVE | gdk4::DragAction::COPY,
        );
        bg_drop.set_types(&[gdk4::FileList::static_type(), gio::File::static_type()]);
        let pane_for_drop = Rc::downgrade(&pane);
        bg_drop.connect_drop(move |target, value, _, _| {
            let Some(p) = pane_for_drop.upgrade() else {
                return false;
            };
            if p.state.borrow().is_trash || p.state.borrow().is_home {
                return false;
            }
            let dest_dir = p.state.borrow().path.clone();
            let paths = extract_dropped_paths(value);
            if paths.is_empty() {
                return false;
            }
            let is_copy = target
                .current_drop()
                .map(|d| !d.actions().contains(gdk4::DragAction::MOVE))
                .unwrap_or(false);
            let filtered: Vec<PathBuf> = paths
                .into_iter()
                .filter(|src| {
                    if is_copy {
                        src != &dest_dir
                    } else {
                        src != &dest_dir && src.parent() != Some(dest_dir.as_path())
                    }
                })
                .collect();
            if filtered.is_empty() {
                return false;
            }
            (p.callbacks.on_drop_files)(filtered, dest_dir, is_copy);
            true
        });
        pane.scroller.add_controller(bg_drop);

        // Filter bar events
        let pane_for_filter = Rc::downgrade(&pane);
        pane.filter_entry.connect_search_changed(move |entry| {
            if let Some(p) = pane_for_filter.upgrade() {
                p.state.borrow_mut().filter_text = entry.text().to_string();
                p.refresh(true);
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
                if key == gdk4::Key::Escape {
                    if p.filter_bar.is_visible() {
                        p.filter_entry.set_text("");
                        p.filter_bar.set_visible(false);
                        p.root.grab_focus();
                        return glib::Propagation::Stop;
                    }
                    if !p.state.borrow().selected_paths.is_empty() {
                        p.clear_selection();
                        return glib::Propagation::Stop;
                    }
                }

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
                                {
                                    let mut st = p.state.borrow_mut();
                                    st.selected_path = Some(entry.path.clone());
                                    st.selected_paths = vec![entry.path.clone()];
                                }
                                p.update_selection_visuals(Some(&entry.path));
                                (p.callbacks.on_selection_changed)(vec![entry]);
                            }
                        }
                        return glib::Propagation::Stop;
                    }
                }
            }
            glib::Propagation::Proceed
        });
        pane.root.add_controller(key_ctrl);

        if refresh_initial {
            pane.refresh(true);
        }
        pane
    }

    pub fn set_breadcrumb_visible(&self, vis: bool) {
        self.breadcrumb.root.set_visible(vis);
    }

    pub fn set_breadcrumb_force_entry(&self, force: bool) {
        self.breadcrumb.set_force_entry(force);
    }

    pub fn set_active_visual(&self, active: bool) {
        if active {
            self.breadcrumb.root.add_css_class("typer-breadcrumb-active");
        } else {
            self.breadcrumb.root.remove_css_class("typer-breadcrumb-active");
        }
    }

    pub fn update_selection_visuals(&self, selected: Option<&Path>) {
        let target_widget: Option<gtk4::Widget> = match &*self.selection_container.borrow() {
            SelectionContainer::Flow(fb, items) => {
                fb.unselect_all();
                selected.and_then(|path| {
                    items.iter().find(|(p, _)| p.as_path() == path).map(|(_, child)| {
                        fb.select_child(child);
                        child.clone().upcast::<gtk4::Widget>()
                    })
                })
            }
            SelectionContainer::List(lb, items) => {
                lb.unselect_all();
                selected.and_then(|path| {
                    items.iter().find(|(p, _)| p.as_path() == path).map(|(_, row)| {
                        lb.select_row(Some(row));
                        row.clone().upcast::<gtk4::Widget>()
                    })
                })
            }
            SelectionContainer::None => None,
        };

        if let Some(widget) = target_widget {
            widget.grab_focus();
            scroll_widget_into_view(&self.scroller, &self.content_box, &widget);
            // Retry on idle so newly populated containers (e.g. go_up focus_previous) have final layout bounds.
            let sc_idle = self.scroller.clone();
            let cb_idle = self.content_box.clone();
            let w_weak = widget.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(w) = w_weak.upgrade() {
                    scroll_widget_into_view(&sc_idle, &cb_idle, &w);
                }
            });
        }
    }

    pub fn open_home(&self) {
        if let Some(prev) = self.file_monitor.borrow_mut().take() {
            prev.cancel();
        }
        *self.monitored_path.borrow_mut() = None;
        {
            let mut st = self.state.borrow_mut();
            let already_at_home_hist = st
                .history
                .get(st.history_idx)
                .map(|p| recents::is_home_sentinel(p))
                .unwrap_or(false);
            if !already_at_home_hist {
                let idx = st.history_idx + 1;
                st.history.truncate(idx);
                st.history.push(PathBuf::from(recents::HOME_SENTINEL));
                st.history_idx = idx;
            }
            st.is_home = true;
            st.is_trash = false;
            st.selected_path = None;
            st.selected_paths.clear();
            st.pending_reveal = None;
            st.filter_text.clear();
        }
        self.load_gen.set(self.load_gen.get().wrapping_add(1));
        self.thumb_queue.borrow_mut().clear();
        self.filter_entry.set_text("");
        self.filter_bar.set_visible(false);
        self.breadcrumb.set_home(true);
        self.content_stack.set_visible_child_name("home");
        self.home_view.refresh();
    }

    pub fn refresh_home(&self) {
        if self.state.borrow().is_home {
            self.home_view.refresh();
        }
    }

    pub fn apply_prefs(&self, prefs: PanePrefs) {
        self.state.borrow_mut().prefs = prefs;
        self.home_view.set_prefs(
            prefs.show_home_recent_dirs,
            prefs.show_home_recent_files,
            prefs.max_recent_files,
            prefs.date_format,
            prefs.use_si_units,
        );
    }

    pub fn navigate_to(&self, path: PathBuf) {
        if recents::is_home_sentinel(&path) {
            self.open_home();
            return;
        }
        let remember = self.state.borrow().prefs.remember_view_props;
        let folder_cfg = if remember {
            crate::app_config::FmAppConfig::get_config_for_path(&path)
        } else {
            None
        };
        let mut st = self.state.borrow_mut();
        let leaving_home = st.is_home;
        st.is_trash = false;
        st.is_home = false;
        if leaving_home || st.path != path {
            let idx = st.history_idx + 1;
            st.history.truncate(idx);
            st.history.push(path.clone());
            st.history_idx = idx;
        }
        st.path = path.clone();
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
        st.selected_paths.clear();
        st.pending_reveal = None;
        st.filter_text.clear();
        drop(st);
        recents::record_recent_dir(&path);
        self.filter_entry.set_text("");
        self.content_stack.set_visible_child_name("files");
        self.refresh(true);
    }

    pub fn open_trash(&self) {
        if let Ok(dir) = vfs::trash_files_dir() {
            let mut st = self.state.borrow_mut();
            st.is_trash = true;
            st.is_home = false;
            st.path = dir;
            st.selected_path = None;
            st.selected_paths.clear();
            st.pending_reveal = None;
            st.filter_text.clear();
            drop(st);
            self.content_stack.set_visible_child_name("files");
            self.refresh(true);
        }
    }

    pub fn go_back(&self) {
        let mut st = self.state.borrow_mut();
        if st.history_idx > 0 {
            st.history_idx -= 1;
            let target = st.history[st.history_idx].clone();
            if recents::is_home_sentinel(&target) {
                st.is_home = true;
            } else {
                st.is_home = false;
                st.path = target;
            }
            st.is_trash = false;
            st.selected_path = None;
            st.selected_paths.clear();
            drop(st);
            self.refresh(true);
        }
    }

    pub fn go_forward(&self) {
        let mut st = self.state.borrow_mut();
        if st.history_idx + 1 < st.history.len() {
            st.history_idx += 1;
            let target = st.history[st.history_idx].clone();
            if recents::is_home_sentinel(&target) {
                st.is_home = true;
            } else {
                st.is_home = false;
                st.path = target;
            }
            st.is_trash = false;
            st.selected_path = None;
            st.selected_paths.clear();
            drop(st);
            self.refresh(true);
        }
    }

    pub fn go_up(&self) {
        if self.state.borrow().is_home {
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            self.navigate_to(home);
            return;
        }
        let (prev, parent, focus_prev) = {
            let st = self.state.borrow();
            (
                st.path.clone(),
                st.path.parent().map(|p| p.to_path_buf()),
                st.focus_previous,
            )
        };
        if let Some(p) = parent {
            if focus_prev {
                self.state.borrow_mut().pending_reveal = Some(prev.clone());
            }
            self.navigate_to(p);
            if focus_prev {
                let mut st = self.state.borrow_mut();
                st.pending_reveal = Some(prev.clone());
                st.selected_path = Some(prev.clone());
                st.selected_paths = vec![prev];
            }
        }
    }

    pub fn set_sort(&self, field: SortField) {
        {
            let mut st = self.state.borrow_mut();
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
        self.refresh(true);
    }

    pub fn reverse_sort(&self) {
        {
            let mut st = self.state.borrow_mut();
            st.sort_dir = match st.sort_dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            };
        }
        self.refresh(true);
    }

    pub fn edit_location(&self) {
        self.breadcrumb.start_edit();
    }

    pub fn toggle_filter(&self) {
        if self.state.borrow().is_home {
            return;
        }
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

    pub fn selected_entries(&self) -> Vec<FileEntry> {
        let st = self.state.borrow();
        let set: HashSet<&PathBuf> = st.selected_paths.iter().collect();
        st.visible_rows
            .iter()
            .filter(|r| set.contains(&r.entry.path))
            .map(|r| r.entry.clone())
            .collect()
    }

    pub fn selected_paths_list(&self) -> Vec<PathBuf> {
        let st = self.state.borrow();
        if !st.selected_paths.is_empty() {
            st.selected_paths.clone()
        } else {
            st.selected_path.clone().into_iter().collect()
        }
    }

    pub fn select_all(&self) {
        match &*self.selection_container.borrow() {
            SelectionContainer::Flow(fb, _) => fb.select_all(),
            SelectionContainer::List(lb, _) => lb.select_all(),
            SelectionContainer::None => {}
        }
    }

    pub fn clear_selection(&self) {
        {
            let mut st = self.state.borrow_mut();
            st.selected_path = None;
            st.selected_paths.clear();
        }
        self.update_selection_visuals(None);
        (self.callbacks.on_selection_changed)(Vec::new());
    }

    pub fn copy_selected(&self) {
        let paths = self.selected_paths_list();
        if !paths.is_empty() {
            (self.callbacks.on_copy)(paths);
        }
    }

    pub fn cut_selected(&self) {
        let paths = self.selected_paths_list();
        if !paths.is_empty() {
            (self.callbacks.on_cut)(paths);
        }
    }

    pub fn paste_here(&self) {
        let dir = self.state.borrow().path.clone();
        (self.callbacks.on_paste)(dir);
    }

    pub fn rename_selected(&self) {
        let paths = self.selected_paths_list();
        if paths.len() >= 2 {
            (self.callbacks.on_bulk_rename)(paths);
        } else if let Some(p) = paths.into_iter().next() {
            (self.callbacks.on_rename)(p);
        }
    }

    pub fn reveal_path(&self, target: &Path) {
        if target.is_dir() {
            self.navigate_to(target.to_path_buf());
            return;
        }
        if let Some(parent) = target.parent() {
            self.navigate_to(parent.to_path_buf());
            let mut st = self.state.borrow_mut();
            st.pending_reveal = Some(target.to_path_buf());
            st.selected_path = Some(target.to_path_buf());
            st.selected_paths = vec![target.to_path_buf()];
        }
    }

    pub fn trash_selected(&self) {
        let is_trash = self.state.borrow().is_trash;
        let paths = self.selected_paths_list();
        if !paths.is_empty() {
            if is_trash {
                (self.callbacks.on_delete_perm)(paths);
            } else {
                (self.callbacks.on_trash)(paths);
            }
        }
    }

    pub fn refresh(&self, is_active: bool) {
        let my_gen = self.load_gen.get().wrapping_add(1);
        self.load_gen.set(my_gen);
        self.thumb_queue.borrow_mut().clear();

        if self.state.borrow().is_home {
            if let Some(prev) = self.file_monitor.borrow_mut().take() {
                prev.cancel();
            }
            *self.monitored_path.borrow_mut() = None;
            self.filter_bar.set_visible(false);
            self.breadcrumb.set_home(is_active);
            self.content_stack.set_visible_child_name("home");
            self.home_view.refresh();
            return;
        }
        self.content_stack.set_visible_child_name("files");

        let (path, is_trash, show_hidden, dirs_first, filter_text, sort_field, sort_dir, view_mode, expanded, prefs) = {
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
                st.prefs,
            )
        };

        self.breadcrumb
            .set_path(&path, is_active, self.callbacks.on_navigate.clone());
        self.ensure_directory_monitor(&path, is_trash);

        // Read & sort directory completely off the UI thread so large/slow folders never freeze GTK
        let (tx, rx) = mpsc::channel::<std::result::Result<Vec<FlatRow>, String>>();
        let path_w = path.clone();
        let filter_w = filter_text.clone();
        let expanded_w = expanded;
        thread::spawn(move || {
            let res: std::result::Result<Vec<FileEntry>, String> = if is_trash {
                Ok(vfs::list_trash_entries().unwrap_or_default())
            } else {
                vfs::list_dir(
                    &path_w,
                    show_hidden,
                    &filter_w,
                    sort_field,
                    sort_dir,
                    dirs_first,
                    prefs.natural_sort,
                    prefs.case_sensitive_sort,
                )
                .map_err(|e| e.to_string())
            };
            let out = res.map(|base_entries| {
                let mut rows = Vec::with_capacity(base_entries.len());
                if view_mode == ViewMode::Details && !is_trash && prefs.expandable_folders {
                    for e in base_entries {
                        flatten_rows(
                            e,
                            0,
                            &expanded_w,
                            show_hidden,
                            &filter_w,
                            sort_field,
                            sort_dir,
                            dirs_first,
                            prefs.natural_sort,
                            prefs.case_sensitive_sort,
                            &mut rows,
                        );
                    }
                } else {
                    for e in base_entries {
                        rows.push(FlatRow { entry: e, depth: 0 });
                    }
                }
                rows
            });
            let _ = tx.send(out);
        });

        let sw = self.self_weak.borrow().clone();
        let path_done = path;
        let filter_done = filter_text;
        glib::timeout_add_local(Duration::from_millis(10), move || {
            let Some(p) = sw.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if p.load_gen.get() != my_gen {
                return glib::ControlFlow::Break;
            }
            match rx.try_recv() {
                Ok(Ok(rows)) => {
                    p.populate_rows(my_gen, &path_done, &filter_done, is_trash, view_mode, rows);
                    glib::ControlFlow::Break
                }
                Ok(Err(err_msg)) => {
                    (p.callbacks.on_error)(
                        "Cannot Open Folder".into(),
                        format!("{}: {}", path_done.display(), err_msg),
                    );
                    p.populate_rows(
                        my_gen,
                        &path_done,
                        &filter_done,
                        is_trash,
                        view_mode,
                        Vec::new(),
                    );
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    }

    fn populate_rows(
        &self,
        my_gen: u64,
        path: &Path,
        filter_text: &str,
        is_trash: bool,
        view_mode: ViewMode,
        rows: Vec<FlatRow>,
    ) {
        if self.load_gen.get() != my_gen {
            return;
        }
        *self.selection_container.borrow_mut() = SelectionContainer::None;
        self.thumb_queue.borrow_mut().clear();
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
            let mut st = self.state.borrow_mut();
            st.visible_rows = Vec::new();
            st.selected_path = None;
            st.selected_paths.clear();
            st.pending_reveal = None;
            return;
        }

        let show_all = self.state.borrow().show_all_override.as_deref() == Some(path);
        const MAX_RENDER_ROWS: usize = 1500;
        let total_count = rows.len();
        let truncated = !show_all && total_count > MAX_RENDER_ROWS;
        let display_rows: Vec<FlatRow> = if truncated {
            let banner = GtkBox::new(Orientation::Horizontal, 8);
            banner.set_margin_start(10);
            banner.set_margin_end(10);
            banner.set_margin_top(6);
            banner.set_margin_bottom(4);
            let blbl = Label::new(Some(&format!(
                "Showing first {} of {} items to keep scrolling smooth.",
                MAX_RENDER_ROWS, total_count
            )));
            blbl.add_css_class("typer-muted");
            blbl.set_halign(Align::Start);
            blbl.set_hexpand(true);
            let show_all_btn = Button::with_label(&format!("Show All {}", total_count));
            show_all_btn.add_css_class("flat");
            let pw = self.self_weak.borrow().clone();
            let p_cap = path.to_path_buf();
            show_all_btn.connect_clicked(move |_| {
                if let Some(p) = pw.upgrade() {
                    p.state.borrow_mut().show_all_override = Some(p_cap.clone());
                    p.refresh(true);
                }
            });
            banner.append(&blbl);
            banner.append(&show_all_btn);
            self.content_box.append(&banner);
            rows.into_iter().take(MAX_RENDER_ROWS).collect()
        } else {
            rows
        };

        let selected_set: HashSet<PathBuf> = self
            .state
            .borrow()
            .selected_paths
            .iter()
            .cloned()
            .collect();
        self.state.borrow_mut().visible_rows = display_rows.clone();

        match view_mode {
            ViewMode::Details => self.render_details(my_gen, display_rows, selected_set, is_trash),
            ViewMode::Icons | ViewMode::Compact => {
                self.render_flow(my_gen, display_rows, selected_set, view_mode == ViewMode::Icons)
            }
        }
    }

    fn schedule_thumb_pump(&self) {
        if self.thumb_pump_queued.replace(true) {
            return;
        }
        let sw = self.self_weak.borrow().clone();
        glib::idle_add_local_once(move || {
            if let Some(p) = sw.upgrade() {
                p.thumb_pump_queued.set(false);
                p.pump_thumbs();
            }
        });
    }

    fn pump_thumbs(&self) {
        if self.thumb_in_flight.get() >= MAX_CONCURRENT_THUMBS {
            return;
        }
        let cur_gen = self.load_gen.get();
        let vadj = self.scroller.vadjustment();
        let scroll_y = vadj.value() as f32;
        let page_h = (vadj.page_size() as f32).max(480.0);
        let min_y = scroll_y - 250.0;
        let max_y = scroll_y + page_h + 250.0;

        while self.thumb_in_flight.get() < MAX_CONCURRENT_THUMBS {
            let next_idx = {
                let mut q = self.thumb_queue.borrow_mut();
                q.retain(|t| t.gen == cur_gen && t.img_weak.upgrade().is_some());
                q.iter().position(|t| {
                    if let Some(anchor) = t.anchor_weak.upgrade() {
                        if let Some(b) = anchor.compute_bounds(&self.content_box) {
                            return b.y() + b.height() >= min_y && b.y() <= max_y;
                        }
                    }
                    // Before first layout pass, kick off the initial visible screenful immediately
                    t.idx < 36
                })
            };
            let Some(idx) = next_idx else {
                break;
            };
            let task = self.thumb_queue.borrow_mut().remove(idx);
            let key: ThumbKey = (task.path.clone(), task.size, task.modified_secs, task.px);
            if let Some(cached) = self.thumb_cache.borrow().get(&key).cloned() {
                if let Some(img) = task.img_weak.upgrade() {
                    img.set_paintable(Some(&cached));
                }
                continue;
            }

            self.thumb_in_flight.set(self.thumb_in_flight.get() + 1);
            let in_flight = self.thumb_in_flight.clone();
            let cache_ref = self.thumb_cache.clone();
            let gen_ref = self.load_gen.clone();
            let sw_next = self.self_weak.borrow().clone();
            let file = gio::File::for_path(&task.path);
            let px = task.px;
            let my_gen = task.gen;
            let img_weak = task.img_weak;

            file.read_async(glib::Priority::LOW, gio::Cancellable::NONE, move |res| {
                let Ok(stream) = res else {
                    in_flight.set(in_flight.get().saturating_sub(1));
                    if let Some(p) = sw_next.upgrade() {
                        p.schedule_thumb_pump();
                    }
                    return;
                };
                gdk4::gdk_pixbuf::Pixbuf::from_stream_at_scale_async(
                    &stream,
                    px,
                    px,
                    true,
                    gio::Cancellable::NONE,
                    move |pb_res| {
                        in_flight.set(in_flight.get().saturating_sub(1));
                        if let Ok(pixbuf) = pb_res {
                            let tex = gdk4::Texture::for_pixbuf(&pixbuf);
                            {
                                let mut cache = cache_ref.borrow_mut();
                                if cache.len() >= MAX_THUMB_CACHE {
                                    cache.clear();
                                }
                                cache.insert(key, tex.clone());
                            }
                            if gen_ref.get() == my_gen {
                                if let Some(img) = img_weak.upgrade() {
                                    img.set_paintable(Some(&tex));
                                }
                            }
                        }
                        if let Some(p) = sw_next.upgrade() {
                            p.schedule_thumb_pump();
                        }
                    },
                );
            });
        }
    }

    fn ensure_directory_monitor(&self, path: &Path, is_trash: bool) {
        if is_trash {
            if let Some(prev) = self.file_monitor.borrow_mut().take() {
                prev.cancel();
            }
            *self.monitored_path.borrow_mut() = None;
            return;
        }
        if self.monitored_path.borrow().as_deref() == Some(path) {
            return;
        }
        if let Some(prev) = self.file_monitor.borrow_mut().take() {
            prev.cancel();
        }
        *self.monitored_path.borrow_mut() = Some(path.to_path_buf());
        if let Ok(mon) = gio::File::for_path(path)
            .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        {
            let queued = self.monitor_refresh_queued.clone();
            let cur_monitored = self.monitored_path.borrow().clone();
            let self_w = self.self_weak.borrow().clone();
            mon.connect_changed(move |_, _, _, _| {
                if queued.replace(true) {
                    return;
                }
                let q = queued.clone();
                let exp = cur_monitored.clone();
                let sw = self_w.clone();
                glib::timeout_add_local_once(Duration::from_millis(280), move || {
                    q.set(false);
                    if let Some(p) = sw.upgrade() {
                        let still_here = {
                            let b = p.state.borrow();
                            !b.is_home && !b.is_trash && Some(b.path.clone()) == exp
                        };
                        if still_here {
                            p.refresh(true);
                        }
                    }
                });
            });
            *self.file_monitor.borrow_mut() = Some(mon);
        }
    }

    fn render_details(
        &self,
        my_gen: u64,
        rows: Vec<FlatRow>,
        selected_set: HashSet<PathBuf>,
        is_trash: bool,
    ) {
        self.scroller
            .set_policy(PolicyType::Automatic, PolicyType::Automatic);
        let (cur_field, cur_dir, prefs) = {
            let st = self.state.borrow();
            (st.sort_field, st.sort_dir, st.prefs)
        };
        let rel_date = prefs.date_format == DateFormat::Relative;
        let show_exp = prefs.expandable_folders && !is_trash;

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
                let self_w = self.self_weak.borrow().clone();
                btn.connect_clicked(move |_| {
                    if let Some(p) = self_w.upgrade() {
                        p.set_sort(field);
                    }
                });
                btn
            };

        let header_row = GtkBox::new(Orientation::Horizontal, 6);
        header_row.add_css_class("typer-col-header");
        header_row.set_margin_start(6);
        header_row.set_margin_end(6);
        if show_exp {
            let exp_hdr_pad = GtkBox::new(Orientation::Horizontal, 0);
            exp_hdr_pad.set_width_request(24);
            header_row.append(&exp_hdr_pad);
        }
        header_row.append(&make_col_header("Name", SortField::Name, 0, true, false));
        if prefs.show_col_size {
            header_row.append(&make_col_header("Size", SortField::Size, 84, false, true));
        }
        if prefs.show_col_type {
            header_row.append(&make_col_header("Description", SortField::Type, 136, false, false));
        }
        if prefs.show_col_permissions {
            let perm_hdr = Label::new(Some("Permissions"));
            perm_hdr.add_css_class("typer-muted");
            perm_hdr.set_width_request(96);
            perm_hdr.set_xalign(0.0);
            header_row.append(&perm_hdr);
        }
        if prefs.show_col_modified {
            header_row.append(&make_col_header("Modified", SortField::Modified, 144, false, true));
        }
        self.content_box.append(&header_row);

        let list = ListBox::new();
        list.add_css_class("typer-list");
        list.set_hexpand(true);
        list.set_selection_mode(gtk4::SelectionMode::Multiple);
        list.set_activate_on_single_click(prefs.single_click_open);

        {
            let st_sel = self.state.clone();
            let cb_sel = self.callbacks.clone();
            list.connect_selected_rows_changed(move |lb| {
                let entries: Vec<FileEntry> = {
                    let st = st_sel.borrow();
                    lb.selected_rows()
                        .into_iter()
                        .filter_map(|r| {
                            let idx = r.index();
                            if idx >= 0 {
                                st.visible_rows
                                    .get(idx as usize)
                                    .map(|row| row.entry.clone())
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                {
                    let mut st = st_sel.borrow_mut();
                    st.selected_paths = entries.iter().map(|e| e.path.clone()).collect();
                    st.selected_path = entries.last().map(|e| e.path.clone());
                }
                if !entries.is_empty() {
                    (cb_sel.on_focus)();
                }
                (cb_sel.on_selection_changed)(entries);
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

        *self.selection_container.borrow_mut() =
            SelectionContainer::List(list.clone(), Vec::with_capacity(rows.len()));
        self.content_box.append(&list);

        let rows_rc = Rc::new(rows);
        let sel_rc = Rc::new(selected_set);
        let first_end = rows_rc.len().min(FIRST_DETAILS_BATCH);
        self.append_details_batch(&list, &rows_rc[..first_end], &sel_rc, is_trash, show_exp, rel_date, prefs);

        if first_end >= rows_rc.len() {
            if let Some(rev) = self.state.borrow_mut().pending_reveal.take() {
                self.update_selection_visuals(Some(&rev));
            }
            return;
        }

        let sw = self.self_weak.borrow().clone();
        let list_c = list;
        let cursor = Rc::new(Cell::new(first_end));
        glib::idle_add_local(move || {
            let Some(p) = sw.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if p.load_gen.get() != my_gen {
                return glib::ControlFlow::Break;
            }
            let start = cursor.get();
            let end = (start + NEXT_CHUNK_BATCH).min(rows_rc.len());
            if start < end {
                p.append_details_batch(
                    &list_c,
                    &rows_rc[start..end],
                    &sel_rc,
                    is_trash,
                    show_exp,
                    rel_date,
                    prefs,
                );
                cursor.set(end);
            }
            if end >= rows_rc.len() {
                if let Some(rev) = p.state.borrow_mut().pending_reveal.take() {
                    p.update_selection_visuals(Some(&rev));
                }
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn append_details_batch(
        &self,
        list: &ListBox,
        batch: &[FlatRow],
        selected_set: &HashSet<PathBuf>,
        is_trash: bool,
        show_exp: bool,
        rel_date: bool,
        prefs: PanePrefs,
    ) {
        let mut new_items: Vec<(PathBuf, ListBoxRow)> = Vec::with_capacity(batch.len());
        let mut to_select: Vec<ListBoxRow> = Vec::new();
        let expanded_snap = self.state.borrow().expanded.clone();

        for row_data in batch {
            let entry = &row_data.entry;
            let row_box = GtkBox::new(Orientation::Horizontal, 6);
            row_box.add_css_class("typer-row");
            row_box.set_margin_start((row_data.depth as i32) * 16);

            if show_exp {
                if entry.is_dir {
                    let expanded = expanded_snap.contains(&entry.path);
                    let exp_btn = Button::from_icon_name(if expanded {
                        "pan-down-symbolic"
                    } else {
                        "pan-end-symbolic"
                    });
                    exp_btn.add_css_class("flat");
                    exp_btn.set_width_request(24);
                    let self_w = self.self_weak.borrow().clone();
                    let exp_path = entry.path.clone();
                    exp_btn.connect_clicked(move |_| {
                        if let Some(p) = self_w.upgrade() {
                            {
                                let mut st = p.state.borrow_mut();
                                if !st.expanded.remove(&exp_path) {
                                    st.expanded.insert(exp_path.clone());
                                }
                            }
                            p.refresh(true);
                        }
                    });
                    row_box.append(&exp_btn);
                } else {
                    let pad = GtkBox::new(Orientation::Horizontal, 0);
                    pad.set_width_request(24);
                    row_box.append(&pad);
                }
            }

            let icon = Image::from_icon_name(icon_name_for(entry));
            icon.set_pixel_size(prefs.compact_icon_size_px.clamp(16, 48) as i32);
            let name = Label::new(Some(&entry.name));
            name.set_hexpand(true);
            name.set_halign(Align::Start);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            row_box.append(&icon);
            row_box.append(&name);

            if prefs.show_col_size {
                let size = Label::new(Some(&if entry.is_dir {
                    String::new()
                } else {
                    vfs::format_bytes_with(entry.size, prefs.use_si_units)
                }));
                size.add_css_class("typer-muted");
                size.add_css_class("typer-mono");
                size.set_width_request(84);
                size.set_xalign(1.0);
                row_box.append(&size);
            }

            if prefs.show_col_type {
                let kind = Label::new(Some(&entry.mime_label));
                kind.add_css_class("typer-muted");
                kind.set_width_request(136);
                kind.set_xalign(0.0);
                kind.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                row_box.append(&kind);
            }

            if prefs.show_col_permissions {
                let perms = Label::new(Some(&vfs::format_permissions(entry.mode, entry.is_dir)));
                perms.add_css_class("typer-muted");
                perms.add_css_class("typer-mono");
                perms.set_width_request(96);
                perms.set_xalign(0.0);
                row_box.append(&perms);
            }

            if prefs.show_col_modified {
                let date = Label::new(Some(&vfs::format_date_with(entry.modified_secs, rel_date)));
                date.add_css_class("typer-muted");
                date.add_css_class("typer-mono");
                date.set_width_request(144);
                date.set_xalign(1.0);
                row_box.append(&date);
            }

            let lrow = ListBoxRow::new();
            lrow.set_selectable(true);
            lrow.set_activatable(true);
            lrow.set_child(Some(&row_box));
            self.attach_item_interactions(&lrow, &row_box, entry, is_trash, {
                let lb_sel = list.clone();
                let r_sel = lrow.clone();
                Box::new(move || {
                    lb_sel.unselect_all();
                    lb_sel.select_row(Some(&r_sel));
                })
            });
            if selected_set.contains(&entry.path) {
                to_select.push(lrow.clone());
            }
            new_items.push((entry.path.clone(), lrow.clone()));
            list.append(&lrow);
        }

        if let SelectionContainer::List(_, ref mut items) = *self.selection_container.borrow_mut() {
            items.extend(new_items);
        }
        for r in to_select {
            list.select_row(Some(&r));
        }
    }

    fn render_flow(
        &self,
        my_gen: u64,
        rows: Vec<FlatRow>,
        selected_set: HashSet<PathBuf>,
        is_icons: bool,
    ) {
        // Horizontal PolicyType::Never guarantees FlowBox wraps into a responsive multi-column grid
        self.scroller
            .set_policy(PolicyType::Never, PolicyType::Automatic);
        let prefs = self.state.borrow().prefs;
        let flow = FlowBox::new();
        flow.set_orientation(Orientation::Horizontal);
        flow.set_selection_mode(gtk4::SelectionMode::Multiple);
        flow.set_activate_on_single_click(prefs.single_click_open);
        flow.set_homogeneous(true);
        flow.set_hexpand(true);
        flow.set_halign(Align::Fill);
        flow.set_valign(Align::Start);
        flow.set_min_children_per_line(1);
        flow.set_max_children_per_line(32);
        flow.set_row_spacing(6);
        flow.set_column_spacing(8);
        flow.set_margin_start(8);
        flow.set_margin_end(8);
        flow.set_margin_top(8);
        flow.set_margin_bottom(8);

        {
            let st_sel = self.state.clone();
            let cb_sel = self.callbacks.clone();
            flow.connect_selected_children_changed(move |fb| {
                let entries: Vec<FileEntry> = {
                    let st = st_sel.borrow();
                    fb.selected_children()
                        .into_iter()
                        .filter_map(|c| {
                            let idx = c.index();
                            if idx >= 0 {
                                st.visible_rows
                                    .get(idx as usize)
                                    .map(|r| r.entry.clone())
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                {
                    let mut st = st_sel.borrow_mut();
                    st.selected_paths = entries.iter().map(|e| e.path.clone()).collect();
                    st.selected_path = entries.last().map(|e| e.path.clone());
                }
                if !entries.is_empty() {
                    (cb_sel.on_focus)();
                }
                (cb_sel.on_selection_changed)(entries);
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
        *self.selection_container.borrow_mut() =
            SelectionContainer::Flow(flow.clone(), Vec::with_capacity(rows.len()));
        self.content_box.append(&flow);

        let rows_rc = Rc::new(rows);
        let sel_rc = Rc::new(selected_set);
        let first_end = rows_rc.len().min(FIRST_FLOW_BATCH);
        self.append_flow_batch(
            my_gen,
            &flow,
            0,
            &rows_rc[..first_end],
            &sel_rc,
            is_icons,
            is_trash,
            prefs,
        );
        self.schedule_thumb_pump();

        if first_end >= rows_rc.len() {
            if let Some(rev) = self.state.borrow_mut().pending_reveal.take() {
                self.update_selection_visuals(Some(&rev));
            }
            return;
        }

        let sw = self.self_weak.borrow().clone();
        let flow_c = flow;
        let cursor = Rc::new(Cell::new(first_end));
        glib::idle_add_local(move || {
            let Some(p) = sw.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if p.load_gen.get() != my_gen {
                return glib::ControlFlow::Break;
            }
            let start = cursor.get();
            let end = (start + NEXT_CHUNK_BATCH).min(rows_rc.len());
            if start < end {
                p.append_flow_batch(
                    my_gen,
                    &flow_c,
                    start,
                    &rows_rc[start..end],
                    &sel_rc,
                    is_icons,
                    is_trash,
                    prefs,
                );
                cursor.set(end);
            }
            if end >= rows_rc.len() {
                if let Some(rev) = p.state.borrow_mut().pending_reveal.take() {
                    p.update_selection_visuals(Some(&rev));
                }
                p.schedule_thumb_pump();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn append_flow_batch(
        &self,
        my_gen: u64,
        flow: &FlowBox,
        start_idx: usize,
        batch: &[FlatRow],
        selected_set: &HashSet<PathBuf>,
        is_icons: bool,
        is_trash: bool,
        prefs: PanePrefs,
    ) {
        let mut new_items: Vec<(PathBuf, FlowBoxChild)> = Vec::with_capacity(batch.len());
        let mut to_select: Vec<FlowBoxChild> = Vec::new();
        let mut queued_thumbs: Vec<ThumbTask> = Vec::new();

        for (offset, row_data) in batch.iter().enumerate() {
            let entry = &row_data.entry;
            let fchild = FlowBoxChild::new();
            fchild.set_halign(Align::Fill);
            fchild.set_valign(Align::Start);

            let cell = if is_icons {
                let sz = prefs.icon_size_px.clamp(24, 96) as i32;
                let b = GtkBox::new(Orientation::Vertical, 4);
                b.add_css_class("typer-icon-cell");
                b.set_width_request((sz + 44).max(88));
                b.set_halign(Align::Center);

                // Always use gtk4::Image (locked to sz×sz) so full-res images never expand FlowBox columns
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(sz);
                img.set_halign(Align::Center);
                b.append(&img);

                if prefs.show_icon_thumbnails
                    && !is_trash
                    && entry.is_image()
                    && entry.size > 0
                    && entry.size <= MAX_THUMB_BYTES
                {
                    let px = (sz * 2).clamp(48, 192);
                    let key: ThumbKey = (entry.path.clone(), entry.size, entry.modified_secs, px);
                    if let Some(cached) = self.thumb_cache.borrow().get(&key).cloned() {
                        img.set_paintable(Some(&cached));
                    } else {
                        queued_thumbs.push(ThumbTask {
                            path: entry.path.clone(),
                            size: entry.size,
                            modified_secs: entry.modified_secs,
                            px,
                            gen: my_gen,
                            img_weak: img.downgrade(),
                            anchor_weak: fchild.clone().upcast::<gtk4::Widget>().downgrade(),
                            idx: start_idx + offset,
                        });
                    }
                }

                let lbl = Label::new(Some(&entry.name));
                lbl.set_max_width_chars(((sz + 44) / 7).clamp(11, 20));
                lbl.set_wrap(true);
                lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                lbl.set_lines(2);
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                lbl.set_justify(gtk4::Justification::Center);
                lbl.set_halign(Align::Center);
                b.append(&lbl);
                b
            } else {
                let sz = prefs.compact_icon_size_px.clamp(16, 48) as i32;
                let b = GtkBox::new(Orientation::Horizontal, 6);
                b.add_css_class("typer-row");
                b.set_width_request((154 + sz).max(176));
                let img = Image::from_icon_name(icon_name_for(entry));
                img.set_pixel_size(sz);
                let lbl = Label::new(Some(&entry.name));
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                lbl.set_halign(Align::Start);
                b.append(&img);
                b.append(&lbl);
                b
            };

            fchild.set_child(Some(&cell));
            self.attach_item_interactions(&fchild, &cell, entry, is_trash, {
                let fb_sel = flow.clone();
                let c_sel = fchild.clone();
                Box::new(move || {
                    fb_sel.unselect_all();
                    fb_sel.select_child(&c_sel);
                })
            });
            if selected_set.contains(&entry.path) {
                to_select.push(fchild.clone());
            }
            new_items.push((entry.path.clone(), fchild.clone()));
            flow.insert(&fchild, -1);
        }

        if !queued_thumbs.is_empty() {
            self.thumb_queue.borrow_mut().extend(queued_thumbs);
        }
        if let SelectionContainer::Flow(_, ref mut items) = *self.selection_container.borrow_mut() {
            items.extend(new_items);
        }
        for c in to_select {
            flow.select_child(&c);
        }
    }

    fn attach_item_interactions<W: IsA<gtk4::Widget>>(
        &self,
        widget: &W,
        visual: &GtkBox,
        entry: &FileEntry,
        is_trash: bool,
        select_item: Box<dyn Fn()>,
    ) {
        // Middle-click folder to open in a new tab (PCManFM / Dolphin)
        if entry.is_dir && !is_trash {
            let mclick = GestureClick::new();
            mclick.set_button(2);
            let mt_path = entry.path.clone();
            let mt_cb = self.callbacks.on_open_new_tab.clone();
            mclick.connect_pressed(move |gesture, _, _, _| {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                mt_cb(mt_path.clone());
            });
            widget.add_controller(mclick);
        }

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
            let already_selected = {
                let mut st = st_r.borrow_mut();
                st.last_item_rclick = Some(Instant::now());
                let keep = st.selected_paths.contains(&entry_r.path);
                if !keep {
                    st.selected_path = Some(entry_r.path.clone());
                    st.selected_paths = vec![entry_r.path.clone()];
                }
                keep
            };
            (cb_r.on_focus)();
            if !already_selected {
                select_item();
            }
            let selected_entries: Vec<FileEntry> = {
                let st = st_r.borrow();
                let set: HashSet<&PathBuf> = st.selected_paths.iter().collect();
                let matched: Vec<FileEntry> = st
                    .visible_rows
                    .iter()
                    .filter(|r| set.contains(&r.entry.path))
                    .map(|r| r.entry.clone())
                    .collect();
                if matched.is_empty() {
                    vec![entry_r.clone()]
                } else {
                    matched
                }
            };
            (cb_r.on_selection_changed)(selected_entries.clone());
            let (rx, ry) = map_point_to_root(&w, &root_box, x, y);
            show_item_context_popover(
                &root_box,
                &active_pop,
                rx,
                ry,
                &entry_r,
                &selected_entries,
                &dir_path,
                is_trash,
                &cb_r,
            );
        });
        widget.add_controller(rclick);

        if !is_trash {
            let drag_src = DragSource::new();
            drag_src.set_actions(gdk4::DragAction::MOVE | gdk4::DragAction::COPY);
            let drag_path = entry.path.clone();
            let st_drag = self.state.clone();
            drag_src.connect_prepare(move |_, _, _| {
                let paths = {
                    let st = st_drag.borrow();
                    if st.selected_paths.len() > 1 && st.selected_paths.contains(&drag_path) {
                        st.selected_paths.clone()
                    } else {
                        vec![drag_path.clone()]
                    }
                };
                let uri_list: String = paths
                    .into_iter()
                    .map(|p| format!("{}\r\n", gio::File::for_path(&p).uri()))
                    .collect();
                Some(gdk4::ContentProvider::for_bytes(
                    "text/uri-list",
                    &glib::Bytes::from(uri_list.as_bytes()),
                ))
            });
            let vis_drag = visual.clone();
            drag_src.connect_drag_begin(move |src, _| {
                let paintable = WidgetPaintable::new(Some(&vis_drag));
                src.set_icon(Some(&paintable), 16, 16);
            });
            widget.add_controller(drag_src);

            if entry.is_dir {
                let folder_drop = DropTarget::new(
                    gdk4::FileList::static_type(),
                    gdk4::DragAction::MOVE | gdk4::DragAction::COPY,
                );
                folder_drop.set_types(&[gdk4::FileList::static_type(), gio::File::static_type()]);
                let vis_enter = visual.clone();
                folder_drop.connect_enter(move |target, _, _| {
                    vis_enter.add_css_class("typer-drop-hover");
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
                let vis_leave = visual.clone();
                folder_drop.connect_leave(move |_| {
                    vis_leave.remove_css_class("typer-drop-hover");
                });
                let vis_drop = visual.clone();
                let dest_dir = entry.path.clone();
                let drop_cb = self.callbacks.on_drop_files.clone();
                folder_drop.connect_drop(move |target, value, _, _| {
                    vis_drop.remove_css_class("typer-drop-hover");
                    let paths = extract_dropped_paths(value);
                    if paths.is_empty() {
                        return false;
                    }
                    let is_copy = target
                        .current_drop()
                        .map(|d| !d.actions().contains(gdk4::DragAction::MOVE))
                        .unwrap_or(false);
                    let filtered: Vec<PathBuf> = paths
                        .into_iter()
                        .filter(|src| {
                            src != &dest_dir && (is_copy || !dest_dir.starts_with(src))
                        })
                        .collect();
                    if filtered.is_empty() {
                        return false;
                    }
                    drop_cb(filtered, dest_dir.clone(), is_copy);
                    true
                });
                widget.add_controller(folder_drop);
            }
        }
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
    natural_sort: bool,
    case_sensitive_sort: bool,
    out: &mut Vec<FlatRow>,
) {
    let should_walk = entry.is_dir && depth < 5 && expanded.contains(&entry.path);
    let path = entry.path.clone();
    out.push(FlatRow { entry, depth });
    if should_walk {
        if let Ok(children) = vfs::list_dir(
            &path,
            show_hidden,
            filter_text,
            sort_field,
            sort_dir,
            dirs_first,
            natural_sort,
            case_sensitive_sort,
        ) {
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
                    natural_sort,
                    case_sensitive_sort,
                    out,
                );
            }
        }
    }
}

fn scroll_widget_into_view(
    scroller: &ScrolledWindow,
    content_box: &GtkBox,
    target: &gtk4::Widget,
) {
    let vadj = scroller.vadjustment();
    let page = vadj.page_size();
    if page <= 0.0 {
        return;
    }
    let Some(bounds) = target.compute_bounds(content_box) else {
        return;
    };
    let item_top = f64::from(bounds.y());
    let item_bottom = item_top + f64::from(bounds.height());
    let view_top = vadj.value();
    let view_bottom = view_top + page;
    let pad = 8.0;
    if item_top < view_top + pad {
        vadj.set_value((item_top - pad).max(vadj.lower()));
    } else if item_bottom > view_bottom - pad {
        let max_val = (vadj.upper() - page).max(vadj.lower());
        vadj.set_value((item_bottom + pad - page).min(max_val));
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

fn extract_dropped_paths(value: &glib::Value) -> Vec<PathBuf> {
    if let Ok(list) = value.get::<gdk4::FileList>() {
        return list.files().into_iter().filter_map(|f| f.path()).collect();
    }
    if let Ok(file) = value.get::<gio::File>() {
        return file.path().into_iter().collect();
    }
    Vec::new()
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
    pop.set_position(gtk4::PositionType::Bottom);
    pop.set_halign(Align::Start);
    pop.add_css_class("typer-context-menu");
    pop.set_pointing_to(Some(&gdk4::Rectangle::new(
        (x.round() as i32) + 2,
        (y.round() as i32) + 2,
        1,
        1,
    )));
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
    menu.set_width_request(220);
    (pop, menu)
}

fn append_menu_row(pop: &Popover, menu: &GtkBox, label: &str, accel: Option<&str>, action: Box<dyn Fn()>) {
    let row = GtkBox::new(Orientation::Horizontal, 16);
    let lbl = Label::new(Some(label));
    lbl.set_halign(Align::Start);
    lbl.set_hexpand(true);
    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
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
    selected: &[FileEntry],
    current_dir: &Path,
    is_trash: bool,
    cb: &PaneCallbacks,
) {
    let (pop, menu) = new_rect_popover(parent, active_slot, x, y);
    let sel_paths: Vec<PathBuf> = selected.iter().map(|e| e.path.clone()).collect();
    let count = sel_paths.len();

    if count > 1 {
        if is_trash {
            let rp = sel_paths.clone();
            let rcb = cb.on_restore.clone();
            append_menu_row(
                &pop,
                &menu,
                &format!("Restore {} Items", count),
                None,
                Box::new(move || rcb(rp.clone())),
            );

            let dp = sel_paths;
            let dcb = cb.on_delete_perm.clone();
            append_menu_row(
                &pop,
                &menu,
                &format!("Delete {} Items Permanently", count),
                Some("Del"),
                Box::new(move || dcb(dp.clone())),
            );
        } else {
            let xp = sel_paths.clone();
            let xcb = cb.on_cut.clone();
            append_menu_row(
                &pop,
                &menu,
                &format!("Cut ({})", count),
                Some("Ctrl+X"),
                Box::new(move || xcb(xp.clone())),
            );

            let cp = sel_paths.clone();
            let ccb = cb.on_copy.clone();
            append_menu_row(
                &pop,
                &menu,
                &format!("Copy ({})", count),
                Some("Ctrl+C"),
                Box::new(move || ccb(cp.clone())),
            );

            if let Some(disp) = gdk4::Display::default() {
                let joined = sel_paths
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                let st_cp = cb.on_status.clone();
                append_menu_row(
                    &pop,
                    &menu,
                    &format!("Copy {} Paths", count),
                    None,
                    Box::new(move || {
                        disp.clipboard().set_text(&joined);
                        st_cp(format!("Copied {} paths to clipboard", count));
                    }),
                );
            }

            let br_paths = sel_paths.clone();
            let br_cb = cb.on_bulk_rename.clone();
            append_menu_row(
                &pop,
                &menu,
                &format!("Bulk Rename ({} Items)...", count),
                Some("F2"),
                Box::new(move || br_cb(br_paths.clone())),
            );

            menu.append(&Separator::new(Orientation::Horizontal));

            let archive_stem = current_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "archive".to_string());
            for (fmt_label, use_zip) in [
                (format!("Compress {} Items to .tar.gz", count), false),
                (format!("Compress {} Items to .zip", count), true),
            ] {
                let srcs = sel_paths.clone();
                let dir_cz = current_dir.to_path_buf();
                let stem_cz = archive_stem.clone();
                let nav_cz = cb.on_navigate.clone();
                let st_cz = cb.on_status.clone();
                let er_cz = cb.on_error.clone();
                let arch_cz = cb.on_archive_created.clone();
                append_menu_row(
                    &pop,
                    &menu,
                    &fmt_label,
                    None,
                    Box::new(move || {
                        st_cz(format!("Compressing {} items…", srcs.len()));
                        let srcs_work = srcs.clone();
                        let base_work = dir_cz.clone();
                        let stem_work = stem_cz.clone();
                        let nav_done = nav_cz.clone();
                        let dir_done = dir_cz.clone();
                        let st_done = st_cz.clone();
                        let er_done = er_cz.clone();
                        let arch_done = arch_cz.clone();
                        kdeconnect::run_async(
                            move || vfs::compress_entries(&srcs_work, &base_work, &stem_work, use_zip),
                            move |res| match res {
                                Ok(out) => {
                                    let out_name = out
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .to_string();
                                    arch_done(out);
                                    nav_done(dir_done);
                                    st_done(format!("Created {}", out_name));
                                }
                                Err(e) => {
                                    st_done("Ready".into());
                                    er_done("Compress Failed".into(), e.to_string());
                                }
                            },
                        );
                    }),
                );
            }

            if !selected.iter().any(|e| e.is_dir) {
                let devices: Vec<KdeDevice> = (cb.get_devices)()
                    .into_iter()
                    .filter(|d| d.reachable)
                    .collect();
                if !devices.is_empty() {
                    menu.append(&Separator::new(Orientation::Horizontal));
                    let lbl = Label::new(Some(&format!("Send {} Items to Device", count)));
                    lbl.add_css_class("typer-muted");
                    lbl.set_halign(Align::Start);
                    lbl.set_margin_start(10);
                    lbl.set_margin_top(2);
                    lbl.set_margin_bottom(2);
                    menu.append(&lbl);

                    for dev in devices {
                        let dev_clone = dev.clone();
                        let fpaths = sel_paths.clone();
                        let status = cb.on_status.clone();
                        let err_cb = cb.on_error.clone();
                        append_menu_row(
                            &pop,
                            &menu,
                            &dev.name,
                            None,
                            Box::new(move || {
                                let dname = dev_clone.name.clone();
                                let n = fpaths.len();
                                let st = status.clone();
                                let er = err_cb.clone();
                                st(format!("Sending {} items to {}…", n, dname));
                                kdeconnect::share_files_async(
                                    dev_clone.clone(),
                                    fpaths.clone(),
                                    move |res| match res {
                                        Ok(()) => st(format!("Sent {} items to {}", n, dname)),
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

            let tp = sel_paths;
            let tcb = cb.on_trash.clone();
            append_menu_row(
                &pop,
                &menu,
                &format!("Move {} Items to Trash", count),
                Some("Del"),
                Box::new(move || tcb(tp.clone())),
            );
        }

        pop.set_child(Some(&menu));
        pop.popup();
        return;
    }

    if is_trash {
        let rp = vec![entry.path.clone()];
        let rcb = cb.on_restore.clone();
        append_menu_row(&pop, &menu, "Restore", None, Box::new(move || rcb(rp.clone())));

        let dp = vec![entry.path.clone()];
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
        let open_label = if entry.is_desktop_file() {
            "Launch Application"
        } else if entry.is_image() {
            "Open Image"
        } else {
            "Open"
        };
        let is_desktop = entry.is_desktop_file();
        let er_open = cb.on_error.clone();
        append_menu_row(
            &pop,
            &menu,
            open_label,
            Some("Enter"),
            Box::new(move || {
                if is_dir {
                    nav(op.clone());
                } else if is_desktop {
                    if let Err(e) = std::process::Command::new("gio")
                        .arg("launch")
                        .arg(&op)
                        .spawn()
                    {
                        er_open("Launch Failed".into(), e.to_string());
                    }
                } else {
                    open(op.clone());
                }
            }),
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

            let tp = entry.path.clone();
            let term_cb = cb.on_open_terminal.clone();
            append_menu_row(
                &pop,
                &menu,
                "Open in Terminal",
                Some("F4"),
                Box::new(move || term_cb(tp.clone())),
            );
        } else {
            // File-type-specific actions
            if entry.is_archive() {
                menu.append(&Separator::new(Orientation::Horizontal));
                for (lbl, sub) in [("Extract Here", false), ("Extract to Subfolder", true)] {
                    let ap = entry.path.clone();
                    let dir = current_dir.to_path_buf();
                    let nav_ext = cb.on_navigate.clone();
                    let st_ext = cb.on_status.clone();
                    let er_ext = cb.on_error.clone();
                    let arch_ext = cb.on_archive_created.clone();
                    append_menu_row(
                        &pop,
                        &menu,
                        lbl,
                        None,
                        Box::new(move || {
                            let fname = ap
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();
                            st_ext(format!("Extracting {}…", fname));
                            let ap_work = ap.clone();
                            let nav_done = nav_ext.clone();
                            let dir_done = dir.clone();
                            let st_done = st_ext.clone();
                            let er_done = er_ext.clone();
                            let arch_done = arch_ext.clone();
                            kdeconnect::run_async(
                                move || vfs::extract_archive(&ap_work, sub),
                                move |res| match res {
                                    Ok(out) => {
                                        arch_done(out);
                                        nav_done(dir_done);
                                        st_done(format!("Extracted {}", fname));
                                    }
                                    Err(e) => {
                                        st_done("Ready".into());
                                        er_done("Extract Failed".into(), e.to_string());
                                    }
                                },
                            );
                        }),
                    );
                }
            }

            if entry.is_executable() || entry.is_script() {
                menu.append(&Separator::new(Orientation::Horizontal));
                if entry.is_executable() {
                    let rp = entry.path.clone();
                    let dir = current_dir.to_path_buf();
                    let er_run = cb.on_error.clone();
                    let st_run = cb.on_status.clone();
                    append_menu_row(
                        &pop,
                        &menu,
                        "Execute Program",
                        None,
                        Box::new(move || {
                            match std::process::Command::new(&rp).current_dir(&dir).spawn() {
                                Ok(_) => st_run(format!(
                                    "Running {}",
                                    rp.file_name().unwrap_or_default().to_string_lossy()
                                )),
                                Err(e) => er_run("Execute Failed".into(), e.to_string()),
                            }
                        }),
                    );
                }

                let mp = entry.path.clone();
                let was_exec = entry.is_executable();
                let cur_mode = entry.mode;
                let dir = current_dir.to_path_buf();
                let nav_m = cb.on_navigate.clone();
                let st_m = cb.on_status.clone();
                let er_m = cb.on_error.clone();
                append_menu_row(
                    &pop,
                    &menu,
                    if was_exec {
                        "Remove Executable (+x)"
                    } else {
                        "Make Executable (+x)"
                    },
                    None,
                    Box::new(move || {
                        let next_mode = if was_exec {
                            cur_mode & !0o111
                        } else {
                            cur_mode | 0o755
                        };
                        match vfs::set_mode(&mp, next_mode) {
                            Ok(()) => {
                                nav_m(dir.clone());
                                st_m("Updated permissions".into());
                            }
                            Err(e) => er_m("Permission Error".into(), e.to_string()),
                        }
                    }),
                );
            }

            if entry.is_desktop_file() {
                let op_txt = entry.path.clone();
                let open_txt = cb.on_open_file.clone();
                append_menu_row(
                    &pop,
                    &menu,
                    "Open in Text Editor",
                    None,
                    Box::new(move || open_txt(op_txt.clone())),
                );
            }

            let mime = entry.mime_essence();
            let apps = gio::AppInfo::recommended_for_type(&mime);
            if !apps.is_empty() {
                let default_id = gio::AppInfo::default_for_type(&mime, false)
                    .and_then(|d| d.id().map(|s| s.to_string()));
                menu.append(&Separator::new(Orientation::Horizontal));
                let hdr = Label::new(Some("Open With"));
                hdr.add_css_class("typer-muted");
                hdr.set_halign(Align::Start);
                hdr.set_margin_start(10);
                hdr.set_margin_top(2);
                hdr.set_margin_bottom(2);
                menu.append(&hdr);

                for app in apps.into_iter().take(4) {
                    let row = GtkBox::new(Orientation::Horizontal, 6);
                    let app_name = app.name().to_string();
                    let app_id = app.id().map(|s| s.to_string());
                    let is_default = default_id.is_some() && app_id == default_id;

                    let launch_btn = Button::new();
                    launch_btn.add_css_class("flat");
                    launch_btn.set_hexpand(true);
                    let launch_lbl = Label::new(Some(&app_name));
                    launch_lbl.set_halign(Align::Start);
                    launch_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    launch_btn.set_child(Some(&launch_lbl));

                    let fp = entry.path.clone();
                    let er_app = cb.on_error.clone();
                    let app_name_cl = app_name.clone();
                    let app_launch = app.clone();
                    let pop_launch = pop.clone();
                    launch_btn.connect_clicked(move |_| {
                        pop_launch.popdown();
                        let file = gio::File::for_path(&fp);
                        if let Err(e) = app_launch.launch(&[file], gio::AppLaunchContext::NONE) {
                            er_app(format!("Open With {} Failed", app_name_cl), e.to_string());
                        }
                    });
                    row.append(&launch_btn);

                    if is_default {
                        let def_lbl = Label::new(Some("Default"));
                        def_lbl.add_css_class("typer-muted");
                        def_lbl.set_margin_end(8);
                        row.append(&def_lbl);
                    } else {
                        let set_btn = Button::with_label("Set default");
                        set_btn.add_css_class("flat");
                        set_btn.add_css_class("typer-muted");
                        set_btn.set_tooltip_text(Some(&format!(
                            "Set {} as the default app for {}",
                            app_name, mime
                        )));
                        let app_def = app.clone();
                        let mime_def = mime.clone();
                        let name_def = app_name.clone();
                        let st_def = cb.on_status.clone();
                        let er_def = cb.on_error.clone();
                        let pop_def = pop.clone();
                        set_btn.connect_clicked(move |_| {
                            pop_def.popdown();
                            match app_def.set_as_default_for_type(&mime_def) {
                                Ok(()) => st_def(format!(
                                    "Set {} as default for {}",
                                    name_def, mime_def
                                )),
                                Err(e) => er_def(
                                    "Set Default Failed".into(),
                                    format!("{}: {}", name_def, e),
                                ),
                            }
                        });
                        row.append(&set_btn);
                    }

                    menu.append(&row);
                }
            }
        }

        menu.append(&Separator::new(Orientation::Horizontal));

        let xp = vec![entry.path.clone()];
        let xcb = cb.on_cut.clone();
        append_menu_row(
            &pop,
            &menu,
            "Cut",
            Some("Ctrl+X"),
            Box::new(move || xcb(xp.clone())),
        );

        let cp = vec![entry.path.clone()];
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

        if let Some(disp) = gdk4::Display::default() {
            let p_str = entry.path.to_string_lossy().to_string();
            let st_cp = cb.on_status.clone();
            append_menu_row(
                &pop,
                &menu,
                "Copy Path",
                None,
                Box::new(move || {
                    disp.clipboard().set_text(&p_str);
                    st_cp("Copied path to clipboard".into());
                }),
            );
        }

        menu.append(&Separator::new(Orientation::Horizontal));

        if !entry.is_archive() {
            for (fmt_label, use_zip) in [
                ("Compress to .tar.gz", false),
                ("Compress to .zip", true),
            ] {
                let cz_p = entry.path.clone();
                let dir_cz = current_dir.to_path_buf();
                let nav_cz = cb.on_navigate.clone();
                let st_cz = cb.on_status.clone();
                let er_cz = cb.on_error.clone();
                append_menu_row(
                    &pop,
                    &menu,
                    fmt_label,
                    None,
                    Box::new(move || {
                        let fname = cz_p
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        st_cz(format!("Compressing {}…", fname));
                        let src_work = cz_p.clone();
                        let nav_done = nav_cz.clone();
                        let dir_done = dir_cz.clone();
                        let st_done = st_cz.clone();
                        let er_done = er_cz.clone();
                        kdeconnect::run_async(
                            move || vfs::compress_entry(&src_work, use_zip),
                            move |res| match res {
                                Ok(out) => {
                                    nav_done(dir_done);
                                    st_done(format!(
                                        "Created {}",
                                        out.file_name().unwrap_or_default().to_string_lossy()
                                    ));
                                }
                                Err(e) => {
                                    st_done("Ready".into());
                                    er_done("Compress Failed".into(), e.to_string());
                                }
                            },
                        );
                    }),
                );
            }
        }

        let rnp = entry.path.clone();
        let rncb = cb.on_rename.clone();
        append_menu_row(
            &pop,
            &menu,
            "Rename...",
            Some("F2"),
            Box::new(move || rncb(rnp.clone())),
        );

        let tp = vec![entry.path.clone()];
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
            "Open in Terminal",
            Some("F4"),
            Box::new(move || term_cb(term_dir.clone())),
        );

        if let Some(disp) = gdk4::Display::default() {
            let dir_str = current_dir.to_string_lossy().to_string();
            let st_cp = cb.on_status.clone();
            append_menu_row(
                &pop,
                &menu,
                "Copy Current Path",
                None,
                Box::new(move || {
                    disp.clipboard().set_text(&dir_str);
                    st_cp("Copied path to clipboard".into());
                }),
            );
        }

        let pw_svp = pane_weak.clone();
        let svp_cb = cb.on_save_folder_props.clone();
        append_menu_row(
            &pop,
            &menu,
            "Save View Properties for This Folder",
            None,
            Box::new(move || {
                if let Some(p) = pw_svp.upgrade() {
                    let (dir, vm, hid, sf, sd) = {
                        let st = p.state.borrow();
                        (st.path.clone(), st.view_mode, st.show_hidden, st.sort_field, st.sort_dir)
                    };
                    svp_cb(dir, vm, hid, sf, sd);
                }
            }),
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
