//! Translated from libfm / PCManFM GTK bookmarks handling (`~/.config/gtk-3.0/bookmarks`).

use std::fs;
use std::path::{Path, PathBuf};

use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};

use crate::error::{Result, TypeRError};

const BOOKMARK_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}');

#[derive(Debug, Clone)]
pub struct Bookmark {
    pub label: String,
    pub path: PathBuf,
}

pub fn bookmarks_file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("gtk-3.0").join("bookmarks"))
}

pub fn load_gtk_bookmarks() -> Vec<Bookmark> {
    let Some(path) = bookmarks_file() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, ' ');
        let Some(uri) = parts.next() else { continue };
        let Some(raw_path) = uri.strip_prefix("file://") else {
            continue;
        };
        let decoded = percent_decode_str(raw_path)
            .decode_utf8_lossy()
            .to_string();
        let pb = PathBuf::from(&decoded);
        let label = parts
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| pb.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| decoded.clone());

        if pb.exists() {
            out.push(Bookmark { label, path: pb });
        }
    }
    out
}

/// Appends a `file://` entry to `~/.config/gtk-3.0/bookmarks` if not already present.
/// Returns `Ok(true)` when added, `Ok(false)` if already bookmarked.
pub fn add_bookmark(path: &Path) -> Result<bool> {
    let Some(file_path) = bookmarks_file() else {
        return Ok(false);
    };
    if load_gtk_bookmarks().iter().any(|b| b.path == path) {
        return Ok(false);
    }
    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).map_err(|e| TypeRError::io(parent, e))?;
    }
    let mut existing = fs::read_to_string(&file_path).unwrap_or_default();
    if !existing.is_empty() && !existing.ends_with('\n') {
        existing.push('\n');
    }
    let raw = path.to_string_lossy();
    let encoded = utf8_percent_encode(&raw, BOOKMARK_ENCODE_SET).to_string();
    let label = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "/".to_string());
    existing.push_str(&format!("file://{} {}\n", encoded, label));
    fs::write(&file_path, existing).map_err(|e| TypeRError::io(&file_path, e))?;
    Ok(true)
}

/// Removes any `file://` entry matching `path` from `~/.config/gtk-3.0/bookmarks`.
/// Returns `Ok(true)` when at least one entry was removed, `Ok(false)` otherwise.
pub fn remove_bookmark(path: &Path) -> Result<bool> {
    let Some(file_path) = bookmarks_file() else {
        return Ok(false);
    };
    if !file_path.exists() {
        return Ok(false);
    }
    let raw = fs::read_to_string(&file_path).map_err(|e| TypeRError::io(&file_path, e))?;
    let mut kept = Vec::new();
    let mut removed = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            kept.push(line);
            continue;
        }
        let uri = trimmed.splitn(2, ' ').next().unwrap_or("");
        if let Some(raw_path) = uri.strip_prefix("file://") {
            let decoded = percent_decode_str(raw_path)
                .decode_utf8_lossy()
                .to_string();
            if Path::new(&decoded) == path {
                removed = true;
                continue;
            }
        }
        kept.push(line);
    }

    if !removed {
        return Ok(false);
    }

    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    fs::write(&file_path, out).map_err(|e| TypeRError::io(&file_path, e))?;
    Ok(true)
}

