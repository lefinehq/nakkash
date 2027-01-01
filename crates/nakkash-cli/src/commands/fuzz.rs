//! `nakkash fuzz`: scenes generated from the format's tables, judged by
//! metamorphic relations (D103). `calibrate` judges every relation on
//! generated scenes, so each rule's tolerance is measured before it is
//! trusted; `run` is the fuzz loop, guided by a coverage build when given
//! one, handing every violation to the reduction and filing it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Subcommand};
use nakkash_engine::{Diagnostic, Kind, Result};
use nakkash_fuzz::campaign::{self, Coverage, Probes, Report, Settings as RunSettings};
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
    /// Run the fuzz loop: scenes drawn and mutated, each probed for a
    /// crash and judged by a relation in turn, kept when they reach code no
    /// case reached (with `--coverage-bin`), and every violation reduced
    /// and filed under the run's `findings/`. With `--stats`, also what
    /// it cost and reached.
    Run(Run),
}

/// How a probe is bounded, and how the scenes are drawn: what both
/// commands share.
#[derive(Args, Debug)]
pub struct Probing {
    /// The relations to judge, by name; every one when none is given.
    #[arg(long = "relation", value_name = "NAME")]
    pub relations: Vec<String>,
    /// The most resident memory a probe may hold, in MiB.
    #[arg(long, default_value_t = 2048)]
    pub probe_mib: u64,
    /// The most frames a scene lasts.
    #[arg(long, default_value_t = 24)]
    pub frames: i64,
}

/// The arguments of `nakkash fuzz run`.
#[derive(Args, Debug)]
pub struct Run {
    /// The run's folder: `corpus/`, `findings/` and `run.json`.
    #[arg(long, default_value = "fuzz-run")]
    pub out: PathBuf,
    /// The longest the run lasts, in minutes.
    #[arg(long, default_value_t = 10.0)]
    pub minutes: f64,
    /// The most cases it runs.
    #[arg(long)]
    pub cases: Option<u64>,
    /// The seed every case's draws start from.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// How many cases run at once.
    #[arg(long, default_value_t = 2)]
    pub jobs: usize,
    /// The threads a probe of the production conditions draws on; a run
    /// holds at most jobs times this many.
    #[arg(long, default_value_t = 2)]
    pub production_threads: usize,
    /// A nakkash built with coverage counters and `--cfg
    /// nakkash_coverage`: each case's first probe runs there, and what it
    /// reached guides the run.
    #[arg(long, requires = "profile_tools")]
    pub coverage_bin: Option<PathBuf>,
    /// The toolchain's `lib/rustlib/<host>/bin` folder, holding the profile
    /// tool the coverage build's counters are merged by.
    #[arg(long)]
    pub profile_tools: Option<PathBuf>,
    /// Count what cases reach but let it guide nothing: the baseline.
    #[arg(long)]
    pub unguided: bool,
    /// The share of cases drawn afresh once the corpus holds scenes.
    #[arg(long, default_value_t = 0.25)]
    pub generate: f64,
    /// The most reductions of one signature.
    #[arg(long, default_value_t = 2)]
    pub reductions: u32,
    /// The most scenes an unguided corpus holds.
    #[arg(long, default_value_t = 256)]
    pub reservoir: usize,
    /// The most swap the machine may add before the run stops, in MiB.
    #[arg(long, default_value_t = 64)]
    pub swap_mib: u64,
    /// How often the timeline is sampled, in seconds.
    #[arg(long, default_value_t = 60.0)]
    pub sample_seconds: f64,
    /// The longest a probe may run, in seconds. A small generated scene is
    /// checked and drawn in a second or two, five on a loaded machine; one
    /// that runs past this is filed as a limit finding.
    #[arg(long, default_value_t = 30)]
    pub probe_seconds: u64,
    /// How probes are bounded and scenes drawn.
    #[command(flatten)]
    pub probing: Probing,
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
    /// How many scenes are judged at once, each probe in a child.
    #[arg(long, default_value_t = 4)]
    pub jobs: usize,
    /// The longest a probe may run, in seconds.
    #[arg(long, default_value_t = 60)]
    pub probe_seconds: u64,
    /// The threads each probe draws on; also the most `threads` asks for.
    #[arg(long, default_value_t = 1)]
    pub probe_threads: usize,
    /// A folder of the run's own, for the files probes read.
    #[arg(long, default_value = "fuzz-work")]
    pub work: PathBuf,
    /// Where to write the calibration as JSON (`nakkash.Calibration.1`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// How probes are bounded and scenes drawn.
    #[command(flatten)]
    pub probing: Probing,
}

impl FuzzCommand {
    /// The folder the command works in.
    pub fn file(&self) -> Option<&Path> {
        match self {
            FuzzCommand::Calibrate(calibrate) => Some(&calibrate.work),
            FuzzCommand::Run(run) => Some(&run.out),
        }
    }

    /// Runs the command; with `stats` (the global `--stats`), a run also
    /// prints what it cost and reached.
    pub fn run(self, stats: bool) -> Result<ExitCode> {
        match self {
            FuzzCommand::Calibrate(calibrate) => calibrate.run(),
            FuzzCommand::Run(run) => run.run(stats),
        }
    }
}

impl Calibrate {
    /// Judges the relations and prints a row for each.
    fn run(self) -> Result<ExitCode> {
        let relations = self.probing.relations()?;
        let work = made(&self.work)?;
        let runner = Runner::Child(Child {
            threads: Some(self.probe_threads),
            ..self.probing.child(current_exe()?, self.probe_seconds)
        });
        let settings = Settings {
            seeds: self.from..self.from.saturating_add(self.seeds),
            config: self.probing.config(),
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
}

impl Probing {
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

    /// A child of `bin` within the probe limits, running at most
    /// `seconds`.
    fn child(&self, bin: PathBuf, seconds: u64) -> Child {
        Child {
            limits: Limits {
                wall_ms: seconds.saturating_mul(1000),
                resident_mib: self.probe_mib,
            },
            ..Child::of(bin)
        }
    }

    /// How the scenes are drawn.
    fn config(&self) -> Config {
        Config {
            frames: self.frames,
            ..Config::default()
        }
    }
}

impl Run {
    /// Runs the loop and prints its findings, and its stats when asked.
    fn run(self, show_stats: bool) -> Result<ExitCode> {
        let relations = self.probing.relations()?;
        let out = made(&self.out)?;
        let coverage = match (&self.coverage_bin, &self.profile_tools) {
            (Some(bin), Some(tools)) => Some(Coverage {
                child: self.probing.child(bin.clone(), self.probe_seconds),
                tools: tools.clone(),
            }),
            _ => None,
        };
        let probes = Probes {
            plain: Runner::Child(self.probing.child(current_exe()?, self.probe_seconds)),
            coverage,
        };
        let settings = RunSettings {
            seed: self.seed,
            seconds: Some(self.minutes * 60.0),
            cases: self.cases,
            jobs: self.jobs,
            production: self.production_threads,
            config: self.probing.config(),
            generate: self.generate,
            relations,
            guided: !self.unguided,
            reductions: self.reductions,
            reservoir: self.reservoir,
            swap_mib: self.swap_mib,
            sample_seconds: self.sample_seconds,
        };
        let report = campaign::run(&settings, &probes, &out)?;
        print!("{}", summary(&report, &out));
        if show_stats {
            print!("{}", stats(&report));
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// `dir`, made if missing, as an absolute path.
fn made(dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))?;
    nakkash_machine::real_path(dir).map_err(|e| Diagnostic::io("open", dir, &e))
}

/// This binary's path, which probes run children of.
fn current_exe() -> Result<PathBuf> {
    std::env::current_exe()
        .map_err(|e| Diagnostic::new(Kind::Io, format!("this binary's path: {e}")))
}

/// Why the run stopped, then one line per finding: its cases, its
/// signature and its folder.
fn summary(report: &Report, out: &Path) -> String {
    let mut text = format!(
        "{} cases, {} findings ({} violating cases); stopped: {:?}\n",
        report.stats.cases, report.stats.findings, report.stats.violations, report.stop
    );
    for finding in &report.findings {
        let folder = finding.folder.as_deref().unwrap_or("-");
        text.push_str(&format!(
            "  {:5}  {}  {}\n",
            finding.cases,
            finding.signature,
            out.join("findings").join(folder).display()
        ));
    }
    text
}

/// What the run cost and reached, one figure a line.
fn stats(report: &Report) -> String {
    let s = &report.stats;
    let swap = s
        .swap_mib
        .map_or("unknown".to_owned(), |mib| format!("{mib:.1} MiB"));
    let mode = match (report.counted, report.guided) {
        (true, true) => "guided",
        (true, false) => "unguided, counted",
        (false, _) => "unguided, not counted",
    };
    format!(
        "mode          {mode}\n\
         cases         {} ({} generated, {} mutated, {} mutants refused)\n\
         probes        {} ({} judged, {} unresolved, {} failed, {} stopped by a limit)\n\
         refusals      {} of {} keys drawn\n\
         features      {} ({} functions)\n\
         corpus        {}\n\
         findings      {} ({} violating cases, {} reductions of {} tests in {:.1} s)\n\
         time          {:.1} s, {:.1} s on processors, {:.1} s merging profiles\n\
         peak memory   {:.0} MiB\n\
         swap added    {swap}\n",
        s.cases,
        s.generated,
        s.mutated,
        s.mutants_refused,
        s.probes,
        s.judged,
        s.unresolved,
        s.failed,
        s.stopped,
        s.refused,
        s.keys,
        s.features,
        s.functions,
        s.corpus,
        s.findings,
        s.violations,
        s.reductions,
        s.reduction_tests,
        s.reduction_seconds,
        s.seconds,
        s.cpu_seconds,
        s.merge_seconds,
        s.peak_mib,
    )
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
