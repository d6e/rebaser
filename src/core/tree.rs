use gix::ObjectId;

use crate::core::Repository;
use crate::error::{RebaserError, Result};

/// Remove files from a tree, returning the new tree OID
pub fn remove_files_from_tree(
    repo: &Repository,
    tree_oid: ObjectId,
    paths: &[String],
) -> Result<ObjectId> {
    // For now, we'll use git commands for tree manipulation
    // In the future, we can use gix's tree editing APIs directly

    let git_dir = repo.workdir();

    // Create a temporary index with the tree
    let output = std::process::Command::new("git")
        .args(["read-tree", &tree_oid.to_string()])
        .current_dir(git_dir)
        .env("GIT_INDEX_FILE", ".git/rebaser-index")
        .output()?;

    if !output.status.success() {
        return Err(RebaserError::Git(format!(
            "Failed to read tree: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    // Remove each path from the index
    for path in paths {
        let output = std::process::Command::new("git")
            .args(["rm", "--cached", "-r", "--ignore-unmatch", path])
            .current_dir(git_dir)
            .env("GIT_INDEX_FILE", ".git/rebaser-index")
            .output()?;

        if !output.status.success() {
            return Err(RebaserError::Git(format!(
                "Failed to remove '{}': {}",
                path,
                String::from_utf8_lossy(&output.stderr)
            )));
        }
    }

    // Write the new tree
    let output = std::process::Command::new("git")
        .args(["write-tree"])
        .current_dir(git_dir)
        .env("GIT_INDEX_FILE", ".git/rebaser-index")
        .output()?;

    if !output.status.success() {
        return Err(RebaserError::Git(format!(
            "Failed to write tree: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    // Clean up temp index
    let _ = std::fs::remove_file(git_dir.join(".git/rebaser-index"));

    let new_tree_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    ObjectId::from_hex(new_tree_str.as_bytes())
        .map_err(|e| RebaserError::Git(format!("Invalid tree OID: {}", e)))
}
