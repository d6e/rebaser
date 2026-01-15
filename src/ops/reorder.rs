use gix::ObjectId;

use crate::core::Repository;
use crate::error::{RebaserError, Result};
use crate::ops::reword::reword_commit;

/// Reorder commits according to the given order
/// Returns the new tip commit OID
pub fn reorder_commits(
    repo: &Repository,
    original_commits: &[ObjectId],
    new_order: &[usize],
    base_parent: ObjectId,
) -> Result<ObjectId> {
    // Validate order
    if new_order.len() != original_commits.len() {
        return Err(RebaserError::ConfigValidation {
            message: format!(
                "Order length {} does not match commit count {}",
                new_order.len(),
                original_commits.len()
            ),
        });
    }

    // Check all indices are valid and unique
    let mut seen = vec![false; original_commits.len()];
    for &idx in new_order {
        if idx >= original_commits.len() {
            return Err(RebaserError::IndexOutOfRange {
                index: idx,
                max: original_commits.len() - 1,
            });
        }
        if seen[idx] {
            return Err(RebaserError::ConfigValidation {
                message: format!("Duplicate index {} in order", idx),
            });
        }
        seen[idx] = true;
    }

    // Replay commits in new order
    let mut current_parent = base_parent;

    for &idx in new_order {
        let oid = original_commits[idx];
        let commit = repo
            .inner()
            .find_commit(oid)
            .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", oid, e)))?;
        let decoded = commit
            .decode()
            .map_err(|e| RebaserError::Git(format!("Failed to decode: {}", e)))?;

        // Recreate commit with new parent
        current_parent = reword_commit(
            repo,
            oid,
            &decoded.message.to_string(),
            Some(current_parent),
        )?;
    }

    Ok(current_parent)
}
