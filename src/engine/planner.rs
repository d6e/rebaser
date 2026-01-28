use gix::ObjectId;

use crate::config::schema::{CommitRef, Operation, RebaseScript};
use crate::config::CommitRange;
use crate::core::{RangeOptions, Repository};
use crate::error::{RebaserError, Result};

/// A planned operation with resolved commit OIDs
#[derive(Debug, Clone)]
pub enum PlannedOp {
    Reword {
        oid: ObjectId,
        message: String,
    },
    Squash {
        oids: Vec<ObjectId>,
        message: Option<String>,
    },
    Fixup {
        oids: Vec<ObjectId>,
    },
    Author {
        oid: ObjectId,
        name: Option<String>,
        email: Option<String>,
        time: Option<String>,
    },
    Committer {
        oid: ObjectId,
        name: Option<String>,
        email: Option<String>,
        time: Option<String>,
    },
    RemoveFile {
        oid: ObjectId,
        paths: Vec<String>,
    },
    Reorder {
        order: Vec<usize>,
    },
    Drop {
        index: usize,
    },
}

/// Execution plan for a rebase
#[derive(Debug)]
pub struct RebasePlan {
    pub commits: Vec<ObjectId>,
    pub base_parent: ObjectId,
    pub operations: Vec<PlannedOp>,
    pub branch: Option<String>,
}

/// Create an execution plan from a script
pub fn create_plan(repo: &Repository, script: &RebaseScript) -> Result<RebasePlan> {
    create_plan_with_opts(repo, script, &RangeOptions::default())
}

/// Create an execution plan from a script with options
pub fn create_plan_with_opts(
    repo: &Repository,
    script: &RebaseScript,
    opts: &RangeOptions,
) -> Result<RebasePlan> {
    // Resolve the range
    let range = if let Some(base) = &script.range.base {
        CommitRange::parse(&format!("{}..HEAD", base))?
    } else if let Some(from) = &script.range.from {
        let to = script.range.to.as_deref().unwrap_or("HEAD");
        CommitRange::parse(&format!("{}..{}", from, to))?
    } else {
        return Err(RebaserError::ConfigValidation {
            message: "No range specified".to_string(),
        });
    };

    let commits: Vec<ObjectId> = repo
        .commits_in_range_with_opts(&range, opts)?
        .iter()
        .map(|c| c.id)
        .collect();

    let base_parent = repo.get_base_parent_with_opts(&range, opts)?;
    let branch = repo.current_branch()?;

    // Convert operations to planned operations
    let mut planned_ops = Vec::new();

    for op in &script.operations {
        match op {
            Operation::Reword(r) => {
                let oid = resolve_commit_ref(&r.commit, &commits)?;
                planned_ops.push(PlannedOp::Reword {
                    oid,
                    message: r.message.clone(),
                });
            }
            Operation::Squash(s) => {
                let oids: Vec<ObjectId> = s
                    .commits
                    .iter()
                    .map(|c| resolve_commit_ref(c, &commits))
                    .collect::<Result<_>>()?;
                planned_ops.push(PlannedOp::Squash {
                    oids,
                    message: s.message.clone(),
                });
            }
            Operation::Fixup(f) => {
                let oids: Vec<ObjectId> = f
                    .commits
                    .iter()
                    .map(|c| resolve_commit_ref(c, &commits))
                    .collect::<Result<_>>()?;
                planned_ops.push(PlannedOp::Fixup { oids });
            }
            Operation::Author(a) => {
                if a.commit.is_all() {
                    for &oid in &commits {
                        planned_ops.push(PlannedOp::Author {
                            oid,
                            name: a.author.name.clone(),
                            email: a.author.email.clone(),
                            time: a.author.time.clone(),
                        });
                    }
                } else {
                    let oid = resolve_commit_ref(&a.commit, &commits)?;
                    planned_ops.push(PlannedOp::Author {
                        oid,
                        name: a.author.name.clone(),
                        email: a.author.email.clone(),
                        time: a.author.time.clone(),
                    });
                }
            }
            Operation::Committer(c) => {
                if c.commit.is_all() {
                    for &oid in &commits {
                        planned_ops.push(PlannedOp::Committer {
                            oid,
                            name: c.committer.name.clone(),
                            email: c.committer.email.clone(),
                            time: c.committer.time.clone(),
                        });
                    }
                } else {
                    let oid = resolve_commit_ref(&c.commit, &commits)?;
                    planned_ops.push(PlannedOp::Committer {
                        oid,
                        name: c.committer.name.clone(),
                        email: c.committer.email.clone(),
                        time: c.committer.time.clone(),
                    });
                }
            }
            Operation::RemoveFile(r) => {
                if r.commit.is_all() {
                    for &oid in &commits {
                        planned_ops.push(PlannedOp::RemoveFile {
                            oid,
                            paths: r.paths.clone(),
                        });
                    }
                } else {
                    let oid = resolve_commit_ref(&r.commit, &commits)?;
                    planned_ops.push(PlannedOp::RemoveFile {
                        oid,
                        paths: r.paths.clone(),
                    });
                }
            }
            Operation::Reorder(r) => {
                planned_ops.push(PlannedOp::Reorder {
                    order: r.order.clone(),
                });
            }
            Operation::Drop(d) => {
                let index = match &d.commit {
                    CommitRef::Index(i) => *i,
                    CommitRef::Sha(s) => {
                        let oid = resolve_commit_ref(&d.commit, &commits)?;
                        commits
                            .iter()
                            .position(|c| *c == oid)
                            .ok_or_else(|| RebaserError::ObjectNotFound(s.clone()))?
                    }
                };
                planned_ops.push(PlannedOp::Drop { index });
            }
        }
    }

    Ok(RebasePlan {
        commits,
        base_parent,
        operations: planned_ops,
        branch,
    })
}

/// Resolve a CommitRef to an ObjectId
fn resolve_commit_ref(commit_ref: &CommitRef, commits: &[ObjectId]) -> Result<ObjectId> {
    match commit_ref {
        CommitRef::Index(i) => {
            if *i >= commits.len() {
                return Err(RebaserError::IndexOutOfRange {
                    index: *i,
                    max: commits.len() - 1,
                });
            }
            Ok(commits[*i])
        }
        CommitRef::Sha(s) => {
            if s == "all" {
                return Err(RebaserError::ConfigValidation {
                    message: "'all' not valid in this context".to_string(),
                });
            }
            // Find commit by SHA prefix
            let matches: Vec<_> = commits
                .iter()
                .filter(|c| c.to_string().starts_with(s))
                .collect();

            match matches.len() {
                0 => Err(RebaserError::ObjectNotFound(s.clone())),
                1 => Ok(*matches[0]),
                _ => Err(RebaserError::AmbiguousCommitRef(s.clone())),
            }
        }
    }
}
