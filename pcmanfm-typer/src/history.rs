use std::path::PathBuf;

use crate::error::Result;
use crate::vfs;

#[derive(Debug, Clone)]
pub enum UndoAction {
    Created { path: PathBuf },
    Renamed { from: PathBuf, to: PathBuf },
    Moved { from: PathBuf, to: PathBuf },
    Trashed { original: PathBuf, trash_path: PathBuf },
}

#[derive(Debug, Default)]
pub struct HistoryManager {
    undo_stack: Vec<UndoAction>,
    redo_stack: Vec<UndoAction>,
    limit: usize,
}

impl HistoryManager {
    pub fn new(limit: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            limit,
        }
    }

    pub fn push(&mut self, action: UndoAction) {
        self.redo_stack.clear();
        self.undo_stack.push(action);
        if self.undo_stack.len() > self.limit {
            self.undo_stack.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn undo(&mut self) -> Result<Option<String>> {
        let Some(action) = self.undo_stack.pop() else {
            return Ok(None);
        };
        let label = match &action {
            UndoAction::Created { path } => {
                vfs::remove_permanent(path)?;
                format!("Removed {}", path.file_name().unwrap_or_default().to_string_lossy())
            }
            UndoAction::Renamed { from, to } => {
                if let Some(name) = from.file_name().and_then(|n| n.to_str()) {
                    vfs::rename_path(to, name)?;
                }
                format!("Restored name {}", from.file_name().unwrap_or_default().to_string_lossy())
            }
            UndoAction::Moved { from, to } => {
                if let Some(parent) = from.parent() {
                    vfs::move_path(to, parent)?;
                }
                format!("Moved back {}", from.file_name().unwrap_or_default().to_string_lossy())
            }
            UndoAction::Trashed { trash_path, .. } => {
                vfs::restore_from_trash(trash_path)?;
                format!("Restored {}", trash_path.file_name().unwrap_or_default().to_string_lossy())
            }
        };
        self.redo_stack.push(action);
        Ok(Some(label))
    }

    pub fn redo(&mut self) -> Result<Option<String>> {
        let Some(action) = self.redo_stack.pop() else {
            return Ok(None);
        };
        let label = match &action {
            UndoAction::Created { path } => {
                format!("Redo create skipped for {}", path.display())
            }
            UndoAction::Renamed { from, to } => {
                if let Some(name) = to.file_name().and_then(|n| n.to_str()) {
                    vfs::rename_path(from, name)?;
                }
                format!("Re-renamed to {}", to.file_name().unwrap_or_default().to_string_lossy())
            }
            UndoAction::Moved { from, to } => {
                if let Some(parent) = to.parent() {
                    vfs::move_path(from, parent)?;
                }
                format!("Re-moved {}", from.file_name().unwrap_or_default().to_string_lossy())
            }
            UndoAction::Trashed { original, .. } => {
                vfs::move_to_trash(original)?;
                format!("Re-trashed {}", original.file_name().unwrap_or_default().to_string_lossy())
            }
        };
        self.undo_stack.push(action);
        Ok(Some(label))
    }
}
