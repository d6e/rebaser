use std::path::Path;

use clap::Parser;

use rebaser::cli::{Cli, Commands, GlobalOpts, ListFormat};
use rebaser::config::{parse_script, CommitRange};
use rebaser::core::commit::CommitInfo;
use rebaser::core::{RangeOptions, Repository};
use rebaser::engine::executor::{execute_plan, ExecuteOptions};
use rebaser::engine::planner::create_plan_with_opts;
use rebaser::engine::rollback;
use rebaser::error::Result;

fn range_opts(global: &GlobalOpts) -> RangeOptions {
    RangeOptions {
        skip_merges: global.skip_merges,
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    // Open repository
    let repo = if let Some(path) = &cli.global.repo {
        Repository::open(path)?
    } else {
        Repository::discover()?
    };

    match cli.command {
        Commands::Run(args) => cmd_run(&repo, &args.script, args.backup, &cli.global)?,
        Commands::Validate(args) => cmd_validate(&args.script)?,
        Commands::Init(args) => cmd_init(&repo, &args.range, args.output.as_deref(), &cli.global)?,
        Commands::List(args) => cmd_list(&repo, &args.range, &args.format, &cli.global)?,
        Commands::Abort => cmd_abort(&repo)?,
        Commands::Status => cmd_status(&repo)?,
        Commands::Author(args) => {
            cmd_author(&repo, &args.commits, args.name, args.email, args.time, &cli.global)?
        }
        Commands::Committer(args) => {
            cmd_committer(&repo, &args.commits, args.name, args.email, args.time, &cli.global)?
        }
        Commands::Reword(args) => {
            let message = get_message(args.message, args.file.as_deref(), args.stdin)?;
            cmd_reword(&repo, &args.commit, &message, &cli.global)?
        }
        Commands::RemoveFiles(args) => {
            cmd_remove_files(&repo, &args.commits, &args.paths, &cli.global)?
        }
        Commands::Squash(args) => {
            cmd_squash(&repo, &args.commits, args.message.as_deref(), &cli.global)?
        }
        Commands::Fixup(args) => cmd_fixup(&repo, &args.commits, &cli.global)?,
        Commands::Reorder(args) => {
            cmd_reorder(&repo, &args.order, args.base.as_deref(), &cli.global)?
        }
        Commands::Drop(args) => cmd_drop(&repo, &args.commits, &cli.global)?,
    }

    Ok(())
}

fn cmd_run(
    repo: &Repository,
    script_path: &Path,
    backup: bool,
    global: &GlobalOpts,
) -> Result<()> {
    let script = parse_script(script_path)?;
    let plan = create_plan_with_opts(repo, &script, &range_opts(global))?;

    let opts = ExecuteOptions {
        dry_run: global.dry_run,
        backup,
        force: global.force,
    };

    execute_plan(repo, &plan, &opts)?;

    if global.dry_run {
        println!("Dry run complete. No changes made.");
    } else {
        println!("Rebase complete.");
    }

    Ok(())
}

fn cmd_validate(script_path: &Path) -> Result<()> {
    let script = parse_script(script_path)?;
    println!("Script is valid.");
    println!("Range: {:?}", script.range);
    println!("Operations: {}", script.operations.len());
    Ok(())
}

fn cmd_init(
    repo: &Repository,
    range_str: &str,
    output: Option<&Path>,
    global: &GlobalOpts,
) -> Result<()> {
    let range = CommitRange::parse(range_str)?;
    let commits = repo.commits_in_range_with_opts(&range, &range_opts(global))?;

    let mut toml = String::new();
    toml.push_str("[range]\n");
    toml.push_str(&format!("from = \"{}\"\n\n", range_str));

    toml.push_str("# Operations to perform on commits\n");
    toml.push_str("# Available types: reword, squash, fixup, author, committer, remove-file, reorder, drop\n\n");

    for (i, commit) in commits.iter().enumerate() {
        let info = CommitInfo::from_commit(commit)?;
        toml.push_str(&format!(
            "# {} {} {}\n",
            i, info.short_id, info.message
        ));
    }

    toml.push_str("\n# Example operations:\n");
    toml.push_str("# [[operations]]\n");
    toml.push_str("# type = \"reword\"\n");
    toml.push_str("# commit = 0\n");
    toml.push_str("# message = \"new message\"\n");

    if let Some(path) = output {
        std::fs::write(path, &toml)?;
        println!("Template written to {}", path.display());
    } else {
        print!("{}", toml);
    }

    Ok(())
}

fn cmd_list(
    repo: &Repository,
    range_str: &str,
    format: &ListFormat,
    global: &GlobalOpts,
) -> Result<()> {
    let range = CommitRange::parse(range_str)?;
    let commits = repo.commits_in_range_with_opts(&range, &range_opts(global))?;

    let infos: Vec<CommitInfo> = commits
        .iter()
        .map(CommitInfo::from_commit)
        .collect::<Result<_>>()?;

    match format {
        ListFormat::Table => {
            for (i, info) in infos.iter().enumerate() {
                println!("{:>3}  {}  {}", i, info.short_id, info.message);
            }
        }
        ListFormat::Json => {
            let json: Vec<_> = infos
                .iter()
                .enumerate()
                .map(|(i, info)| {
                    serde_json::json!({
                        "index": i,
                        "sha": info.oid.to_string(),
                        "short_sha": info.short_id,
                        "message": info.message,
                        "author_name": info.author_name,
                        "author_email": info.author_email,
                    })
                })
                .collect();
            println!("{}", serde_json::to_string_pretty(&json).unwrap());
        }
        ListFormat::Toml => {
            for (i, info) in infos.iter().enumerate() {
                println!("[[commits]]");
                println!("index = {}", i);
                println!("sha = \"{}\"", info.oid);
                println!("message = \"{}\"", info.message.replace('"', "\\\""));
                println!();
            }
        }
    }

    Ok(())
}

fn cmd_abort(repo: &Repository) -> Result<()> {
    if !rollback::is_rebase_in_progress(repo) {
        println!("No rebase in progress.");
        return Ok(());
    }

    rollback::abort_rebase(repo)?;
    println!("Rebase aborted. Original state restored.");
    Ok(())
}

fn cmd_status(repo: &Repository) -> Result<()> {
    if !rollback::is_rebase_in_progress(repo) {
        println!("No rebase in progress.");
        return Ok(());
    }

    let state = rollback::read_state(repo)?;
    println!("Rebase in progress:");
    println!("  Started: {}", state.started_at);
    println!("  Original HEAD: {}", state.original_head);
    println!("  Backup ref: {}", state.backup_ref);
    if let Some(branch) = &state.branch {
        println!("  Branch: {}", branch);
    }

    Ok(())
}

fn cmd_author(
    repo: &Repository,
    commits: &[String],
    name: Option<String>,
    email: Option<String>,
    time: Option<String>,
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::config::schema::SignatureConfig;
    use rebaser::ops::author::change_author;

    let config = SignatureConfig { name, email, time };
    let head_oid = repo.resolve_rev("HEAD")?;
    let mut new_head = None;

    for commit_ref in commits {
        let oid = repo.resolve_rev(commit_ref)?;

        if global.dry_run {
            println!("Would change author of {}", &oid.to_string()[..7]);
            continue;
        }

        let new_oid = change_author(repo, oid, &config, None)?;
        println!("Changed author: {} -> {}", &oid.to_string()[..7], &new_oid.to_string()[..7]);

        if oid == head_oid {
            new_head = Some(new_oid);
        }
    }

    if let Some(oid) = new_head {
        update_head(repo, oid)?;
    }

    Ok(())
}

fn cmd_committer(
    repo: &Repository,
    commits: &[String],
    name: Option<String>,
    email: Option<String>,
    time: Option<String>,
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::config::schema::SignatureConfig;
    use rebaser::ops::author::change_committer;

    let config = SignatureConfig { name, email, time };
    let head_oid = repo.resolve_rev("HEAD")?;
    let mut new_head = None;

    for commit_ref in commits {
        let oid = repo.resolve_rev(commit_ref)?;

        if global.dry_run {
            println!("Would change committer of {}", &oid.to_string()[..7]);
            continue;
        }

        let new_oid = change_committer(repo, oid, &config, None)?;
        println!("Changed committer: {} -> {}", &oid.to_string()[..7], &new_oid.to_string()[..7]);

        if oid == head_oid {
            new_head = Some(new_oid);
        }
    }

    if let Some(oid) = new_head {
        update_head(repo, oid)?;
    }

    Ok(())
}

fn cmd_reword(
    repo: &Repository,
    commit_ref: &str,
    message: &str,
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::ops::reword::reword_commit;

    let oid = repo.resolve_rev(commit_ref)?;
    let head_oid = repo.resolve_rev("HEAD")?;

    if global.dry_run {
        println!("Would reword {} to: {}", &oid.to_string()[..7], message.lines().next().unwrap_or(""));
        return Ok(());
    }

    let new_oid = reword_commit(repo, oid, message, None)?;
    println!("Reworded: {} -> {}", &oid.to_string()[..7], &new_oid.to_string()[..7]);

    // Update HEAD if we modified it
    if oid == head_oid {
        update_head(repo, new_oid)?;
    }

    Ok(())
}

fn cmd_remove_files(
    repo: &Repository,
    commits: &[String],
    paths: &[String],
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::ops::remove_files::remove_files_from_commit;

    for commit_ref in commits {
        let oid = repo.resolve_rev(commit_ref)?;

        if global.dry_run {
            println!("Would remove {:?} from {}", paths, &oid.to_string()[..7]);
            continue;
        }

        let new_oid = remove_files_from_commit(repo, oid, paths, None)?;
        println!("Removed files: {} -> {}", &oid.to_string()[..7], &new_oid.to_string()[..7]);
    }

    Ok(())
}

fn cmd_squash(
    repo: &Repository,
    commits: &[String],
    message: Option<&str>,
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::ops::squash::squash_commits;

    let oids: Vec<_> = commits
        .iter()
        .map(|c| repo.resolve_rev(c))
        .collect::<Result<_>>()?;

    if global.dry_run {
        println!("Would squash {} commits", oids.len());
        return Ok(());
    }

    let new_oid = squash_commits(repo, &oids, message, None)?;
    println!("Squashed {} commits -> {}", oids.len(), &new_oid.to_string()[..7]);

    Ok(())
}

fn cmd_fixup(
    repo: &Repository,
    commits: &[String],
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::ops::squash::fixup_commits;

    let oids: Vec<_> = commits
        .iter()
        .map(|c| repo.resolve_rev(c))
        .collect::<Result<_>>()?;

    if global.dry_run {
        println!("Would fixup {} commits", oids.len());
        return Ok(());
    }

    let new_oid = fixup_commits(repo, &oids, None)?;
    println!("Fixed up {} commits -> {}", oids.len(), &new_oid.to_string()[..7]);

    Ok(())
}

fn cmd_reorder(
    repo: &Repository,
    order_str: &str,
    base: Option<&str>,
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::ops::reorder::reorder_commits;

    let order: Vec<usize> = order_str
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<std::result::Result<_, _>>()
        .map_err(|e| rebaser::error::RebaserError::ConfigValidation {
            message: format!("Invalid order: {}", e),
        })?;

    let base_ref = base.unwrap_or("HEAD~10");
    let range = CommitRange::parse(&format!("{}..HEAD", base_ref))?;
    let opts = range_opts(global);
    let commits = repo.commits_in_range_with_opts(&range, &opts)?;
    let oids: Vec<_> = commits.iter().map(|c| c.id).collect();
    let base_parent = repo.get_base_parent_with_opts(&range, &opts)?;

    if global.dry_run {
        println!("Would reorder commits to: {:?}", order);
        return Ok(());
    }

    let new_tip = reorder_commits(repo, &oids, &order, base_parent)?;
    println!("Reordered commits. New tip: {}", &new_tip.to_string()[..7]);

    Ok(())
}

fn cmd_drop(
    repo: &Repository,
    commits: &[String],
    global: &GlobalOpts,
) -> Result<()> {
    use rebaser::ops::drop::drop_commits;

    // For simplicity, we'll work with the last N commits
    let range = CommitRange::parse("HEAD~20..HEAD")?;
    let opts = range_opts(global);
    let all_commits = repo.commits_in_range_with_opts(&range, &opts)?;
    let all_oids: Vec<_> = all_commits.iter().map(|c| c.id).collect();

    // Find indices of commits to drop
    let mut drop_indices = Vec::new();
    for commit_ref in commits {
        let oid = repo.resolve_rev(commit_ref)?;
        if let Some(idx) = all_oids.iter().position(|o| *o == oid) {
            drop_indices.push(idx);
        }
    }

    if global.dry_run {
        println!("Would drop {} commits", drop_indices.len());
        return Ok(());
    }

    let base_parent = repo.get_base_parent_with_opts(&range, &opts)?;
    let new_tip = drop_commits(repo, &all_oids, &drop_indices, base_parent)?;
    println!("Dropped {} commits. New tip: {}", drop_indices.len(), &new_tip.to_string()[..7]);

    Ok(())
}

fn update_head(repo: &Repository, new_oid: gix::ObjectId) -> Result<()> {
    if let Some(branch) = repo.current_branch()? {
        let ref_name = format!("refs/heads/{}", branch);
        repo.update_ref(&ref_name, new_oid, "rebaser: update")?;
    }
    // Reset working tree
    let output = std::process::Command::new("git")
        .args(["reset", "--hard", &new_oid.to_string()])
        .current_dir(repo.workdir())
        .output()?;
    if !output.status.success() {
        return Err(rebaser::error::RebaserError::Git(format!(
            "Failed to reset: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}

fn get_message(
    message: Option<String>,
    file: Option<&Path>,
    stdin: bool,
) -> Result<String> {
    if let Some(msg) = message {
        return Ok(msg);
    }

    if let Some(path) = file {
        return Ok(std::fs::read_to_string(path)?);
    }

    if stdin {
        use std::io::Read;
        let mut buf = String::new();
        std::io::stdin().read_to_string(&mut buf)?;
        return Ok(buf);
    }

    Err(rebaser::error::RebaserError::ConfigValidation {
        message: "No message provided. Use -m, -F, or --stdin".to_string(),
    })
}
