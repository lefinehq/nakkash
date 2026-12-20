//! `nakkash skill install`: puts the agent skills this binary carries into
//! an agent's skills folder, so an agent can learn the write, check and
//! edit loop without a checkout of the repository.
//!
//! The skills are the repository's `skills/` folder, built in
//! ([`embedded`]). The folder they go into is given by path or by
//! convention ([`destination`]), and what installing does is worked out
//! before anything is written ([`install`]): a file that is there and
//! differs is replaced only with `--force`, and `--dry-run` prints the
//! plan and writes nothing.

use std::path::Path;
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Args, Subcommand};
use nakkash_engine::Result;

pub mod destination;
pub mod embedded;
pub mod install;

use destination::Target;
use install::Line;

/// The `nakkash skill` commands.
#[derive(Subcommand)]
pub enum SkillCommand {
    /// Install the agent skills this nakkash carries into an agent's skills
    /// folder: one folder per skill, holding its `SKILL.md`. A file that is
    /// there and differs is left alone unless `--force` is given.
    Install(Install),
}

/// The arguments of `nakkash skill install`.
#[derive(Args)]
pub struct Install {
    /// The skills to install, by name; every one when none is given.
    #[arg(value_name = "SKILL", value_parser = PossibleValuesParser::new(embedded::names()))]
    pub skills: Vec<String>,
    /// Where they go.
    #[command(flatten)]
    pub target: Target,
    /// Replace files that are there and differ from the skill.
    #[arg(long)]
    pub force: bool,
    /// Print what would be written, and write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

impl SkillCommand {
    /// The folder the command works on, when it was given as a path.
    pub fn file(&self) -> Option<&Path> {
        match self {
            SkillCommand::Install(install) => install.target.dir.as_deref(),
        }
    }

    /// Runs the command.
    pub fn run(self) -> Result<ExitCode> {
        match self {
            SkillCommand::Install(install) => install.run(),
        }
    }
}

impl Install {
    /// Installs the chosen skills, or with `--dry-run` prints what that
    /// would do. Prints one line per file.
    fn run(self) -> Result<ExitCode> {
        let folder = self.target.folder(std::env::home_dir().as_deref())?;
        destination::check_folder(&folder, Path::is_file)?;
        let steps = install::plan(&folder, &embedded::chosen(&self.skills), install::read_file)?;
        let print = || {
            for step in &steps {
                println!(
                    "{}",
                    Line {
                        step,
                        dry_run: self.dry_run,
                        force: self.force,
                    }
                );
            }
        };
        if self.dry_run {
            // The plan first, so a refusal still shows every file.
            print();
            install::guard(&steps, self.force)?;
        } else {
            install::guard(&steps, self.force)?;
            install::apply(&steps)?;
            print();
        }
        Ok(ExitCode::SUCCESS)
    }
}
