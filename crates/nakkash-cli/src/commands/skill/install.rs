//! What installing skills does to a skills folder, worked out before
//! anything is written: each file is created, replaced or left as it is.
//! A file that is there and differs is someone's change, so it is replaced
//! only when asked; without that, nothing at all is written.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nakkash_engine::{Diagnostic, Kind, Result};

use super::destination::file_path;
use super::embedded::Skill;

/// What installing does to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The file is not there: it is written.
    Create,
    /// The file is there with other bytes: it is written over, when asked.
    Replace,
    /// The file is there with the same bytes: nothing is done.
    Keep,
}

impl Action {
    /// What installing a file whose text is `wanted` does where `existing`
    /// is what the file holds, `None` when there is no file.
    pub fn of(existing: Option<&[u8]>, wanted: &str) -> Self {
        match existing {
            None => Action::Create,
            Some(bytes) if bytes == wanted.as_bytes() => Action::Keep,
            Some(_) => Action::Replace,
        }
    }

    /// Whether the action writes the file.
    pub fn writes(self) -> bool {
        self != Action::Keep
    }
}

/// One file of an install: where it goes, its text and what happens to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Where the file goes.
    pub path: PathBuf,
    /// What it holds once installed.
    pub text: &'static str,
    /// What installing does to it.
    pub action: Action,
}

/// Every file an install of `skills` into the skills folder `folder`
/// touches, in order, each with what installing does to it. `read` gives
/// what a file holds, `None` when there is no file; the plan itself writes
/// nothing.
pub fn plan(
    folder: &Path,
    skills: &[&Skill],
    read: impl Fn(&Path) -> Result<Option<Vec<u8>>>,
) -> Result<Vec<Step>> {
    skills
        .iter()
        .flat_map(|skill| skill.files.iter().map(move |file| (*skill, file)))
        .map(|(skill, file)| {
            let path = file_path(folder, skill, file);
            let action = Action::of(read(&path)?.as_deref(), file.text);
            Ok(Step {
                path,
                text: file.text,
                action,
            })
        })
        .collect()
}

/// Refuses a plan that replaces a file, unless `force`: a file that is
/// there and differs may hold someone's change. Every such file is named.
pub fn guard(steps: &[Step], force: bool) -> Result<()> {
    let differing: Vec<String> = steps
        .iter()
        .filter(|step| step.action == Action::Replace)
        .map(|step| format!("`{}`", step.path.display()))
        .collect();
    match force || differing.is_empty() {
        true => Ok(()),
        false => Err(Diagnostic::new(
            Kind::Conflict,
            format!(
                "{} {} already there and {} from the skill this nakkash carries",
                differing.join(", "),
                match differing.len() {
                    1 => "is",
                    _ => "are",
                },
                match differing.len() {
                    1 => "differs",
                    _ => "differ",
                },
            ),
        )
        .expected("`--force` to replace what differs")),
    }
}

/// What a file is read as for [`plan`]: its bytes, or `None` when there is
/// no file.
pub fn read_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Diagnostic::io("read", path, &e)),
    }
}

/// Writes every step that writes, creating the folders on the way.
pub fn apply(steps: &[Step]) -> Result<()> {
    for step in steps.iter().filter(|step| step.action.writes()) {
        if let Some(parent) = step.path.parent() {
            fs::create_dir_all(parent).map_err(|e| Diagnostic::io("create", parent, &e))?;
        }
        fs::write(&step.path, step.text).map_err(|e| Diagnostic::io("write", &step.path, &e))?;
    }
    Ok(())
}

/// One printed line of an install: what was done to a file, or with
/// `--dry-run` what would be.
#[derive(Debug, Clone, Copy)]
pub struct Line<'a> {
    /// The file and what happens to it.
    pub step: &'a Step,
    /// Whether nothing is written.
    pub dry_run: bool,
    /// Whether a differing file is replaced; without it, the line says the
    /// file differs, and [`guard`] refuses the install.
    pub force: bool,
}

impl fmt::Display for Line<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verb = match (self.step.action, self.dry_run, self.force) {
            (Action::Create, false, _) => "created",
            (Action::Create, true, _) => "would create",
            (Action::Replace, _, false) => "differs",
            (Action::Replace, false, true) => "replaced",
            (Action::Replace, true, true) => "would replace",
            (Action::Keep, _, _) => "unchanged",
        };
        write!(f, "{verb} {}", self.step.path.display())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/commands/skill/install.rs"]
mod tests;
