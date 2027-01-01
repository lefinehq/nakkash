//! Where `nakkash skill install` puts the skills: a skills folder, which
//! holds one folder per skill, given by its path (`--dir`) or by one of
//! the shared conventions agents read (`--to`).
//!
//! The conventions are `.agents/skills` in a project and in the home
//! folder, which many agents read without naming any one of them (Codex
//! among them), and `.claude/skills` in a project and in the home folder,
//! which Claude Code reads instead. An agent that reads its skills from a
//! folder of its own takes that folder as `--dir`.

use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use nakkash_engine::{Diagnostic, Kind, Result};

use super::embedded::{File, Skill};

/// The skills folder of the shared convention, under a project or a home
/// folder.
pub const CONVENTION: &str = ".agents/skills";

/// The skills folder Claude Code reads, under a project or a home folder.
pub const CLAUDE_CONVENTION: &str = ".claude/skills";

/// The file every skill's folder holds, which marks a folder as one skill
/// rather than a folder of skills.
pub const SKILL_FILE: &str = "SKILL.md";

/// The `--to` values: a skills folder by convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Convention {
    /// `.agents/skills` in the current folder, for agents working in this
    /// project.
    Project,
    /// `.agents/skills` in your home folder, for every project.
    Home,
    /// `.claude/skills` in the current folder, for Claude Code in this
    /// project.
    ClaudeProject,
    /// `.claude/skills` in your home folder, for Claude Code in every
    /// project.
    ClaudeHome,
}

impl Convention {
    /// The skills folder this convention names, with `home` the user's home
    /// folder when there is one. The project's folder is relative, so what
    /// is printed reads as it was asked.
    pub fn folder(self, home: Option<&Path>) -> Result<PathBuf> {
        let in_home = |convention: &str, project: &str| {
            home.filter(|home| !home.as_os_str().is_empty())
                .map(|home| home.join(parts(convention)))
                .ok_or_else(|| {
                    Diagnostic::new(Kind::Missing, "there is no home folder to install into")
                        .expected(format!("`--dir <folder>` or `--to {project}`"))
                })
        };
        match self {
            Convention::Project => Ok(parts(CONVENTION)),
            Convention::Home => in_home(CONVENTION, "project"),
            Convention::ClaudeProject => Ok(parts(CLAUDE_CONVENTION)),
            Convention::ClaudeHome => in_home(CLAUDE_CONVENTION, "claude-project"),
        }
    }
}

/// The folder a convention writes with `/`, as the system writes it.
fn parts(convention: &str) -> PathBuf {
    convention.split('/').collect()
}

/// The skills folder asked for: by path or by convention, exactly one.
#[derive(Debug, Clone, PartialEq, Eq, Args)]
#[group(required = true, multiple = false)]
pub struct Target {
    /// The skills folder to install into, which holds one folder per
    /// skill; created if missing.
    #[arg(long, value_name = "DIR")]
    pub dir: Option<PathBuf>,
    /// A skills folder by convention: `.agents/skills` (read by Codex and
    /// many other agents) or `.claude/skills` (read by Claude Code), in this
    /// project or in your home folder.
    #[arg(long, value_enum)]
    pub to: Option<Convention>,
}

impl Target {
    /// The skills folder this target names, with `home` the user's home
    /// folder when there is one. `--dir` is taken as written.
    pub fn folder(&self, home: Option<&Path>) -> Result<PathBuf> {
        match (&self.dir, self.to) {
            (Some(dir), _) => Ok(dir.clone()),
            (None, Some(convention)) => convention.folder(home),
            (None, None) => Err(Diagnostic::new(Kind::Missing, "no skills folder was given")
                .expected("`--dir <folder>` or `--to project|home|claude-project|claude-home`")),
        }
    }
}

/// Where a file of a skill goes in the skills folder `folder`:
/// `<folder>/<skill>/<path>`, its `/`-separated path joined part by part.
pub fn file_path(folder: &Path, skill: &Skill, file: &File) -> PathBuf {
    file.path
        .split('/')
        .fold(folder.join(skill.name), |path, part| path.join(part))
}

/// Refuses a `folder` that is one skill's own folder, a mistake that
/// would put a skill inside another, where no agent looks for it.
/// `is_file` says whether a path is a file.
pub fn check_folder(folder: &Path, is_file: impl Fn(&Path) -> bool) -> Result<()> {
    match is_file(&folder.join(SKILL_FILE)) {
        true => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "`{}` holds a {SKILL_FILE}, so it is one skill's folder, not a folder of skills",
                folder.display()
            ),
        )
        .expected(match folder.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => {
                format!("the folder that holds it, `--dir {}`", parent.display())
            }
            _ => "the folder that holds it".to_owned(),
        })),
        false => Ok(()),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/commands/skill/destination.rs"]
mod tests;
