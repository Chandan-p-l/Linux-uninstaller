use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("command execution failed: {program}: {message}")]
    CommandFailed { program: String, message: String },

    #[error("safety policy rejected operation: {0}")]
    SafetyRejected(String),

    #[error("application not found: {0}")]
    NotFound(String),

    #[error("adapter unavailable: {0}")]
    AdapterUnavailable(String),

    #[error("adapter not yet implemented: {0}")]
    NotImplemented(String),

    #[error("operation cancelled")]
    Cancelled,

    #[error("invalid desktop entry: {0}")]
    InvalidDesktopEntry(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("backup error: {0}")]
    Backup(String),

    #[error("uninstall failed: {0}")]
    UninstallFailed(String),

    #[error("package manager busy/locked: {0}")]
    PackageManagerLocked(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
