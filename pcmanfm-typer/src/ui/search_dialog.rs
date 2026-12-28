use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, DropTarget,
    EventControllerKey, FileDialog, FileFilter, FlowBox, FlowBoxChild, Image, Label, ListBox,
    ListBoxRow, Orientation, PolicyType, ScrolledWindow, SearchEntry, SelectionMode, Stack,
    StackTransitionType, ToggleButton, Window,
};

use crate::app_config::DateFormat;
use crate::search::{self, SearchEvent, SearchMode, SearchOptions, SearchResult};
use crate::vfs;

#[derive(Clone)]
pub struct SearchDialogCallbacks {
    pub on_open_file: Rc<dyn Fn(PathBuf)>,
    pub on_reveal: Rc<dyn Fn(PathBuf)>,
    pub on_open_parent_new_tab: Rc<dyn Fn(PathBuf)>,
}

fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| search::is_visual_image(&e.to_lowercase()))
        .unwrap_or(false)
}

fn load_async_thumb(img: &Image, path: &Path, size: i32) {
    let weak = img.downgrade();
    let file = gio::File::for_path(path);
    file.read_async(glib::Priority::LOW, gio::Cancellable::NONE, move |res| {
        let Ok(stream) = res else { return };
        gdk4::gdk_pixbuf::Pixbuf::from_stream_at_scale_async(
            &stream,
            size,
            size,
            true,
            gio::Cancellable::NONE,
            move |pb_res| {
                if let Ok(pb) = pb_res {
                    if let Some(target) = weak.upgrade() {
                        let tex = gdk4::Texture::for_pixbuf(&pb);
                        target.set_paintable(Some(&tex));
                    }
                }
            },
        );
    });
}

fn selected_mode(dd: &DropDown) -> SearchMode {
    match dd.selected() {
        1 => SearchMode::Visual,
        2 => SearchMode::ExactName,
        _ => SearchMode::Semantic,
    }
}

fn mode_placeholder(mode: SearchMode) -> &'static str {
    match mode {
        SearchMode::Semantic => {
            "Try \"recent pdf\", \"dark blue wallpaper\", \"tax invoice\", \"big videos\"…"
        }
        SearchMode::Visual => {
            "Try \"dark blue\", \"warm\", \"landscape hd\", \"monochrome\", or drop a reference image…"
        }
        SearchMode::ExactName => "Match exact substring in file or folder name…",
    }
}

fn mode_hint(mode: SearchMode) -> &'static str {
    match mode {
        SearchMode::Semantic => {
            "Local offline semantic + visual search — understands synonyms, typos, colors, aspect ratio, recency, size, and contents."
        }
        SearchMode::Visual => {
            "Local visual search — compares perceptual hash, color palette, brightness, aspect ratio, and dimensions. Leave blank to browse images."
        }
        SearchMode::ExactName => "Exact filename substring search (case-insensitive).",
    }
}

pub fn show_search_dialog(
    parent: &ApplicationWindow,
    root_dir: PathBuf,
    initial_hidden: bool,
    use_si_units: bool,
    date_format: DateFormat,
    callbacks: SearchDialogCallbacks,
) {
    let win = Window::builder()
        .transient_for(parent)
        .modal(false)
        .title(format!("Search — {}", root_dir.display()))
        .default_width(820)
        .default_height(600)
        .build();
    win.add_css_class("typer-window");

    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(14);
    body.set_margin_end(14);
    body.set_margin_top(12);
    body.set_margin_bottom(12);

    // Search input row
    let query_row = GtkBox::new(Orientation::Horizontal, 6);
    let query_entry = SearchEntry::new();
    query_entry.set_hexpand(true);
    query_entry.set_placeholder_text(Some(mode_placeholder(SearchMode::Semantic)));

    let mode_dd = DropDown::from_strings(&["Semantic", "Visual", "Exact Name"]);
    mode_dd.set_selected(0);

    let ref_btn = Button::with_label("Ref Image…");
    ref_btn.set_tooltip_text(Some(
        "Pick a reference image to find visually similar images (or drag an image here)",
    ));

    let search_btn = Button::with_label("Search");
    search_btn.add_css_class("suggested-action");
    let cancel_btn = Button::with_label("Stop");
    cancel_btn.set_sensitive(false);

    query_row.append(&query_entry);
    query_row.append(&mode_dd);
    query_row.append(&ref_btn);
    query_row.append(&search_btn);
    query_row.append(&cancel_btn);
    body.append(&query_row);

    // Active reference image bar (shown when a reference image is selected or dropped)
    let ref_bar = GtkBox::new(Orientation::Horizontal, 8);
    ref_bar.set_visible(false);
    ref_bar.set_margin_start(2);
    ref_bar.set_margin_end(2);

    let ref_thumb = Image::from_icon_name("image-x-generic");
    ref_thumb.set_pixel_size(28);
    ref_thumb.set_size_request(28, 28);

    let ref_lbl = Label::new(None);
    ref_lbl.add_css_class("typer-mono");
    ref_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    ref_lbl.set_halign(Align::Start);
    ref_lbl.set_hexpand(true);

    let ref_clear_btn = Button::from_icon_name("edit-clear-symbolic");
    ref_clear_btn.add_css_class("flat");
    ref_clear_btn.set_tooltip_text(Some("Clear reference image"));

    ref_bar.append(&ref_thumb);
    ref_bar.append(&ref_lbl);
    ref_bar.append(&ref_clear_btn);
    body.append(&ref_bar);

    // Options + view toggle row
    let opt_row = GtkBox::new(Orientation::Horizontal, 12);
    let contents_check = CheckButton::with_label("Search inside text files");
    contents_check.set_active(true);
    let hidden_check = CheckButton::with_label("Include hidden files");
    hidden_check.set_active(initial_hidden);

    let root_lbl = Label::new(Some(&format!("In: {}", root_dir.display())));
    root_lbl.add_css_class("typer-muted");
    root_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
    root_lbl.set_hexpand(true);
    root_lbl.set_halign(Align::End);

    let view_box = GtkBox::new(Orientation::Horizontal, 0);
    view_box.add_css_class("linked");
    let list_toggle = ToggleButton::new();
    list_toggle.set_icon_name("view-list-symbolic");
    list_toggle.set_tooltip_text(Some("List view"));
    list_toggle.set_active(true);
    let grid_toggle = ToggleButton::new();
    grid_toggle.set_icon_name("view-grid-symbolic");
    grid_toggle.set_tooltip_text(Some("Visual grid view"));
    grid_toggle.set_group(Some(&list_toggle));
    view_box.append(&list_toggle);
    view_box.append(&grid_toggle);

    opt_row.append(&contents_check);
    opt_row.append(&hidden_check);
    opt_row.append(&root_lbl);
    opt_row.append(&view_box);
    body.append(&opt_row);

    // Status line
    let status_lbl = Label::new(Some(mode_hint(SearchMode::Semantic)));
    status_lbl.add_css_class("typer-muted");
    status_lbl.set_halign(Align::Start);
    status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    body.append(&status_lbl);

    // Results stack (List view & Visual Grid view)
    let results_stack = Stack::new();
    results_stack.set_transition_type(StackTransitionType::Crossfade);
    results_stack.set_transition_duration(120);
    results_stack.set_vexpand(true);
    results_stack.set_hexpand(true);

    let list_scroller = ScrolledWindow::new();
    list_scroller.set_vexpand(true);
    list_scroller.set_hexpand(true);
    let results_list = ListBox::new();
    results_list.set_selection_mode(SelectionMode::Single);
    results_list.add_css_class("typer-listbox");
    list_scroller.set_child(Some(&results_list));
    results_stack.add_named(&list_scroller, Some("list"));

    let grid_scroller = ScrolledWindow::new();
    grid_scroller.set_vexpand(true);
    grid_scroller.set_hexpand(true);
    grid_scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
    let results_grid = FlowBox::new();
    results_grid.set_selection_mode(SelectionMode::Single);
    results_grid.set_activate_on_single_click(false);
    results_grid.set_homogeneous(true);
    results_grid.set_min_children_per_line(2);
    results_grid.set_max_children_per_line(8);
    results_grid.set_row_spacing(6);
    results_grid.set_column_spacing(6);
    results_grid.set_valign(Align::Start);
    results_grid.set_margin_start(4);
    results_grid.set_margin_end(4);
    results_grid.set_margin_top(4);
    results_grid.set_margin_bottom(4);
    grid_scroller.set_child(Some(&results_grid));
    results_stack.add_named(&grid_scroller, Some("grid"));

    results_stack.set_visible_child_name("list");
    body.append(&results_stack);

    // Footer buttons
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_halign(Align::End);
    let close_btn = Button::with_label("Close");
    let w_close = win.clone();
    close_btn.connect_clicked(move |_| w_close.close());
    footer.append(&close_btn);
    body.append(&footer);

    // Shared mutable state
    let active_cancel: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let search_gen: Rc<RefCell<u64>> = Rc::new(RefCell::new(0));
    let ref_image: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let last_results: Rc<RefCell<Vec<SearchResult>>> = Rc::new(RefCell::new(Vec::new()));
    let grid_paths: Rc<RefCell<Vec<(PathBuf, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    let suppress_auto_search: Rc<Cell<bool>> = Rc::new(Cell::new(false));

    let clear_list = {
        let list = results_list.clone();
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
        })
    };

    let clear_grid = {
        let grid = results_grid.clone();
        let gp = grid_paths.clone();
        Rc::new(move || {
            gp.borrow_mut().clear();
            while let Some(c) = grid.first_child() {
                grid.remove(&c);
            }
        })
    };

    let clear_results = {
        let cl = clear_list.clone();
        let cg = clear_grid.clone();
        let last = last_results.clone();
        Rc::new(move || {
            last.borrow_mut().clear();
            cl();
            cg();
        })
    };

    let render_list = {
        let list = results_list.clone();
        let cl = clear_list.clone();
        let root_base = root_dir.clone();
        let cbs = callbacks.clone();
        let rel_date = date_format == DateFormat::Relative;
        Rc::new(move |items: &[SearchResult]| {
            cl();
            if items.is_empty() {
                let empty = Label::new(Some("No matching files found."));
                empty.add_css_class("typer-muted");
                empty.set_margin_top(28);
                empty.set_margin_bottom(28);
                let row = ListBoxRow::new();
                row.set_selectable(false);
                row.set_activatable(false);
                row.set_child(Some(&empty));
                list.append(&row);
                return;
            }
            for item in items {
                let row = ListBoxRow::new();
                let outer = GtkBox::new(Orientation::Horizontal, 8);
                outer.set_margin_start(8);
                outer.set_margin_end(8);
                outer.set_margin_top(5);
                outer.set_margin_bottom(5);

                let is_img = !item.is_dir && is_image_path(&item.path);
                let icon_name = if item.is_dir {
                    "folder"
                } else if is_img {
                    "image-x-generic"
                } else {
                    "text-x-generic"
                };
                let icon = Image::from_icon_name(icon_name);
                let icon_sz = if is_img { 40 } else { 24 };
                icon.set_pixel_size(icon_sz);
                icon.set_size_request(40, if is_img { 40 } else { 24 });
                icon.set_valign(Align::Center);
                if is_img {
                    load_async_thumb(&icon, &item.path, 40);
                }
                outer.append(&icon);

                let col = GtkBox::new(Orientation::Vertical, 2);
                col.set_hexpand(true);

                let top = GtkBox::new(Orientation::Horizontal, 8);
                let name_lbl = Label::new(Some(&item.name));
                name_lbl.set_halign(Align::Start);
                name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                name_lbl.set_hexpand(true);
                top.append(&name_lbl);

                if !item.reasons.is_empty() {
                    let reason_txt = format!("{} · {}%", item.reasons.join(", "), item.score);
                    let badge = Label::new(Some(&reason_txt));
                    badge.add_css_class("typer-muted");
                    badge.add_css_class("typer-mono");
                    top.append(&badge);
                }
                col.append(&top);

                let rel_parent = item
                    .path
                    .parent()
                    .and_then(|p| p.strip_prefix(&root_base).ok())
                    .map(|p| {
                        let s = p.to_string_lossy().to_string();
                        if s.is_empty() {
                            ".".to_string()
                        } else {
                            s
                        }
                    })
                    .unwrap_or_else(|| {
                        item.path
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default()
                    });
                let size_str = if item.is_dir {
                    "Folder".to_string()
                } else {
                    vfs::format_bytes_with(item.size, use_si_units)
                };
                let meta_txt = if let Some((dw, dh)) = item.image_dims {
                    format!(
                        "{}  ·  {}×{}  ·  {}  ·  {}",
                        rel_parent,
                        dw,
                        dh,
                        size_str,
                        vfs::format_date_with(item.modified_secs, rel_date)
                    )
                } else {
                    format!(
                        "{}  ·  {}  ·  {}",
                        rel_parent,
                        size_str,
                        vfs::format_date_with(item.modified_secs, rel_date)
                    )
                };
                let meta_lbl = Label::new(Some(&meta_txt));
                meta_lbl.add_css_class("typer-muted");
                meta_lbl.set_halign(Align::Start);
                meta_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                col.append(&meta_lbl);

                if let Some(snip) = &item.snippet {
                    let snip_lbl = Label::new(Some(snip));
                    snip_lbl.add_css_class("typer-mono");
                    snip_lbl.add_css_class("typer-muted");
                    snip_lbl.set_halign(Align::Start);
                    snip_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    col.append(&snip_lbl);
                }

                outer.append(&col);

                let btns = GtkBox::new(Orientation::Horizontal, 4);
                btns.set_valign(Align::Center);

                let open_btn = Button::with_label("Open");
                open_btn.add_css_class("flat");
                {
                    let p = item.path.clone();
                    let is_d = item.is_dir;
                    let c = cbs.clone();
                    open_btn.connect_clicked(move |_| {
                        if is_d {
                            (c.on_reveal)(p.clone());
                        } else {
                            (c.on_open_file)(p.clone());
                        }
                    });
                }

                let reveal_btn = Button::with_label("Reveal");
                reveal_btn.add_css_class("flat");
                {
                    let p = item.path.clone();
                    let c = cbs.clone();
                    reveal_btn.connect_clicked(move |_| (c.on_reveal)(p.clone()));
                }

                let tab_btn = Button::from_icon_name("tab-new-symbolic");
                tab_btn.add_css_class("flat");
                tab_btn.set_tooltip_text(Some("Open folder in new tab"));
                {
                    let p = if item.is_dir {
                        item.path.clone()
                    } else {
                        item.path
                            .parent()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| item.path.clone())
                    };
                    let c = cbs.clone();
                    tab_btn.connect_clicked(move |_| (c.on_open_parent_new_tab)(p.clone()));
                }

                btns.append(&open_btn);
                btns.append(&reveal_btn);
                btns.append(&tab_btn);
                outer.append(&btns);

                row.set_child(Some(&outer));
                list.append(&row);
            }
        })
    };

    let render_grid = {
        let grid = results_grid.clone();
        let cg = clear_grid.clone();
        let gp = grid_paths.clone();
        let cbs = callbacks.clone();
        Rc::new(move |items: &[SearchResult]| {
            cg();
            if items.is_empty() {
                let empty = Label::new(Some("No matching files found."));
                empty.add_css_class("typer-muted");
                empty.set_margin_top(28);
                empty.set_margin_bottom(28);
                let child = FlowBoxChild::new();
                child.set_focusable(false);
                child.set_child(Some(&empty));
                grid.insert(&child, -1);
                return;
            }
            let mut paths_mut = gp.borrow_mut();
            for item in items {
                paths_mut.push((item.path.clone(), item.is_dir));

                let card = GtkBox::new(Orientation::Vertical, 4);
                card.add_css_class("typer-icon-cell");
                card.set_halign(Align::Center);
                card.set_valign(Align::Start);
                card.set_margin_start(4);
                card.set_margin_end(4);
                card.set_margin_top(6);
                card.set_margin_bottom(6);

                let is_img = !item.is_dir && is_image_path(&item.path);
                let icon_name = if item.is_dir {
                    "folder"
                } else if is_img {
                    "image-x-generic"
                } else {
                    "text-x-generic"
                };
                let thumb = Image::from_icon_name(icon_name);
                thumb.set_pixel_size(96);
                thumb.set_size_request(96, 96);
                thumb.set_halign(Align::Center);
                if is_img {
                    load_async_thumb(&thumb, &item.path, 96);
                }
                card.append(&thumb);

                let name_lbl = Label::new(Some(&item.name));
                name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                name_lbl.set_max_width_chars(16);
                name_lbl.set_justify(gtk4::Justification::Center);
                name_lbl.set_halign(Align::Center);
                name_lbl.set_tooltip_text(Some(&item.path.to_string_lossy()));
                card.append(&name_lbl);

                let sub_txt = if let Some((dw, dh)) = item.image_dims {
                    format!("{}×{} · {}%", dw, dh, item.score)
                } else if item.is_dir {
                    format!("Folder · {}%", item.score)
                } else {
                    format!(
                        "{} · {}%",
                        vfs::format_bytes_with(item.size, use_si_units),
                        item.score
                    )
                };
                let sub_lbl = Label::new(Some(&sub_txt));
                sub_lbl.add_css_class("typer-muted");
                sub_lbl.add_css_class("typer-mono");
                sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                sub_lbl.set_halign(Align::Center);
                card.append(&sub_lbl);

                let actions = GtkBox::new(Orientation::Horizontal, 2);
                actions.set_halign(Align::Center);

                let open_b = Button::from_icon_name("document-open-symbolic");
                open_b.add_css_class("flat");
                open_b.set_tooltip_text(Some("Open"));
                {
                    let p = item.path.clone();
                    let is_d = item.is_dir;
                    let c = cbs.clone();
                    open_b.connect_clicked(move |_| {
                        if is_d {
                            (c.on_reveal)(p.clone());
                        } else {
                            (c.on_open_file)(p.clone());
                        }
                    });
                }

                let reveal_b = Button::from_icon_name("folder-symbolic");
                reveal_b.add_css_class("flat");
                reveal_b.set_tooltip_text(Some("Reveal in folder"));
                {
                    let p = item.path.clone();
                    let c = cbs.clone();
                    reveal_b.connect_clicked(move |_| (c.on_reveal)(p.clone()));
                }

                let tab_b = Button::from_icon_name("tab-new-symbolic");
                tab_b.add_css_class("flat");
                tab_b.set_tooltip_text(Some("Open folder in new tab"));
                {
                    let p = if item.is_dir {
                        item.path.clone()
                    } else {
                        item.path
                            .parent()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| item.path.clone())
                    };
                    let c = cbs.clone();
                    tab_b.connect_clicked(move |_| (c.on_open_parent_new_tab)(p.clone()));
                }

                actions.append(&open_b);
                actions.append(&reveal_b);
                actions.append(&tab_b);
                card.append(&actions);

                let child = FlowBoxChild::new();
                child.set_child(Some(&card));
                grid.insert(&child, -1);
            }
        })
    };

    // Double-click / activate in visual grid opens the item
    {
        let gp = grid_paths.clone();
        let cbs = callbacks.clone();
        results_grid.connect_child_activated(move |_, child| {
            let idx = child.index();
            if idx >= 0 {
                if let Some((p, is_d)) = gp.borrow().get(idx as usize).cloned() {
                    if is_d {
                        (cbs.on_reveal)(p);
                    } else {
                        (cbs.on_open_file)(p);
                    }
                }
            }
        });
    }

    let populate_active_view = {
        let stack = results_stack.clone();
        let rl = render_list.clone();
        let rg = render_grid.clone();
        let last = last_results.clone();
        Rc::new(move || {
            let items = last.borrow();
            if stack.visible_child_name().as_deref() == Some("grid") {
                rg(&items);
            } else {
                rl(&items);
            }
        })
    };

    let populate_results = {
        let last = last_results.clone();
        let pav = populate_active_view.clone();
        Rc::new(move |items: Vec<SearchResult>| {
            *last.borrow_mut() = items;
            pav();
        })
    };

    // View mode toggle buttons
    {
        let stack = results_stack.clone();
        let pav = populate_active_view.clone();
        let last = last_results.clone();
        list_toggle.connect_toggled(move |b| {
            if b.is_active() {
                stack.set_visible_child_name("list");
                if !last.borrow().is_empty() {
                    pav();
                }
            }
        });
    }
    {
        let stack = results_stack.clone();
        let pav = populate_active_view.clone();
        let last = last_results.clone();
        grid_toggle.connect_toggled(move |b| {
            if b.is_active() {
                stack.set_visible_child_name("grid");
                if !last.borrow().is_empty() {
                    pav();
                }
            }
        });
    }

    let update_mode_ui = {
        let entry = query_entry.clone();
        let mode_ref = mode_dd.clone();
        let contents_ref = contents_check.clone();
        let status_ref = status_lbl.clone();
        Rc::new(move || {
            let mode = selected_mode(&mode_ref);
            entry.set_placeholder_text(Some(mode_placeholder(mode)));
            let show_contents = mode == SearchMode::Semantic;
            contents_ref.set_sensitive(show_contents);
            contents_ref.set_visible(mode != SearchMode::Visual);
            status_ref.set_text(mode_hint(mode));
        })
    };

    let run_search: Rc<dyn Fn()> = {
        let entry = query_entry.clone();
        let mode_ref = mode_dd.clone();
        let contents_ref = contents_check.clone();
        let hidden_ref = hidden_check.clone();
        let status_ref = status_lbl.clone();
        let stop_ref = cancel_btn.clone();
        let cancel_slot = active_cancel.clone();
        let gen_slot = search_gen.clone();
        let ref_slot = ref_image.clone();
        let pop = populate_results.clone();
        let clear = clear_results.clone();
        let root_ref = root_dir.clone();

        Rc::new(move || {
            if let Some(prev) = cancel_slot.borrow_mut().take() {
                prev.store(true, Ordering::Relaxed);
            }
            let mode = selected_mode(&mode_ref);
            let query = entry.text().trim().to_string();
            let active_ref = ref_slot.borrow().clone();

            if query.is_empty() && active_ref.is_none() && mode != SearchMode::Visual {
                stop_ref.set_sensitive(false);
                clear();
                status_ref.set_text(mode_hint(mode));
                return;
            }

            let my_gen = {
                let mut g = gen_slot.borrow_mut();
                *g += 1;
                *g
            };
            let cancel_flag = Arc::new(AtomicBool::new(false));
            *cancel_slot.borrow_mut() = Some(cancel_flag.clone());
            stop_ref.set_sensitive(true);
            status_ref.set_text(if mode == SearchMode::Visual {
                "Scanning images visually…"
            } else {
                "Searching…"
            });

            let opts = SearchOptions {
                root: root_ref.clone(),
                query,
                mode,
                include_hidden: hidden_ref.is_active(),
                include_contents: contents_ref.is_active(),
                reference_image: active_ref,
            };
            let rx = search::spawn_search(opts, cancel_flag);

            let gen_chk = gen_slot.clone();
            let stop_done = stop_ref.clone();
            let status_done = status_ref.clone();
            let cancel_done = cancel_slot.clone();
            let pop_done = pop.clone();
            glib::timeout_add_local(Duration::from_millis(60), move || {
                if *gen_chk.borrow() != my_gen {
                    return glib::ControlFlow::Break;
                }
                loop {
                    match rx.try_recv() {
                        Ok(SearchEvent::Progress { scanned, matches }) => {
                            status_done.set_text(&format!(
                                "Scanned {} items · {} match(es)…",
                                scanned, matches
                            ));
                        }
                        Ok(SearchEvent::Done {
                            scanned,
                            cancelled,
                            results,
                        }) => {
                            stop_done.set_sensitive(false);
                            cancel_done.borrow_mut().take();
                            let n = results.len();
                            pop_done(results);
                            status_done.set_text(&if cancelled {
                                format!(
                                    "Stopped after {} items · showing {} match(es)",
                                    scanned, n
                                )
                            } else {
                                format!("{} match(es) across {} items", n, scanned)
                            });
                            return glib::ControlFlow::Break;
                        }
                        Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            stop_done.set_sensitive(false);
                            cancel_done.borrow_mut().take();
                            return glib::ControlFlow::Break;
                        }
                    }
                }
            });
        })
    };

    // Helper to apply (or clear) a reference image and trigger visual search
    let set_reference_image = {
        let ref_slot = ref_image.clone();
        let bar = ref_bar.clone();
        let thumb = ref_thumb.clone();
        let lbl = ref_lbl.clone();
        let mode_ref = mode_dd.clone();
        let grid_tog = grid_toggle.clone();
        let guard = suppress_auto_search.clone();
        let ui_upd = update_mode_ui.clone();
        let r_search = run_search.clone();
        let status_ref = status_lbl.clone();
        Rc::new(move |maybe_path: Option<PathBuf>| {
            if let Some(path) = maybe_path {
                if !is_image_path(&path) {
                    status_ref.set_text(
                        "Reference file must be an image (png, jpg, webp, gif, bmp, tiff, avif).",
                    );
                    return;
                }
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image");
                lbl.set_text(&format!("Matching visually against: {}", fname));
                lbl.set_tooltip_text(Some(&path.to_string_lossy()));
                thumb.set_icon_name(Some("image-x-generic"));
                load_async_thumb(&thumb, &path, 28);
                bar.set_visible(true);
                *ref_slot.borrow_mut() = Some(path);

                guard.set(true);
                if selected_mode(&mode_ref) == SearchMode::ExactName {
                    mode_ref.set_selected(1); // switch to Visual
                } else if selected_mode(&mode_ref) == SearchMode::Semantic {
                    mode_ref.set_selected(1); // focus Visual similarity view
                }
                grid_tog.set_active(true);
                guard.set(false);
                ui_upd();
                r_search();
            } else {
                *ref_slot.borrow_mut() = None;
                bar.set_visible(false);
                lbl.set_text("");
                thumb.set_icon_name(Some("image-x-generic"));
                r_search();
            }
        })
    };

    // Reference image picker button (native GTK4 FileDialog)
    {
        let w_parent = win.clone();
        let set_ref = set_reference_image.clone();
        ref_btn.connect_clicked(move |_| {
            let dialog = FileDialog::builder()
                .title("Select Reference Image")
                .modal(true)
                .build();

            let img_filter = FileFilter::new();
            img_filter.set_name(Some("Images"));
            img_filter.add_mime_type("image/*");
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&img_filter);
            dialog.set_filters(Some(&filters));
            dialog.set_default_filter(Some(&img_filter));

            let set_cb = set_ref.clone();
            dialog.open(Some(&w_parent), None::<&gio::Cancellable>, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        set_cb(Some(path));
                    }
                }
            });
        });
    }

    // Clear reference image button
    {
        let set_ref = set_reference_image.clone();
        ref_clear_btn.connect_clicked(move |_| set_ref(None));
    }

    // Drag-and-drop an image anywhere on the dialog body to use it as reference
    {
        let drop_target = DropTarget::new(gio::File::static_type(), gdk4::DragAction::COPY);
        drop_target.set_types(&[gdk4::FileList::static_type(), gio::File::static_type()]);
        let set_ref = set_reference_image.clone();
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(list) = value.get::<gdk4::FileList>() {
                if let Some(first) = list.files().into_iter().next() {
                    if let Some(path) = first.path() {
                        set_ref(Some(path));
                        return true;
                    }
                }
                return false;
            }
            if let Ok(file) = value.get::<gio::File>() {
                if let Some(path) = file.path() {
                    set_ref(Some(path));
                    return true;
                }
            }
            false
        });
        body.add_controller(drop_target);
    }

    {
        let r = run_search.clone();
        search_btn.connect_clicked(move |_| r());
    }
    {
        let r = run_search.clone();
        query_entry.connect_activate(move |_| r());
    }
    {
        let r = run_search.clone();
        let ui_upd = update_mode_ui.clone();
        let grid_tog = grid_toggle.clone();
        let guard = suppress_auto_search.clone();
        mode_dd.connect_selected_notify(move |dd| {
            if guard.get() {
                return;
            }
            ui_upd();
            if selected_mode(dd) == SearchMode::Visual {
                grid_tog.set_active(true);
            }
            r();
        });
    }
    {
        let r = run_search.clone();
        contents_check.connect_toggled(move |_| r());
    }
    {
        let r = run_search.clone();
        hidden_check.connect_toggled(move |_| r());
    }
    {
        let c = active_cancel.clone();
        cancel_btn.connect_clicked(move |b| {
            if let Some(flag) = c.borrow().as_ref() {
                flag.store(true, Ordering::Relaxed);
            }
            b.set_sensitive(false);
        });
    }
    {
        let c = active_cancel;
        win.connect_close_request(move |_| {
            if let Some(flag) = c.borrow_mut().take() {
                flag.store(true, Ordering::Relaxed);
            }
            glib::Propagation::Proceed
        });
    }

    let keys = EventControllerKey::new();
    let w_esc = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk4::Key::Escape {
            w_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);

    win.set_child(Some(&body));
    win.present();
    query_entry.grab_focus();
}
