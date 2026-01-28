use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "rebaser")]
#[command(version, about = "Non-interactive git rebasing")]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalOpts,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Parser, Debug)]
pub struct GlobalOpts {
    /// Repository path (defaults to current directory)
    #[arg(long, short = 'C', global = true)]
    pub repo: Option<PathBuf>,

    /// Dry run - show what would be done without making changes
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Verbose output
    #[arg(long, short, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Force operation even if working tree is dirty
    #[arg(long, global = true)]
    pub force: bool,

    /// Skip merge commits in the range instead of erroring
    #[arg(long, global = true)]
    pub skip_merges: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Execute a rebase script from a TOML file
    Run(RunArgs),

    /// Validate a TOML script without executing
    Validate(ValidateArgs),

    /// Generate a template TOML script from a commit range
    Init(InitArgs),

    /// Show commits in range with indices
    List(ListArgs),

    /// Change commit author
    Author(AuthorArgs),

    /// Change commit committer
    Committer(CommitterArgs),

    /// Reword commit message
    Reword(RewordArgs),

    /// Remove files from commits
    RemoveFiles(RemoveFilesArgs),

    /// Squash commits together
    Squash(SquashArgs),

    /// Fixup commits (squash without message)
    Fixup(FixupArgs),

    /// Reorder commits
    Reorder(ReorderArgs),

    /// Drop commits
    Drop(DropArgs),

    /// Abort an in-progress rebase and restore original state
    Abort,

    /// Show status of in-progress rebase
    Status,
}

#[derive(Parser, Debug)]
pub struct RunArgs {
    /// Path to TOML script file
    pub script: PathBuf,

    /// Create backup ref before rebasing
    #[arg(long, default_value = "true")]
    pub backup: bool,
}

#[derive(Parser, Debug)]
pub struct ValidateArgs {
    /// Path to TOML script file
    pub script: PathBuf,
}

#[derive(Parser, Debug)]
pub struct InitArgs {
    /// Commit range (e.g., HEAD~5, main..HEAD, abc123..def456)
    pub range: String,

    /// Output file path (defaults to stdout)
    #[arg(long, short)]
    pub output: Option<PathBuf>,
}

#[derive(Parser, Debug)]
pub struct ListArgs {
    /// Commit range
    #[arg(default_value = "HEAD~10..HEAD")]
    pub range: String,

    /// Output format
    #[arg(long, value_enum, default_value = "table")]
    pub format: ListFormat,
}

#[derive(Clone, ValueEnum, Debug)]
pub enum ListFormat {
    Table,
    Json,
    Toml,
}

#[derive(Parser, Debug)]
pub struct AuthorArgs {
    /// Commit(s) to modify (SHA, HEAD~N, or range)
    #[arg(required = true)]
    pub commits: Vec<String>,

    /// Author name
    #[arg(long)]
    pub name: Option<String>,

    /// Author email
    #[arg(long)]
    pub email: Option<String>,

    /// Author timestamp (ISO 8601 or Unix timestamp)
    #[arg(long)]
    pub time: Option<String>,
}

#[derive(Parser, Debug)]
pub struct CommitterArgs {
    /// Commit(s) to modify
    #[arg(required = true)]
    pub commits: Vec<String>,

    #[arg(long)]
    pub name: Option<String>,

    #[arg(long)]
    pub email: Option<String>,

    #[arg(long)]
    pub time: Option<String>,
}

#[derive(Parser, Debug)]
pub struct RewordArgs {
    /// Commit to reword
    pub commit: String,

    /// New commit message
    #[arg(long, short)]
    pub message: Option<String>,

    /// Read message from file
    #[arg(long, short = 'F')]
    pub file: Option<PathBuf>,

    /// Read message from stdin
    #[arg(long)]
    pub stdin: bool,
}

#[derive(Parser, Debug)]
pub struct RemoveFilesArgs {
    /// Commit range or specific commits
    #[arg(required = true)]
    pub commits: Vec<String>,

    /// File paths or glob patterns to remove
    #[arg(long, short, required = true)]
    pub paths: Vec<String>,
}

#[derive(Parser, Debug)]
pub struct SquashArgs {
    /// Commits to squash (first becomes base)
    #[arg(required = true, num_args = 2..)]
    pub commits: Vec<String>,

    /// Combined commit message
    #[arg(long, short)]
    pub message: Option<String>,
}

#[derive(Parser, Debug)]
pub struct FixupArgs {
    /// Commits to fixup (last N commits into first)
    #[arg(required = true, num_args = 2..)]
    pub commits: Vec<String>,
}

#[derive(Parser, Debug)]
pub struct ReorderArgs {
    /// New commit order as comma-separated indices or SHAs
    #[arg(required = true)]
    pub order: String,

    /// Base commit (start of range)
    #[arg(long)]
    pub base: Option<String>,
}

#[derive(Parser, Debug)]
pub struct DropArgs {
    /// Commits to drop
    #[arg(required = true)]
    pub commits: Vec<String>,
}
