use gix::ObjectId;

use crate::core::Repository;
use crate::error::{RebaserError, Result};
use crate::ops::cherry_pick::{cherry_pick, CommitModifications};
use crate::ops::squash;

use super::planner::{PlannedOp, RebasePlan};
use super::rollback::{self, RebaseState};

/// Options for executing a rebase
#[derive(Debug, Default)]
pub struct ExecuteOptions {
    pub dry_run: bool,
    pub backup: bool,
    pub force: bool,
}

/// Action to perform on a commit during replay
#[derive(Debug, Clone)]
enum Action {
    /// Pick the commit with optional modifications
    Pick { modifications: CommitModifications },
    /// Squash this commit into the previous one
    SquashIntoPrevious { message: Option<String> },
    /// Fixup this commit into the previous one (keep previous message)
    FixupIntoPrevious,
    /// Drop this commit
    Drop,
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
    // Build actions for each commit
    let actions = build_actions(plan)?;

    if opts.dry_run {
        print_dry_run(&actions);
        return Ok(());
    }

    // Replay commits
    let mut current_parent = plan.base_parent;
    let mut new_commits: Vec<ObjectId> = Vec::new();

    for (original_oid, action) in &actions {
        match action {
            Action::Drop => {
                // Skip this commit
                continue;
            }

            Action::Pick { modifications } => {
                let new_oid = cherry_pick(repo, *original_oid, current_parent, modifications)?;
                current_parent = new_oid;
                new_commits.push(new_oid);
            }

            Action::SquashIntoPrevious { message } => {
                // Combine this commit's changes into previous
                let prev_oid = new_commits.pop().ok_or_else(|| {
                    RebaserError::ConfigValidation {
                        message: "Cannot squash: no previous commit".to_string(),
                    }
                })?;
                let new_oid = squash_into(repo, prev_oid, *original_oid, message.as_deref())?;
                current_parent = new_oid;
                new_commits.push(new_oid);
            }

            Action::FixupIntoPrevious => {
                // Combine this commit's changes into previous, keeping previous message
                let prev_oid = new_commits.pop().ok_or_else(|| {
                    RebaserError::ConfigValidation {
                        message: "Cannot fixup: no previous commit".to_string(),
                    }
                })?;
                let new_oid = fixup_into(repo, prev_oid, *original_oid)?;
                current_parent = new_oid;
                new_commits.push(new_oid);
            }
        }
    }

    // Update the branch reference
    let new_tip = current_parent;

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

    Ok(())
}

/// Build a list of actions from the rebase plan
fn build_actions(plan: &RebasePlan) -> Result<Vec<(ObjectId, Action)>> {
    // Start with Pick for all commits in order
    let mut actions: Vec<(ObjectId, Action)> = plan
        .commits
        .iter()
        .map(|oid| {
            (
                *oid,
                Action::Pick {
                    modifications: CommitModifications::default(),
                },
            )
        })
        .collect();

    // Apply operations to modify actions
    for op in &plan.operations {
        match op {
            PlannedOp::Reword { oid, message } => {
                if let Some(idx) = find_action_index(&actions, oid) {
                    if let Action::Pick { modifications } = &mut actions[idx].1 {
                        modifications.new_message = Some(message.clone());
                    }
                }
            }

            PlannedOp::Squash { oids, message } => {
                // First commit stays Pick, rest become SquashIntoPrevious
                // The last one to be squashed carries the message
                for (i, oid) in oids.iter().enumerate().skip(1) {
                    if let Some(idx) = find_action_index(&actions, oid) {
                        let is_last = i == oids.len() - 1;
                        actions[idx].1 = Action::SquashIntoPrevious {
                            message: if is_last { message.clone() } else { None },
                        };
                    }
                }
            }

            PlannedOp::Fixup { oids } => {
                // First commit stays Pick, rest become FixupIntoPrevious
                for oid in oids.iter().skip(1) {
                    if let Some(idx) = find_action_index(&actions, oid) {
                        actions[idx].1 = Action::FixupIntoPrevious;
                    }
                }
            }

            PlannedOp::Author {
                oid,
                name,
                email,
                time,
            } => {
                if let Some(idx) = find_action_index(&actions, oid) {
                    if let Action::Pick { modifications } = &mut actions[idx].1 {
                        if name.is_some() {
                            modifications.author_name = name.clone();
                        }
                        if email.is_some() {
                            modifications.author_email = email.clone();
                        }
                        if time.is_some() {
                            modifications.author_time = time.clone();
                        }
                    }
                }
            }

            PlannedOp::Committer {
                oid,
                name,
                email,
                time,
            } => {
                if let Some(idx) = find_action_index(&actions, oid) {
                    if let Action::Pick { modifications } = &mut actions[idx].1 {
                        if name.is_some() {
                            modifications.committer_name = name.clone();
                        }
                        if email.is_some() {
                            modifications.committer_email = email.clone();
                        }
                        if time.is_some() {
                            modifications.committer_time = time.clone();
                        }
                    }
                }
            }

            PlannedOp::RemoveFile { oid, paths } => {
                if let Some(idx) = find_action_index(&actions, oid) {
                    if let Action::Pick { modifications } = &mut actions[idx].1 {
                        modifications.remove_paths.extend(paths.clone());
                    }
                }
            }

            PlannedOp::Drop { index } => {
                if *index < actions.len() {
                    actions[*index].1 = Action::Drop;
                }
            }

            PlannedOp::Reorder { order } => {
                // Reorder the actions list according to the new order
                if order.len() != actions.len() {
                    return Err(RebaserError::ConfigValidation {
                        message: format!(
                            "Order length {} does not match commit count {}",
                            order.len(),
                            actions.len()
                        ),
                    });
                }

                let mut reordered = Vec::with_capacity(actions.len());
                for &idx in order {
                    if idx >= actions.len() {
                        return Err(RebaserError::IndexOutOfRange {
                            index: idx,
                            max: actions.len() - 1,
                        });
                    }
                    reordered.push(actions[idx].clone());
                }
                actions = reordered;
            }
        }
    }

    Ok(actions)
}

/// Find the index of a commit in the actions list
fn find_action_index(actions: &[(ObjectId, Action)], target_oid: &ObjectId) -> Option<usize> {
    actions.iter().position(|(oid, _)| oid == target_oid)
}

/// Squash a commit into the previous one
fn squash_into(
    repo: &Repository,
    prev_oid: ObjectId,
    squash_oid: ObjectId,
    message: Option<&str>,
) -> Result<ObjectId> {
    squash::squash_commits(repo, &[prev_oid, squash_oid], message, None)
}

/// Fixup a commit into the previous one (keep previous message)
fn fixup_into(repo: &Repository, prev_oid: ObjectId, fixup_oid: ObjectId) -> Result<ObjectId> {
    squash::fixup_commits(repo, &[prev_oid, fixup_oid], None)
}

/// Print dry run output
fn print_dry_run(actions: &[(ObjectId, Action)]) {
    for (oid, action) in actions {
        let short_id = &oid.to_string()[..7];
        match action {
            Action::Pick { modifications } => {
                if modifications.new_message.is_some()
                    || modifications.author_name.is_some()
                    || modifications.author_email.is_some()
                    || modifications.committer_name.is_some()
                    || modifications.committer_email.is_some()
                    || !modifications.remove_paths.is_empty()
                {
                    println!("pick {} (with modifications)", short_id);
                } else {
                    println!("pick {}", short_id);
                }
            }
            Action::SquashIntoPrevious { message } => {
                if message.is_some() {
                    println!("squash {} (with new message)", short_id);
                } else {
                    println!("squash {}", short_id);
                }
            }
            Action::FixupIntoPrevious => {
                println!("fixup {}", short_id);
            }
            Action::Drop => {
                println!("drop {}", short_id);
            }
        }
    }
}
