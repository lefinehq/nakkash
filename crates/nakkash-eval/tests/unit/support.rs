//! What the unit tests share: scratch folders under the workspace's
//! `target/`, and git checkouts made in them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// An empty scratch folder for the test `name`, under the workspace's
/// `target/`, with links resolved.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/nakkash-eval-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Runs `git args` in `dir` with a fixed author and no signing, and
/// returns what it printed, trimmed; panics when git fails.
pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A git checkout in a scratch folder for `name`, with one committed
/// file, and its commit. The message names the checkout, so two checkouts
/// made in the same second still have different commits: tests tell base
/// records apart by their commit.
pub(crate) fn checkout(name: &str) -> (PathBuf, String) {
    let dir = scratch(name);
    fs::write(dir.join("a.txt"), "one").unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", &format!("first {name}")]);
    let commit = git(&dir, &["rev-parse", "HEAD"]);
    (dir, commit)
}
