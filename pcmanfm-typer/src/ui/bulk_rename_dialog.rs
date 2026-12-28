//! Multi-file Bulk Rename dialog with live preview, collision checking,
//! find/replace, prefix/suffix (preserving extensions), and numbering.

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, Entry, EventControllerKey, Grid,
    Label, ListBox, ListBoxRow, Orientation, ScrolledWindow, SelectionMode, SpinButton, Window,
};

use crate::vfs;

fn split_stem_ext(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    match name.rfind('.') {
        Some(idx) if idx > 0 => (name[..idx].to_string(), name[idx..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

fn replace_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let low_h = haystack.to_lowercase();
    let low_n = needle.to_lowercase();
    if low_h.len() != haystack.len() || low_n.len() != needle.len() {
        // Safe fallback when Unicode case-folding changes byte length
        return haystack.replace(needle, replacement);
    }
    let mut out = String::with_capacity(haystack.len());
    let mut pos = 0usize;
    while let Some(rel) = low_h[pos..].find(&low_n) {
        let abs = pos + rel;
        out.push_str(&haystack[pos..abs]);
        out.push_str(replacement);
        pos = abs + low_n.len();
    }
    out.push_str(&haystack[pos..]);
    out
}

pub fn show_bulk_rename_dialog(
    parent: &ApplicationWindow,
    paths: Vec<PathBuf>,
    on_done: Rc<dyn Fn(Vec<(PathBuf, PathBuf)>, Option<String>)>,
) {
    if paths.len() < 2 {
        return;
    }

    let win = Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(format!("Bulk Rename — {} items", paths.len()))
        .default_width(580)
        .default_height(480)
        .build();
    win.add_css_class("typer-window");

    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(14);
    body.set_margin_end(14);
    body.set_margin_top(14);
    body.set_margin_bottom(12);

    let grid = Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(10);

    let find_entry = Entry::new();
    find_entry.set_hexpand(true);
    find_entry.set_placeholder_text(Some("Text to find"));
    let replace_entry = Entry::new();
    replace_entry.set_hexpand(true);
    replace_entry.set_placeholder_text(Some("Replace with"));
    let ci_check = CheckButton::with_label("Case-insensitive");

    let prefix_entry = Entry::new();
    prefix_entry.set_hexpand(true);
    prefix_entry.set_placeholder_text(Some("Add before name"));
    let suffix_entry = Entry::new();
    suffix_entry.set_hexpand(true);
    suffix_entry.set_placeholder_text(Some("Add before extension"));

    let num_check = CheckButton::with_label("Number sequence (overrides base name if set)");
    let base_entry = Entry::new();
    base_entry.set_hexpand(true);
    base_entry.set_placeholder_text(Some("Base name (optional, e.g. photo_)"));
    let start_spin = SpinButton::with_range(0.0, 99999.0, 1.0);
    start_spin.set_value(1.0);
    let pad_spin = SpinButton::with_range(1.0, 6.0, 1.0);
    pad_spin.set_value(2.0);

    let lbl = |text: &str| {
        let l = Label::new(Some(text));
        l.set_halign(Align::Start);
        l.add_css_class("typer-muted");
        l
    };

    grid.attach(&lbl("Find:"), 0, 0, 1, 1);
    grid.attach(&find_entry, 1, 0, 1, 1);
    grid.attach(&lbl("Replace:"), 2, 0, 1, 1);
    grid.attach(&replace_entry, 3, 0, 1, 1);
    grid.attach(&ci_check, 1, 1, 3, 1);

    grid.attach(&lbl("Prefix:"), 0, 2, 1, 1);
    grid.attach(&prefix_entry, 1, 2, 1, 1);
    grid.attach(&lbl("Suffix:"), 2, 2, 1, 1);
    grid.attach(&suffix_entry, 3, 2, 1, 1);

    grid.attach(&num_check, 0, 3, 4, 1);
    grid.attach(&lbl("Base:"), 0, 4, 1, 1);
    grid.attach(&base_entry, 1, 4, 1, 1);
    let num_opts = GtkBox::new(Orientation::Horizontal, 6);
    num_opts.append(&lbl("Start:"));
    num_opts.append(&start_spin);
    num_opts.append(&lbl("Pad:"));
    num_opts.append(&pad_spin);
    grid.attach(&num_opts, 2, 4, 2, 1);

    body.append(&grid);

    let warn_lbl = Label::new(Some(""));
    warn_lbl.add_css_class("typer-muted");
    warn_lbl.set_halign(Align::Start);
    body.append(&warn_lbl);

    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    let preview_list = ListBox::new();
    preview_list.set_selection_mode(SelectionMode::None);
    preview_list.add_css_class("typer-listbox");
    scroller.set_child(Some(&preview_list));
    body.append(&scroller);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    let cancel_btn = Button::with_label("Cancel");
    let w_cancel = win.clone();
    cancel_btn.connect_clicked(move |_| w_cancel.close());
    let apply_btn = Button::with_label("Rename All");
    apply_btn.add_css_class("suggested-action");
    btn_row.append(&cancel_btn);
    btn_row.append(&apply_btn);
    body.append(&btn_row);

    let compute_names: Rc<dyn Fn() -> (Vec<String>, Option<String>)> = {
        let p = paths.clone();
        let f = find_entry.clone();
        let r = replace_entry.clone();
        let ci = ci_check.clone();
        let pre = prefix_entry.clone();
        let suf = suffix_entry.clone();
        let nc = num_check.clone();
        let bs = base_entry.clone();
        let ss = start_spin.clone();
        let ps = pad_spin.clone();
        Rc::new(move || {
            let find = f.text().to_string();
            let repl = r.text().to_string();
            let case_i = ci.is_active();
            let prefix = pre.text().to_string();
            let suffix = suf.text().to_string();
            let use_num = nc.is_active();
            let base = bs.text().to_string();
            let start = ss.value().round() as usize;
            let pad = ps.value().round().clamp(1.0, 6.0) as usize;

            let mut out = Vec::with_capacity(p.len());
            let mut seen = HashSet::new();
            let mut err: Option<String> = None;

            for (i, path) in p.iter().enumerate() {
                let orig = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let (mut stem_part, ext_part) = split_stem_ext(&orig, path.is_dir());

                if !find.is_empty() {
                    stem_part = if case_i {
                        replace_ci(&stem_part, &find, &repl)
                    } else {
                        stem_part.replace(&find, &repl)
                    };
                }
                if use_num {
                    let num = format!("{:0width$}", start + i, width = pad);
                    if !base.is_empty() {
                        stem_part = format!("{}{}", base, num);
                    } else {
                        stem_part = format!("{}{}", stem_part, num);
                    }
                }
                let next_name = format!("{}{}{}{}", prefix, stem_part, suffix, ext_part);
                if next_name.trim().is_empty() {
                    err = Some("One or more resulting filenames are empty.".into());
                } else if next_name.contains('/') {
                    err = Some("Filenames cannot contain '/'.".into());
                } else if !seen.insert(next_name.clone()) {
                    err = Some(format!("Duplicate name conflict: \"{}\"", next_name));
                }
                out.push(next_name);
            }
            (out, err)
        })
    };

    let refresh_preview: Rc<dyn Fn()> = {
        let p = paths.clone();
        let list = preview_list.clone();
        let compute = compute_names.clone();
        let warn = warn_lbl.clone();
        let apply = apply_btn.clone();
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let (next_names, err) = compute();
            if let Some(msg) = &err {
                warn.set_text(msg);
                apply.set_sensitive(false);
            } else {
                warn.set_text("");
                apply.set_sensitive(true);
            }
            for (path, new_name) in p.iter().zip(next_names.iter()) {
                let old_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let row_box = GtkBox::new(Orientation::Horizontal, 8);
                row_box.set_margin_start(8);
                row_box.set_margin_end(8);
                row_box.set_margin_top(3);
                row_box.set_margin_bottom(3);

                let old_lbl = Label::new(Some(&old_name));
                old_lbl.add_css_class("typer-muted");
                old_lbl.set_hexpand(true);
                old_lbl.set_halign(Align::Start);
                old_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                let arrow = Label::new(Some("→"));
                arrow.add_css_class("typer-muted");

                let new_lbl = Label::new(Some(new_name));
                new_lbl.add_css_class("typer-mono");
                new_lbl.set_hexpand(true);
                new_lbl.set_halign(Align::Start);
                new_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                row_box.append(&old_lbl);
                row_box.append(&arrow);
                row_box.append(&new_lbl);

                let row = ListBoxRow::new();
                row.set_child(Some(&row_box));
                list.append(&row);
            }
        })
    };

    refresh_preview();

    for entry in [&find_entry, &replace_entry, &prefix_entry, &suffix_entry, &base_entry] {
        let rf = refresh_preview.clone();
        entry.connect_changed(move |_| rf());
    }
    for chk in [&ci_check, &num_check] {
        let rf = refresh_preview.clone();
        chk.connect_toggled(move |_| rf());
    }
    for spin in [&start_spin, &pad_spin] {
        let rf = refresh_preview.clone();
        spin.connect_value_changed(move |_| rf());
    }

    let w_apply = win.clone();
    let p_apply = paths;
    apply_btn.connect_clicked(move |_| {
        let (next_names, err) = compute_names();
        if err.is_some() {
            return;
        }
        let mut renamed = Vec::new();
        let mut first_err: Option<String> = None;
        for (src, new_name) in p_apply.iter().zip(next_names.iter()) {
            let old_name = src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if &old_name == new_name {
                continue;
            }
            match vfs::rename_path(src, new_name) {
                Ok(dst) => renamed.push((src.clone(), dst)),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e.to_string());
                    }
                }
            }
        }
        w_apply.close();
        on_done(renamed, first_err);
    });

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
    find_entry.grab_focus();
}
