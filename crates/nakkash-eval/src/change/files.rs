//! The files that differ between two trees: every file of either tree that
//! git does not ignore, tracked or not, compared by its bytes as it is in
//! the tree, so a candidate's uncommitted edits count.
//!
//! The files of a tree are what `git ls-files -z --cached --others
//! --exclude-standard` lists, NUL-separated, read with winnow. A file git
//! lists that is gone from the tree (deleted, not yet committed) is absent;
//! a link is compared by where it points; a submodule is refused.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::Serialize;
use winnow::combinator::{repeat, terminated};
use winnow::error::ModalResult;
use winnow::prelude::*;
use winnow::token::take_till;

use crate::rules::RepoPath;

/// How a file differs between the base and the candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// Only the candidate has it.
    Added,
    /// Only the base has it.
    Removed,
    /// Both have it, with other bytes.
    Modified,
}

/// One file that differs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct FileChange {
    /// Its path from either tree's top folder.
    pub path: RepoPath,
    /// How it differs.
    pub kind: FileKind,
}

/// The files of the tree at `root` that git does not ignore.
///
/// # Errors
/// An invalid diagnostic at `root` when git cannot list them (not a
/// checkout) or lists a path that is not one from the tree's top folder.
pub fn listed(root: &Path) -> Result<BTreeSet<RepoPath>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .map_err(|e| Diagnostic::io("run git in", root, &e))?;
    let refuse = |message: String| {
        Diagnostic::new(Kind::Invalid, message)
            .at(Place::other(root.display().to_string()))
            .expected("a git checkout whose files git lists")
    };
    if !output.status.success() {
        return Err(refuse(format!(
            "git cannot list its files: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let paths = parse(&output.stdout)
        .ok_or_else(|| refuse("git listed its files in another form".to_owned()))?;
    paths
        .into_iter()
        .map(|path| {
            let text = String::from_utf8(path.to_vec())
                .map_err(|_| refuse("git listed a path that is not UTF-8".to_owned()))?;
            RepoPath::try_from(text)
        })
        .collect()
}

/// The paths of `ls-files -z` output, each ended by a NUL; none when the
/// output is not of that form.
pub fn parse(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut input = bytes;
    let paths: Vec<&[u8]> = entries.parse_next(&mut input).ok()?;
    input.is_empty().then_some(paths)
}

/// Every NUL-ended path.
fn entries<'a>(input: &mut &'a [u8]) -> ModalResult<Vec<&'a [u8]>> {
    repeat(0.., terminated(take_till(1.., 0u8), 0u8)).parse_next(input)
}

/// The bytes a tree holds at `path`: a file's, a link's target, or none
/// when nothing is there.
///
/// # Errors
/// An I/O diagnostic when it cannot be read; an invalid one when git lists
/// a folder there (a submodule, whose code is not the tree's).
fn content(root: &Path, path: &RepoPath) -> Result<Option<Vec<u8>>> {
    let full = path.under(root);
    let metadata = match fs::symlink_metadata(&full) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Diagnostic::io("read", &full, &e)),
    };
    let read = match metadata.file_type().is_symlink() {
        true => fs::read_link(&full).map(|target| target.as_os_str().as_encoded_bytes().to_vec()),
        false if metadata.is_dir() => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("git lists the folder `{path}`, a submodule"),
            )
            .at(Place::other(root.display().to_string()))
            .expected("a tree without submodules, whose every file is its own"));
        }
        false => fs::read(&full),
    };
    read.map(Some)
        .map_err(|e| Diagnostic::io("read", &full, &e))
}

/// The files that differ between the trees at `base` and `candidate`, by
/// path.
///
/// # Errors
/// As [`listed`]; an I/O diagnostic when a file cannot be read.
pub fn changed(base: &Path, candidate: &Path) -> Result<Vec<FileChange>> {
    let paths: BTreeSet<RepoPath> = listed(base)?
        .into_iter()
        .chain(listed(candidate)?)
        .collect();
    let mut changes = Vec::new();
    for path in paths {
        let kind = match (content(base, &path)?, content(candidate, &path)?) {
            (None, None) => None,
            (None, Some(_)) => Some(FileKind::Added),
            (Some(_), None) => Some(FileKind::Removed),
            (Some(b), Some(c)) => (b != c).then_some(FileKind::Modified),
        };
        changes.extend(kind.map(|kind| FileChange { path, kind }));
    }
    Ok(changes)
}
