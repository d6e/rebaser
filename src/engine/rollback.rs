use std::fs;
use std::path::PathBuf;

use gix::ObjectId;
use serde::{Deserialize, Serialize};

use crate::core::Repository;
use crate::error::{RebaserError, Result};

const STATE_FILE: &str = ".git/rebaser-state.json";

/// State of an in-progress rebase
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebaseState {
    pub original_head: String,
    pub backup_ref: String,
    pub branch: Option<String>,
    pub started_at: String,
}

impl RebaseState {
    /// Create a new rebase state
    pub fn new(original_head: ObjectId, branch: Option<String>) -> Self {
        let timestamp = chrono::Utc::now().timestamp();
        let backup_ref = format!(
            "refs/rebaser/backup/{}/{}",
            branch.as_deref().unwrap_or("detached"),
            timestamp
        );

        Self {
            original_head: original_head.to_string(),
            backup_ref,
            branch,
            started_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

/// Get the state file path for a repository
fn state_file_path(repo: &Repository) -> PathBuf {
    repo.workdir().join(STATE_FILE)
}

/// Check if a rebase is in progress
pub fn is_rebase_in_progress(repo: &Repository) -> bool {
    state_file_path(repo).exists()
}

/// Read the current rebase state
pub fn read_state(repo: &Repository) -> Result<RebaseState> {
    let path = state_file_path(repo);
    let content = fs::read_to_string(&path)?;
    let state: RebaseState =
        serde_json::from_str(&content).map_err(|e| RebaserError::ConfigValidation {
            message: format!("Invalid state file: {}", e),
        })?;
    Ok(state)
}

/// Write the rebase state
pub fn write_state(repo: &Repository, state: &RebaseState) -> Result<()> {
    let path = state_file_path(repo);
    let content = serde_json::to_string_pretty(state).map_err(|e| RebaserError::Io(
        std::io::Error::new(std::io::ErrorKind::Other, e.to_string()),
    ))?;
    fs::write(&path, content)?;
    Ok(())
}

/// Remove the state file
pub fn remove_state(repo: &Repository) -> Result<()> {
    let path = state_file_path(repo);
    if path.exists() {
        fs::remove_file(&path)?;
    }
    Ok(())
}

/// Create a backup before starting rebase
pub fn create_backup(repo: &Repository, state: &RebaseState) -> Result<()> {
    let oid = ObjectId::from_hex(state.original_head.as_bytes())
        .map_err(|e| RebaserError::Git(format!("Invalid OID: {}", e)))?;

    repo.update_ref(&state.backup_ref, oid, "rebaser: create backup")?;
    write_state(repo, state)?;

    Ok(())
}

/// Abort the rebase and restore from backup
pub fn abort_rebase(repo: &Repository) -> Result<()> {
    let state = read_state(repo)?;

    // Get the backup OID
    let backup_oid = repo.resolve_rev(&state.backup_ref)?;

    // Restore the branch or HEAD
    if let Some(branch) = &state.branch {
        let ref_name = format!("refs/heads/{}", branch);
        repo.update_ref(&ref_name, backup_oid, "rebaser: abort")?;

        // Reset working tree
        let output = std::process::Command::new("git")
            .args(["reset", "--hard", &backup_oid.to_string()])
            .current_dir(repo.workdir())
            .output()?;

        if !output.status.success() {
            return Err(RebaserError::Git(format!(
                "Failed to reset: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
    }

    // Clean up
    remove_state(repo)?;

    Ok(())
}

/// Clean up after successful rebase
pub fn cleanup_rebase(repo: &Repository) -> Result<()> {
    remove_state(repo)
}
