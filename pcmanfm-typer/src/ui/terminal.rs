use std::cell::RefCell;
use std::path::{Path, PathBuf};
#[cfg(not(feature = "vte-terminal"))]
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation};
#[cfg(not(feature = "vte-terminal"))]
use gtk4::{Entry, ScrolledWindow, TextView};

#[cfg(not(feature = "vte-terminal"))]
use crate::kdeconnect;
#[cfg(feature = "vte-terminal")]
use vte4::TerminalExt;

/// Embedded terminal drawer synced to the active file pane's working directory.
/// When compiled with `--features vte-terminal`, swaps in a full libvte PTY.
pub struct TerminalDrawer {
    pub root: GtkBox,
    cwd: Rc<RefCell<PathBuf>>,
    cwd_label: Label,
    #[cfg(feature = "vte-terminal")]
    vte: vte4::Terminal,
    #[cfg(not(feature = "vte-terminal"))]
    input: Entry,
}

impl TerminalDrawer {
    pub fn new(initial_cwd: PathBuf, on_close: Rc<dyn Fn()>, on_dir_changed: Rc<dyn Fn(PathBuf)>) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_height_request(185);
        root.add_css_class("typer-terminal");

        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.set_margin_start(10);
        header.set_margin_end(6);
        header.set_margin_top(4);
        header.set_margin_bottom(4);

        let title = Label::new(Some("Terminal"));
        let cwd_label = Label::new(Some(&initial_cwd.to_string_lossy()));
        cwd_label.set_halign(Align::Start);
        cwd_label.set_hexpand(true);
        cwd_label.add_css_class("typer-muted");
        cwd_label.add_css_class("typer-mono");

        let close_btn = Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("flat");
        close_btn.connect_clicked(move |_| on_close());

        header.append(&title);
        header.append(&cwd_label);
        header.append(&close_btn);
        root.append(&header);

        let cwd = Rc::new(RefCell::new(initial_cwd.clone()));

        #[cfg(feature = "vte-terminal")]
        {
            let term = vte4::Terminal::new();
            term.set_vexpand(true);
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
            term.spawn_async(
                vte4::PtyFlags::DEFAULT,
                Some(&initial_cwd.to_string_lossy()),
                &[shell.as_str()],
                &[],
                glib::SpawnFlags::DEFAULT,
                || {},
                -1,
                gio::Cancellable::NONE,
                |_| {},
            );
            root.append(&term);
            let _ = on_dir_changed;
            Self {
                root,
                cwd,
                cwd_label,
                vte: term,
            }
        }

        #[cfg(not(feature = "vte-terminal"))]
        {
            let view = TextView::new();
            view.set_editable(false);
            view.set_monospace(true);
            view.set_wrap_mode(gtk4::WrapMode::WordChar);
            view.set_margin_start(8);
            view.set_margin_end(8);
            let buffer = view.buffer();
            buffer.set_text("PCmanFM-TypeR shell ready (build with --features vte-terminal for full PTY).\n");

            let scroller = ScrolledWindow::new();
            scroller.set_vexpand(true);
            scroller.set_child(Some(&view));
            root.append(&scroller);

            let input = Entry::new();
            input.set_placeholder_text(Some("Run command (e.g. ls -la, pwd, cd .., kdeconnect-cli --list-devices)..."));
            input.set_margin_start(8);
            input.set_margin_end(8);
            input.set_margin_bottom(6);
            root.append(&input);

            let cwd_ref = cwd.clone();
            let buf_ref = buffer.clone();
            let lbl_ref = cwd_label.clone();
            let view_ref = view.clone();
            input.connect_activate(move |entry| {
                let cmd_line = entry.text().to_string();
                entry.set_text("");
                let trimmed = cmd_line.trim();
                if trimmed.is_empty() {
                    return;
                }

                let cur = cwd_ref.borrow().clone();
                append_line(&buf_ref, &format!("{}$ {}\n", cur.display(), trimmed));

                if trimmed == "clear" {
                    buf_ref.set_text("");
                    return;
                }
                let cd_arg = if trimmed == "cd" {
                    Some("")
                } else {
                    trimmed.strip_prefix("cd ").map(str::trim)
                };
                if let Some(arg) = cd_arg {
                    let next = if arg.is_empty() || arg == "~" {
                        dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
                    } else if arg.starts_with('/') {
                        PathBuf::from(arg)
                    } else {
                        cur.join(arg)
                    };
                    if let Ok(canon) = next.canonicalize() {
                        *cwd_ref.borrow_mut() = canon.clone();
                        lbl_ref.set_text(&canon.to_string_lossy());
                        on_dir_changed(canon);
                    } else {
                        append_line(&buf_ref, &format!("cd: {}: No such directory\n", arg));
                    }
                    return;
                }

                let cmd_owned = trimmed.to_string();
                let buf_done = buf_ref.clone();
                let view_done = view_ref.clone();
                kdeconnect::run_async(
                    move || {
                        Command::new("sh")
                            .arg("-c")
                            .arg(&cmd_owned)
                            .current_dir(&cur)
                            .output()
                    },
                    move |output| {
                        match output {
                            Ok(out) => {
                                let stdout = String::from_utf8_lossy(&out.stdout);
                                let stderr = String::from_utf8_lossy(&out.stderr);
                                if !stdout.is_empty() {
                                    append_line(&buf_done, &stdout);
                                }
                                if !stderr.is_empty() {
                                    append_line(&buf_done, &stderr);
                                }
                            }
                            Err(e) => append_line(&buf_done, &format!("error: {}\n", e)),
                        }
                        let mut end = buf_done.end_iter();
                        view_done.scroll_to_iter(&mut end, 0.0, false, 0.0, 1.0);
                    },
                );
            });

            Self {
                root,
                cwd,
                cwd_label,
                input,
            }
        }
    }

    pub fn set_cwd(&self, path: &Path) {
        *self.cwd.borrow_mut() = path.to_path_buf();
        self.cwd_label.set_text(&path.to_string_lossy());
    }

    #[cfg(not(feature = "vte-terminal"))]
    pub fn focus_input(&self) {
        self.input.grab_focus();
    }

    #[cfg(feature = "vte-terminal")]
    pub fn apply_theme(&self, fg: Option<&gdk4::RGBA>, bg: Option<&gdk4::RGBA>) {
        self.vte.set_colors(fg, bg, &[]);
    }

    #[cfg(not(feature = "vte-terminal"))]
    pub fn apply_theme(&self, _fg: Option<&gdk4::RGBA>, _bg: Option<&gdk4::RGBA>) {}
}

#[cfg(not(feature = "vte-terminal"))]
fn append_line(buf: &gtk4::TextBuffer, text: &str) {
    let mut end = buf.end_iter();
    buf.insert(&mut end, text);
}
