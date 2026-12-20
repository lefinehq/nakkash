//! `nakkash-eval`, the evaluator's command line (Plan B): each subcommand
//! is a module of the library. It prints its progress to stderr and, with
//! `--json`, its final report as one JSON line on stdout. It exits 0 when
//! it reached its result, 30 when it refused its input (a tree, binary or
//! record that is not what it names), and 1 when it failed or, for
//! `compare`, when the two runs differ. `run` exits with the code its
//! verdict names ([`nakkash_eval::run::report`]): 0, 10, 20, 30 or 40.
//! Every report names the evaluator's own build; `run`, `cover` and
//! `record` refuse (30) to work from a build with changes or without a
//! commit ([`nakkash_eval::pin`]). `mutate` exits 20 when a frame escaped
//! the selection, and 30 when it proved nothing.

use std::ffi::OsString;
use std::num::NonZero;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use nakkash_engine::record::Build;
use nakkash_eval::compare::{CompareArgs, compare};
use nakkash_eval::compiled::recipe::{self, CompileArgs, compile};
use nakkash_eval::confine::{ConfineArgs, Confined, Outcome, confine};
use nakkash_eval::cover::{CoverArgs, CoverReport, cover};
use nakkash_eval::mutate::harness::{
    CompiledBase, MutateArgs, Settings, exit_code as mutate_exit, hollow, mutate,
};
use nakkash_eval::mutate::results::MutateReport;
use nakkash_eval::pin;
use nakkash_eval::plan::{self, Order, audit};
use nakkash_eval::record::{RecordArgs, RecordReport, mem_cap_mib, record};
use nakkash_eval::regions::{Regions, RegionsArgs, regions};
use nakkash_eval::rules::Rules;
use nakkash_eval::run::PLAIN_ABOVE;
use nakkash_eval::run::report::{EvalReport, LimitPolicy, Mode};
use nakkash_eval::run::selection::ByCoverage;
use nakkash_eval::run::time::TimeArgs;
use nakkash_eval::run::{RunArgs, evaluate, exit_code};
use nakkash_eval::select::frames::Policy;
use nakkash_eval::select::{CompiledPair, SelectArgs, Selection, select};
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
        /// The most threads the running samples may draw on together; the
        /// slots times the threads when not given.
        #[arg(long, value_name = "N")]
        threads_cap: Option<NonZero<usize>>,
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
        /// The folder of the toolchain's profile and coverage tools; a
        /// counter build's coverage needs them.
        #[arg(long, value_name = "DIR", required_unless_present = "flags")]
        profile_tools: Option<PathBuf>,
        /// The binary is a flag build (D109, `compile --flags --binary`):
        /// each frame's atoms come from its set flags, without the profile
        /// tools, and a selection compares flag builds.
        #[arg(long)]
        flags: bool,
        /// The flag build's compiled file (`compile --flags --binary
        /// --out`): it ties the binary, which names no commit of its own,
        /// to the base tree by its commit, recipe and the binary's content
        /// hash. Required with `--flags`.
        #[arg(long, value_name = "FILE", required_if_eq("flags", "true"))]
        compiled: Option<PathBuf>,
        /// The most frame processes at once.
        #[arg(long, value_name = "N")]
        slots: NonZero<usize>,
        /// The most the frame processes' predicted peaks may sum to, in
        /// GiB.
        #[arg(long, value_name = "G")]
        mem_cap_gib: NonZero<u64>,
        /// The most threads the frame processes may draw on together, each
        /// its condition's threads; a process wider than the cap runs
        /// alone. The slots times the production threads when not given.
        #[arg(long, value_name = "N")]
        threads_cap: Option<NonZero<usize>>,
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
        /// The base's and the candidate's compiled files (`compile`): the
        /// compiled code then decides what the source model would read as
        /// names or a global rule.
        #[arg(long, num_args = 2, value_names = ["BASE", "CANDIDATE"])]
        compiled: Option<Vec<PathBuf>>,
    },
    /// Build a tree by the comparison's recipe (no optimisation, the
    /// release profile's meaning) and write its compiled code, cut into
    /// atoms and digested, as `nakkash.Compiled.1` (D106).
    Compile {
        /// The tree.
        #[arg(long, value_name = "T")]
        tree: PathBuf,
        /// The target folder: absent, empty, or one this command built in
        /// (a build of another tree is removed first).
        #[arg(long, value_name = "DIR")]
        target: PathBuf,
        /// A compiler cache to compile through, keyed by content.
        #[arg(long, value_name = "PROGRAM")]
        cache: Option<PathBuf>,
        /// The compiled file.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// The most compilations at once.
        #[arg(long, default_value_t = 4)]
        jobs: usize,
        /// The memory the build may use, in GiB.
        #[arg(long, default_value_t = 16)]
        mem_cap_gib: u64,
        /// Make the flag build (D109) instead: optimised as the release
        /// ships, with a flag in every block, its runtime compiled in.
        #[arg(long)]
        flags: bool,
        /// Copy the linked binary to this file.
        #[arg(long, value_name = "FILE")]
        binary: Option<PathBuf>,
    },
    /// Judge a candidate against a base record, drawing only the frames its
    /// change can reach, and write `RUN/report.json` (`nakkash.EvalReport.1`).
    /// Exits 0 (verdict reached), 10 (pixels differ), 20 (the selection
    /// missed a frame), 30 (refused input or assembly), 40 (the candidate
    /// failed) or 1 (the evaluator failed).
    Run(Box<RunFlags>),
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
    /// Test the selection against mechanical edits of the crates the rules
    /// name: each mutation built in a clone of the base tree, selected, and
    /// the frames it calls unaffected drawn and compared with the base
    /// record (the cover set, those of the edited names, an audit sample),
    /// with the cheapest affected ones. Exits 20 when an unaffected frame
    /// drew otherwise, naming it in `OUT/escapes.json`, and 30 when no
    /// mutation built or no unaffected frame was drawn. Resumes per
    /// mutation.
    Mutate {
        /// The base record's folder, as `nakkash-eval record` made it.
        #[arg(long, value_name = "R")]
        base: PathBuf,
        /// Its coverage record; `R/coverage` when not given.
        #[arg(long, value_name = "DIR")]
        coverage: Option<PathBuf>,
        /// The base tree: a clean checkout at the record's commit.
        #[arg(long, value_name = "TB")]
        base_tree: PathBuf,
        /// The builders' folder: a clone of the base tree and a target
        /// folder for each.
        #[arg(long, value_name = "WT")]
        work: PathBuf,
        /// The manifest the base record was made of.
        #[arg(long, value_name = "M")]
        manifest: PathBuf,
        /// How many mutations, drawn stratified over operators and crates.
        #[arg(long, value_name = "N")]
        count: usize,
        /// The seed they are drawn with.
        #[arg(long, value_name = "S")]
        seed: u64,
        /// The run's folder: its plan, each mutation's result, the report
        /// and the escapes.
        #[arg(long, value_name = "MUT")]
        out: PathBuf,
        /// How many mutations are built and judged at once.
        #[arg(long, value_name = "N", default_value = "2")]
        builders: NonZero<usize>,
        /// The threads each prepare and draw runs on; the machine's
        /// default over the builders when not given.
        #[arg(long, value_name = "T")]
        draw_threads: Option<NonZero<usize>>,
        /// The most unaffected frames drawn per mutation for the names it
        /// edits, the cheapest.
        #[arg(long, value_name = "N", default_value = "64")]
        name_frames: usize,
        /// How long one prepare of the manifest may take, in seconds.
        #[arg(long, value_name = "S", default_value = "1800")]
        prepare_limit_s: u64,
        /// The memory each builder's prepares and draws may use, in MiB:
        /// their budget (`--mem-mib`) and cap; three quarters of the
        /// machine's memory over the builders when not given.
        #[arg(long, value_name = "MIB")]
        mem_mib: Option<NonZero<u64>>,
        /// The cargo program the mutations are built with.
        #[arg(long, value_name = "PROGRAM", default_value = "cargo")]
        cargo: OsString,
        /// The base tree's compiled file (`compile`): each mutation's tree
        /// is then compiled by the recipe too, and the compiled code
        /// decides its selection (D106).
        #[arg(long, value_name = "FILE")]
        compiled: Option<PathBuf>,
        /// A compiler cache the recipe's builds compile through.
        #[arg(long, value_name = "PROGRAM", requires = "compiled")]
        compile_cache: Option<PathBuf>,
    },
    /// Name the lines of the items a spec lists in a clean base tree, the
    /// only lines a search's candidate may change, into a regions file
    /// (`nakkash.Regions.1`).
    Regions {
        /// The base tree: a clean checkout.
        #[arg(long, value_name = "TB")]
        tree: PathBuf,
        /// The spec: `[[region]]` tables of `id`, `crate`, `module`,
        /// `impl` and `name`.
        #[arg(long, value_name = "SPEC")]
        spec: PathBuf,
        /// Where the regions file goes.
        #[arg(long, value_name = "REG")]
        out: PathBuf,
    },
    /// Refuse a candidate tree that changes anything outside its regions,
    /// before it is built: writes the verdict (`nakkash.Confined.1`) and
    /// exits 0 when confined, 30 when refused.
    Confine {
        /// The base tree: a clean checkout at the regions' commit.
        #[arg(long, value_name = "TB")]
        base_tree: PathBuf,
        /// The candidate tree.
        #[arg(long, value_name = "TC")]
        candidate_tree: PathBuf,
        /// The regions file, as `nakkash-eval regions` wrote it.
        #[arg(long, value_name = "REG")]
        regions: PathBuf,
        /// Where the verdict goes.
        #[arg(long, value_name = "C")]
        out: PathBuf,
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

/// What a run judges.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum ModeFlag {
    /// Every frame, into the candidate's ledger.
    Ledger,
    /// Until the first affected frame that differs; no ledger.
    FirstDifference,
}

/// The flags of `run`.
#[derive(Debug, clap::Args)]
struct RunFlags {
    /// The base record's folder, as `record` and `cover` made it.
    #[arg(long, value_name = "R")]
    base: PathBuf,
    /// The base tree: a clean checkout at the record's commit.
    #[arg(long, value_name = "TB")]
    base_tree: PathBuf,
    /// The candidate tree.
    #[arg(long, value_name = "TC")]
    candidate_tree: PathBuf,
    /// The candidate's `nakkash` binary, built from the candidate tree.
    #[arg(long, value_name = "BIN")]
    candidate_bin: PathBuf,
    /// The manifest of local samples.
    #[arg(long, value_name = "M")]
    manifest: PathBuf,
    /// The run's folder, absent or empty.
    #[arg(long, value_name = "RUN")]
    out: PathBuf,
    /// What the run judges.
    #[arg(long, value_enum)]
    mode: ModeFlag,
    /// The share of unaffected frames the audit draws.
    #[arg(long, value_name = "SHARE", default_value_t = audit::RATE)]
    audit_rate: f64,
    /// The fewest audit frames, unless there are fewer.
    #[arg(long, value_name = "N", default_value_t = audit::MIN)]
    audit_min: usize,
    /// The share of the prepared frames past which a selection's draws
    /// are drawn by one plain run instead of jobs, every frame; 1 never.
    #[arg(long, value_name = "SHARE", default_value_t = PLAIN_ABOVE)]
    plain_above: f64,
    /// The most frame jobs at once.
    #[arg(long, value_name = "N", default_value = "7")]
    slots: NonZero<usize>,
    /// The threads a frame job draws on.
    #[arg(long, value_name = "N", default_value = "2")]
    threads: NonZero<usize>,
    /// The threads a heavy frame's job draws on; the slots when not given.
    #[arg(long, value_name = "N")]
    heavy_threads: Option<NonZero<usize>>,
    /// The most threads the frame jobs may draw on together; the slots
    /// times the widest job's threads when not given.
    #[arg(long, value_name = "N")]
    threads_cap: Option<NonZero<usize>>,
    /// A frame whose recorded draws took more seconds is a job alone.
    #[arg(long, value_name = "S", default_value = "60")]
    heavy_cost_s: f64,
    /// Lighter frames of a sample are grouped into jobs of at least this
    /// many recorded seconds.
    #[arg(long, value_name = "S", default_value = "10")]
    quantum_s: f64,
    /// The most the running jobs' predicted peaks may sum to, in GiB;
    /// three quarters of the machine's memory when not given.
    #[arg(long, value_name = "G")]
    mem_cap_gib: Option<NonZero<u64>>,
    /// The budget, in MiB, of a sample that reached its default budget.
    #[arg(long, value_name = "MIB", default_value = "8192")]
    big_mem_mib: NonZero<u64>,
    /// The threads the candidate's prepare, plain run and assembly draw
    /// on; the machine's default when not given.
    #[arg(long, value_name = "N")]
    all_threads: Option<NonZero<usize>>,
    /// A first-difference run's passes, one per thread count, such as
    /// `1,2`; the frame jobs' threads when not given.
    #[arg(long, value_name = "T", value_delimiter = ',')]
    check_threads: Vec<NonZero<usize>>,
    /// A job may run this many times its frames' recorded seconds...
    #[arg(long, value_name = "X", default_value = "5")]
    limit_factor: f64,
    /// ...plus this many seconds.
    #[arg(long, value_name = "S", default_value = "30")]
    limit_floor_s: f64,
    /// A job may hold this many times the memory it was admitted at.
    #[arg(long, value_name = "X", default_value = "2")]
    limit_memory_factor: f64,
    /// The wall limit of the candidate's prepare, plain run and assembly,
    /// in seconds; the job limit of every recorded frame when not given.
    #[arg(long, value_name = "S")]
    limit_process_s: Option<f64>,
    /// A file of the frames that caught changes before, outside the base
    /// record: read for the order, and added to, at best, by a run that
    /// finds a frame differing.
    #[arg(long, value_name = "FILE")]
    catches: Option<PathBuf>,
    /// The base's and the candidate's compiled files (`compile`): the
    /// compiled code then decides what the source model would read as
    /// names or a global rule (D106).
    #[arg(long, num_args = 2, value_names = ["BASE", "CANDIDATE"])]
    compiled: Option<Vec<PathBuf>>,
    /// Time the candidate against this base binary after every pass found
    /// no difference.
    #[arg(long, value_name = "A")]
    time_against: Option<PathBuf>,
    /// The threads both binaries draw at while timed.
    #[arg(long, value_name = "N", default_value = "2", requires = "time_against")]
    time_threads: NonZero<usize>,
    /// The timed rounds.
    #[arg(long, value_name = "K", default_value = "1", requires = "time_against")]
    rounds: NonZero<usize>,
    /// The slots timed pairs run on at once.
    #[arg(long, value_name = "N", default_value = "7", requires = "time_against")]
    time_slots: NonZero<usize>,
}

impl RunFlags {
    /// The run's arguments.
    fn args(self) -> Result<RunArgs> {
        let mode = match self.mode {
            ModeFlag::Ledger => Mode::Ledger,
            ModeFlag::FirstDifference => Mode::FirstDifference,
        };
        let policy = plan::Policy {
            slots: self.slots.get(),
            threads: self.threads.get(),
            heavy_threads: self.heavy_threads.unwrap_or(self.slots).get(),
            heavy_cost_s: self.heavy_cost_s,
            quantum_s: self.quantum_s,
            mem_cap_mib: mem_cap_mib(self.mem_cap_gib, nakkash_machine::memory())?,
            big_mem_mib: self.big_mem_mib.get(),
            fixed_threads: None,
            order: Order::Longest,
        };
        let time = self.time_against.map(|against| TimeArgs {
            against,
            threads: self.time_threads.get(),
            rounds: self.rounds.get(),
            slots: self.time_slots.get(),
        });
        Ok(RunArgs {
            base: self.base,
            base_tree: self.base_tree,
            candidate_tree: self.candidate_tree,
            candidate_bin: self.candidate_bin,
            manifest: self.manifest,
            out: self.out,
            mode,
            audit_rate: self.audit_rate,
            audit_min: self.audit_min,
            plain_above: self.plain_above,
            policy,
            threads_cap: self.threads_cap,
            all_threads: self
                .all_threads
                .map_or_else(nakkash_machine::default_threads, NonZero::get),
            check_threads: self.check_threads.into_iter().map(NonZero::get).collect(),
            limits: LimitPolicy {
                time_factor: self.limit_factor,
                time_floor_s: self.limit_floor_s,
                memory_factor: self.limit_memory_factor,
            },
            process_limit_s: self.limit_process_s,
            catches: self.catches,
            time,
        })
    }
}

/// What a `run` says.
fn run_line(report: &EvalReport) -> String {
    let verdict = serde_json::to_string(&report.verdict).unwrap_or_default();
    format!(
        "verdict {verdict}: {} frames, {} drawn, {} of {} audit frames matched (seed {})",
        report.frames.total,
        report.frames.drawn,
        report.frames.audited,
        report.frames.audit_picked,
        report.frames.audit_seed
    )
}

impl From<PolicyArg> for Policy {
    fn from(policy: PolicyArg) -> Policy {
        match policy {
            PolicyArg::Whole => Policy::Whole,
            PolicyArg::DrawPhase => Policy::DrawPhase,
        }
    }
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

/// A report as it prints: named by the evaluator's build that made it.
#[derive(serde::Serialize)]
struct Named<'a, T: serde::Serialize> {
    /// The evaluator's build.
    evaluator: &'a Build,
    /// The report.
    #[serde(flatten)]
    report: &'a T,
}

/// Prints `report` as one JSON line with `--json`, named by the
/// evaluator's build, else as `text`.
fn print_report(report: &impl serde::Serialize, json: bool, text: String) -> Result<()> {
    match json {
        true => {
            let named = Named {
                evaluator: &pin::evaluator(),
                report,
            };
            let line = serde_json::to_string(&named)
                .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
            println!("{line}");
        }
        false => println!("{text}"),
    }
    Ok(())
}

/// What a `cover` run says.
fn cover_line(report: &CoverReport) -> String {
    let mut line = format!(
        "covered {} samples, {} frames, {} jobs ({} drawn now) against {} functions into {}",
        report.samples,
        report.frames,
        report.jobs,
        report.drawn,
        report.functions,
        report.out.display()
    );
    if !report.unmapped.is_empty() {
        line.push_str(&format!(
            "; counted symbols of crates outside the tree that the coverage map does not name: {}",
            report.unmapped
        ));
    }
    line
}

/// What a `select` run says.
fn select_line(selection: &Selection) -> String {
    format!(
        "{} of {} frames affected ({} under the other policy)",
        selection.affected, selection.frames, selection.affected_other
    )
}

/// What a `mutate` run says.
fn mutate_line(report: &MutateReport) -> String {
    let total = report.total;
    format!(
        "{} of {} mutations judged: {} built, {} did not build, {} killed, {} escaped ({} frames), {} unaffected frames drawn",
        total.mutations,
        report.planned,
        total.built,
        total.unbuilt,
        total.killed,
        total.escaped,
        total.escapes,
        total.unaffected_drawn
    )
}

/// What a `regions` run says.
fn regions_line(regions: &Regions) -> String {
    let each: Vec<String> = (regions.regions.iter())
        .map(|r| format!("{} {}:{}-{}", r.id, r.file, r.lines[0], r.lines[1]))
        .collect();
    format!(
        "{} regions at {}: {}",
        each.len(),
        regions.tree.commit,
        each.join(", ")
    )
}

/// What a `confine` run says.
fn confine_line(confined: &Confined) -> String {
    match &confined.verdict {
        Outcome::Confined { changed } => format!("confined: changed {}", changed.join(", ")),
        Outcome::Refused(refused) => {
            let at = match (&refused.path, refused.line) {
                (Some(path), Some(line)) => format!(" at {path}:{line}"),
                (Some(path), None) => format!(" at {path}"),
                _ => String::new(),
            };
            format!("refused{at}: {}", refused.reason)
        }
    }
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
        Command::Run(flags) => {
            let flags_compiled = flags.compiled.clone();
            let args = flags.args()?;
            // Refuses a dirty or unidentified evaluator itself, in its report.
            let selector = ByCoverage {
                compiled: (flags_compiled.clone()).map(|pair| CompiledPair {
                    base: pair[0].clone(),
                    candidate: pair[1].clone(),
                }),
            };
            let evaluated =
                evaluate(&args, &selector, &pin::evaluator(), audit::seed()).and_then(|report| {
                    let line = match json {
                        true => serde_json::to_string(&report)
                            .map_err(|e| Diagnostic::new(Kind::Io, e.to_string()))?,
                        false => run_line(&report),
                    };
                    println!("{line}");
                    Ok(report)
                });
            // Once its input is read, any failure of the evaluator is its
            // own: exit 1, whatever the diagnostic's kind.
            if let Err(error) = &evaluated {
                eprintln!("nakkash-eval: {error}");
            }
            Ok(ExitCode::from(exit_code(&evaluated)))
        }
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
            threads_cap,
            record_cap,
            mem_cap_gib,
        } => {
            pin::judges(&pin::evaluator())?;
            let args = RecordArgs {
                bin,
                manifest,
                out,
                slots: slots.get(),
                threads,
                threads_cap,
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
            threads_cap,
            production_threads,
            phases,
            cargo_home,
            flags,
            compiled,
        } => {
            pin::judges(&pin::evaluator())?;
            let args = CoverArgs {
                bin,
                record,
                tree,
                out,
                profile_tools: profile_tools.unwrap_or_default(),
                slots: slots.get(),
                mem_cap_gib: mem_cap_gib.get(),
                threads_cap,
                production_threads,
                phases,
                cargo_home,
                flags,
                compiled,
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
            compiled,
        } => {
            let args = SelectArgs {
                record,
                coverage,
                base,
                candidate,
                plans,
                policy: policy.into(),
                compiled: compiled.map(|pair| CompiledPair {
                    base: pair[0].clone(),
                    candidate: pair[1].clone(),
                }),
            };
            let selection = select(&args)?;
            print_report(&selection, json, select_line(&selection))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Compile {
            tree,
            target,
            cache,
            out,
            jobs,
            mem_cap_gib,
            flags,
            binary,
        } => {
            let args = CompileArgs {
                tree,
                target,
                cache,
                jobs,
                mem_mib: mem_cap_gib * 1024,
                build: if flags {
                    recipe::Build::Flags
                } else {
                    recipe::Build::Plain
                },
                binary,
            };
            let compiled = compile(&args)?;
            compiled.write(&out)?;
            let line = format!(
                "compiled {} atoms; {} unreadable; wrote {}",
                compiled.atoms.len(),
                compiled.unreadable.len(),
                out.display()
            );
            println!("{line}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Mutate {
            base,
            coverage,
            base_tree,
            work,
            manifest,
            count,
            seed,
            out,
            builders,
            draw_threads,
            name_frames,
            prepare_limit_s,
            mem_mib,
            cargo,
            compiled,
            compile_cache,
        } => {
            pin::judges(&pin::evaluator())?;
            let mem_mib = match mem_mib {
                Some(mib) => mib.get(),
                None => mem_cap_mib(None, nakkash_machine::memory())? / builders.get() as u64,
            };
            let draw_threads = draw_threads.map_or_else(
                || (nakkash_machine::default_threads() / builders.get()).max(1),
                NonZero::get,
            );
            let args = MutateArgs {
                base,
                coverage,
                base_tree,
                cargo,
                settings: Settings {
                    out,
                    work,
                    builders: builders.get(),
                    seed,
                    count,
                    name_frames,
                    draw_threads,
                    mem_mib,
                    prepare_limit_s,
                    manifest,
                    evaluator: pin::evaluator(),
                    rules: Rules::compiled()?,
                    compiled: compiled.map(|file| CompiledBase {
                        file,
                        cache: compile_cache,
                    }),
                },
            };
            let report = mutate(&args)?;
            print_report(&report, json, mutate_line(&report))?;
            if let Some(why) = hollow(&report) {
                eprintln!("nakkash-eval: {why}");
            }
            Ok(ExitCode::from(mutate_exit(&report)))
        }
        Command::Regions { tree, spec, out } => {
            let found = regions(&RegionsArgs { tree, spec, out })?;
            print_report(&found, json, regions_line(&found))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Confine {
            base_tree,
            candidate_tree,
            regions,
            out,
        } => {
            let confined = confine(&ConfineArgs {
                base: base_tree,
                candidate: candidate_tree,
                regions,
            })?;
            let mut text = serde_json::to_string_pretty(&confined)
                .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
            text.push('\n');
            std::fs::write(&out, text).map_err(|e| Diagnostic::io("write", &out, &e))?;
            print_report(&confined, json, confine_line(&confined))?;
            match &confined.verdict {
                Outcome::Confined { .. } => Ok(ExitCode::SUCCESS),
                Outcome::Refused(_) => {
                    eprintln!("nakkash-eval: {}", confine_line(&confined));
                    Ok(ExitCode::from(REFUSED))
                }
            }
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
    if nakkash_eval::compiled::wrapper::active() {
        return nakkash_eval::compiled::wrapper::run();
    }
    let cli = Cli::parse();
    match run(cli.command, cli.json) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("nakkash-eval: {error}");
            failed(&error)
        }
    }
}
