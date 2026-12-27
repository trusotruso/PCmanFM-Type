use crate::vfs::FileEntry;

/// Maps entries to non-symbolic FreeDesktop Icon Naming Spec names so the user's
/// system icon theme renders full-color folder and file icons like PCManFM.
pub fn icon_name_for(entry: &FileEntry) -> &'static str {
    if entry.is_dir {
        return "folder";
    }
    if entry.is_image() {
        return "image-x-generic";
    }
    let ext = entry
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "rs" | "blood" | "c" | "h" | "cpp" | "py" | "js" | "ts" | "tsx" | "go" | "sh" | "json" => {
            "text-x-script"
        }
        "md" | "txt" | "log" | "csv" | "ini" | "conf" | "cfg" | "toml" | "yaml" | "yml" => {
            "text-x-generic"
        }
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => "audio-x-generic",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "video-x-generic",
        "zip" | "tar" | "gz" | "xz" | "bz2" | "7z" | "zst" => "package-x-generic",
        "pdf" => "application-pdf",
        _ => "text-x-generic",
    }
}

pub fn device_icon_name(device_type: &str) -> &'static str {
    match device_type {
        "laptop" | "desktop" => "computer",
        "tablet" => "tablet",
        "tv" => "video-display",
        _ => "phone",
    }
}
