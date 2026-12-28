//! Real XDG recent files (`~/.local/share/recently-used.xbel`) and
//! persistent recent directories tracker for the Home / Favorites screen.

use std::fs;
use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;

use crate::vfs::{self, FileEntry};

pub const HOME_SENTINEL: &str = "typer://home";
const MAX_RECENT_DIRS: usize = 16;
const MAX_RECENT_FILES: usize = 18;

fn recent_dirs_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("pcmanfm-typer").join("recent-dirs.txt"))
}

pub fn is_home_sentinel(path: &Path) -> bool {
    path.as_os_str() == HOME_SENTINEL
}

/// Loads recently visited directories, newest first.
/// Seeds with real XDG user directories and recent file parents when empty.
pub fn load_recent_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(store) = recent_dirs_path() {
        if let Ok(raw) = fs::read_to_string(&store) {
            for line in raw.lines() {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let p = PathBuf::from(t);
                if p.is_dir() && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }

    if out.is_empty() {
        // Seed from real recently-used file parents first
        for f in load_recent_files(12) {
            if let Some(parent) = f.path.parent() {
                let pb = parent.to_path_buf();
                if pb.is_dir() && !out.contains(&pb) {
                    out.push(pb);
                }
            }
        }
        for candidate in [
            dirs::download_dir(),
            dirs::document_dir(),
            dirs::picture_dir(),
            dirs::desktop_dir(),
        ]
        .into_iter()
        .flatten()
        {
            if candidate.is_dir() && !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }

    out.truncate(MAX_RECENT_DIRS);
    out
}

/// Records a visited directory at the front of the persistent recent-dirs list.
pub fn record_recent_dir(dir: &Path) {
    if is_home_sentinel(dir) || !dir.is_dir() {
        return;
    }
    if let Ok(trash_dir) = vfs::trash_files_dir() {
        if dir.starts_with(&trash_dir) {
            return;
        }
    }
    let Some(store) = recent_dirs_path() else {
        return;
    };

    let mut list: Vec<PathBuf> = vec![dir.to_path_buf()];
    if let Ok(raw) = fs::read_to_string(&store) {
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            let p = PathBuf::from(t);
            if p != dir && !list.contains(&p) {
                list.push(p);
            }
        }
    }
    list.truncate(MAX_RECENT_DIRS);

    if let Some(parent) = store.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let body = list
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let _ = fs::write(&store, format!("{}\n", body));
}

pub fn clear_recent_dirs() {
    if let Some(store) = recent_dirs_path() {
        let _ = fs::remove_file(store);
    }
}

/// Reads real XDG recently-used files from `~/.local/share/recently-used.xbel`,
/// sorted most-recent first and filtered to existing local files.
pub fn load_recent_files(limit: usize) -> Vec<FileEntry> {
    let cap = limit.min(MAX_RECENT_FILES);
    let Some(data_dir) = dirs::data_dir() else {
        return Vec::new();
    };
    let xbel_path = data_dir.join("recently-used.xbel");
    let Ok(xml) = fs::read_to_string(&xbel_path) else {
        return Vec::new();
    };

    let mut parsed: Vec<(String, PathBuf)> = Vec::new();
    let mut cursor = xml.as_str();
    while let Some(start) = cursor.find("<bookmark ") {
        let after_tag = &cursor[start..];
        let Some(end_gt) = after_tag.find('>') else {
            break;
        };
        let attrs = &after_tag[..end_gt];
        cursor = &after_tag[end_gt + 1..];

        let Some(href) = extract_xml_attr(attrs, "href") else {
            continue;
        };
        let Some(encoded_path) = href.strip_prefix("file://") else {
            continue;
        };
        let Ok(decoded) = percent_decode_str(encoded_path).decode_utf8() else {
            continue;
        };
        let path = PathBuf::from(decoded.to_string());
        if !path.is_file() {
            continue;
        }
        let modified = extract_xml_attr(attrs, "modified")
            .or_else(|| extract_xml_attr(attrs, "visited"))
            .unwrap_or_default();
        parsed.push((modified, path));
    }

    // ISO-8601 timestamps sort lexicographically newest-first when reversed
    parsed.sort_by(|a, b| b.0.cmp(&a.0));

    let mut seen = Vec::new();
    let mut entries = Vec::new();
    for (_, path) in parsed {
        if seen.contains(&path) {
            continue;
        }
        if let Ok(entry) = FileEntry::from_path(&path) {
            seen.push(path);
            entries.push(entry);
            if entries.len() >= cap {
                break;
            }
        }
    }
    entries
}

fn extract_xml_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=\"", attr);
    let idx = tag.find(&needle)?;
    let rest = &tag[idx + needle.len()..];
    let end = rest.find('"')?;
    Some(
        rest[..end]
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'"),
    )
}
