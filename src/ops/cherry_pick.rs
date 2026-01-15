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
/// This performs a proper three-way merge to apply only the changes introduced
/// by the original commit, rather than copying its entire tree.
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

    // Get the original commit's parent tree for the three-way merge
    let original_parent_tree = {
        let parents: Vec<_> = decoded.parents().collect();
        if let Some(parent_oid) = parents.first() {
            let parent_oid_owned: ObjectId = (*parent_oid).into();
            let parent_commit = repo
                .inner()
                .find_commit(parent_oid_owned)
                .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", parent_oid, e)))?;
            let parent_decoded = parent_commit
                .decode()
                .map_err(|e| RebaserError::Git(format!("Failed to decode parent: {}", e)))?;
            parent_decoded.tree()
        } else {
            // Root commit: use empty tree
            ObjectId::empty_tree(gix::hash::Kind::Sha1)
        }
    };

    let git_dir = repo.workdir();

    // Use git merge-tree to do a three-way merge:
    // - base: original commit's parent tree
    // - ours: new_parent's tree
    // - theirs: original commit's tree
    let new_parent_commit = repo
        .inner()
        .find_commit(new_parent)
        .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", new_parent, e)))?;
    let new_parent_decoded = new_parent_commit
        .decode()
        .map_err(|e| RebaserError::Git(format!("Failed to decode new parent: {}", e)))?;
    let new_parent_tree = new_parent_decoded.tree();

    let original_tree = decoded.tree();

    // Perform three-way merge using git merge-tree with --write-tree mode
    // This uses commits/trees as merge inputs and handles content merges properly
    let merge_output = std::process::Command::new("git")
        .args([
            "merge-tree",
            "--write-tree",
            &format!("--merge-base={}", original_parent_tree),
            &new_parent_tree.to_string(),
            &original_tree.to_string(),
        ])
        .current_dir(git_dir)
        .output()?;

    let merged_tree = if merge_output.status.success() {
        let tree_str = String::from_utf8_lossy(&merge_output.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        ObjectId::from_hex(tree_str.as_bytes())
            .map_err(|e| RebaserError::Git(format!("Invalid tree OID from merge-tree: {}", e)))?
    } else {
        // Non-zero exit might still have a tree on first line (with conflicts)
        let stdout = String::from_utf8_lossy(&merge_output.stdout);
        let stderr = String::from_utf8_lossy(&merge_output.stderr);

        // Try to extract tree from first line
        if let Some(first_line) = stdout.lines().next() {
            let tree_str = first_line.trim();
            if tree_str.len() == 40
                && tree_str.chars().all(|c| c.is_ascii_hexdigit())
            {
                // Got a tree, but there are conflicts
                return Err(RebaserError::Git(format!(
                    "Merge conflict while cherry-picking {}:\n{}",
                    original_oid, stdout
                )));
            }
        }
        return Err(RebaserError::Git(format!(
            "merge-tree failed: {} {}",
            stderr, stdout
        )));
    };

    // Apply file removals if any
    let final_tree = if mods.remove_paths.is_empty() {
        merged_tree
    } else {
        remove_files_from_tree(repo, merged_tree, &mods.remove_paths)?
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

    let mut cmd = std::process::Command::new("git");
    cmd.args([
        "commit-tree",
        &final_tree.to_string(),
        "-p",
        &new_parent.to_string(),
    ])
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
