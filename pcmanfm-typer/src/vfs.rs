use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local};
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};

use crate::error::{Result, TypeRError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Name,
    Size,
    Modified,
    Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub hidden: bool,
    pub size: u64,
    pub mode: u32,
    pub modified_secs: i64,
    pub mime_label: String,
    pub trash_origin: Option<PathBuf>,
}

impl FileEntry {
    pub fn from_path(path: &Path) -> Result<Self> {
        let meta = fs::symlink_metadata(path).map_err(|e| TypeRError::io(path, e))?;
        let file_type = meta.file_type();
        let is_symlink = file_type.is_symlink();
        let is_dir = if is_symlink {
            fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
        } else {
            meta.is_dir()
        };

        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let hidden = name.starts_with('.');
        let mode = meta.permissions().mode();
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let mime_label = if is_dir {
            "Folder".to_string()
        } else if name.ends_with(".rs") {
            "Rust source".to_string()
        } else if name.ends_with(".blood") {
            "Blood source".to_string()
        } else {
            mime_guess::from_path(path)
                .first()
                .map(|m| m.essence_str().to_string())
                .unwrap_or_else(|| "File".to_string())
        };

        Ok(Self {
            name,
            path: path.to_path_buf(),
            is_dir,
            is_symlink,
            hidden,
            size: meta.len(),
            mode,
            modified_secs,
            mime_label,
            trash_origin: None,
        })
    }

    pub fn is_image(&self) -> bool {
        !self.is_dir
            && matches!(
                self.path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_lowercase())
                    .as_deref(),
                Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "avif")
            )
    }
}

pub fn list_dir(
    dir: &Path,
    show_hidden: bool,
    filter_text: &str,
    sort_field: SortField,
    sort_dir: SortDir,
    dirs_first: bool,
) -> Result<Vec<FileEntry>> {
    if !dir.exists() {
        return Err(TypeRError::NotFound(dir.to_path_buf()));
    }

    let needle = filter_text.trim().to_lowercase();
    let mut out = Vec::new();
    let iter = fs::read_dir(dir).map_err(|e| TypeRError::io(dir, e))?;

    for item in iter.flatten() {
        let path = item.path();
        let Ok(entry) = FileEntry::from_path(&path) else {
            continue;
        };
        if !show_hidden && entry.hidden {
            continue;
        }
        if !needle.is_empty() && !entry.name.to_lowercase().contains(&needle) {
            continue;
        }
        out.push(entry);
    }

    sort_entries(&mut out, sort_field, sort_dir, dirs_first);
    Ok(out)
}

pub fn sort_entries(
    entries: &mut [FileEntry],
    field: SortField,
    dir: SortDir,
    dirs_first: bool,
) {
    entries.sort_by(|a, b| {
        if dirs_first && a.is_dir != b.is_dir {
            return if a.is_dir {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }

        let ord = match field {
            SortField::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortField::Size => a.size.cmp(&b.size),
            SortField::Modified => a.modified_secs.cmp(&b.modified_secs),
            SortField::Type => a
                .mime_label
                .to_lowercase()
                .cmp(&b.mime_label.to_lowercase())
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        };

        if dir == SortDir::Asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

pub fn compute_folder_stats(dir: &Path) -> (usize, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    if let Ok(iter) = fs::read_dir(dir) {
        for item in iter.flatten() {
            count += 1;
            if let Ok(meta) = item.metadata() {
                if meta.is_file() {
                    bytes = bytes.saturating_add(meta.len());
                }
            }
        }
    }
    (count, bytes)
}

pub fn create_dir(parent: &Path, name: &str) -> Result<PathBuf> {
    validate_name(name)?;
    let target = unique_path(parent, name);
    fs::create_dir(&target).map_err(|e| TypeRError::io(&target, e))?;
    Ok(target)
}

pub fn create_file(parent: &Path, name: &str, content: &str) -> Result<PathBuf> {
    validate_name(name)?;
    let target = unique_path(parent, name);
    fs::write(&target, content).map_err(|e| TypeRError::io(&target, e))?;
    Ok(target)
}

pub fn rename_path(old_path: &Path, new_name: &str) -> Result<PathBuf> {
    validate_name(new_name)?;
    let parent = old_path
        .parent()
        .ok_or_else(|| TypeRError::ProtectedPath(old_path.to_path_buf()))?;
    let target = parent.join(new_name);
    if target == old_path {
        return Ok(target);
    }
    if target.exists() {
        return Err(TypeRError::AlreadyExists(target));
    }
    fs::rename(old_path, &target).map_err(|e| TypeRError::io(&target, e))?;
    Ok(target)
}

pub fn copy_recursive(src: &Path, dst_dir: &Path) -> Result<PathBuf> {
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| TypeRError::InvalidName(src.to_string_lossy().to_string()))?;
    let target = unique_path(dst_dir, &name);
    copy_into(src, &target)?;
    Ok(target)
}

fn copy_into(src: &Path, dst: &Path) -> Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| TypeRError::io(dst, e))?;
        for entry in fs::read_dir(src).map_err(|e| TypeRError::io(src, e))?.flatten() {
            let child_src = entry.path();
            let child_dst = dst.join(entry.file_name());
            copy_into(&child_src, &child_dst)?;
        }
    } else {
        fs::copy(src, dst).map_err(|e| TypeRError::io(dst, e))?;
    }
    Ok(())
}

pub fn move_path(src: &Path, dst_dir: &Path) -> Result<PathBuf> {
    if src == dst_dir || dst_dir.starts_with(src) {
        return Err(TypeRError::ProtectedPath(src.to_path_buf()));
    }
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| TypeRError::InvalidName(src.to_string_lossy().to_string()))?;
    let target = unique_path(dst_dir, &name);
    if fs::rename(src, &target).is_ok() {
        return Ok(target);
    }
    // Cross-device move fallback
    copy_into(src, &target)?;
    remove_permanent(src)?;
    Ok(target)
}

pub fn remove_permanent(path: &Path) -> Result<()> {
    if path == Path::new("/") || Some(path) == dirs::home_dir().as_deref() {
        return Err(TypeRError::ProtectedPath(path.to_path_buf()));
    }
    if path.is_dir() && !path.is_symlink() {
        fs::remove_dir_all(path).map_err(|e| TypeRError::io(path, e))
    } else {
        fs::remove_file(path).map_err(|e| TypeRError::io(path, e))
    }
}

pub fn set_mode(path: &Path, mode: u32) -> Result<()> {
    let perms = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, perms).map_err(|e| TypeRError::io(path, e))
}

pub fn unique_path(dir: &Path, desired: &str) -> PathBuf {
    let candidate = dir.join(desired);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(desired);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| desired.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    let mut i = 1u32;
    loop {
        let next = dir.join(format!("{} ({}){}", stem, i, ext));
        if !next.exists() {
            return next;
        }
        i += 1;
    }
}

pub fn read_preview_text(path: &Path, max_bytes: usize) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 2_000_000 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let slice = &bytes[..bytes.len().min(max_bytes)];
    if slice.contains(&0) {
        return None; // Likely binary
    }
    Some(String::from_utf8_lossy(slice).to_string())
}

fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty() || name.contains('/') || name == "." || name == ".." {
        return Err(TypeRError::InvalidName(name.to_string()));
    }
    Ok(())
}

// ---------- FreeDesktop XDG Trash spec ----------

pub fn trash_root() -> Result<PathBuf> {
    let base = dirs::data_dir().ok_or_else(|| TypeRError::Trash("No XDG data dir".into()))?;
    let root = base.join("Trash");
    fs::create_dir_all(root.join("files")).map_err(|e| TypeRError::io(&root, e))?;
    fs::create_dir_all(root.join("info")).map_err(|e| TypeRError::io(&root, e))?;
    Ok(root)
}

pub fn trash_files_dir() -> Result<PathBuf> {
    Ok(trash_root()?.join("files"))
}

pub fn list_trash_entries() -> Result<Vec<FileEntry>> {
    let root = trash_root()?;
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    let mut out = Vec::new();

    for item in fs::read_dir(&files_dir).map_err(|e| TypeRError::io(&files_dir, e))?.flatten() {
        let path = item.path();
        let Ok(mut entry) = FileEntry::from_path(&path) else {
            continue;
        };
        let info_path = info_dir.join(format!("{}.trashinfo", entry.name));
        if let Ok(info) = fs::read_to_string(&info_path) {
            for line in info.lines() {
                if let Some(raw) = line.strip_prefix("Path=") {
                    if let Ok(decoded) = percent_decode_str(raw).decode_utf8() {
                        entry.trash_origin = Some(PathBuf::from(decoded.to_string()));
                    }
                }
            }
        }
        out.push(entry);
    }
    Ok(out)
}

pub fn move_to_trash(path: &Path) -> Result<PathBuf> {
    if path == Path::new("/") || Some(path) == dirs::home_dir().as_deref() {
        return Err(TypeRError::ProtectedPath(path.to_path_buf()));
    }
    let root = trash_root()?;
    let files_dir = root.join("files");
    let info_dir = root.join("info");

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| TypeRError::InvalidName(path.to_string_lossy().to_string()))?;
    let dest = unique_path(&files_dir, &name);
    let trash_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or(name);

    let encoded = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();
    let now = Local::now().format("%Y-%m-%dT%H:%M:%S");
    let info_body = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encoded, now);
    let info_path = info_dir.join(format!("{}.trashinfo", trash_name));
    fs::write(&info_path, info_body).map_err(|e| TypeRError::io(&info_path, e))?;

    if fs::rename(path, &dest).is_err() {
        copy_into(path, &dest)?;
        remove_permanent(path)?;
    }
    Ok(dest)
}

pub fn restore_from_trash(trash_path: &Path) -> Result<PathBuf> {
    let root = trash_root()?;
    let name = trash_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| TypeRError::Trash("Invalid trash item".into()))?;
    let info_path = root.join("info").join(format!("{}.trashinfo", name));
    let info = fs::read_to_string(&info_path).map_err(|e| TypeRError::io(&info_path, e))?;

    let mut orig: Option<PathBuf> = None;
    for line in info.lines() {
        if let Some(raw) = line.strip_prefix("Path=") {
            if let Ok(decoded) = percent_decode_str(raw).decode_utf8() {
                orig = Some(PathBuf::from(decoded.to_string()));
            }
        }
    }

    let orig_path = orig.unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join(&name)
    });
    let parent = orig_path.parent().unwrap_or_else(|| Path::new("/tmp"));
    fs::create_dir_all(parent).map_err(|e| TypeRError::io(parent, e))?;

    let restore_name = orig_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or(name);
    let target = unique_path(parent, &restore_name);

    if fs::rename(trash_path, &target).is_err() {
        copy_into(trash_path, &target)?;
        remove_permanent(trash_path)?;
    }
    let _ = fs::remove_file(&info_path);
    Ok(target)
}

pub fn empty_trash() -> Result<()> {
    let root = trash_root()?;
    for sub in ["files", "info"] {
        let dir = root.join(sub);
        if let Ok(iter) = fs::read_dir(&dir) {
            for item in iter.flatten() {
                let _ = remove_permanent(&item.path());
            }
        }
    }
    Ok(())
}

pub fn trash_count() -> usize {
    trash_files_dir()
        .ok()
        .and_then(|d| fs::read_dir(d).ok())
        .map(|iter| iter.flatten().count())
        .unwrap_or(0)
}

// ---------- Formatting ----------

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes == 0 {
        return "0 B".to_string();
    }
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{} B", bytes)
    } else if val >= 100.0 {
        format!("{:.0} {}", val, UNITS[idx])
    } else {
        format!("{:.1} {}", val, UNITS[idx])
    }
}

pub fn format_date(secs: i64) -> String {
    let dt: DateTime<Local> = DateTime::from(
        UNIX_EPOCH + std::time::Duration::from_secs(secs.max(0) as u64),
    );
    let _ = SystemTime::now();
    dt.format("%Y-%m-%d %H:%M").to_string()
}

pub fn format_permissions(mode: u32, is_dir: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_dir { 'd' } else { '-' });
    for shift in [6, 3, 0] {
        let tri = (mode >> shift) & 0o7;
        s.push(if tri & 4 != 0 { 'r' } else { '-' });
        s.push(if tri & 2 != 0 { 'w' } else { '-' });
        s.push(if tri & 1 != 0 { 'x' } else { '-' });
    }
    s
}
