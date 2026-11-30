//! `nakkash fuzz`: scenes generated from the format's tables, judged by
//! metamorphic relations (D103). `calibrate` judges every relation on
//! generated scenes, so each rule's tolerance is measured before it is
//! trusted.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Subcommand};
use nakkash_engine::{Diagnostic, Kind, Result};
use nakkash_fuzz::exec::{Child, Limits, Runner};
use nakkash_fuzz::generate::Config;
use nakkash_fuzz::relation::calibrate::{Calibration, Settings, calibrate};
use nakkash_fuzz::relation::{RELATIONS, Relation, named};

/// The `nakkash fuzz` commands.
#[derive(Subcommand, Debug)]
pub enum FuzzCommand {
    /// Judge every relation, or those named, on scenes generated from
    /// seeds, and print for each how many it was tested on, could not be
    /// made of and was violated by, and the farthest a kept scene came.
    Calibrate(Calibrate),
}

/// The arguments of `nakkash fuzz calibrate`.
#[derive(Args, Debug)]
pub struct Calibrate {
    /// How many scenes, drawn from consecutive seeds.
    #[arg(long, default_value_t = 100)]
    pub seeds: u64,
    /// The first seed.
    #[arg(long, default_value_t = 0)]
    pub from: u64,
    /// The relations to judge, by name; every one when none is given.
    #[arg(long = "relation", value_name = "NAME")]
    pub relations: Vec<String>,
    /// How many scenes are judged at once, each probe in a child.
    #[arg(long, default_value_t = 4)]
    pub jobs: usize,
    /// The threads each probe draws on; also the most `threads` asks for.
    #[arg(long, default_value_t = 1)]
    pub probe_threads: usize,
    /// The longest a probe may run, in seconds.
    #[arg(long, default_value_t = 60)]
    pub probe_seconds: u64,
    /// The most resident memory a probe may hold, in MiB.
    #[arg(long, default_value_t = 2048)]
    pub probe_mib: u64,
    /// The most frames a scene lasts.
    #[arg(long, default_value_t = 24)]
    pub frames: i64,
    /// A folder of the run's own, for the files probes read.
    #[arg(long, default_value = "fuzz-work")]
    pub work: PathBuf,
    /// Where to write the calibration as JSON (`nakkash.Calibration.1`).
    #[arg(long)]
    pub out: Option<PathBuf>,
}

impl FuzzCommand {
    /// The folder the command works in.
    pub fn file(&self) -> Option<&Path> {
        match self {
            FuzzCommand::Calibrate(calibrate) => Some(&calibrate.work),
        }
    }

    /// Runs the command.
    pub fn run(self) -> Result<ExitCode> {
        match self {
            FuzzCommand::Calibrate(calibrate) => calibrate.run(),
        }
    }
}

impl Calibrate {
    /// Judges the relations and prints a row for each.
    fn run(self) -> Result<ExitCode> {
        let relations = self.relations()?;
        fs::create_dir_all(&self.work).map_err(|e| Diagnostic::io("create", &self.work, &e))?;
        let work = self
            .work
            .canonicalize()
            .map_err(|e| Diagnostic::io("open", &self.work, &e))?;
        let bin = std::env::current_exe()
            .map_err(|e| Diagnostic::new(Kind::Io, format!("this binary's path: {e}")))?;
        let runner = Runner::Child(Child {
            limits: Limits {
                wall_ms: self.probe_seconds.saturating_mul(1000),
                resident_mib: self.probe_mib,
            },
            threads: Some(self.probe_threads),
            ..Child::of(bin)
        });
        let settings = Settings {
            seeds: self.from..self.from.saturating_add(self.seeds),
            config: Config {
                frames: self.frames,
                ..Config::default()
            },
            relations,
            jobs: self.jobs,
        };
        let calibration = calibrate(&settings, &runner, &work);
        print!("{}", table(&calibration));
        if let Some(out) = &self.out {
            let text = serde_json::to_string_pretty(&calibration)
                .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
            fs::write(out, text + "\n").map_err(|e| Diagnostic::io("write", out, &e))?;
        }
        Ok(ExitCode::SUCCESS)
    }

    /// The relations named, or every one.
    fn relations(&self) -> Result<Vec<&'static Relation>> {
        match self.relations.is_empty() {
            true => Ok(RELATIONS.iter().collect()),
            false => self
                .relations
                .iter()
                .map(|name| {
                    named(name).ok_or_else(|| {
                        let all: Vec<&str> = RELATIONS.iter().map(|r| r.name).collect();
                        Diagnostic::new(Kind::UnknownName, format!("no relation `{name}`"))
                            .expected(format!("one of {}", all.join(", ")))
                    })
                })
                .collect(),
        }
    }
}

/// One line per relation: its counts, its farthest kept distance and the
/// seeds that violated it.
fn table(calibration: &Calibration) -> String {
    let mut out = String::new();
    for row in &calibration.relations {
        let farthest = row.farthest.map_or("-".to_owned(), |d| {
            format!(
                "largest {} mean {:.4} past {:.5}",
                d.largest, d.mean, d.past
            )
        });
        let seeds: Vec<String> = row.violated.iter().map(|v| v.seed.to_string()).collect();
        out.push_str(&format!(
            "{:16} tested {:4} unresolved {:4} violated {:4}  kept: {farthest}{}\n",
            row.name,
            row.tested,
            row.unresolved,
            row.violated.len(),
            match seeds.is_empty() {
                true => String::new(),
                false => format!("  seeds {}", seeds.join(",")),
            }
        ));
    }
    out
}
