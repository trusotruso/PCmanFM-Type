//! Rust translation of upstream `lxde/pcmanfm` `src/volume-manager.c`
//! using `gio::VolumeMonitor` to enumerate real mounted drives and removable media.

use std::path::PathBuf;

use gio::prelude::*;
use gio::VolumeMonitor;

#[derive(Debug, Clone)]
pub struct MountedVolume {
    pub name: String,
    pub root_path: PathBuf,
}

/// Lists real mounted volumes/drives via GVFS / `gio::VolumeMonitor`.
pub fn list_mounted_volumes() -> Vec<MountedVolume> {
    let monitor = VolumeMonitor::get();
    let mut out = Vec::new();
    for m in monitor.mounts() {
        let name = m.name().to_string();
        if let Some(path) = m.root().path() {
            out.push(MountedVolume {
                name,
                root_path: path,
            });
        }
    }
    out
}
