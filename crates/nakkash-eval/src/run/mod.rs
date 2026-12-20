//! `nakkash-eval run`: a candidate judged against a base record, drawing
//! only the frames its change can reach (Plan B Task 18, design §4 P4–P8).
//!
//! `nakkash-eval run --base R --base-tree TB --candidate-tree TC
//! --candidate-bin BIN --manifest M --out RUN --mode ledger|first-difference`:
//!
//! 1. **Provenance.** `TB` is a clean checkout at the commit of `R`'s
//!    build; `R`'s coverage and every sample's record are that build's;
//!    `BIN` names `TC`'s commit and changes and draws on `R`'s platform;
//!    the evaluator lies outside both trees.
//! 2. **Prepare.** `BIN fidelity M --prepare RUN/prepare`: each sample's
//!    lists, drawn by nothing.
//! 3. **Select** ([`selection`]): each prepared frame's reason, by the
//!    compiled code of both trees when `--compiled` gives it (D106). Frames
//!    called unaffected are checked against what the run sees itself.
//! 4. **Plain.** A change that reaches what judges frames runs `BIN`'s
//!    plain `fidelity`, every frame drawn. So does a selection whose draws
//!    (its affected frames and the audit's) pass `--plain-above` of the
//!    prepared frames, without timing or thread checks: one process draws
//!    every frame faster than jobs draw that many, since each job pays its
//!    start and its sample's loading alone. Every frame the selection
//!    called unaffected is then held to the base record, as an audit frame
//!    is.
//! 5. **Draw** ([`crate::plan`]): the affected frames and the audit's, in
//!    jobs of `BIN frames … --record`, under per-job limits. A ledger run
//!    draws once, longest first; a first-difference run makes one full
//!    pass per thread count of `--check-threads`, in P6 order, each job at
//!    exactly that count, and stops at the first affected frame whose
//!    hashes differ from the base record's.
//! 6. **Audit.** Each audit frame must draw the base record's bits, or the
//!    run is an escape (exit 20) and writes no ledger.
//! 7. **Assemble** ([`assemble`], a ledger run): the reuse list vouches for
//!    every frame, `BIN fidelity M --reuse` writes the ledger drawing
//!    nothing, and its report is checked: no frame drawn, every sample's
//!    frame count, the failing samples, the build.
//! 8. **Time** ([`time`], a first-difference run whose every pass found no
//!    difference, when asked): the candidate against the base binary,
//!    interleaved, its draws checked again.
//! 9. **Report** ([`report`]): `RUN/report.json`, and the exit code its
//!    verdict names.

pub mod assemble;
pub mod report;
pub mod selection;
pub mod time;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::num::NonZero;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_engine::Manifest;
use nakkash_engine::record::{
    Build, FAILED, FidelityRun, FrameDraws, FrameHashes, FramePlan, FrameRecord, Hex128, PLAN,
    SampleRecord, SampleRun, read_failed, read_pinned,
};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use nakkash_machine::process::{Signal, signal_group};

use self::assemble::{DrawnJob, REUSE};
use self::report::{
    BaseSide, CandidateSide, Cause, EvalReport, EvalSchema, Failure, Frames, LedgerFile,
    LimitPolicy, Mode, Pass, Phase, Time, Verdict,
};
use self::selection::{Inputs, Picked, Prepared, Reason, Selector};
use crate::cover::store::{COVERAGE, Coverage};
use crate::cover::{FIDELITY, RUN};
use crate::history::{HISTORY, History};
use crate::jobs::{self, Job, Limits, Outcome, Start, Stopped};
use crate::plan::history::Catches;
use crate::plan::order::{self, Class};
use crate::plan::{self, Frame, FrameRef, Order, PlannedJob, audit};
use crate::profile::table::FnId;
use crate::record::probe_bin;
use crate::trees::{Tree, outside};

/// The base record's coverage folder, in its folder.
const COVERAGE_DIR: &str = "coverage";

/// The candidate's prepared samples, in the run's folder.
const PREPARE: &str = "prepare";

/// The jobs' drawn frames, in the run's folder.
const DRAWS: &str = "draws";

/// The work folder of the candidate's fidelity runs, in the run's folder.
const WORK: &str = "work";

/// The candidate's ledger, in the run's folder.
const LEDGER: &str = "ledger.json";

/// The frame this run found differing, in the run's folder.
const CATCHES: &str = "catches.json";

/// The report of the candidate's fidelity run, in the run's folder.
const FIDELITY_RUN: &str = "fidelity-run.json";

/// The tag of the hash of a base record's `run.json` bytes.
const RECORD_PIN: &str = "nakkash.eval.record";

/// The tag of the hash of a ledger's bytes.
const LEDGER_PIN: &str = "nakkash.eval.ledger";

/// The most a job's drawn frames may take, in GiB a frame, at most
/// [`FRAMES_CAP_GIB`] a job.
const FRAME_CAP_GIB: usize = 1;

/// The file a first-difference job writes its frames' hashes to, in its
/// folder (`frames --hashes`, `nakkash.FrameHashes.1`): no frame is kept,
/// as nothing assembles from them.
const HASHES: &str = "hashes.json";

/// The most a job's drawn frames may take, in GiB.
const FRAMES_CAP_GIB: usize = 8;

/// The share of the prepared frames past which a selection's draws are
/// drawn by one plain run (`--plain-above`). Measured on the Mac record of
/// `ed79f700` (2,940 frames, 10 threads): jobs of 2 threads, 5 at once,
/// drew every frame in 727-785 s where one process took 489-692 s, each
/// job paying its start and its sample's loading alone; the two cross at
/// about 1,350 frames, 46 %.
pub const PLAIN_ABOVE: f64 = 0.45;

/// What `run` takes.
#[derive(Debug, Clone)]
pub struct RunArgs {
    /// The base record's folder, as `record` and `cover` made it.
    pub base: PathBuf,
    /// The base tree: a clean checkout at the record's commit.
    pub base_tree: PathBuf,
    /// The candidate tree.
    pub candidate_tree: PathBuf,
    /// The candidate's `nakkash` binary, built from the candidate tree.
    pub candidate_bin: PathBuf,
    /// The manifest of the samples.
    pub manifest: PathBuf,
    /// The run's folder, absent or empty.
    pub out: PathBuf,
    /// What the run judges.
    pub mode: Mode,
    /// The share of unaffected frames the audit draws.
    pub audit_rate: f64,
    /// The fewest audit frames, unless there are fewer.
    pub audit_min: usize,
    /// The share of the prepared frames past which a selection's draws
    /// are drawn by one plain run instead of jobs; 1 never.
    pub plain_above: f64,
    /// How frames become jobs; its order is the mode's.
    pub policy: plan::Policy,
    /// The most threads the running frame jobs may draw on together; the
    /// slots times the widest job's threads when none.
    pub threads_cap: Option<NonZero<usize>>,
    /// The threads the candidate's prepare, plain run and assembly draw on.
    pub all_threads: usize,
    /// The thread counts of a first-difference run's passes; the policy's
    /// threads when empty.
    pub check_threads: Vec<usize>,
    /// The limits each job runs under.
    pub limits: LimitPolicy,
    /// The wall limit, in seconds, of the candidate's prepare, plain run
    /// and assembly; when none, the job limit of every recorded frame
    /// drawn on `all_threads`.
    pub process_limit_s: Option<f64>,
    /// A file of the frames that caught changes before, outside the base
    /// record, read for the order and added to, at best, when a frame
    /// differs.
    pub catches: Option<PathBuf>,
    /// The candidate timed against the base binary, when asked.
    pub time: Option<time::TimeArgs>,
}

/// Why a run ended before its verdict: an input refused, the evaluator's
/// own failure, or a verdict reached early.
enum Stop {
    /// An input is not what it must be (exit 30).
    Refused(Diagnostic),
    /// The evaluator failed (exit 1).
    Fault(Diagnostic),
    /// A verdict reached before the last step.
    Verdict(Verdict),
}

impl From<Diagnostic> for Stop {
    /// An I/O failure is the evaluator's; any other diagnostic refuses an
    /// input.
    fn from(error: Diagnostic) -> Stop {
        match error.kind {
            Kind::Io => Stop::Fault(error),
            _ => Stop::Refused(error),
        }
    }
}

/// A step of a run.
type Step<T> = std::result::Result<T, Stop>;

/// A run's state: what it has read and checked, and its report so far.
struct Judge<'a> {
    args: &'a RunArgs,
    report: EvalReport,
    seed: u64,
    phase: (Instant, f64),
    /// Whether the run's folder is this run's: made, or found empty.
    began: bool,
    /// The wall limit of a candidate process that is no frame job.
    process_s: Option<f64>,
}

/// The processor time of this process's children waited for so far, in
/// seconds.
fn children_core_s() -> f64 {
    let usage = nakkash_machine::children_usage();
    (usage.user + usage.system).as_secs_f64()
}

impl Judge<'_> {
    /// Notes a thread count frames were drawn at and held to the base
    /// record, once, in the order first used.
    fn checked(&mut self, threads: usize) {
        if !self.report.checked_threads.contains(&threads) {
            self.report.checked_threads.push(threads);
        }
    }

    /// Ends the current phase as `name`, and starts the next.
    fn phase(&mut self, name: &str) {
        let (started, core) = self.phase;
        let now = children_core_s();
        self.report.time.phases.push(Phase {
            phase: name.to_owned(),
            wall_s: started.elapsed().as_secs_f64(),
            core_s: (now - core).max(0.0),
        });
        self.phase = (Instant::now(), now);
    }
}

/// Judges the candidate of `args` against its base record, the frames
/// picked by `selector`, the audit's by `seed`, and writes its report into
/// the run's folder. The report's verdict names the exit code.
///
/// # Errors
/// An I/O diagnostic, or another the evaluator raised about itself (a
/// selection of another shape than the plans, a stopped job runner), when
/// the evaluator failed: no verdict was reached and no report is written.
/// A run refused before its folder was found empty writes no report there
/// either; its report is returned.
pub fn evaluate(
    args: &RunArgs,
    selector: &dyn Selector,
    evaluator: &Build,
    seed: u64,
) -> Result<EvalReport> {
    let report = EvalReport {
        schema: EvalSchema::V1,
        evaluator: evaluator.clone(),
        mode: args.mode,
        base: None,
        candidate: None,
        verdict: Verdict::AffectsNoFrame,
        frames: Frames {
            audit_seed: seed,
            ..Frames::default()
        },
        checked_threads: Vec::new(),
        limits: args.limits,
        time: Time::default(),
        ledger: None,
        caught: None,
    };
    let mut judge = Judge {
        args,
        report,
        seed,
        phase: (Instant::now(), children_core_s()),
        began: false,
        process_s: None,
    };
    let verdict = match judge_run(&mut judge, selector) {
        Ok(verdict) | Err(Stop::Verdict(verdict)) => verdict,
        Err(Stop::Refused(error)) => Verdict::refused(&error),
        Err(Stop::Fault(error)) => return Err(error),
    };
    let (mut report, began) = (judge.report, judge.began);
    // A ledger stands only with a verdict reached: one the candidate wrote
    // before its assembly was refused is removed.
    if verdict.exit_code() != 0 && began {
        report.ledger = None;
        let ledger = args.out.join(LEDGER);
        if ledger.exists() {
            fs::remove_file(&ledger).map_err(|e| Diagnostic::io("remove", &ledger, &e))?;
        }
    }
    // A frame that differs caught the change: the report and the run's
    // folder say so, and the catches file, if any, gains it at best. The
    // base record is never written.
    if let (
        Verdict::PixelsDiffer {
            sample,
            index: Some(index),
            ..
        },
        true,
    ) = (&verdict, began)
    {
        let frame = FrameRef {
            sample: sample.clone(),
            index: *index,
        };
        let mut caught = Catches::default();
        caught.add(&frame);
        caught.write(&args.out.join(CATCHES))?;
        if let Some(path) = &args.catches {
            let added = Catches::read(path).and_then(|mut all| {
                all.add(&frame);
                all.write(path)
            });
            if let Err(error) = added {
                eprintln!(
                    "nakkash-eval: warning: the catch is not in {}: {error}",
                    path.display()
                );
            }
        }
        report.caught = Some(frame);
    }
    report.verdict = verdict;
    // Another run's folder is never written into.
    if began {
        report.write(&args.out)?;
    }
    Ok(report)
}

/// The code a run exits with: its verdict's, or 1 when the evaluator
/// failed, whatever the kind of its diagnostic (a stopped runner, a
/// selection of another shape, a report it could not write).
pub fn exit_code(evaluated: &Result<EvalReport>) -> u8 {
    match evaluated {
        Ok(report) => report.verdict.exit_code(),
        Err(_) => 1,
    }
}

/// An invalid diagnostic at `path`.
fn invalid(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string()))
}

/// Refuses arguments no run can use. The audit may be raised, never
/// lowered below 1 % and 3 frames: it is what checks the selection.
fn check_args(args: &RunArgs) -> Result<()> {
    let rate = args.audit_rate;
    let limits = [
        args.limits.time_factor,
        args.limits.time_floor_s,
        args.limits.memory_factor,
    ];
    let wrong = [
        (
            !(audit::RATE..=1.0).contains(&rate),
            "the audit rate is below 1 % or above the whole",
            "`--audit-rate` from 0.01 to 1",
        ),
        (
            args.audit_min < audit::MIN,
            "the audit takes fewer than 3 frames",
            "`--audit-min` of 3 or more",
        ),
        (
            !(args.plain_above > 0.0 && args.plain_above <= 1.0),
            "the share past which a selection is drawn whole is not above 0 and at most 1",
            "`--plain-above` above 0 and at most 1",
        ),
        (
            (limits.iter().chain(&args.process_limit_s)).any(|x| !x.is_finite() || *x <= 0.0),
            "the job limits are not positive numbers",
            "positive `--limit-factor`, `--limit-floor-s`, `--limit-memory-factor` and `--limit-process-s`",
        ),
        (
            args.check_threads.contains(&0) || args.all_threads == 0,
            "a thread count is 0",
            "thread counts of 1 or more",
        ),
        (
            args.mode == Mode::Ledger && !args.check_threads.is_empty(),
            "`--check-threads` is given to a ledger run, which draws once",
            "`--check-threads` with `--mode first-difference` only",
        ),
        (
            args.mode == Mode::Ledger && args.time.is_some(),
            "`--time-against` is given to a ledger run",
            "`--time-against` with `--mode first-difference` only",
        ),
    ];
    match wrong.into_iter().find(|(wrong, ..)| *wrong) {
        Some((_, message, expected)) => {
            Err(Diagnostic::new(Kind::Invalid, message).expected(expected))
        }
        None => Ok(()),
    }
}

/// Makes the run's folder, which must be absent or empty: a run never
/// mixes its files with another's.
fn begin_out(out: &Path) -> Result<()> {
    fs::create_dir_all(out).map_err(|e| Diagnostic::io("create", out, &e))?;
    let mut entries = fs::read_dir(out).map_err(|e| Diagnostic::io("read", out, &e))?;
    match entries.next() {
        None => Ok(()),
        Some(_) => Err(invalid(out, "the run's folder is not empty")
            .expected("a new or empty folder for the run")),
    }
}

/// What a run has read of the base record, each part checked.
struct Base {
    run: FidelityRun,
    records: BTreeMap<String, SampleRecord>,
    pins: BTreeMap<String, Hex128>,
    coverage: Coverage,
    history: History,
    /// Each sample's median recorded frame seconds, and the record's.
    medians: (BTreeMap<String, f64>, Option<f64>),
}

/// The median of `values`; none when there are none.
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len().checked_sub(1)? / 2).copied()
}

impl Base {
    /// Frame `index` of `sample`'s recorded seconds; for a frame the record
    /// does not hold, its sample's median, else the record's.
    fn frame_s(&self, sample: &str, index: usize) -> Option<f64> {
        let recorded = (self.records.get(sample))
            .and_then(|r| r.frames.get(index))
            .map(plan::history::frame_s);
        recorded
            .or_else(|| self.medians.0.get(sample).copied())
            .or(self.medians.1)
    }

    /// What frame `index` of `sample` is predicted to take, in seconds, on
    /// `threads`: the core-seconds `cover` measured at one thread when the
    /// history holds them (an upper bound at any count, and slower still
    /// for the counters), else its recorded seconds scaled from the
    /// record's thread count to `threads`.
    fn wall_s(&self, sample: &str, index: usize, threads: usize) -> Option<f64> {
        let one = (self.history.samples.get(sample))
            .and_then(|s| s.frame_core_s.get(&1))
            .and_then(|frames| frames.get(index).copied());
        let scaled = || {
            let ratio = self.run.threads.max(1) as f64 / threads.max(1) as f64;
            self.frame_s(sample, index).map(|s| s * ratio)
        };
        one.or_else(scaled)
    }

    /// The limits of `job` under `policy`: [`limits`] of its frames'
    /// predicted seconds on its threads.
    fn job_limits(&self, job: &PlannedJob, policy: &LimitPolicy) -> Limits {
        let frames = job
            .frames
            .iter()
            .map(|&i| self.wall_s(&job.sample, i, job.threads));
        limits(frames.sum(), job.peak_mib, policy)
    }

    /// The limit of a candidate process that drew every frame on
    /// `threads`: the job limit of all the record's frames.
    fn process_limit_s(&self, threads: usize, policy: &LimitPolicy) -> Option<f64> {
        let ratio = self.run.threads.max(1) as f64 / threads.max(1) as f64;
        let all: f64 = (self.records.values().flat_map(|r| &r.frames))
            .map(|f| plan::history::frame_s(f) * ratio)
            .sum();
        let floors = policy.time_floor_s * (self.run.samples.len() + 1) as f64;
        Some(all * policy.time_factor + floors)
    }
}

/// Whether two builds name the same code: commit and changes.
fn same_code(one: &Build, other: &Build) -> bool {
    (one.commit.as_ref(), one.tree) == (other.commit.as_ref(), other.tree)
}

/// Reads the base record in `dir`: its run, its measured samples' records,
/// its coverage and its history, each the run's build's.
fn read_base(dir: &Path) -> Result<(Base, Hex128)> {
    let path = dir.join(RUN);
    let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
    let pin = Hex128(nakkash_hash::content_hash(RECORD_PIN, &bytes));
    let run = FidelityRun::read(&path)?;
    let coverage_dir = dir.join(COVERAGE_DIR);
    let coverage = Coverage::read(&coverage_dir)?;
    let unlike = coverage.platform.unlike(&run.platform);
    if coverage.base != run.build || unlike.is_some() {
        return Err(invalid(
            &coverage_dir.join(COVERAGE),
            "the coverage was taken of another build's record, or on another platform",
        )
        .expected("the coverage `nakkash-eval cover` took of this base record"));
    }
    let mut records = BTreeMap::new();
    let mut pins = BTreeMap::new();
    for (id, sample) in &run.samples {
        if !matches!(sample, SampleRun::Measured { .. }) {
            continue;
        }
        let folder = dir.join(FIDELITY).join(id);
        let (record, pin) = read_pinned(&folder)?;
        if record.sample != *id || !same_code(&record.build, &run.build) {
            return Err(invalid(
                &folder,
                format!("the record is not the base run's record of {id}"),
            )
            .expected("the record the base run made of the sample"));
        }
        pins.insert(id.clone(), pin);
        records.insert(id.clone(), record);
    }
    let history = match dir.join(HISTORY).exists() {
        true => History::read(dir)?,
        false => History::default(),
    };
    let of = |r: &SampleRecord| {
        r.frames
            .iter()
            .map(plan::history::frame_s)
            .collect::<Vec<_>>()
    };
    let by_sample = (records.iter())
        .filter_map(|(id, r)| Some((id.clone(), median(of(r))?)))
        .collect();
    let all = median(records.values().flat_map(of).collect());
    let base = Base {
        run,
        records,
        pins,
        coverage,
        history,
        medians: (by_sample, all),
    };
    Ok((base, pin))
}

/// How a limited process ended.
enum Ended {
    /// It ran past its limit and was killed.
    TimedOut,
    /// It exited, with this code; none when a signal ended it.
    Exited(Option<i32>),
}

/// Runs `bin argv` in a process group of its own, its output in `log`,
/// killed past `wall_s`; a set `stop` kills it and is the evaluator's
/// fault.
fn run_limited(
    bin: &Path,
    argv: &[OsString],
    log: &Path,
    wall_s: Option<f64>,
    stop: &AtomicBool,
) -> Step<Ended> {
    if let Some(folder) = log.parent() {
        fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
    }
    let out = File::create(log).map_err(|e| Diagnostic::io("create", log, &e))?;
    let err = (out.try_clone()).map_err(|e| Diagnostic::io("open", log, &e))?;
    let started = Instant::now();
    let mut child = Command::new(bin)
        .args(argv)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .process_group(0)
        .spawn()
        .map_err(|e| Diagnostic::io("start", bin, &e))?;
    let group = child.id();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| Diagnostic::io("wait for", bin, &e))?
        {
            return Ok(Ended::Exited(status.code()));
        }
        let late = wall_s.is_some_and(|s| started.elapsed().as_secs_f64() > s);
        let stopped = stop.load(Ordering::SeqCst);
        if late || stopped {
            // Not reaped yet, the group is still the child's own.
            let _ = signal_group(group, Signal::Kill);
            let _ = child.wait();
            return match stopped {
                true => Err(Stop::Fault(Diagnostic::new(Kind::Invalid, "stopped"))),
                false => Ok(Ended::TimedOut),
            };
        }
        thread::sleep(POLL);
    }
}

/// How often a limited process is looked at.
const POLL: Duration = Duration::from_millis(20);

/// Runs a candidate process that is no frame job (its probe aside): the
/// prepare, the plain run, the assembly, within the run's process limit;
/// it must exit with one of `ok`.
fn run_candidate(judge: &Judge<'_>, argv: &[OsString], log: &Path, ok: &[i32]) -> Step<()> {
    let never = AtomicBool::new(false);
    let bin = &judge.args.candidate_bin;
    match run_limited(bin, argv, log, judge.process_s, &never)? {
        Ended::Exited(Some(code)) if ok.contains(&code) => Ok(()),
        ended => Err(Stop::Verdict(Verdict::CandidateFailed {
            sample: None,
            index: None,
            reason: match ended {
                Ended::TimedOut => Failure::TimedOut,
                Ended::Exited(code) => Failure::Exited { code },
            },
        })),
    }
}

/// A candidate's output that is missing or not what it should be.
fn bad_output(sample: Option<&str>, index: Option<usize>, error: &Diagnostic) -> Stop {
    Stop::Verdict(Verdict::CandidateFailed {
        sample: sample.map(str::to_owned),
        index,
        reason: Failure::Output {
            message: error.to_string(),
        },
    })
}

/// Reads each manifest sample as the candidate prepared it in `dir`, each
/// plan of `build` and on `platform`'s machine.
fn read_plans(
    manifest: &Manifest,
    dir: &Path,
    build: &Build,
    base: &FidelityRun,
) -> Step<BTreeMap<String, Prepared>> {
    let mut plans = BTreeMap::new();
    for sample in &manifest.samples {
        let folder = dir.join(&sample.id);
        let prepared = match (folder.join(PLAN).is_file(), folder.join(FAILED).is_file()) {
            (true, false) => {
                let plan =
                    FramePlan::read(&folder).map_err(|e| bad_output(Some(&sample.id), None, &e))?;
                if plan.sample != sample.id || plan.build != *build {
                    return Err(Stop::Refused(invalid(
                        &folder,
                        "the plan names another sample, or another build than the candidate binary's",
                    )));
                }
                if let Some(why) = base.platform.unlike(&plan.platform) {
                    return Err(Stop::Refused(invalid(
                        &folder,
                        format!(
                            "the plan was made on another platform than the base record's: {why}"
                        ),
                    )));
                }
                Prepared::Plan(Box::new(plan))
            }
            (false, true) => Prepared::Failed(
                read_failed(&folder).map_err(|e| bad_output(Some(&sample.id), None, &e))?,
            ),
            _ => {
                let error = invalid(&folder, "the sample has neither a plan nor a failure");
                return Err(bad_output(Some(&sample.id), None, &error));
            }
        };
        plans.insert(sample.id.clone(), prepared);
    }
    Ok(plans)
}

/// Refuses a run when the base record holds no frames of a sample the
/// candidate prepares: the base failed it (a draw, a reference, a cap, or
/// an import the candidate now gets through), so nothing judges its
/// frames.
fn judged_by_base(base: &Base, plans: &BTreeMap<String, Prepared>, dir: &Path) -> Step<()> {
    let unjudged = (plans.iter())
        .find(|(id, p)| matches!(p, Prepared::Plan(_)) && !base.records.contains_key(*id));
    match unjudged {
        None => Ok(()),
        Some((id, _)) => Err(Stop::Refused(
            invalid(
                &dir.join(FIDELITY).join(id),
                format!("{id}: the base record failed the sample, and the candidate prepares it"),
            )
            .expected(
                "a base record that measured every sample the candidate prepares; record it again",
            ),
        )),
    }
}

/// In a first-difference run, the first sample whose state differs between
/// the base record and the candidate's plans: measured against failed, or
/// another frame count. A sample whose manifest entry differs from its
/// record's refuses the run: the manifest is not the record's.
fn sample_states(base: &Base, plans: &BTreeMap<String, Prepared>) -> Step<()> {
    for (id, prepared) in plans {
        let differs = match (prepared, base.records.get(id)) {
            (Prepared::Plan(plan), Some(record)) => {
                if plan.entry != record.entry {
                    return Err(Stop::Refused(Diagnostic::new(
                        Kind::Invalid,
                        format!("{id}: the manifest's entry differs from the one the base record measured"),
                    )
                    .expected("the manifest the base record was made with")));
                }
                plan.frames.len() != record.frames.len()
            }
            (Prepared::Plan(_), None) => true,
            (Prepared::Failed(_), Some(_)) => true,
            (Prepared::Failed(_), None) => false,
        };
        if differs {
            return Err(Stop::Verdict(Verdict::PixelsDiffer {
                sample: id.clone(),
                index: None,
                threads: None,
            }));
        }
    }
    Ok(())
}

/// Checks that `picked` has one reason per frame of each prepared plan,
/// and none for another sample: anything else is the evaluator's fault.
fn check_shape(picked: &Picked, plans: &BTreeMap<String, Prepared>) -> Step<()> {
    let planned: BTreeMap<&String, usize> = (plans.iter())
        .filter_map(|(id, p)| match p {
            Prepared::Plan(plan) => Some((id, plan.frames.len())),
            Prepared::Failed(_) => None,
        })
        .collect();
    let picked_counts: BTreeMap<&String, usize> =
        picked.samples.iter().map(|(id, r)| (id, r.len())).collect();
    let plain_mixed =
        (picked.samples.values().flatten()).any(|r| (*r == Reason::Plain) != picked.plain);
    match planned == picked_counts && !plain_mixed {
        true => Ok(()),
        false => Err(Stop::Fault(Diagnostic::new(
            Kind::Invalid,
            "the selection does not give one reason per prepared frame, or mixes plain with other reasons",
        ))),
    }
}

/// What differs between the base record's `record` and the candidate's
/// `plan` for frame `index`, as the run can see it itself; none when
/// nothing does.
fn seen_difference(
    record: Option<&SampleRecord>,
    plan: &FramePlan,
    index: usize,
) -> Option<(Cause, String)> {
    let no_record =
        |what: &str| Some((Cause::NoRecord, format!("the base record holds no {what}")));
    let Some(record) = record else {
        return no_record("record of the sample");
    };
    let (planned, recorded) = (plan.frames.get(index)?, record.frames.get(index));
    let Some(recorded) = recorded else {
        return no_record("such frame");
    };
    let checks = [
        (
            plan.entry != record.entry,
            Cause::Entry,
            "the sample's manifest entry",
        ),
        (
            plan.replay != record.replay,
            Cause::Replay,
            "the sample's replay",
        ),
        (
            plan.frames.len() != record.frames.len(),
            Cause::FrameCount,
            "the sample's frame count",
        ),
        (
            planned.file != recorded.file,
            Cause::File,
            "the frame's reference file",
        ),
        (
            planned.time.to_bits() != recorded.time.to_bits(),
            Cause::Time,
            "the frame's time",
        ),
        (
            planned.identities != recorded.identities(),
            Cause::Lists,
            "the frame's lists",
        ),
    ];
    let (_, cause, what) = checks.into_iter().find(|(differs, ..)| *differs)?;
    Some((
        cause,
        format!("{what} differs between the base record and the candidate's plan"),
    ))
}

/// The names of `functions` in the coverage's table.
fn function_names(coverage: &Coverage, functions: &BTreeSet<FnId>) -> Vec<String> {
    (functions.iter())
        .map(|&id| match coverage.table.function(id) {
            Some(f) => format!("{} ({})", f.name, f.file.as_str()),
            None => format!("function {}", id.0),
        })
        .collect()
}

/// The escape of `frame`, for `reason`, naming every changed function.
fn escape(
    frame: &FrameRef,
    (cause, reason): (Cause, String),
    base: &Base,
    picked: &Picked,
) -> Verdict {
    Verdict::Escape {
        sample: frame.sample.clone(),
        index: frame.index,
        functions: function_names(&base.coverage, &picked.changed()),
        cause,
        reason: format!("P4: the selection called the frame unaffected, and {reason}"),
    }
}

/// Checks every frame the selection calls unaffected against what the run
/// sees itself: an unaffected frame whose sample, time or lists differ is
/// an escape.
fn guard(picked: &Picked, base: &Base, plans: &BTreeMap<String, Prepared>) -> Step<()> {
    for (id, reasons) in &picked.samples {
        let Some(Prepared::Plan(plan)) = plans.get(id) else {
            continue;
        };
        for (index, reason) in reasons.iter().enumerate() {
            if *reason != Reason::Unaffected {
                continue;
            }
            if let Some(what) = seen_difference(base.records.get(id), plan, index) {
                let frame = FrameRef {
                    sample: id.clone(),
                    index,
                };
                return Err(Stop::Verdict(escape(&frame, what, base, picked)));
            }
        }
    }
    Ok(())
}

/// The class of a frame drawn for `reason`; none for one not drawn.
fn class(reason: &Reason) -> Option<Class> {
    match reason {
        Reason::Identity => Some(Class::Identity),
        Reason::Sample => Some(Class::Sample),
        Reason::Code(_) => Some(Class::Code),
        Reason::Global => Some(Class::Global),
        Reason::Plain | Reason::Unaffected => None,
    }
}

/// The frames a run draws, the affected ones with their P6 priorities,
/// and the unaffected ones the audit picks from.
fn frames(
    picked: &Picked,
    base: &Base,
    catches: &Catches,
    coverage_dir: &Path,
) -> Result<(Vec<Frame>, Vec<FrameRef>)> {
    let mut affected = Vec::new();
    let mut unaffected = Vec::new();
    for (id, reasons) in &picked.samples {
        let executed = match base.coverage.samples.contains_key(id) {
            true => base.coverage.frames(coverage_dir, id)?,
            false => Vec::new(),
        };
        for (index, reason) in reasons.iter().enumerate() {
            let frame = FrameRef {
                sample: id.clone(),
                index,
            };
            let Some(class) = class(reason) else {
                unaffected.push(frame);
                continue;
            };
            let cost_s = base.frame_s(id, index);
            let ran = executed
                .get(index)
                .map(|f| f.executed())
                .unwrap_or_default();
            let exposure = match reason {
                Reason::Code(functions) => {
                    order::exposure(&ran, &functions.iter().copied().collect())
                }
                _ => ran.0.iter().map(|&(_, bucket)| f64::from(bucket)).sum(),
            };
            let priority = order::priority(exposure, catches.count(&frame), cost_s.unwrap_or(0.0));
            affected.push(Frame {
                frame,
                class,
                cost_s,
                priority,
            });
        }
    }
    Ok((affected, unaffected))
}

/// The audit frames as frames to draw.
fn audit_frames(audit: &[FrameRef], base: &Base) -> Vec<Frame> {
    (audit.iter())
        .map(|frame| Frame {
            frame: frame.clone(),
            class: Class::Audit,
            cost_s: base.frame_s(&frame.sample, frame.index),
            priority: 0.0,
        })
        .collect()
}

/// Whether a frame drew the pixels the base record's `recorded` did: its
/// three hashes (ours, coverage, shown mask), what feeds the ledger. An
/// affected or timed frame is judged by these alone: a change may build
/// other lists that draw the same bits (Task 18 step 7).
fn same_pixels(
    (ours, coverage, shown): (Hex128, Hex128, Option<Hex128>),
    recorded: &FrameRecord,
) -> bool {
    (ours, coverage, shown) == (recorded.ours_pixels, recorded.coverage, recorded.shown_mask)
}

/// A drawn frame's three pixel hashes.
fn pixels(drawn: &nakkash_engine::record::DrawnFrame) -> (Hex128, Hex128, Option<Hex128>) {
    (drawn.ours_pixels, drawn.coverage, drawn.shown_mask)
}

/// Whether a selection that draws `drawing` of `total` prepared frames is
/// drawn by one plain run: past the share `--plain-above` names, when
/// neither timing nor thread checks ask for jobs.
fn draws_whole(args: &RunArgs, drawing: usize, total: usize) -> bool {
    let jobs_asked = args.time.is_some() || !args.check_threads.is_empty();
    !jobs_asked && drawing as f64 > args.plain_above * total as f64
}

/// The first frame of a whole run `run` that the selection `picked`
/// called unaffected and that drew other bits than the base record: an
/// escape, as an audit frame's would be.
fn unaffected_differing(run: &FidelityRun, base: &Base, picked: &Picked) -> Option<FrameRef> {
    (run.samples.iter()).find_map(|(id, sample)| {
        let (SampleRun::Measured { frames, .. }, Some(record), Some(reasons)) =
            (sample, base.records.get(id), picked.samples.get(id))
        else {
            return None;
        };
        (frames.iter().zip(&record.frames).zip(reasons))
            .filter(|(_, reason)| **reason == Reason::Unaffected)
            .find(|((drawn, recorded), _)| !drew_as_recorded(&drawn.frame, recorded))
            .map(|((drawn, _), _)| FrameRef {
                sample: id.clone(),
                index: drawn.frame.index,
            })
    })
}

/// Whether a whole run's frame `ours` drew what the base record's
/// `recorded` did, as an audit frame is held: its lists and its pixels.
fn drew_as_recorded(ours: &FrameRecord, recorded: &FrameRecord) -> bool {
    let pixels = (ours.ours_pixels, ours.coverage, ours.shown_mask);
    ours.identities() == recorded.identities() && same_pixels(pixels, recorded)
}

/// The frame `index` a whole run `run` drew of `sample`, when it measured
/// that sample.
fn whole_frame<'a>(run: &'a FidelityRun, sample: &str, index: usize) -> Option<&'a FrameRecord> {
    match run.samples.get(sample) {
        Some(SampleRun::Measured { frames, .. }) => (frames.iter())
            .map(|drawn| &drawn.frame)
            .find(|frame| frame.index == index),
        _ => None,
    }
}

/// How many of the `audit` frames a whole run `run` drew as the base
/// record did, lists and pixels: an audit pass's `audited`.
fn audited_whole(run: &FidelityRun, base: &Base, audit: &[FrameRef]) -> usize {
    (audit.iter())
        .filter(|frame| {
            let recorded =
                (base.records.get(&frame.sample)).and_then(|r| r.frames.get(frame.index));
            match (whole_frame(run, &frame.sample, frame.index), recorded) {
                (Some(ours), Some(recorded)) => drew_as_recorded(ours, recorded),
                _ => false,
            }
        })
        .count()
}

/// How many frames a whole run `run` drew that the selection `picked`
/// called affected (any reason but unaffected, `plain` among them) and
/// whose pixels differ from the base record's, or that the record lacks:
/// what a ledger pass counts of its jobs' affected frames.
fn affected_differing(run: &FidelityRun, base: &Base, picked: &Picked) -> usize {
    (run.samples.iter())
        .map(|(id, sample)| {
            let (SampleRun::Measured { frames, .. }, Some(reasons)) =
                (sample, picked.samples.get(id))
            else {
                return 0;
            };
            let record = base.records.get(id);
            (frames.iter().map(|drawn| &drawn.frame))
                .filter(|ours| {
                    reasons
                        .get(ours.index)
                        .is_some_and(|r| *r != Reason::Unaffected)
                })
                .filter(|ours| {
                    let drew = (ours.ours_pixels, ours.coverage, ours.shown_mask);
                    !(record.and_then(|r| r.frames.get(ours.index)))
                        .is_some_and(|recorded| same_pixels(drew, recorded))
                })
                .count()
        })
        .sum()
}

/// Whether an audit frame drew what the base record's `recorded` did: its
/// lists as well as its pixels, since the selection called it unchanged.
fn same_bits(drawn: &nakkash_engine::record::DrawnFrame, recorded: &FrameRecord) -> bool {
    drawn.identities == recorded.identities() && same_pixels(pixels(drawn), recorded)
}

/// What a job's finish step found.
#[derive(Debug, Clone)]
enum Found {
    /// An affected frame drew other bits than the base record.
    Differs(FrameRef),
    /// An audit frame drew other bits than the base record.
    Escape(FrameRef),
    /// The job's draws are not what it was asked to draw.
    Output(FrameRef, Diagnostic),
}

/// What a draw pass found, and what its affected frames took.
struct PassResult {
    found: Vec<Found>,
    outcomes: Vec<Outcome>,
    jobs: Vec<PlannedJob>,
    pass: Pass,
    audited: usize,
    drawn: BTreeSet<FrameRef>,
    differing: usize,
}

/// What a finish step needs: the plans, the base records, the candidate's
/// build, which frames are audit frames, whether a difference ends the
/// pass, and where its findings and sums go.
struct Checker {
    plans: BTreeMap<String, FramePlan>,
    records: BTreeMap<String, SampleRecord>,
    build: Build,
    first_difference: bool,
    by_job: BTreeMap<String, PlannedJob>,
    found: Mutex<Vec<Found>>,
    sums: Mutex<PassSums>,
}

/// A pass's sums so far.
#[derive(Default)]
struct PassSums {
    frames: usize,
    candidate_ms: f64,
    base_ms: f64,
    audited: usize,
    differing: usize,
    drawn: BTreeSet<FrameRef>,
}

impl Checker {
    /// Checks the draws of `job` in `dir`: the frames asked for, of the
    /// candidate's plan, by its build; each audit frame's bits and, in a
    /// first-difference pass, each affected frame's against the base
    /// record. A finding fails the job, which ends the pass.
    fn finish(&self, job: &PlannedJob, dir: &Path) -> Result<()> {
        let first = FrameRef {
            sample: job.sample.clone(),
            index: job.frames.first().copied().unwrap_or(0),
        };
        let found = |found: Found| {
            let message = format!("{found:?}");
            self.found
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(found);
            Err(Diagnostic::new(Kind::Invalid, message))
        };
        let draws = match self.consistent(job, dir) {
            Ok(draws) => draws,
            Err(error) => return found(Found::Output(first, error)),
        };
        let record = self.records.get(&job.sample);
        let mut sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
        for drawn in &draws.frames {
            let frame = FrameRef {
                sample: job.sample.clone(),
                index: drawn.index,
            };
            sums.drawn.insert(frame.clone());
            let recorded = record.and_then(|r| r.frames.get(drawn.index));
            if job.class == Class::Audit {
                if !recorded.is_some_and(|r| same_bits(drawn, r)) {
                    drop(sums);
                    return found(Found::Escape(frame));
                }
                sums.audited += 1;
                continue;
            }
            sums.frames += 1;
            sums.candidate_ms += drawn.ms.draw + drawn.ms.coverage + drawn.ms.shown;
            sums.base_ms += recorded.map_or(0.0, |r| plan::history::frame_s(r) * 1000.0);
            if !recorded.is_some_and(|r| same_pixels(pixels(drawn), r)) {
                sums.differing += 1;
                if self.first_difference {
                    drop(sums);
                    return found(Found::Differs(frame));
                }
            }
        }
        Ok(())
    }

    /// The draws in `dir` of `job`, which must be the frames it asked for,
    /// each drawing the lists the candidate's plan names, from the plan's
    /// scene and replay, by the candidate's build: a first-difference
    /// job's hashes, a ledger job's recorded draws.
    fn consistent(&self, job: &PlannedJob, dir: &Path) -> Result<FrameHashes> {
        let draws = match self.first_difference {
            true => FrameHashes::read(&dir.join(HASHES))?,
            false => FrameHashes::from(FrameDraws::read(dir)?),
        };
        consistent(&draws, job, self.plans.get(&job.sample), &self.build, dir)?;
        Ok(draws)
    }
}

/// Checks the candidate's `draws` of `job`, read from `dir`: the frames
/// asked for, of the job's sample, by the candidate's `build`, from
/// `plan`'s scene and replay, each drawing the lists `plan` names.
///
/// # Errors
/// An invalid diagnostic at `dir` naming the first that fails.
fn consistent(
    draws: &FrameHashes,
    job: &PlannedJob,
    plan: Option<&FramePlan>,
    build: &Build,
    dir: &Path,
) -> Result<()> {
    let plan = plan.ok_or_else(|| invalid(dir, "no plan"))?;
    let indices: Vec<usize> = draws.frames.iter().map(|f| f.index).collect();
    let same_lists = (draws.frames.iter())
        .all(|f| (plan.frames.get(f.index)).is_some_and(|p| p.identities == f.identities));
    let checks = [
        (draws.sample != job.sample, "they are of another sample"),
        (draws.build != *build, "they were drawn by another build"),
        (
            (draws.scene, draws.replay) != (plan.scene, plan.replay),
            "they were drawn from another scene or replay than the plan's",
        ),
        (indices != job.frames, "they are not the frames asked for"),
        (!same_lists, "a frame drew other lists than the plan names"),
    ];
    match checks.into_iter().find(|(wrong, _)| *wrong) {
        Some((_, message)) => Err(invalid(dir, format!("the job's draws: {message}"))),
        None => Ok(()),
    }
}

impl Judge<'_> {
    /// Draws `frames` in jobs `policy` makes, into `folder`, the candidate
    /// binary drawing each from its prepared sample.
    fn draw_pass(
        &self,
        frames: &[Frame],
        policy: &plan::Policy,
        folder: &Path,
        plans: &BTreeMap<String, Prepared>,
        base: &Base,
        build: &Build,
    ) -> Step<PassResult> {
        let args = self.args;
        let planned = plan::jobs(frames, &base.history, policy);
        let first_difference = args.mode == Mode::FirstDifference;
        let checker = Arc::new(Checker {
            plans: (plans.iter())
                .filter_map(|(id, p)| match p {
                    Prepared::Plan(plan) => Some((id.clone(), FramePlan::clone(plan))),
                    Prepared::Failed(_) => None,
                })
                .collect(),
            records: base.records.clone(),
            build: build.clone(),
            first_difference,
            by_job: planned.iter().map(|j| (j.id.clone(), j.clone())).collect(),
            found: Mutex::new(Vec::new()),
            sums: Mutex::new(PassSums::default()),
        });
        let jobs: Vec<Job> = (planned.iter())
            .map(|planned| self.job(planned, folder, base))
            .collect::<Result<_>>()?;
        let finishing = Arc::clone(&checker);
        let finish: jobs::Finish = Arc::new(move |job: &Job| match finishing.by_job.get(&job.id) {
            Some(planned) => finishing.finish(planned, &job.output),
            None => Err(Diagnostic::new(Kind::Invalid, format!("no job {}", job.id))),
        });
        let runner = jobs::Policy {
            slots: policy.slots.max(1),
            threads_cap: args.threads_cap,
            mem_cap_mib: policy.mem_cap_mib,
            floor_mib: 1024,
            fail_fast: true,
            halt: true,
            start: Start::AsGiven,
        };
        let outcomes = jobs::run(jobs, &runner, |_| Ok(false), &finish).map_err(Stop::Fault)?;
        let found =
            std::mem::take(&mut *checker.found.lock().unwrap_or_else(PoisonError::into_inner));
        let sums =
            std::mem::take(&mut *checker.sums.lock().unwrap_or_else(PoisonError::into_inner));
        let pass = Pass {
            threads: policy.fixed_threads.or_else(|| {
                planned
                    .iter()
                    .all(|j| j.threads == policy.threads)
                    .then_some(policy.threads)
            }),
            jobs: planned.len(),
            frames: sums.frames,
            candidate_ms: sums.candidate_ms,
            base_ms: sums.base_ms,
            ratio: (sums.base_ms > 0.0).then(|| sums.candidate_ms / sums.base_ms),
        };
        Ok(PassResult {
            found,
            outcomes,
            jobs: planned,
            pass,
            audited: sums.audited,
            drawn: sums.drawn,
            differing: sums.differing,
        })
    }

    /// The runner's job drawing `planned` into `folder`: in a ledger run
    /// it records the frames, which the assembly reuses; in a
    /// first-difference run it writes their hashes alone.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder a job's hashes go to cannot be
    /// made.
    fn job(&self, planned: &PlannedJob, folder: &Path, base: &Base) -> Result<Job> {
        let args = self.args;
        let dir = folder.join(&planned.sample).join(format!(
            "{:05}",
            planned.frames.first().copied().unwrap_or(0)
        ));
        let list: Vec<String> = planned.frames.iter().map(usize::to_string).collect();
        let mut argv: Vec<OsString> = vec![
            args.candidate_bin.clone().into(),
            "--threads".into(),
            planned.threads.to_string().into(),
        ];
        if let Some(mib) = planned.mem_mib {
            argv.extend(["--mem-mib".into(), mib.to_string().into()]);
        }
        argv.extend([
            "frames".into(),
            args.out.join(PREPARE).join(&planned.sample).into(),
            "--frames".into(),
            list.join(",").into(),
        ]);
        match args.mode {
            Mode::FirstDifference => {
                fs::create_dir_all(&dir).map_err(|e| Diagnostic::io("create", &dir, &e))?;
                argv.extend(["--hashes".into(), dir.join(HASHES).into()]);
            }
            Mode::Ledger => {
                let cap = (planned.frames.len() * FRAME_CAP_GIB).clamp(1, FRAMES_CAP_GIB);
                argv.extend([
                    "--record".into(),
                    dir.clone().into(),
                    "--record-cap".into(),
                    cap.to_string().into(),
                ]);
            }
        }
        Ok(Job {
            id: planned.id.clone(),
            argv,
            env: Vec::new(),
            cost: planned.cost_s(),
            threads: planned.threads,
            peak_mib: planned.peak_mib,
            log: dir.with_extension("log"),
            output: dir,
            limits: base.job_limits(planned, &args.limits),
            dir: None,
            unset: Vec::new(),
        })
    }
}

/// The limits of a job predicted to take `predicted_s` and admitted at
/// `peak_mib`, under `policy`: the prediction times the factor plus the
/// floor (none without a prediction), the admitted memory times the
/// memory factor.
pub fn limits(predicted_s: Option<f64>, peak_mib: u64, policy: &LimitPolicy) -> Limits {
    Limits {
        wall_s: predicted_s.map(|s| s * policy.time_factor + policy.time_floor_s),
        // Whole MiB are enough: the factor is a bound, not a measure.
        resident_mib: Some((peak_mib as f64 * policy.memory_factor).ceil() as u64),
    }
}

/// The verdict a pass ends with, if any: an escape first, then a
/// difference, then a candidate's failure.
fn pass_verdict(
    result: &PassResult,
    threads: Option<usize>,
    base: &Base,
    picked: &Picked,
) -> Option<Verdict> {
    let escape_at = result.found.iter().find_map(|f| match f {
        Found::Escape(frame) => Some(frame),
        _ => None,
    });
    if let Some(frame) = escape_at {
        let reason = "its lists or pixels differ from the base record's".to_owned();
        return Some(escape(frame, (Cause::AuditBits, reason), base, picked));
    }
    let differs = result.found.iter().find_map(|f| match f {
        Found::Differs(frame) => Some(frame),
        _ => None,
    });
    if let Some(frame) = differs {
        return Some(Verdict::PixelsDiffer {
            sample: frame.sample.clone(),
            index: Some(frame.index),
            threads,
        });
    }
    if let Some(Found::Output(frame, error)) = result.found.first() {
        return Some(Verdict::CandidateFailed {
            sample: Some(frame.sample.clone()),
            index: Some(frame.index),
            reason: Failure::Output {
                message: error.to_string(),
            },
        });
    }
    let failed =
        (result.outcomes.iter()).find(|o| !o.succeeded() && o.stopped != Some(Stopped::Halted))?;
    let job = result.jobs.iter().find(|j| j.id == failed.job);
    let reason = match failed.stopped {
        Some(Stopped::TimedOut) => Failure::TimedOut,
        Some(Stopped::OverMemory) => Failure::OverMemory,
        _ => Failure::Exited {
            code: failed.status.code(),
        },
    };
    Some(Verdict::CandidateFailed {
        sample: job.map(|j| j.sample.clone()),
        index: job.and_then(|j| j.frames.first().copied()),
        reason,
    })
}

/// The catches of the run's catches file, which must lie outside the base
/// record: a run never writes into the record it judges by.
fn read_catches(args: &RunArgs) -> Step<Catches> {
    let Some(path) = &args.catches else {
        return Ok(Catches::default());
    };
    let resolve = |p: &Path| fs::canonicalize(p).map_err(|e| Diagnostic::io("resolve", p, &e));
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if resolve(folder)?.starts_with(resolve(&args.base)?) {
        return Err(Stop::Refused(
            invalid(path, "the catches file lies inside the base record")
                .expected("a catches file outside the base record"),
        ));
    }
    Ok(Catches::read(path)?)
}

/// Runs the whole judgement.
fn judge_run(judge: &mut Judge<'_>, selector: &dyn Selector) -> Step<Verdict> {
    let args = judge.args;
    check_args(args)?;
    // Nothing is judged by an evaluator that cannot say what code it is.
    crate::pin::judges(&judge.report.evaluator)?;
    begin_out(&args.out)?;
    judge.began = true;
    // 1. Provenance.
    let (base, record_pin) = read_base(&args.base)?;
    judge.report.base = Some(BaseSide {
        build: base.run.build.clone(),
        platform: base.run.platform.clone(),
        record: record_pin,
    });
    let base_tree = Tree::base(&args.base_tree, &base.run.build)?;
    let candidate_tree = Tree::candidate(&args.candidate_tree)?;
    let exe = std::env::current_exe().map_err(|e| {
        Diagnostic::new(Kind::Io, format!("cannot find the evaluator's binary: {e}"))
    })?;
    outside(&exe, &[&base_tree, &candidate_tree])?;
    let manifest = Manifest::read(&args.manifest)?;
    // Every sample is judged against the base record's: one it never ran
    // has nothing to judge by.
    if let Some(absent) = manifest
        .samples
        .iter()
        .find(|s| !base.run.samples.contains_key(&s.id))
    {
        return Err(Stop::Refused(
            invalid(
                &args.base.join(RUN),
                format!("{}: the base record never ran the sample", absent.id),
            )
            .expected("a base record made of this manifest"),
        ));
    }
    let catches = read_catches(args)?;
    judge.process_s = args
        .process_limit_s
        .or_else(|| base.process_limit_s(args.all_threads, &args.limits));
    let work = args.out.join(WORK);
    fs::create_dir_all(&work).map_err(|e| Diagnostic::io("create", &work, &e))?;
    let probed = probe_bin(
        &args.candidate_bin,
        &args.manifest,
        &manifest,
        &work.join("build.json"),
    )?;
    candidate_tree.binary_matches(&probed.build)?;
    if let Some(why) = base.run.platform.unlike(&probed.platform) {
        return Err(Stop::Refused(invalid(
            &args.candidate_bin,
            format!("the candidate draws on another platform than the base record's: {why}"),
        )));
    }
    let build = probed.build.clone();
    judge.report.candidate = Some(CandidateSide {
        build: build.clone(),
    });
    judge.phase("provenance");
    // 2. Prepare.
    let all = args.all_threads.to_string();
    let argv: Vec<OsString> = vec![
        "--threads".into(),
        all.clone().into(),
        "fidelity".into(),
        args.manifest.clone().into(),
        "--prepare".into(),
        args.out.join(PREPARE).into(),
    ];
    run_candidate(judge, &argv, &work.join("prepare.log"), &[0, 1])?;
    let plans = read_plans(&manifest, &args.out.join(PREPARE), &build, &base.run)?;
    judged_by_base(&base, &plans, &args.base)?;
    judge.report.frames.total = (plans.values())
        .map(|p| match p {
            Prepared::Plan(plan) => plan.frames.len(),
            Prepared::Failed(_) => 0,
        })
        .sum();
    judge.phase("prepare");
    if args.mode == Mode::FirstDifference {
        sample_states(&base, &plans)?;
    }
    // 3. Select.
    let inputs = Inputs {
        base_tree: &base_tree,
        candidate_tree: &candidate_tree,
        record: &args.base,
        run: &base.run,
        records: &base.records,
        coverage: &base.coverage,
        coverage_dir: &args.base.join(COVERAGE_DIR),
        plans: &plans,
    };
    let picked = selector.select(&inputs)?;
    check_shape(&picked, &plans)?;
    let counts = &mut judge.report.frames;
    for reason in picked.samples.values().flatten() {
        *counts
            .by_reason
            .entry(selection::name(reason).to_owned())
            .or_default() += 1;
    }
    for reason in picked.draw_phase.values().flatten() {
        let name = selection::name(reason).to_owned();
        *counts.draw_phase_by_reason.entry(name).or_default() += 1;
    }
    // A sample the base measured and the candidate could not prepare
    // changed as a whole: its recorded frames count as the sample's.
    let lost: usize = (base.records.iter())
        .filter(|(id, _)| matches!(plans.get(*id), Some(Prepared::Failed(_))))
        .map(|(_, record)| record.frames.len())
        .sum();
    if lost > 0 {
        *counts.by_reason.entry("sample".to_owned()).or_default() += lost;
    }
    judge.phase("select");
    // 4. Plain.
    if picked.plain {
        return plain(judge, &base, &plans, &picked, &build, &[]);
    }
    guard(&picked, &base, &plans)?;
    let (affected, unaffected) = frames(&picked, &base, &catches, &args.base.join(COVERAGE_DIR))?;
    let audit = audit::pick(&unaffected, args.audit_rate, args.audit_min, judge.seed);
    judge.report.frames.audit_picked = audit.len();
    let mut drawing = affected.clone();
    drawing.extend(audit_frames(&audit, &base));
    if draws_whole(args, drawing.len(), judge.report.frames.total) {
        judge.report.frames.drawn_whole = true;
        return plain(judge, &base, &plans, &picked, &build, &audit);
    }
    // 5–7. Draw, audit, first difference.
    match args.mode {
        Mode::Ledger => ledger(
            judge,
            &drawing,
            &base,
            &plans,
            &picked,
            &build,
            affected.is_empty() && lost == 0,
        ),
        Mode::FirstDifference => {
            first_difference(judge, &drawing, &base, &plans, &picked, &build, &affected)
        }
    }
}

/// A ledger run's draws, reuse list, assembly and checks.
fn ledger(
    judge: &mut Judge<'_>,
    drawing: &[Frame],
    base: &Base,
    plans: &BTreeMap<String, Prepared>,
    picked: &Picked,
    build: &Build,
    unaffecting: bool,
) -> Step<Verdict> {
    let args = judge.args;
    let policy = plan::Policy {
        order: Order::Longest,
        fixed_threads: None,
        ..args.policy
    };

    let folder = args.out.join(DRAWS);
    let result = judge.draw_pass(drawing, &policy, &folder, plans, base, build)?;
    // Only the audit frames are held to the record in a ledger run.
    (result.jobs.iter())
        .filter(|job| job.class == Class::Audit)
        .for_each(|job| judge.checked(job.threads));
    judge.report.frames.drawn = result.drawn.len();
    judge.report.frames.audited = result.audited;
    judge.report.frames.differing = result.differing;
    judge.report.time.passes.push(result.pass.clone());
    judge.phase("draw");
    if let Some(verdict) = pass_verdict(&result, policy.fixed_threads, base, picked) {
        return Err(Stop::Verdict(verdict));
    }
    // 8. The reuse list: unaffected frames from the record, the others
    // from the jobs that drew them.
    let drawn: Vec<DrawnJob> = (result.jobs.iter())
        .filter(|job| job.class != Class::Audit)
        .map(|job| DrawnJob {
            sample: job.sample.clone(),
            dir: folder
                .join(&job.sample)
                .join(format!("{:05}", job.frames.first().copied().unwrap_or(0))),
            frames: job.frames.clone(),
        })
        .collect();
    let reuse = assemble::reuse_list(
        &base.run.platform,
        &args.base.join(FIDELITY),
        &base.pins,
        &base.records,
        plans,
        &picked.samples,
        &drawn,
    )
    .map_err(Stop::Fault)?;
    let reuse_path = args.out.join(REUSE);
    let bytes = serde_json::to_vec_pretty(&reuse)
        .map_err(|e| Stop::Fault(Diagnostic::new(Kind::Invalid, e.to_string())))?;
    crate::cover::store::write_whole(&reuse_path, &bytes)?;
    // 9. Assemble, drawing nothing.
    let ledger = args.out.join(LEDGER);
    let report = args.out.join(FIDELITY_RUN);
    let argv: Vec<OsString> = vec![
        "--threads".into(),
        args.all_threads.to_string().into(),
        "fidelity".into(),
        args.manifest.clone().into(),
        "--reuse".into(),
        reuse_path.into(),
        "--ledger".into(),
        ledger.clone().into(),
        "--write".into(),
        "--report".into(),
        report.clone().into(),
        "--work".into(),
        args.out.join(WORK).into(),
    ];
    run_candidate(
        judge,
        &argv,
        &args.out.join(WORK).join("assemble.log"),
        &[0, 1],
    )?;
    let run = FidelityRun::read(&report).map_err(|e| bad_output(None, None, &e))?;
    judge.phase("assemble");
    // 10. Check the assembly.
    assemble::check(&report, &run, build, plans, &base.records, &picked.samples)?;
    judge.report.ledger = Some(ledger_file(&ledger)?);
    Ok(match unaffecting {
        true => Verdict::AffectsNoFrame,
        false => Verdict::LedgerWritten,
    })
}

/// The ledger at `path`, named by the hash of its bytes.
fn ledger_file(path: &Path) -> Step<LedgerFile> {
    let bytes =
        fs::read(path).map_err(|e| bad_output(None, None, &Diagnostic::io("read", path, &e)))?;
    Ok(LedgerFile {
        path: path.to_path_buf(),
        hash: Hex128(nakkash_hash::content_hash(LEDGER_PIN, &bytes)),
    })
}

/// A first-difference run's passes, one per thread count, then its timing.
fn first_difference(
    judge: &mut Judge<'_>,
    drawing: &[Frame],
    base: &Base,
    plans: &BTreeMap<String, Prepared>,
    picked: &Picked,
    build: &Build,
    affected: &[Frame],
) -> Step<Verdict> {
    let args = judge.args;
    let counts = match args.check_threads.is_empty() {
        true => vec![args.policy.threads],
        false => args.check_threads.clone(),
    };
    let cores = args.policy.slots.max(1) * args.policy.threads.max(1);
    let mut drawn = BTreeSet::new();
    for threads in counts {
        let policy = plan::Policy {
            slots: (cores / threads).max(1),
            fixed_threads: Some(threads),
            order: Order::Evidence,
            ..args.policy
        };
        let folder = args.out.join(DRAWS).join(threads.to_string());
        let result = judge.draw_pass(drawing, &policy, &folder, plans, base, build)?;
        judge.checked(threads);
        drawn.extend(result.drawn.iter().cloned());
        judge.report.frames.drawn = drawn.len();
        judge.report.frames.audited = judge.report.frames.audited.max(result.audited);
        judge.report.time.passes.push(result.pass.clone());
        judge.phase(&format!("draw at {threads} threads"));
        if let Some(verdict) = pass_verdict(&result, Some(threads), base, picked) {
            return Err(Stop::Verdict(verdict));
        }
    }
    if affected.is_empty() {
        return Ok(Verdict::AffectsNoFrame);
    }
    if let Some(timing) = &args.time {
        let policy = plan::Policy {
            slots: timing.slots.max(1),
            fixed_threads: Some(timing.threads),
            order: Order::Longest,
            ..args.policy
        };
        let jobs = plan::jobs(affected, &base.history, &policy);
        let limits: BTreeMap<String, Limits> = (jobs.iter())
            .map(|job| (job.id.clone(), base.job_limits(job, &args.limits)))
            .collect();
        let prepared: BTreeMap<String, FramePlan> = (plans.iter())
            .filter_map(|(id, p)| match p {
                Prepared::Plan(plan) => Some((id.clone(), FramePlan::clone(plan))),
                Prepared::Failed(_) => None,
            })
            .collect();
        let timed = time::Timing {
            args: timing,
            candidate: &args.candidate_bin,
            manifest: &args.manifest,
            record: &args.base,
            out: &args.out,
            base_build: &base.run.build,
            platform: &base.run.platform,
            records: &base.records,
            limits: &limits,
            candidate_build: build,
            plans: &prepared,
        };
        let against = time::time_against(&timed, &jobs)?;
        judge.checked(timing.threads);
        judge.report.time.against = Some(against);
        judge.phase("time against the base binary");
    }
    Ok(Verdict::PixelsIdentical)
}

/// A plain run: the candidate's own `fidelity`, every frame drawn, the
/// `audit` frames among them when a selection is drawn whole. Its report
/// counts what a ledger pass's would: the audit frames that drew the base
/// record's bits, and the affected frames whose pixels differ from it.
fn plain(
    judge: &mut Judge<'_>,
    base: &Base,
    plans: &BTreeMap<String, Prepared>,
    picked: &Picked,
    build: &Build,
    audit: &[FrameRef],
) -> Step<Verdict> {
    let args = judge.args;
    if args.time.is_some() || !args.check_threads.is_empty() {
        return Err(Stop::Refused(
            Diagnostic::new(Kind::Invalid, "timing and thread checks need a selective run")
                .expected("a change the selection can run selectively, or neither `--time-against` nor `--check-threads`"),
        ));
    }
    let ledger = args.out.join(LEDGER);
    let report = args.out.join(FIDELITY_RUN);
    let mut argv: Vec<OsString> = vec![
        "--threads".into(),
        args.all_threads.to_string().into(),
        "fidelity".into(),
        args.manifest.clone().into(),
    ];
    if args.mode == Mode::Ledger {
        argv.extend(["--ledger".into(), ledger.clone().into(), "--write".into()]);
    }
    argv.extend([
        "--report".into(),
        report.clone().into(),
        "--work".into(),
        args.out.join(WORK).into(),
    ]);
    run_candidate(
        judge,
        &argv,
        &args.out.join(WORK).join("plain.log"),
        &[0, 1],
    )?;
    let run = FidelityRun::read(&report).map_err(|e| bad_output(None, None, &e))?;
    judge.report.frames.drawn = judge.report.frames.total;
    // Its audit frames are held to the base record at its thread count,
    // as an audit job's are at theirs.
    if args.mode == Mode::FirstDifference || !audit.is_empty() {
        judge.checked(args.all_threads);
    }
    judge.phase("plain");
    // A sample the candidate prepared and then failed to draw is its own
    // failure, as a draw job's is in a selective run.
    let failed = (run.samples.iter()).find_map(|(id, sample)| match (sample, plans.get(id)) {
        (SampleRun::Failed { message, .. }, Some(Prepared::Plan(_))) => Some((id, message)),
        _ => None,
    });
    if let Some((id, message)) = failed {
        return Err(Stop::Verdict(Verdict::CandidateFailed {
            sample: Some(id.clone()),
            index: None,
            reason: Failure::Output {
                message: message.clone(),
            },
        }));
    }
    // A plain run draws every frame itself: the reuse path judges nothing.
    let reasons: BTreeMap<String, Vec<Reason>> = picked.samples.clone();
    assemble::check_plain(&report, &run, build, plans, &reasons)?;
    // A selection drawn whole is still held to: every frame it called
    // unaffected must draw the base record's bits.
    if let Some(frame) = unaffected_differing(&run, base, picked) {
        let reason = "drew other lists or pixels than the base record in the whole run".to_owned();
        return Err(Stop::Verdict(escape(
            &frame,
            (Cause::AuditBits, reason),
            base,
            picked,
        )));
    }
    judge.report.frames.audited = audited_whole(&run, base, audit);
    match args.mode {
        Mode::Ledger => {
            judge.report.frames.differing = affected_differing(&run, base, picked);
            judge.report.ledger = Some(ledger_file(&ledger)?);
            Ok(Verdict::LedgerWritten)
        }
        Mode::FirstDifference => {
            for (id, sample) in &run.samples {
                let (SampleRun::Measured { frames, .. }, Some(record)) =
                    (sample, base.records.get(id))
                else {
                    continue;
                };
                for (drawn, recorded) in frames.iter().zip(&record.frames) {
                    let ours = &drawn.frame;
                    let drew = (ours.ours_pixels, ours.coverage, ours.shown_mask);
                    if !same_pixels(drew, recorded) {
                        return Ok(Verdict::PixelsDiffer {
                            sample: id.clone(),
                            index: Some(ours.index),
                            threads: Some(args.all_threads),
                        });
                    }
                }
            }
            Ok(Verdict::PixelsIdentical)
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/run/mod.rs"]
mod tests;
