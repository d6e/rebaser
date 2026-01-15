use gix::ObjectId;

use crate::error::Result;

/// Information about a commit for display and manipulation
#[derive(Debug, Clone)]
pub struct CommitInfo {
    pub oid: ObjectId,
    pub short_id: String,
    pub message: String,
    pub author_name: String,
    pub author_email: String,
    pub author_time: gix::date::Time,
    pub committer_name: String,
    pub committer_email: String,
    pub committer_time: gix::date::Time,
}

impl CommitInfo {
    /// Extract info from a gix commit
    pub fn from_commit(commit: &gix::Commit) -> Result<Self> {
        let decoded = commit.decode().map_err(|e| {
            crate::error::RebaserError::Git(format!("Failed to decode commit: {}", e))
        })?;

        let oid = commit.id;
        let short_id = oid.to_string()[..7].to_string();

        let message = decoded.message.to_string();
        let first_line = message.lines().next().unwrap_or("").to_string();

        Ok(Self {
            oid,
            short_id,
            message: first_line,
            author_name: decoded.author().name.to_string(),
            author_email: decoded.author().email.to_string(),
            author_time: decoded.author().time,
            committer_name: decoded.committer().name.to_string(),
            committer_email: decoded.committer().email.to_string(),
            committer_time: decoded.committer().time,
        })
    }
}
