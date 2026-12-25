use crate::vfs::FileEntry;

/// Maps entries to standard FreeDesktop Icon Naming Spec names so the user's
/// system GTK icon theme (`Papirus`, `Adwaita`, `Breeze`, etc.) renders them natively.
pub fn icon_name_for(entry: &FileEntry) -> &'static str {
    if entry.is_dir {
        return "folder-symbolic";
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
        "ini" | "conf" | "cfg" | "toml" | "yaml" | "yml" => "preferences-system-symbolic",
        "md" | "txt" | "log" | "csv" => "text-x-generic",
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => "audio-x-generic",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "video-x-generic",
        "zip" | "tar" | "gz" | "xz" | "bz2" | "7z" | "zst" => "package-x-generic",
        "pdf" => "application-pdf",
        _ => "text-x-generic",
    }
}

pub fn device_icon_name(device_type: &str) -> &'static str {
    match device_type {
        "laptop" | "desktop" => "computer-symbolic",
        "tablet" => "tablet-symbolic",
        "tv" => "video-display-symbolic",
        _ => "phone-symbolic",
    }
}
