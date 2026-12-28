//! Rust translation of upstream `lxde/pcmanfm` `src/volume-manager.c`
//! using `gio::VolumeMonitor` to enumerate real mounted drives and removable media.

use std::path::{Path, PathBuf};

use gio::prelude::*;
use gio::{MountOperation, MountUnmountFlags, MountMountFlags, VolumeMonitor};

use crate::vfs;

#[derive(Debug, Clone)]
pub struct MountedVolume {
    pub name: String,
    pub root_path: PathBuf,
    pub can_unmount: bool,
    pub used_percent: Option<u8>,
    pub usage_tooltip: Option<String>,
}

/// Queries `(used_bytes, total_bytes, used_percent)` for a local or mounted path via GIO.
pub fn query_storage_usage(path: &Path) -> Option<(u64, u64, u8)> {
    let info = gio::File::for_path(path)
        .query_filesystem_info("filesystem::free,filesystem::size", gio::Cancellable::NONE)
        .ok()?;
    if !info.has_attribute("filesystem::free") || !info.has_attribute("filesystem::size") {
        return None;
    }
    let total = info.attribute_uint64("filesystem::size");
    if total == 0 {
        return None;
    }
    let free = info.attribute_uint64("filesystem::free").min(total);
    let used = total.saturating_sub(free);
    let pct = ((used as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0) as u8;
    Some((used, total, pct))
}

fn is_remote_uri(uri: &str) -> bool {
    let low = uri.to_lowercase();
    low.starts_with("sftp://")
        || low.starts_with("smb://")
        || low.starts_with("ftp://")
        || low.starts_with("ftps://")
        || low.starts_with("dav://")
        || low.starts_with("davs://")
        || low.starts_with("mtp://")
}

/// Lists real mounted volumes/drives via GVFS / `gio::VolumeMonitor`.
pub fn list_mounted_volumes() -> Vec<MountedVolume> {
    let monitor = VolumeMonitor::get();
    let mut out = Vec::new();
    for m in monitor.mounts() {
        let name = m.name().to_string();
        let can_unmount = m.can_unmount();
        let root = m.root();
        let remote = is_remote_uri(&root.uri());
        if let Some(path) = root.path() {
            let (used_percent, usage_tooltip) = if !remote {
                query_storage_usage(&path)
                    .map(|(used, total, pct)| {
                        (
                            Some(pct),
                            Some(format!(
                                "{} / {} used ({}%)",
                                vfs::format_bytes(used),
                                vfs::format_bytes(total),
                                pct
                            )),
                        )
                    })
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };
            out.push(MountedVolume {
                name,
                root_path: path,
                can_unmount,
                used_percent,
                usage_tooltip,
            });
        }
    }
    out
}

/// Asynchronously unmounts a mounted volume identified by its root path.
pub fn unmount_volume_by_path<F>(root_path: &Path, on_done: F)
where
    F: FnOnce(Result<(), String>) + 'static,
{
    let monitor = VolumeMonitor::get();
    let target = monitor
        .mounts()
        .into_iter()
        .find(|m| m.root().path().as_deref() == Some(root_path));
    let Some(mount) = target else {
        on_done(Err("Volume is no longer mounted".to_string()));
        return;
    };
    mount.unmount_with_operation(
        MountUnmountFlags::NONE,
        MountOperation::NONE,
        gio::Cancellable::NONE,
        move |res| on_done(res.map_err(|e| e.to_string())),
    );
}

/// Attempts to mount an unmounted `gio::Volume` (used by `mount_on_startup` / `mount_removable`).
pub fn mount_volume<F>(volume: &gio::Volume, on_done: F)
where
    F: FnOnce(Result<PathBuf, String>) + 'static,
{
    let vol_clone = volume.clone();
    volume.mount(
        MountMountFlags::NONE,
        MountOperation::NONE,
        gio::Cancellable::NONE,
        move |res| match res {
            Ok(()) => {
                if let Some(path) = vol_clone.get_mount().and_then(|m| m.root().path()) {
                    on_done(Ok(path));
                } else {
                    on_done(Err("Mounted volume has no local path".to_string()));
                }
            }
            Err(e) => on_done(Err(e.to_string())),
        },
    );
}

/// Mounts all currently unmounted automountable volumes on startup.
pub fn mount_unmounted_volumes<F>(on_mounted: F)
where
    F: Fn(String, PathBuf) + Clone + 'static,
{
    let monitor = VolumeMonitor::get();
    for vol in monitor.volumes() {
        if vol.get_mount().is_some() || !vol.can_mount() || !vol.should_automount() {
            continue;
        }
        let name = vol.name().to_string();
        let cb = on_mounted.clone();
        mount_volume(&vol, move |res| {
            if let Ok(path) = res {
                cb(name, path);
            }
        });
    }
}
