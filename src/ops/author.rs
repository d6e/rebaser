use gix::ObjectId;

use crate::config::schema::SignatureConfig;
use crate::core::Repository;
use crate::error::{RebaserError, Result};

/// Change the author of a commit, returning the new commit OID
pub fn change_author(
    repo: &Repository,
    commit_oid: ObjectId,
    author_config: &SignatureConfig,
    new_parent: Option<ObjectId>,
) -> Result<ObjectId> {
    let commit = repo
        .inner()
        .find_commit(commit_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", commit_oid, e)))?;

    let decoded = commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    let tree = decoded.tree();
    let parent = new_parent.unwrap_or_else(|| {
        decoded
            .parents()
            .next()
            .map(|p| ObjectId::from_hex(p.as_bytes()).unwrap())
            .unwrap_or(commit_oid)
    });

    let git_dir = repo.workdir();

    let mut cmd = std::process::Command::new("git");
    cmd.args(["commit-tree", &tree.to_string(), "-p", &parent.to_string()])
        .current_dir(git_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    // Set author from config, falling back to original
    let author_name = author_config
        .name
        .as_ref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| decoded.author().name.to_string());
    let author_email = author_config
        .email
        .as_ref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| decoded.author().email.to_string());
    let author_time = author_config
        .time
        .as_ref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{} +0000", decoded.author().time.seconds));

    cmd.env("GIT_AUTHOR_NAME", author_name);
    cmd.env("GIT_AUTHOR_EMAIL", author_email);
    cmd.env("GIT_AUTHOR_DATE", author_time);

    // Preserve committer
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

/// Change the committer of a commit, returning the new commit OID
pub fn change_committer(
    repo: &Repository,
    commit_oid: ObjectId,
    committer_config: &SignatureConfig,
    new_parent: Option<ObjectId>,
) -> Result<ObjectId> {
    let commit = repo
        .inner()
        .find_commit(commit_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", commit_oid, e)))?;

    let decoded = commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    let tree = decoded.tree();
    let parent = new_parent.unwrap_or_else(|| {
        decoded
            .parents()
            .next()
            .map(|p| ObjectId::from_hex(p.as_bytes()).unwrap())
            .unwrap_or(commit_oid)
    });

    let git_dir = repo.workdir();

    let mut cmd = std::process::Command::new("git");
    cmd.args(["commit-tree", &tree.to_string(), "-p", &parent.to_string()])
        .current_dir(git_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    // Preserve author
    cmd.env("GIT_AUTHOR_NAME", decoded.author().name.to_string());
    cmd.env("GIT_AUTHOR_EMAIL", decoded.author().email.to_string());
    cmd.env(
        "GIT_AUTHOR_DATE",
        format!("{} +0000", decoded.author().time.seconds),
    );

    // Set committer from config
    let committer_name = committer_config
        .name
        .as_ref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| decoded.committer().name.to_string());
    let committer_email = committer_config
        .email
        .as_ref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| decoded.committer().email.to_string());
    let committer_time = committer_config
        .time
        .as_ref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{} +0000", decoded.committer().time.seconds));

    cmd.env("GIT_COMMITTER_NAME", committer_name);
    cmd.env("GIT_COMMITTER_EMAIL", committer_email);
    cmd.env("GIT_COMMITTER_DATE", committer_time);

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
