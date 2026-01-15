use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum RebaserError {
    #[error("Repository error: {0}")]
    Repository(String),

    #[error("Object not found: {0}")]
    ObjectNotFound(String),

    #[error("Invalid commit reference: {0}")]
    InvalidCommitRef(String),

    #[error("Config parse error: {0}")]
    ConfigParse(#[from] toml::de::Error),

    #[error("Config validation error: {message}")]
    ConfigValidation { message: String },

    #[error("Operation failed: {operation} - {reason}")]
    OperationFailed { operation: String, reason: String },

    #[error("Working tree is dirty. Use --force to override.")]
    DirtyWorkTree,

    #[error("Rebase in progress. Use 'rebaser abort' or 'rebaser status'.")]
    RebaseInProgress,

    #[error("Cannot resolve range: {0}")]
    InvalidRange(String),

    #[error("Commit index {index} out of range (max: {max})")]
    IndexOutOfRange { index: usize, max: usize },

    #[error("File not found: {0}")]
    FileNotFound(PathBuf),

    #[error("Merge commits not supported: {0}")]
    MergeCommitNotSupported(String),

    #[error("No commits in range")]
    EmptyRange,

    #[error("Ambiguous commit reference: {0}")]
    AmbiguousCommitRef(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Git error: {0}")]
    Git(String),
}

pub type Result<T> = std::result::Result<T, RebaserError>;
