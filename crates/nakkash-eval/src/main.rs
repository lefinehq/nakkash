//! `nakkash-eval`, the evaluator's command line (Plan B): each subcommand
//! is a module of the library. It prints its progress to stderr and, with
//! `--json`, its final report as one JSON line on stdout. It exits 0 when
//! it reached its result, 30 when it refused its input (a tree, binary or
//! record that is not what it names), and 1 when it failed or, for
//! `compare`, when the two runs differ.

use std::num::NonZero;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nakkash_eval::compare::{CompareArgs, compare};
use nakkash_eval::cover::{CoverArgs, CoverReport, cover};
use nakkash_eval::record::{RecordArgs, RecordReport, record};
use nakkash_eval::rules::Rules;
use nakkash_eval::select::frames::Policy;
use nakkash_eval::select::{SelectArgs, Selection, select};
use nakkash_format::{Diagnostic, Kind, Result};

/// Judge a candidate tree against a base record, drawing only the frames
/// a change can reach.
#[derive(Parser)]
#[command(name = "nakkash-eval", version)]
struct Cli {
    /// Print the final report as one JSON line on stdout.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

/// The evaluator's subcommands.
#[derive(Subcommand)]
enum Command {
    /// Print the rules this evaluator was built with, as JSON.
    Rules,
    /// Make a base record: each sample of the manifest recorded by a
    /// `fidelity` run of its own, longest first, their reports merged into
    /// `OUT/run.json`. No ledger is written. Resumes where a stopped run
    /// left off.
    Record {
        /// The `nakkash` binary, built in a git checkout.
        #[arg(long, value_name = "BIN")]
        bin: PathBuf,
        /// The manifest of local samples.
        #[arg(long, value_name = "M")]
        manifest: PathBuf,
        /// The record's folder.
        #[arg(long, value_name = "R")]
        out: PathBuf,
        /// The most samples run at once.
        #[arg(long, value_name = "N", default_value = "7")]
        slots: NonZero<usize>,
        /// How many threads each sample draws on.
        #[arg(long, value_name = "N", default_value = "2")]
        threads: NonZero<usize>,
        /// The most each sample's records may take, in GiB, such as `8`.
        #[arg(long, value_name = "GIB")]
        record_cap: String,
        /// The most the running samples' predicted peaks may sum to, in
        /// GiB; three quarters of the machine's memory when not given.
        #[arg(long, value_name = "G")]
        mem_cap_gib: Option<NonZero<u64>>,
    },
    /// Record which functions each frame of a base record runs, under
    /// every run condition of the rules: one process of a binary built
    /// with coverage counters per frame and condition, each frame's hashes
    /// checked against the record's. Resumes where a stopped run left off.
    Cover {
        /// The `nakkash` binary built from the base tree with coverage
        /// counters.
        #[arg(long, value_name = "COV_BIN")]
        bin: PathBuf,
        /// The base record's folder, as `nakkash-eval record` made it.
        #[arg(long, value_name = "R")]
        record: PathBuf,
        /// The base tree: a clean checkout at the record's commit.
        #[arg(long, value_name = "T")]
        tree: PathBuf,
        /// Where the coverage record goes, usually `R/coverage`.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// The folder of the toolchain's profile and coverage tools.
        #[arg(long, value_name = "DIR")]
        profile_tools: PathBuf,
        /// The most frame processes at once.
        #[arg(long, value_name = "N")]
        slots: NonZero<usize>,
        /// The most the frame processes' predicted peaks may sum to, in
        /// GiB.
        #[arg(long, value_name = "G")]
        mem_cap_gib: NonZero<u64>,
        /// The production thread count; the machine's default when not
        /// given.
        #[arg(long, value_name = "P")]
        production_threads: Option<NonZero<usize>>,
        /// Split each frame's counters at its lists (`frames --phases`): a
        /// binary built with `--cfg nakkash_coverage` too.
        #[arg(long)]
        phases: bool,
        /// Cargo's home the binary's dependencies were built from;
        /// `CARGO_HOME`, else `~/.cargo`, when not given.
        #[arg(long, value_name = "DIR")]
        cargo_home: Option<PathBuf>,
    },
    /// Select the frames a candidate tree's change can affect, each with
    /// its reason under the policy and under the other
    /// (`nakkash.Selection.1` with `--json`).
    Select {
        /// The base record's folder, as `nakkash-eval record` made it.
        #[arg(long, value_name = "R")]
        record: PathBuf,
        /// Its coverage record; `R/coverage` when not given.
        #[arg(long, value_name = "DIR")]
        coverage: Option<PathBuf>,
        /// The base tree: a clean checkout at the record's commit.
        #[arg(long, value_name = "T")]
        base: PathBuf,
        /// The candidate tree.
        #[arg(long, value_name = "C")]
        candidate: PathBuf,
        /// The candidate's prepared samples (`fidelity --prepare`).
        #[arg(long, value_name = "P")]
        plans: PathBuf,
        /// Which functions count as run by a frame.
        #[arg(long, value_enum, default_value = "whole")]
        policy: PolicyArg,
    },
    /// Compare two runs frame by frame, bit for bit: per sample its frame
    /// count and failure, per frame its identities, hashes and unrounded
    /// errors. Prints `RESULT: IDENTICAL` and exits 0, or the first 20
    /// differences and exits 1.
    Compare {
        /// One run: a `fidelity --report` file or a `--record` folder.
        #[arg(value_name = "A")]
        a: PathBuf,
        /// The other run, in either form.
        #[arg(value_name = "B")]
        b: PathBuf,
        /// The two runs' ledgers, compared byte for byte.
        #[arg(long, num_args = 2, value_names = ["LA", "LB"])]
        ledgers: Option<Vec<PathBuf>>,
        /// Compare runs of two builds; without it both must be one build's.
        #[arg(long)]
        across_builds: bool,
    },
}

/// `--policy`: which functions count as run by a frame.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum PolicyArg {
    /// The whole frame process (ruling G1).
    Whole,
    /// Only what ran while drawing.
    DrawPhase,
}

/// The exit code of a run that refused its input.
const REFUSED: u8 = 30;

/// The exit code of a run that failed: `REFUSED` for input that is not
/// what it names, 1 otherwise.
fn failed(error: &Diagnostic) -> ExitCode {
    match error.kind {
        Kind::Io => ExitCode::FAILURE,
        _ => ExitCode::from(REFUSED),
    }
}

/// Prints `report` as one JSON line with `--json`, else as `text`.
fn print_report(report: &impl serde::Serialize, json: bool, text: String) -> Result<()> {
    match json {
        true => {
            let line = serde_json::to_string(report)
                .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
            println!("{line}");
        }
        false => println!("{text}"),
    }
    Ok(())
}

/// What a `cover` run says.
fn cover_line(report: &CoverReport) -> String {
    format!(
        "covered {} samples, {} frames, {} jobs ({} drawn now) against {} functions into {}",
        report.samples,
        report.frames,
        report.jobs,
        report.drawn,
        report.functions,
        report.out.display()
    )
}

/// What a `select` run says.
fn select_line(selection: &Selection) -> String {
    format!(
        "{} of {} frames affected ({} under the other policy)",
        selection.affected, selection.frames, selection.affected_other
    )
}

/// What a `record` run says.
fn record_line(report: &RecordReport) -> String {
    format!(
        "recorded {} samples ({} failed, {} run now) into {}",
        report.measured,
        report.failed,
        report.ran,
        report.run.display()
    )
}

/// Runs `command`, returning the code it exits with when it reached its
/// result.
fn run(command: Command, json: bool) -> Result<ExitCode> {
    match command {
        Command::Compare {
            a,
            b,
            ledgers,
            across_builds,
        } => {
            let ledgers = match ledgers.map(<[PathBuf; 2]>::try_from) {
                Some(Err(_)) => {
                    let message = "`--ledgers` takes two files";
                    return Err(Diagnostic::new(Kind::Invalid, message));
                }
                Some(Ok(pair)) => Some(pair),
                None => None,
            };
            let args = CompareArgs {
                a,
                b,
                ledgers,
                across_builds,
            };
            let report = compare(&args)?;
            print_report(&report, json, report.text())?;
            Ok(match report.identical {
                true => ExitCode::SUCCESS,
                false => ExitCode::FAILURE,
            })
        }
        Command::Record {
            bin,
            manifest,
            out,
            slots,
            threads,
            record_cap,
            mem_cap_gib,
        } => {
            let args = RecordArgs {
                bin,
                manifest,
                out,
                slots: slots.get(),
                threads,
                record_cap,
                mem_cap_gib,
            };
            let report = record(&args)?;
            print_report(&report, json, record_line(&report))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Cover {
            bin,
            record,
            tree,
            out,
            profile_tools,
            slots,
            mem_cap_gib,
            production_threads,
            phases,
            cargo_home,
        } => {
            let args = CoverArgs {
                bin,
                record,
                tree,
                out,
                profile_tools,
                slots: slots.get(),
                mem_cap_gib: mem_cap_gib.get(),
                production_threads,
                phases,
                cargo_home,
            };
            let report = cover(&args)?;
            print_report(&report, json, cover_line(&report))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Select {
            record,
            coverage,
            base,
            candidate,
            plans,
            policy,
        } => {
            let policy = match policy {
                PolicyArg::Whole => Policy::Whole,
                PolicyArg::DrawPhase => Policy::DrawPhase,
            };
            let args = SelectArgs {
                record,
                coverage,
                base,
                candidate,
                plans,
                policy,
            };
            let selection = select(&args)?;
            print_report(&selection, json, select_line(&selection))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Rules => {
            let rules = Rules::compiled()?;
            let text = match json {
                true => serde_json::to_string(&rules),
                false => serde_json::to_string_pretty(&rules),
            };
            println!(
                "{}",
                text.map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command, cli.json) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("nakkash-eval: {error}");
            failed(&error)
        }
    }
}
