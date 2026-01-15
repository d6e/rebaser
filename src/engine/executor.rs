use std::collections::HashMap;

use gix::ObjectId;

use crate::config::schema::SignatureConfig;
use crate::core::Repository;
use crate::error::{RebaserError, Result};
use crate::ops::{author, drop, remove_files, reorder, reword, squash};

use super::planner::{PlannedOp, RebasePlan};
use super::rollback::{self, RebaseState};

/// Options for executing a rebase
#[derive(Debug, Default)]
pub struct ExecuteOptions {
    pub dry_run: bool,
    pub backup: bool,
    pub force: bool,
}

/// Execute a rebase plan
pub fn execute_plan(repo: &Repository, plan: &RebasePlan, opts: &ExecuteOptions) -> Result<()> {
    // Check for dirty working tree
    if !opts.force && repo.is_dirty()? {
        return Err(RebaserError::DirtyWorkTree);
    }

    // Check for existing rebase
    if rollback::is_rebase_in_progress(repo) {
        return Err(RebaserError::RebaseInProgress);
    }

    // Create backup if requested
    let original_head = repo.resolve_rev("HEAD")?;
    if opts.backup && !opts.dry_run {
        let state = RebaseState::new(original_head, plan.branch.clone());
        rollback::create_backup(repo, &state)?;
    }

    // Execute the plan
    let result = execute_plan_inner(repo, plan, opts);

    // Clean up on success
    if result.is_ok() && !opts.dry_run {
        rollback::cleanup_rebase(repo)?;
    }

    result
}

fn execute_plan_inner(repo: &Repository, plan: &RebasePlan, opts: &ExecuteOptions) -> Result<()> {
    // Track rewritten commits: old OID -> new OID
    let mut rewritten: HashMap<ObjectId, ObjectId> = HashMap::new();

    // Track current commit list (may be modified by squash/drop/reorder)
    let mut current_commits: Vec<ObjectId> = plan.commits.clone();
    let current_parent = plan.base_parent;

    // Process operations
    for op in &plan.operations {
        match op {
            PlannedOp::Reword { oid, message } => {
                if opts.dry_run {
                    println!("Would reword {} to: {}", &oid.to_string()[..7], message.lines().next().unwrap_or(""));
                    continue;
                }

                let actual_oid = rewritten.get(oid).copied().unwrap_or(*oid);
                let new_oid = reword::reword_commit(repo, actual_oid, message, None)?;
                rewritten.insert(*oid, new_oid);
            }

            PlannedOp::Squash { oids, message } => {
                if opts.dry_run {
                    println!(
                        "Would squash {} commits: {}",
                        oids.len(),
                        oids.iter()
                            .map(|o| o.to_string()[..7].to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    continue;
                }

                let actual_oids: Vec<ObjectId> = oids
                    .iter()
                    .map(|o| rewritten.get(o).copied().unwrap_or(*o))
                    .collect();

                let new_oid =
                    squash::squash_commits(repo, &actual_oids, message.as_deref(), None)?;

                // Map all squashed commits to the new one
                for oid in oids {
                    rewritten.insert(*oid, new_oid);
                }

                // Update current_commits to reflect squash
                let first_idx = current_commits.iter().position(|c| oids.contains(c));
                if let Some(idx) = first_idx {
                    current_commits.retain(|c| !oids.contains(c));
                    current_commits.insert(idx, new_oid);
                }
            }

            PlannedOp::Fixup { oids } => {
                if opts.dry_run {
                    println!(
                        "Would fixup {} commits",
                        oids.len()
                    );
                    continue;
                }

                let actual_oids: Vec<ObjectId> = oids
                    .iter()
                    .map(|o| rewritten.get(o).copied().unwrap_or(*o))
                    .collect();

                let new_oid = squash::fixup_commits(repo, &actual_oids, None)?;

                for oid in oids {
                    rewritten.insert(*oid, new_oid);
                }
            }

            PlannedOp::Author {
                oid,
                name,
                email,
                time,
            } => {
                if opts.dry_run {
                    println!(
                        "Would change author of {}: {:?} <{:?}>",
                        &oid.to_string()[..7],
                        name,
                        email
                    );
                    continue;
                }

                let actual_oid = rewritten.get(oid).copied().unwrap_or(*oid);
                let config = SignatureConfig {
                    name: name.clone(),
                    email: email.clone(),
                    time: time.clone(),
                };
                let new_oid = author::change_author(repo, actual_oid, &config, None)?;
                rewritten.insert(*oid, new_oid);
            }

            PlannedOp::Committer {
                oid,
                name,
                email,
                time,
            } => {
                if opts.dry_run {
                    println!(
                        "Would change committer of {}: {:?} <{:?}>",
                        &oid.to_string()[..7],
                        name,
                        email
                    );
                    continue;
                }

                let actual_oid = rewritten.get(oid).copied().unwrap_or(*oid);
                let config = SignatureConfig {
                    name: name.clone(),
                    email: email.clone(),
                    time: time.clone(),
                };
                let new_oid = author::change_committer(repo, actual_oid, &config, None)?;
                rewritten.insert(*oid, new_oid);
            }

            PlannedOp::RemoveFile { oid, paths } => {
                if opts.dry_run {
                    println!(
                        "Would remove files from {}: {:?}",
                        &oid.to_string()[..7],
                        paths
                    );
                    continue;
                }

                let actual_oid = rewritten.get(oid).copied().unwrap_or(*oid);
                let new_oid =
                    remove_files::remove_files_from_commit(repo, actual_oid, paths, None)?;
                rewritten.insert(*oid, new_oid);
            }

            PlannedOp::Reorder { order } => {
                if opts.dry_run {
                    println!("Would reorder commits to: {:?}", order);
                    continue;
                }

                let current_oids: Vec<ObjectId> = current_commits
                    .iter()
                    .map(|o| rewritten.get(o).copied().unwrap_or(*o))
                    .collect();

                let new_tip = reorder::reorder_commits(repo, &current_oids, order, current_parent)?;

                // The reorder replays all commits, so update mappings
                // For simplicity, we'll update the tip tracking
                if let Some(last) = current_commits.last() {
                    rewritten.insert(*last, new_tip);
                }
            }

            PlannedOp::Drop { index } => {
                if opts.dry_run {
                    println!("Would drop commit at index {}", index);
                    continue;
                }

                let current_oids: Vec<ObjectId> = current_commits
                    .iter()
                    .map(|o| rewritten.get(o).copied().unwrap_or(*o))
                    .collect();

                let new_tip =
                    drop::drop_commits(repo, &current_oids, &[*index], current_parent)?;

                // Remove the dropped commit from tracking
                if *index < current_commits.len() {
                    current_commits.remove(*index);
                }

                if let Some(last) = current_commits.last() {
                    rewritten.insert(*last, new_tip);
                }
            }
        }
    }

    // Update the branch reference
    if !opts.dry_run {
        // Find the new tip
        let new_tip = if let Some(last) = plan.commits.last() {
            rewritten.get(last).copied().unwrap_or(*last)
        } else {
            return Ok(());
        };

        if let Some(branch) = &plan.branch {
            let ref_name = format!("refs/heads/{}", branch);
            repo.update_ref(&ref_name, new_tip, "rebaser: rebase complete")?;

            // Reset working tree
            let output = std::process::Command::new("git")
                .args(["reset", "--hard", &new_tip.to_string()])
                .current_dir(repo.workdir())
                .output()?;

            if !output.status.success() {
                return Err(RebaserError::Git(format!(
                    "Failed to reset: {}",
                    String::from_utf8_lossy(&output.stderr)
                )));
            }
        }
    }

    Ok(())
}
