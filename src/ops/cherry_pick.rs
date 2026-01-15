use gix::ObjectId;

use crate::core::tree::remove_files_from_tree;
use crate::core::Repository;
use crate::error::{RebaserError, Result};

/// Modifications to apply when cherry-picking a commit
#[derive(Debug, Clone, Default)]
pub struct CommitModifications {
    pub new_message: Option<String>,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub author_time: Option<String>,
    pub committer_name: Option<String>,
    pub committer_email: Option<String>,
    pub committer_time: Option<String>,
    pub remove_paths: Vec<String>,
}

/// Cherry-pick a commit onto a new parent, optionally with modifications
pub fn cherry_pick(
    repo: &Repository,
    original_oid: ObjectId,
    new_parent: ObjectId,
    mods: &CommitModifications,
) -> Result<ObjectId> {
    let commit = repo
        .inner()
        .find_commit(original_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", original_oid, e)))?;

    let decoded = commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    // Get the tree (or modified tree if removing files)
    let tree = if mods.remove_paths.is_empty() {
        decoded.tree()
    } else {
        remove_files_from_tree(repo, decoded.tree(), &mods.remove_paths)?
    };

    // Get message
    let message = mods
        .new_message
        .clone()
        .unwrap_or_else(|| decoded.message.to_string());

    // Get author fields
    let author_name = mods
        .author_name
        .clone()
        .unwrap_or_else(|| decoded.author().name.to_string());
    let author_email = mods
        .author_email
        .clone()
        .unwrap_or_else(|| decoded.author().email.to_string());
    let author_time = mods.author_time.clone().unwrap_or_else(|| {
        format!("{} +0000", decoded.author().time.seconds)
    });

    // Get committer fields
    let committer_name = mods
        .committer_name
        .clone()
        .unwrap_or_else(|| decoded.committer().name.to_string());
    let committer_email = mods
        .committer_email
        .clone()
        .unwrap_or_else(|| decoded.committer().email.to_string());
    let committer_time = mods.committer_time.clone().unwrap_or_else(|| {
        format!("{} +0000", decoded.committer().time.seconds)
    });

    let git_dir = repo.workdir();

    let mut cmd = std::process::Command::new("git");
    cmd.args(["commit-tree", &tree.to_string(), "-p", &new_parent.to_string()])
        .current_dir(git_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    cmd.env("GIT_AUTHOR_NAME", author_name);
    cmd.env("GIT_AUTHOR_EMAIL", author_email);
    cmd.env("GIT_AUTHOR_DATE", author_time);
    cmd.env("GIT_COMMITTER_NAME", committer_name);
    cmd.env("GIT_COMMITTER_EMAIL", committer_email);
    cmd.env("GIT_COMMITTER_DATE", committer_time);

    let mut child = cmd.spawn()?;

    if let Some(stdin) = child.stdin.as_mut() {
        use std::io::Write;
        stdin.write_all(message.as_bytes())?;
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
