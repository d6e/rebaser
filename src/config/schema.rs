use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebaseScript {
    pub range: RangeConfig,
    #[serde(default)]
    pub operations: Vec<Operation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RangeConfig {
    /// Base branch/commit (implies base..HEAD)
    pub base: Option<String>,
    /// Start of range
    pub from: Option<String>,
    /// End of range (defaults to HEAD)
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Operation {
    Reword(RewordOp),
    Squash(SquashOp),
    Fixup(FixupOp),
    Author(AuthorOp),
    Committer(CommitterOp),
    RemoveFile(RemoveFileOp),
    Reorder(ReorderOp),
    Drop(DropOp),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RewordOp {
    pub commit: CommitRef,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SquashOp {
    pub commits: Vec<CommitRef>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixupOp {
    pub commits: Vec<CommitRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorOp {
    pub commit: CommitRef,
    pub author: SignatureConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitterOp {
    pub commit: CommitRef,
    pub committer: SignatureConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignatureConfig {
    pub name: Option<String>,
    pub email: Option<String>,
    pub time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveFileOp {
    pub commit: CommitRef,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReorderOp {
    pub order: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DropOp {
    pub commit: CommitRef,
}

/// Reference to a commit: by index, SHA prefix, or "all"
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CommitRef {
    Index(usize),
    Sha(String),
}

impl CommitRef {
    pub fn is_all(&self) -> bool {
        matches!(self, CommitRef::Sha(s) if s == "all")
    }
}
