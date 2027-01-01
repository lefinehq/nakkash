//! The repository's own chores, run as `cargo xtask <task>` from anywhere
//! in the repository (the alias is in `.cargo/config.toml`).
//!
//! - `decisions check`: the decision records are well formed, no two share
//!   a number, and every link to one points at its file. CI's hygiene job
//!   runs it.
//! - `decisions fix`: points every link to a decision at its file.
//! - `decisions split`: moves records written into `decisions.md` into
//!   files of their own, then runs `fix`.
//! - `decisions next`: the number a new decision takes.
//! - `decisions list`: every record's number, title and file.
//! - `d18 check`: checks repository paths and text files for D18 naming
//!   and machine-specific home-path leaks. CI's hygiene job runs it.
//! - `changelog check [--base REV] [--head REV] [--waived]`: every fragment
//!   is well formed and, given a base, the change since it adds a fragment
//!   if it touches `crates/`. CI's hygiene job runs it on pull requests.
//! - `changelog assemble [--release VERSION --date YYYY-MM-DD]`: moves the
//!   fragments into `CHANGELOG.md`, the release step.
//! - `release targets`: lists supported release target triples.
//! - `release package --version VERSION --target TRIPLE --bin PATH --out DIR`:
//!   builds a release archive, `.tar.gz` or `.zip`, and its `.sha256` sidecar.
//! - `release checksums --dir DIR`: refreshes `.sha256` sidecars and writes
//!   `SHA256SUMS.txt` for all archives in `DIR`.
//! - `release verify --dir DIR`: verifies checksums and archive layout.
//! - `target [status] [--dir DIR] [--keep N]`: reports `target/` disk usage
//!   and reclaimable stale build artifacts.
//! - `target prune [--apply] [--keep N] [--dir DIR]`: removes stale
//!   incremental copies, superseded `.rcgu.o` objects, and old-hash artifacts
//!   (dry-run by default).
//!
//! It uses the standard library only, so the hygiene job builds it in
//! seconds.

mod changelog;
mod d18;
mod decisions;
mod release;
mod target;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use decisions::Place;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["decisions", "check"] => decisions_check(),
        ["decisions", "fix"] => decisions_fix().map(|_| ()),
        ["decisions", "split"] => decisions_split(),
        ["decisions", "next"] => {
            records().map(|(names, _)| println!("D{}", decisions::next(&names)))
        }
        ["decisions", "list"] => decisions_list(),
        ["d18", "check"] => d18_check(),
        ["changelog", "check", rest @ ..] => changelog_check(rest),
        ["changelog", "assemble", rest @ ..] => changelog_assemble(rest),
        ["release", "targets"] => release_targets(),
        ["release", "package", rest @ ..] => release_package(rest),
        ["release", "checksums", rest @ ..] => release_checksums(rest),
        ["release", "verify", rest @ ..] => release_verify(rest),
        ["target"] => target_status(&[]),
        ["target", "status", rest @ ..] => target_status(rest),
        ["target", "prune", rest @ ..] => target_prune(rest),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage: cargo xtask decisions check|fix|split|next|list
       cargo xtask d18 check
       cargo xtask changelog check [--base REV] [--head REV] [--waived]
       cargo xtask changelog assemble [--release VERSION --date YYYY-MM-DD]
       cargo xtask release targets
       cargo xtask release package --version VERSION --target TRIPLE --bin PATH --out DIR
       cargo xtask release checksums --dir DIR
       cargo xtask release verify --dir DIR
       cargo xtask target [status] [--dir DIR] [--keep N]
       cargo xtask target prune [--apply] [--keep N] [--dir DIR]";

/// The repository's root: two folders above this crate.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> Result<String, String> {
    fs::read_to_string(root().join(path)).map_err(|e| format!("{path}: {e}"))
}

fn write(path: &str, text: &str) -> Result<(), String> {
    fs::write(root().join(path), text).map_err(|e| format!("{path}: {e}"))
}

/// The `.md` files of a folder, by name, with their text.
fn folder(dir: &str) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    let entries = match fs::read_dir(root().join(dir)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(files),
        Err(e) => return Err(format!("{dir}: {e}")),
    };
    for entry in entries {
        let name = entry
            .map_err(|e| format!("{dir}: {e}"))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if name.ends_with(".md") {
            let text = read(&format!("{dir}/{name}"))?;
            files.push((name, text));
        }
    }
    files.sort();
    Ok(files)
}

/// Runs git in the repository's root and returns what it printed.
fn git(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The records' number-to-name table and the problems with the records.
fn records() -> Result<(BTreeMap<u32, String>, Vec<decisions::Problem>), String> {
    let files = folder(decisions::DIR)?;
    let index = read(decisions::INDEX)?;
    Ok(decisions::check_records(&files, &index))
}

/// The text files git tracks or would track whose links [`decisions::fix`]
/// reads: everything but the owned rasteriser in `vendor/` and this crate,
/// whose tests write links of every form.
fn linking_files() -> Result<Vec<String>, String> {
    let listed = git(&["ls-files", "--cached", "--others", "--exclude-standard"])?;
    Ok(listed
        .lines()
        .filter(|p| !p.starts_with("vendor/") && !p.starts_with("crates/xtask/"))
        .filter(|p| root().join(p).is_file())
        .map(str::to_owned)
        .collect())
}

/// Every link to a decision that is out of date, by file; written back when
/// `apply`. Returns the problems as lines to print.
fn links(names: &BTreeMap<u32, String>, apply: bool) -> Result<(usize, Vec<String>), String> {
    let mut changed = 0;
    let mut problems = Vec::new();
    for path in linking_files()? {
        // Binary files are not text and hold no links.
        let Ok(text) = fs::read_to_string(root().join(&path)) else {
            continue;
        };
        let (fixed, findings) = decisions::fix(&text, Place::of(&path), names);
        for f in &findings {
            match (&f.becomes, apply) {
                (None, _) => problems.push(format!(
                    "{path}:{}: `{}` names a decision no record has",
                    f.line, f.found
                )),
                (Some(to), false) => problems.push(format!(
                    "{path}:{}: `{}` should be `{to}`; run `cargo xtask decisions fix`",
                    f.line, f.found
                )),
                (Some(_), true) => changed += 1,
            }
        }
        if apply && fixed != text {
            write(&path, &fixed)?;
        }
    }
    Ok((changed, problems))
}

fn decisions_check() -> Result<(), String> {
    let (names, problems) = records()?;
    let mut lines: Vec<String> = problems
        .iter()
        .map(|p| format!("{}: {}", p.path, p.message))
        .collect();
    lines.extend(links(&names, false)?.1);
    if lines.is_empty() {
        println!(
            "{} decision records, numbered uniquely; every link points at its file; next is D{}",
            names.len(),
            decisions::next(&names)
        );
        return Ok(());
    }
    Err(format!(
        "{}\n{} problem(s) with the decision records",
        lines.join("\n"),
        lines.len()
    ))
}

fn decisions_fix() -> Result<usize, String> {
    let (names, problems) = records()?;
    if let Some(p) = problems.iter().find(|p| p.path != decisions::INDEX) {
        return Err(format!("{}: {}; fix the records first", p.path, p.message));
    }
    let (changed, problems) = links(&names, true)?;
    println!("{changed} link(s) now point at their decision's file");
    if problems.is_empty() {
        Ok(changed)
    } else {
        Err(problems.join("\n"))
    }
}

fn decisions_split() -> Result<(), String> {
    let index = read(decisions::INDEX)?;
    let (kept, moved) = decisions::split(&index);
    fs::create_dir_all(root().join(decisions::DIR))
        .map_err(|e| format!("{}: {e}", decisions::DIR))?;
    let existing = folder(decisions::DIR)?;
    for record in &moved {
        if let Some((name, _)) = existing
            .iter()
            .find(|(name, _)| decisions::file_number(name) == Some(record.number))
        {
            return Err(format!(
                "D{} is in {} already ({name}); take the next free number in the index first",
                record.number,
                decisions::DIR
            ));
        }
    }
    for record in &moved {
        let name = decisions::file_name(record.number, &record.title);
        write(&format!("{}/{name}", decisions::DIR), &record.text)?;
    }
    write(decisions::INDEX, &kept)?;
    println!("{} record(s) moved to {}", moved.len(), decisions::DIR);
    decisions_fix().map(|_| ())
}

fn decisions_list() -> Result<(), String> {
    for (name, text) in folder(decisions::DIR)? {
        let title = text.lines().next().and_then(decisions::heading);
        if let Some((number, title)) = title {
            println!("D{number}\t{title}\t{}/{name}", decisions::DIR);
        }
    }
    Ok(())
}

fn d18_check() -> Result<(), String> {
    let listed = git(&["ls-files", "--cached", "--others", "--exclude-standard"])?;
    let mut checked = 0usize;
    let mut lines = Vec::new();
    for path in listed.lines() {
        if d18::is_skipped(path) {
            continue;
        }
        let full = root().join(path);
        if !full.is_file() {
            continue;
        }
        for finding in d18::check_path(path) {
            lines.push(d18::format_finding(&finding));
        }
        // Binary files are not valid UTF-8 and are skipped for text scanning.
        let Ok(text) = fs::read_to_string(&full) else {
            continue;
        };
        checked += 1;
        for finding in d18::check_text(path, &text) {
            lines.push(d18::format_finding(&finding));
        }
    }
    if lines.is_empty() {
        println!("{checked} text file(s) checked for D18 naming and path hygiene, 0 problem(s)");
        return Ok(());
    }
    Err(format!(
        "{}\n{} D18 hygiene problem(s)",
        lines.join("\n"),
        lines.len()
    ))
}

/// The value after `flag` in `args`, if the flag is there.
fn value<'a>(args: &[&'a str], flag: &str) -> Result<Option<&'a str>, String> {
    match args.iter().position(|a| *a == flag) {
        None => Ok(None),
        Some(i) => args
            .get(i + 1)
            .copied()
            .map(Some)
            .ok_or_else(|| format!("{flag} takes a value")),
    }
}

/// Every fragment, parsed, or every problem with them.
fn fragments() -> Result<Vec<changelog::Fragment>, String> {
    let mut parsed = Vec::new();
    let mut problems = Vec::new();
    for (file, text) in folder(changelog::DIR)? {
        if file == changelog::README {
            continue;
        }
        match changelog::parse(&file, &text) {
            Ok(f) => parsed.push(f),
            Err(e) => problems.push(e),
        }
    }
    if problems.is_empty() {
        Ok(parsed)
    } else {
        Err(problems.join("\n"))
    }
}

fn changelog_check(args: &[&str]) -> Result<(), String> {
    let known = ["--base", "--head", "--waived"];
    if let Some(a) = args
        .iter()
        .find(|a| a.starts_with("--") && !known.contains(a))
    {
        return Err(format!("unknown option {a}\n{USAGE}"));
    }
    let count = fragments()?.len();
    let Some(base) = value(args, "--base")? else {
        println!("{count} changelog fragment(s), all well formed");
        return Ok(());
    };
    let head = value(args, "--head")?.unwrap_or("HEAD");
    let range = format!("{base}...{head}");
    let changed: Vec<String> = git(&["diff", "--name-only", "--diff-filter=d", &range])?
        .lines()
        .map(str::to_owned)
        .collect();
    let messages = git(&["log", "--format=%B", &format!("{base}..{head}")])?;
    if args.contains(&"--waived") || !changelog::lacks_entry(&changed, &messages) {
        println!(
            "{count} changelog fragment(s), all well formed; the change has its entry or needs none"
        );
        return Ok(());
    }
    Err(format!(
        "this change touches crates/ but adds no changelog fragment: add {}/<branch>.<kind>.md \
         (kind: {}; see {}/{}), or, if it changes nothing a user sees, put the trailer `{}` \
         in a commit message or the label `no-changelog` on the pull request",
        changelog::DIR,
        changelog::KINDS.join(", "),
        changelog::DIR,
        changelog::README,
        changelog::NO_ENTRY
    ))
}

/// When a fragment was added, as a Unix time from git; a fragment git does
/// not have yet is the newest.
fn added_at(file: &str) -> Result<u64, String> {
    let path = format!("{}/{file}", changelog::DIR);
    let out = git(&["log", "--diff-filter=A", "--format=%ct", "-1", "--", &path])?;
    Ok(out.trim().parse().unwrap_or(u64::MAX))
}

fn changelog_assemble(args: &[&str]) -> Result<(), String> {
    let version = value(args, "--release")?;
    let date = value(args, "--date")?;
    if version.is_some() != date.is_some() {
        return Err("--release and --date go together".to_owned());
    }
    let mut parsed = Vec::new();
    for fragment in fragments()? {
        parsed.push((added_at(&fragment.file)?, fragment));
    }
    // Newest first, as the changelog lists entries.
    parsed.sort_by(|(a, fa), (b, fb)| b.cmp(a).then_with(|| fa.file.cmp(&fb.file)));
    let parsed: Vec<_> = parsed.into_iter().map(|(_, f)| f).collect();
    let mut text = changelog::assemble(&read(changelog::CHANGELOG)?, &parsed)?;
    if let (Some(version), Some(date)) = (version, date) {
        text = changelog::release(&text, version, date)?;
    }
    write(changelog::CHANGELOG, &text)?;
    for f in &parsed {
        let path = format!("{}/{}", changelog::DIR, f.file);
        fs::remove_file(root().join(&path)).map_err(|e| format!("{path}: {e}"))?;
    }
    println!(
        "{} fragment(s) moved into {}{}",
        parsed.len(),
        changelog::CHANGELOG,
        version.map_or(String::new(), |v| format!(", released as {v}"))
    );
    Ok(())
}

fn required_value<'a>(args: &[&'a str], flag: &str) -> Result<&'a str, String> {
    value(args, flag)?.ok_or_else(|| format!("missing required option {flag}\n{USAGE}"))
}

fn reject_unknown_flags(args: &[&str], known: &[&str]) -> Result<(), String> {
    if let Some(a) = args
        .iter()
        .find(|a| a.starts_with("--") && !known.contains(a))
    {
        return Err(format!("unknown option {a}\n{USAGE}"));
    }
    Ok(())
}

fn release_targets() -> Result<(), String> {
    for spec in release::TARGETS {
        println!("{}\t{}\t{}", spec.triple, spec.label, spec.bin_name);
    }
    Ok(())
}

fn release_package(args: &[&str]) -> Result<(), String> {
    reject_unknown_flags(args, &["--version", "--target", "--bin", "--out"])?;
    let version = required_value(args, "--version")?;
    let target = required_value(args, "--target")?;
    let bin = Path::new(required_value(args, "--bin")?);
    let out = Path::new(required_value(args, "--out")?);
    let packaged = release::package_archive(&root(), version, target, bin, out)?;
    println!(
        "packaged {} ({} bytes, sha256 {})",
        packaged.archive, packaged.bytes, packaged.sha256
    );
    Ok(())
}

fn release_checksums(args: &[&str]) -> Result<(), String> {
    reject_unknown_flags(args, &["--dir"])?;
    let dir = Path::new(required_value(args, "--dir")?);
    let rows = release::write_checksums(dir)?;
    println!(
        "wrote {} checksum(s) to {}/{}",
        rows.len(),
        dir.display(),
        release::CHECKSUMS_FILE
    );
    Ok(())
}

fn release_verify(args: &[&str]) -> Result<(), String> {
    reject_unknown_flags(args, &["--dir"])?;
    let dir = Path::new(required_value(args, "--dir")?);
    let count = release::verify_dir(dir)?;
    println!("verified {count} release archive(s) in {}", dir.display());
    Ok(())
}

fn resolve_target_dir(args: &[&str]) -> Result<PathBuf, String> {
    let raw = if let Some(dir) = value(args, "--dir")? {
        PathBuf::from(dir)
    } else if let Ok(env_dir) = std::env::var("CARGO_TARGET_DIR")
        && !env_dir.is_empty()
    {
        let p = PathBuf::from(env_dir);
        if p.is_absolute() { p } else { root().join(p) }
    } else {
        root().join("target")
    };
    Ok(fs::canonicalize(&raw).unwrap_or(raw))
}

fn parse_keep(args: &[&str]) -> Result<usize, String> {
    match value(args, "--keep")? {
        None => Ok(target::DEFAULT_KEEP),
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| format!("invalid `--keep` value `{raw}`; expected a positive integer")),
    }
}

fn target_status(args: &[&str]) -> Result<(), String> {
    reject_unknown_flags(args, &["--dir", "--keep"])?;
    let dir = resolve_target_dir(args)?;
    let keep = parse_keep(args)?;
    let report = target::inspect(&dir, keep)?;
    print!("{}", target::format_status(&report));
    Ok(())
}

fn target_prune(args: &[&str]) -> Result<(), String> {
    reject_unknown_flags(args, &["--apply", "--dir", "--keep"])?;
    let dir = resolve_target_dir(args)?;
    let keep = parse_keep(args)?;
    let apply = args.contains(&"--apply");
    let plan = target::plan_prune(&dir, keep)?;
    if apply {
        let outcome = target::apply_prune(&dir, &plan)?;
        print!("{}", target::format_prune_summary(&plan, true));
        if outcome.removed_entries != plan.entries.len() {
            println!(
                "removed {} entries ({} files, {})",
                outcome.removed_entries,
                outcome.removed_files,
                target::format_bytes(outcome.freed_bytes)
            );
        }
    } else {
        print!("{}", target::format_prune_summary(&plan, false));
    }
    Ok(())
}
