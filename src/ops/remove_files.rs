use gix::ObjectId;

use crate::core::tree::remove_files_from_tree;
use crate::core::Repository;
use crate::error::{RebaserError, Result};

/// Remove files from a commit, returning the new commit OID
pub fn remove_files_from_commit(
    repo: &Repository,
    commit_oid: ObjectId,
    paths: &[String],
    new_parent: Option<ObjectId>,
) -> Result<ObjectId> {
    let commit = repo
        .inner()
        .find_commit(commit_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", commit_oid, e)))?;

    let decoded = commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    let old_tree = decoded.tree();

    // Remove files from tree
    let new_tree = remove_files_from_tree(repo, old_tree, paths)?;

    // If tree unchanged, return original commit
    if new_tree == old_tree {
        return Ok(commit_oid);
    }

    let parent = new_parent.unwrap_or_else(|| {
        decoded
            .parents()
            .next()
            .map(|p| ObjectId::from_hex(p.as_bytes()).unwrap())
            .unwrap_or(commit_oid)
    });

    let git_dir = repo.workdir();

    let mut cmd = std::process::Command::new("git");
    cmd.args([
        "commit-tree",
        &new_tree.to_string(),
        "-p",
        &parent.to_string(),
    ])
    .current_dir(git_dir)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());

    // Preserve author/committer
    cmd.env("GIT_AUTHOR_NAME", decoded.author().name.to_string());
    cmd.env("GIT_AUTHOR_EMAIL", decoded.author().email.to_string());
    cmd.env(
        "GIT_AUTHOR_DATE",
        format!("{} +0000", decoded.author().time.seconds),
    );
    cmd.env("GIT_COMMITTER_NAME", decoded.committer().name.to_string());
    cmd.env("GIT_COMMITTER_EMAIL", decoded.committer().email.to_string());
    cmd.env(
        "GIT_COMMITTER_DATE",
        format!("{} +0000", decoded.committer().time.seconds),
    );

    let mut child = cmd.spawn()?;

    if let Some(stdin) = child.stdin.as_mut() {
        use std::io::Write;
        stdin.write_all(decoded.message.as_ref())?;
    }

    let output = child.wait_with_output()?;

    if !output.status.success() {
        return Err(RebaserError::Git(format!(
            "Failed to create commit: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    let new_oid_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    ObjectId::from_hex(new_oid_str.as_bytes())
        .map_err(|e| RebaserError::Git(format!("Invalid commit OID: {}", e)))
}
