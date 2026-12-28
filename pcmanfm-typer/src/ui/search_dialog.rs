use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, EventControllerKey,
    Image, Label, ListBox, ListBoxRow, Orientation, ScrolledWindow, SearchEntry, SelectionMode,
    Window,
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
        .default_width(720)
        .default_height(560)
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
    query_entry.set_placeholder_text(Some(
        "Try \"recent pdf\", \"big videos\", \"tax invoice\", \"rust config\"…",
    ));
    let mode_dd = DropDown::from_strings(&["Semantic", "Exact Name"]);
    mode_dd.set_selected(0);
    let search_btn = Button::with_label("Search");
    search_btn.add_css_class("suggested-action");
    let cancel_btn = Button::with_label("Stop");
    cancel_btn.set_sensitive(false);

    query_row.append(&query_entry);
    query_row.append(&mode_dd);
    query_row.append(&search_btn);
    query_row.append(&cancel_btn);
    body.append(&query_row);

    // Options row
    let opt_row = GtkBox::new(Orientation::Horizontal, 14);
    let contents_check = CheckButton::with_label("Search inside text files");
    contents_check.set_active(true);
    let hidden_check = CheckButton::with_label("Include hidden files");
    hidden_check.set_active(initial_hidden);
    let root_lbl = Label::new(Some(&format!("In: {}", root_dir.display())));
    root_lbl.add_css_class("typer-muted");
    root_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
    root_lbl.set_hexpand(true);
    root_lbl.set_halign(Align::End);

    opt_row.append(&contents_check);
    opt_row.append(&hidden_check);
    opt_row.append(&root_lbl);
    body.append(&opt_row);

    // Status line
    let status_lbl = Label::new(Some(
        "Local offline semantic search — understands synonyms, typos, recency, size, and file contents.",
    ));
    status_lbl.add_css_class("typer-muted");
    status_lbl.set_halign(Align::Start);
    body.append(&status_lbl);

    // Results list
    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    let results_list = ListBox::new();
    results_list.set_selection_mode(SelectionMode::Single);
    results_list.add_css_class("typer-listbox");
    scroller.set_child(Some(&results_list));
    body.append(&scroller);

    // Footer buttons
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_halign(Align::End);
    let close_btn = Button::with_label("Close");
    let w_close = win.clone();
    close_btn.connect_clicked(move |_| w_close.close());
    footer.append(&close_btn);
    body.append(&footer);

    let active_cancel: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let search_gen: Rc<RefCell<u64>> = Rc::new(RefCell::new(0));

    let clear_results = {
        let list = results_list.clone();
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
        })
    };

    let populate_results = {
        let list = results_list.clone();
        let clear = clear_results.clone();
        let root_base = root_dir.clone();
        let cbs = callbacks.clone();
        let rel_date = date_format == DateFormat::Relative;
        Rc::new(move |items: Vec<SearchResult>| {
            clear();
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

                let icon_name = if item.is_dir {
                    "folder"
                } else {
                    "text-x-generic"
                };
                let icon = Image::from_icon_name(icon_name);
                icon.set_pixel_size(24);
                icon.set_valign(Align::Start);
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
                let meta_txt = format!(
                    "{}  ·  {}  ·  {}",
                    rel_parent,
                    size_str,
                    vfs::format_date_with(item.modified_secs, rel_date)
                );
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

    let run_search: Rc<dyn Fn()> = {
        let entry = query_entry.clone();
        let mode_ref = mode_dd.clone();
        let contents_ref = contents_check.clone();
        let hidden_ref = hidden_check.clone();
        let status_ref = status_lbl.clone();
        let stop_ref = cancel_btn.clone();
        let cancel_slot = active_cancel.clone();
        let gen_slot = search_gen.clone();
        let pop = populate_results.clone();
        let clear = clear_results.clone();
        let root_ref = root_dir.clone();

        Rc::new(move || {
            if let Some(prev) = cancel_slot.borrow_mut().take() {
                prev.store(true, Ordering::Relaxed);
            }
            let query = entry.text().trim().to_string();
            if query.is_empty() {
                stop_ref.set_sensitive(false);
                clear();
                status_ref.set_text("Type a query to search files recursively.");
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
            status_ref.set_text("Searching…");

            let opts = SearchOptions {
                root: root_ref.clone(),
                query,
                mode: if mode_ref.selected() == 1 {
                    SearchMode::ExactName
                } else {
                    SearchMode::Semantic
                },
                include_hidden: hidden_ref.is_active(),
                include_contents: contents_ref.is_active(),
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
        mode_dd.connect_selected_notify(move |_| r());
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
