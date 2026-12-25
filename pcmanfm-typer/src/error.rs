use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TypeRError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Path does not exist: {0}")]
    NotFound(PathBuf),

    #[error("Destination already exists: {0}")]
    AlreadyExists(PathBuf),

    #[error("Invalid file name: {0}")]
    InvalidName(String),

    #[error("Cannot operate on protected path: {0}")]
    ProtectedPath(PathBuf),

    #[error("Trash error: {0}")]
    Trash(String),

    #[error("KDE Connect error: {0}")]
    KdeConnect(String),

    #[error("Config parse error: {0}")]
    Config(String),
}

pub type Result<T> = std::result::Result<T, TypeRError>;

impl TypeRError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
