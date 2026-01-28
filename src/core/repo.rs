use std::path::Path;

use gix::ObjectId;

use crate::config::CommitRange;
use crate::error::{RebaserError, Result};

/// Options for retrieving commits in a range
#[derive(Debug, Clone, Default)]
pub struct RangeOptions {
    /// Skip merge commits instead of erroring
    pub skip_merges: bool,
}

/// Wrapper around gix::Repository with convenience methods
pub struct Repository {
    inner: gix::Repository,
}

impl Repository {
    /// Open a repository at the given path
    pub fn open(path: &Path) -> Result<Self> {
        let inner = gix::open(path).map_err(|e| RebaserError::Repository(e.to_string()))?;
        Ok(Self { inner })
    }

    /// Discover and open a repository from the current directory
    pub fn discover() -> Result<Self> {
        let inner = gix::discover(".").map_err(|e| RebaserError::Repository(e.to_string()))?;
        Ok(Self { inner })
    }

    /// Get the inner gix repository
    pub fn inner(&self) -> &gix::Repository {
        &self.inner
    }

    /// Resolve a revision string to an ObjectId
    pub fn resolve_rev(&self, rev: &str) -> Result<ObjectId> {
        self.inner
            .rev_parse_single(rev)
            .map(|r| r.detach())
            .map_err(|e| RebaserError::InvalidCommitRef(format!("{}: {}", rev, e)))
    }

    /// Get commits in a range, oldest first
    /// Uses git rev-list for reliable range parsing
    pub fn commits_in_range(&self, range: &CommitRange) -> Result<Vec<gix::Commit<'_>>> {
        self.commits_in_range_with_opts(range, &RangeOptions::default())
    }

    /// Get commits in a range with options
    pub fn commits_in_range_with_opts(
        &self,
        range: &CommitRange,
        opts: &RangeOptions,
    ) -> Result<Vec<gix::Commit<'_>>> {
        let range_str = range.to_range_string();
        let git_dir = self.workdir();

        // Use git rev-list to get commit OIDs in the range
        let output = std::process::Command::new("git")
            .args(["rev-list", "--reverse", &range_str])
            .current_dir(git_dir)
            .output()?;

        if !output.status.success() {
            return Err(RebaserError::InvalidRange(format!(
                "{}: {}",
                range_str,
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut commits = Vec::new();

        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            let oid = ObjectId::from_hex(line.as_bytes())
                .map_err(|e| RebaserError::Git(format!("Invalid OID '{}': {}", line, e)))?;

            let commit = self
                .inner
                .find_commit(oid)
                .map_err(|e| RebaserError::ObjectNotFound(format!("{}: {}", oid, e)))?;

            // Check for merge commits
            {
                let decoded = commit
                    .decode()
                    .map_err(|e| RebaserError::Git(format!("Failed to decode: {}", e)))?;

                if decoded.parents().count() > 1 {
                    if opts.skip_merges {
                        continue;
                    }
                    return Err(RebaserError::MergeCommitNotSupported(oid.to_string()));
                }
            }

            commits.push(commit);
        }

        if commits.is_empty() {
            return Err(RebaserError::EmptyRange);
        }

        Ok(commits)
    }

    /// Check if the working tree is dirty
    pub fn is_dirty(&self) -> Result<bool> {
        let output = std::process::Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(self.workdir())
            .output()?;

        Ok(!output.stdout.is_empty())
    }

    /// Get the current branch name
    pub fn current_branch(&self) -> Result<Option<String>> {
        let output = std::process::Command::new("git")
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .current_dir(self.workdir())
            .output()?;

        if !output.status.success() {
            return Ok(None);
        }

        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if branch == "HEAD" {
            Ok(None) // Detached HEAD
        } else {
            Ok(Some(branch))
        }
    }

    /// Update a branch reference to point to a new commit
    pub fn update_ref(&self, ref_name: &str, new_oid: ObjectId, reason: &str) -> Result<()> {
        let output = std::process::Command::new("git")
            .args([
                "update-ref",
                "-m",
                reason,
                ref_name,
                &new_oid.to_string(),
            ])
            .current_dir(self.workdir())
            .output()?;

        if !output.status.success() {
            return Err(RebaserError::Git(format!(
                "Failed to update ref: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        Ok(())
    }

    /// Get the repository working directory path
    pub fn workdir(&self) -> &Path {
        self.inner.work_dir().unwrap_or_else(|| self.inner.path())
    }

    /// Get the base commit (parent of first commit in range)
    pub fn get_base_parent(&self, range: &CommitRange) -> Result<ObjectId> {
        self.get_base_parent_with_opts(range, &RangeOptions::default())
    }

    /// Get the base commit with options
    pub fn get_base_parent_with_opts(
        &self,
        range: &CommitRange,
        opts: &RangeOptions,
    ) -> Result<ObjectId> {
        let commits = self.commits_in_range_with_opts(range, opts)?;
        if let Some(first) = commits.first() {
            let decoded = first
                .decode()
                .map_err(|e| RebaserError::Git(format!("Failed to decode: {}", e)))?;

            // Collect parents to avoid lifetime issues
            let parents: Vec<_> = decoded.parents().collect();

            if let Some(parent) = parents.first() {
                return Ok((*parent).into());
            }
        }
        Err(RebaserError::EmptyRange)
    }
}
