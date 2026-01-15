use gix::ObjectId;

use crate::core::Repository;
use crate::error::{RebaserError, Result};

/// Squash multiple commits into one, returning the new commit OID
/// The first commit in the list becomes the base, subsequent commits are squashed into it
pub fn squash_commits(
    repo: &Repository,
    commit_oids: &[ObjectId],
    message: Option<&str>,
    new_parent: Option<ObjectId>,
) -> Result<ObjectId> {
    if commit_oids.is_empty() {
        return Err(RebaserError::ConfigValidation {
            message: "No commits to squash".to_string(),
        });
    }

    if commit_oids.len() == 1 {
        return Ok(commit_oids[0]);
    }

    // Get the last commit (has the final tree state)
    let last_oid = commit_oids.last().unwrap();
    let last_commit = repo
        .inner()
        .find_commit(*last_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", last_oid, e)))?;
    let last_decoded = last_commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    // Get the first commit (use its parent as new parent, and its author)
    let first_oid = commit_oids.first().unwrap();
    let first_commit = repo
        .inner()
        .find_commit(*first_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", first_oid, e)))?;
    let first_decoded = first_commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    let tree = last_decoded.tree();
    let parent = new_parent.unwrap_or_else(|| {
        first_decoded
            .parents()
            .next()
            .map(|p| ObjectId::from_hex(p.as_bytes()).unwrap())
            .unwrap_or(*first_oid)
    });

    // Build combined message if not provided
    let combined_message = if let Some(msg) = message {
        msg.to_string()
    } else {
        let mut parts = Vec::new();
        for oid in commit_oids {
            let commit = repo.inner().find_commit(*oid).map_err(|e| {
                RebaserError::ObjectNotFound(format!("{}: {}", oid, e))
            })?;
            let decoded = commit
                .decode()
                .map_err(|e| RebaserError::Git(format!("Failed to decode: {}", e)))?;
            parts.push(decoded.message.to_string());
        }
        parts.join("\n\n")
    };

    let git_dir = repo.workdir();

    let mut cmd = std::process::Command::new("git");
    cmd.args(["commit-tree", &tree.to_string(), "-p", &parent.to_string()])
        .current_dir(git_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    // Use first commit's author
    cmd.env("GIT_AUTHOR_NAME", first_decoded.author().name.to_string());
    cmd.env("GIT_AUTHOR_EMAIL", first_decoded.author().email.to_string());
    cmd.env(
        "GIT_AUTHOR_DATE",
        format!("{} +0000", first_decoded.author().time.seconds),
    );
    cmd.env(
        "GIT_COMMITTER_NAME",
        first_decoded.committer().name.to_string(),
    );
    cmd.env(
        "GIT_COMMITTER_EMAIL",
        first_decoded.committer().email.to_string(),
    );
    cmd.env(
        "GIT_COMMITTER_DATE",
        format!("{} +0000", first_decoded.committer().time.seconds),
    );

    let mut child = cmd.spawn()?;

    if let Some(stdin) = child.stdin.as_mut() {
        use std::io::Write;
        stdin.write_all(combined_message.as_bytes())?;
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

/// Fixup commits (squash without combining messages, keep first message only)
pub fn fixup_commits(
    repo: &Repository,
    commit_oids: &[ObjectId],
    new_parent: Option<ObjectId>,
) -> Result<ObjectId> {
    if commit_oids.is_empty() {
        return Err(RebaserError::ConfigValidation {
            message: "No commits to fixup".to_string(),
        });
    }

    // Get the first commit's message
    let first_oid = commit_oids.first().unwrap();
    let first_commit = repo
        .inner()
        .find_commit(*first_oid)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", first_oid, e)))?;
    let first_decoded = first_commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode commit: {}", e)))?;

    squash_commits(
        repo,
        commit_oids,
        Some(&first_decoded.message.to_string()),
        new_parent,
    )
}
