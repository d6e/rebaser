use gix::ObjectId;

use crate::core::Repository;
use crate::error::{RebaserError, Result};
use crate::ops::reword::reword_commit;

/// Drop commits from a sequence, replaying the rest
/// Returns the new tip commit OID
pub fn drop_commits(
    repo: &Repository,
    commits: &[ObjectId],
    drop_indices: &[usize],
    base_parent: ObjectId,
) -> Result<ObjectId> {
    // Validate indices
    for &idx in drop_indices {
        if idx >= commits.len() {
            return Err(RebaserError::IndexOutOfRange {
                index: idx,
                max: commits.len() - 1,
            });
        }
    }

    let drop_set: std::collections::HashSet<_> = drop_indices.iter().copied().collect();

    // Replay commits, skipping dropped ones
    let mut current_parent = base_parent;

    for (idx, &oid) in commits.iter().enumerate() {
        if drop_set.contains(&idx) {
            continue;
        }

        let commit = repo
            .inner()
            .find_commit(oid)
            .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", oid, e)))?;
        let decoded = commit
            .decode()
            .map_err(|e| RebaserError::Git(format!("Failed to decode: {}", e)))?;

        current_parent = reword_commit(
            repo,
            oid,
            &decoded.message.to_string(),
            Some(current_parent),
        )?;
    }

    Ok(current_parent)
}
