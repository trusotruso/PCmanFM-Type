//! Background chunked file copy/move worker with delayed progress dialog,
//! cancellation, and interactive conflict resolution (Overwrite / Skip / Keep Both).

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, CheckButton, Label, Orientation, ProgressBar,
    Window,
};

use crate::error::{Result, TypeRError};
use crate::vfs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictAction {
    Overwrite,
    Skip,
    KeepBoth,
}

#[derive(Debug, Clone)]
pub struct TransferItemResult {
    pub src: PathBuf,
    pub dst: PathBuf,
}

pub struct TransferOutcome {
    pub completed: Vec<TransferItemResult>,
    pub skipped: usize,
    pub cancelled: bool,
    pub first_error: Option<String>,
}

enum WorkerEvent {
    Progress {
        current_name: String,
        bytes_done: u64,
        bytes_total: u64,
        items_done: usize,
        items_total: usize,
    },
    Conflict {
        name: String,
        dst: PathBuf,
        reply: mpsc::Sender<(ConflictAction, bool)>,
    },
    Done(TransferOutcome),
}

const CHUNK_SIZE: usize = 64 * 1024;

pub fn start_transfer(
    parent: &ApplicationWindow,
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    is_copy: bool,
    use_si_units: bool,
    on_done: Rc<dyn Fn(TransferOutcome)>,
) {
    if sources.is_empty() {
        return;
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<WorkerEvent>();

    let sources_w = sources;
    let dest_w = dest_dir;
    let cancel_w = cancel.clone();
    thread::spawn(move || {
        let outcome = run_transfer_worker(sources_w, dest_w, is_copy, cancel_w, &tx);
        let _ = tx.send(WorkerEvent::Done(outcome));
    });

    // Build dialog (shown only if transfer takes > 140ms so instant moves never flicker)
    let win = Window::builder()
        .transient_for(parent)
        .modal(false)
        .title(if is_copy { "Copying Files" } else { "Moving Files" })
        .default_width(440)
        .resizable(false)
        .build();
    win.add_css_class("typer-window");

    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(14);
    body.set_margin_bottom(14);

    let title_lbl = Label::new(Some(if is_copy {
        "Preparing copy…"
    } else {
        "Preparing move…"
    }));
    title_lbl.set_halign(Align::Start);
    body.append(&title_lbl);

    let file_lbl = Label::new(Some(""));
    file_lbl.add_css_class("typer-muted");
    file_lbl.set_halign(Align::Start);
    file_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    body.append(&file_lbl);

    let bar = ProgressBar::new();
    bar.set_show_text(true);
    body.append(&bar);

    // Inline conflict prompt (hidden until needed)
    let conflict_box = GtkBox::new(Orientation::Vertical, 8);
    conflict_box.set_visible(false);
    let conflict_lbl = Label::new(Some(""));
    conflict_lbl.set_wrap(true);
    conflict_lbl.set_halign(Align::Start);
    conflict_box.append(&conflict_lbl);

    let apply_all_check = CheckButton::with_label("Apply this choice to all remaining conflicts");
    conflict_box.append(&apply_all_check);

    let conflict_btns = GtkBox::new(Orientation::Horizontal, 6);
    let btn_overwrite = Button::with_label("Overwrite");
    btn_overwrite.add_css_class("destructive-action");
    let btn_skip = Button::with_label("Skip");
    let btn_keep = Button::with_label("Keep Both");
    btn_keep.add_css_class("suggested-action");
    conflict_btns.append(&btn_overwrite);
    conflict_btns.append(&btn_skip);
    conflict_btns.append(&btn_keep);
    conflict_box.append(&conflict_btns);
    body.append(&conflict_box);

    let reply_slot: Rc<std::cell::RefCell<Option<mpsc::Sender<(ConflictAction, bool)>>>> =
        Rc::new(std::cell::RefCell::new(None));

    for (btn, action) in [
        (btn_overwrite, ConflictAction::Overwrite),
        (btn_skip, ConflictAction::Skip),
        (btn_keep, ConflictAction::KeepBoth),
    ] {
        let slot = reply_slot.clone();
        let all_chk = apply_all_check.clone();
        let cbox = conflict_box.clone();
        btn.connect_clicked(move |_| {
            if let Some(sender) = slot.borrow_mut().take() {
                let _ = sender.send((action, all_chk.is_active()));
            }
            cbox.set_visible(false);
        });
    }

    let cancel_row = GtkBox::new(Orientation::Horizontal, 8);
    cancel_row.set_halign(Align::End);
    let cancel_btn = Button::with_label("Cancel");
    {
        let c = cancel.clone();
        let slot = reply_slot.clone();
        cancel_btn.connect_clicked(move |b| {
            c.store(true, Ordering::Relaxed);
            if let Some(sender) = slot.borrow_mut().take() {
                let _ = sender.send((ConflictAction::Skip, true));
            }
            b.set_sensitive(false);
        });
    }
    cancel_row.append(&cancel_btn);
    body.append(&cancel_row);

    win.set_child(Some(&body));
    let reply_poll = reply_slot.clone();
    {
        let c = cancel.clone();
        let slot = reply_slot;
        win.connect_close_request(move |_| {
            c.store(true, Ordering::Relaxed);
            if let Some(sender) = slot.borrow_mut().take() {
                let _ = sender.send((ConflictAction::Skip, true));
            }
            glib::Propagation::Proceed
        });
    }

    let shown = Rc::new(Cell::new(false));
    let started = Instant::now();
    let mut done_cb = Some(on_done);

    let win_poll = win;
    let shown_poll = shown;
    glib::timeout_add_local(Duration::from_millis(50), move || {
        if !shown_poll.get() && started.elapsed() >= Duration::from_millis(140) {
            shown_poll.set(true);
            win_poll.present();
        }
        loop {
            match rx.try_recv() {
                Ok(WorkerEvent::Progress {
                    current_name,
                    bytes_done,
                    bytes_total,
                    items_done,
                    items_total,
                }) => {
                    title_lbl.set_text(&format!(
                        "{} {} of {} item(s)",
                        if is_copy { "Copying" } else { "Moving" },
                        items_done.min(items_total),
                        items_total
                    ));
                    file_lbl.set_text(&current_name);
                    if bytes_total > 0 {
                        let frac = (bytes_done as f64 / bytes_total as f64).clamp(0.0, 1.0);
                        bar.set_fraction(frac);
                        bar.set_text(Some(&format!(
                            "{} / {} ({:.0}%)",
                            vfs::format_bytes_with(bytes_done, use_si_units),
                            vfs::format_bytes_with(bytes_total, use_si_units),
                            frac * 100.0
                        )));
                    } else {
                        bar.pulse();
                    }
                }
                Ok(WorkerEvent::Conflict { name, dst, reply }) => {
                    if !shown_poll.get() {
                        shown_poll.set(true);
                        win_poll.present();
                    }
                    conflict_lbl.set_text(&format!(
                        "\"{}\" already exists at {}.",
                        name,
                        dst.parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ));
                    apply_all_check.set_active(false);
                    *reply_poll.borrow_mut() = Some(reply);
                    conflict_box.set_visible(true);
                    return glib::ControlFlow::Continue;
                }
                Ok(WorkerEvent::Done(outcome)) => {
                    if shown_poll.get() {
                        win_poll.close();
                    }
                    if let Some(cb) = done_cb.take() {
                        cb(outcome);
                    }
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if shown_poll.get() {
                        win_poll.close();
                    }
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
}

fn measure_total_bytes(paths: &[PathBuf]) -> u64 {
    let mut total = 0u64;
    for p in paths {
        total = total.saturating_add(measure_path(p));
    }
    total
}

fn measure_path(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if meta.is_dir() {
        let mut sum = 0u64;
        if let Ok(iter) = fs::read_dir(path) {
            for ent in iter.flatten() {
                sum = sum.saturating_add(measure_path(&ent.path()));
            }
        }
        return sum;
    }
    0
}

fn run_transfer_worker(
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    is_copy: bool,
    cancel: Arc<AtomicBool>,
    tx: &mpsc::Sender<WorkerEvent>,
) -> TransferOutcome {
    let items_total = sources.len();
    let bytes_total = measure_total_bytes(&sources);
    let mut bytes_done = 0u64;
    let mut completed = Vec::new();
    let mut skipped = 0usize;
    let mut first_error: Option<String> = None;
    let mut remember_conflict: Option<ConflictAction> = None;

    for (idx, src) in sources.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return TransferOutcome {
                completed,
                skipped,
                cancelled: true,
                first_error,
            };
        }

        let name = match src.file_name() {
            Some(n) => n.to_string_lossy().to_string(),
            None => {
                if first_error.is_none() {
                    first_error = Some(format!("Invalid source path: {}", src.display()));
                }
                continue;
            }
        };

        if !is_copy && (src == dest_dir || dest_dir.starts_with(&src)) {
            if first_error.is_none() {
                first_error = Some(format!("Cannot move \"{}\" into itself.", name));
            }
            continue;
        }

        let mut target = dest_dir.join(&name);
        if target.exists() {
            if target == src && is_copy {
                target = vfs::unique_path(&dest_dir, &name);
            } else if target == src && !is_copy {
                skipped += 1;
                continue;
            } else {
                let action = if let Some(saved) = remember_conflict {
                    saved
                } else {
                    let (rtx, rrx) = mpsc::channel();
                    let _ = tx.send(WorkerEvent::Conflict {
                        name: name.clone(),
                        dst: target.clone(),
                        reply: rtx,
                    });
                    match rrx.recv() {
                        Ok((act, apply_all)) => {
                            if apply_all {
                                remember_conflict = Some(act);
                            }
                            act
                        }
                        Err(_) => {
                            return TransferOutcome {
                                completed,
                                skipped,
                                cancelled: true,
                                first_error,
                            };
                        }
                    }
                };

                match action {
                    ConflictAction::Skip => {
                        skipped += 1;
                        continue;
                    }
                    ConflictAction::KeepBoth => {
                        target = vfs::unique_path(&dest_dir, &name);
                    }
                    ConflictAction::Overwrite => {}
                }
            }
        }

        let _ = tx.send(WorkerEvent::Progress {
            current_name: name.clone(),
            bytes_done,
            bytes_total,
            items_done: idx + 1,
            items_total,
        });

        let res = if is_copy {
            copy_with_progress(
                &src,
                &target,
                &mut bytes_done,
                bytes_total,
                idx + 1,
                items_total,
                &cancel,
                tx,
            )
        } else {
            // Fast atomic same-device rename when target is a file or doesn't exist
            if (!target.exists() || target.is_file()) && fs::rename(&src, &target).is_ok() {
                bytes_done = bytes_done.saturating_add(measure_path(&target));
                Ok(())
            } else {
                let cr = copy_with_progress(
                    &src,
                    &target,
                    &mut bytes_done,
                    bytes_total,
                    idx + 1,
                    items_total,
                    &cancel,
                    tx,
                );
                if cr.is_ok() && !cancel.load(Ordering::Relaxed) {
                    vfs::remove_permanent(&src)
                } else {
                    cr
                }
            }
        };

        match res {
            Ok(()) => {
                if !cancel.load(Ordering::Relaxed) {
                    completed.push(TransferItemResult { src, dst: target });
                }
            }
            Err(e) => {
                if first_error.is_none() {
                    first_error = Some(e.to_string());
                }
            }
        }
    }

    TransferOutcome {
        completed,
        skipped,
        cancelled: cancel.load(Ordering::Relaxed),
        first_error,
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_with_progress(
    src: &Path,
    dst: &Path,
    bytes_done: &mut u64,
    bytes_total: u64,
    items_done: usize,
    items_total: usize,
    cancel: &Arc<AtomicBool>,
    tx: &mpsc::Sender<WorkerEvent>,
) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    if src.is_dir() && !src.is_symlink() {
        fs::create_dir_all(dst).map_err(|e| TypeRError::io(dst, e))?;
        for ent in fs::read_dir(src).map_err(|e| TypeRError::io(src, e))?.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let child_src = ent.path();
            let child_dst = dst.join(ent.file_name());
            copy_with_progress(
                &child_src,
                &child_dst,
                bytes_done,
                bytes_total,
                items_done,
                items_total,
                cancel,
                tx,
            )?;
        }
        return Ok(());
    }

    let current_name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut reader = File::open(src).map_err(|e| TypeRError::io(src, e))?;
    let mut writer = File::create(dst).map_err(|e| TypeRError::io(dst, e))?;
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut last_emit = Instant::now();

    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(writer);
            let _ = fs::remove_file(dst);
            return Ok(());
        }
        let n = reader.read(&mut buf).map_err(|e| TypeRError::io(src, e))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| TypeRError::io(dst, e))?;
        *bytes_done = bytes_done.saturating_add(n as u64);
        if last_emit.elapsed() >= Duration::from_millis(60) {
            last_emit = Instant::now();
            let _ = tx.send(WorkerEvent::Progress {
                current_name: current_name.clone(),
                bytes_done: *bytes_done,
                bytes_total,
                items_done,
                items_total,
            });
        }
    }
    writer.flush().map_err(|e| TypeRError::io(dst, e))?;
    Ok(())
}
