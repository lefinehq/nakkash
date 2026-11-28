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
//! 3. **Select** ([`selection`]): each prepared frame's reason. Frames
//!    called unaffected are checked against what the run sees itself.
//! 4. **Plain.** A change that reaches what judges frames runs `BIN`'s
//!    plain `fidelity`, every frame drawn.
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
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use nakkash_engine::Manifest;
use nakkash_engine::record::{
    Build, FAILED, FidelityRun, FrameDraws, FramePlan, FrameRecord, Hex128, PLAN, SampleRecord,
    SampleRun, read_failed, read_pinned,
};
use nakkash_format::{Diagnostic, Kind, Place, Result};

use self::assemble::{DrawnJob, REUSE};
use self::report::{
    BaseSide, CandidateSide, EvalReport, EvalSchema, Failure, Frames, LedgerFile, LimitPolicy,
    Mode, Pass, Phase, Time, Verdict,
};
use self::selection::{Inputs, Picked, Prepared, Reason, Selector};
use crate::cover::store::{COVERAGE, Coverage};
use crate::cover::{FIDELITY, RUN};
use crate::history::{HISTORY, History};
use crate::jobs::{self, Job, Limits, Outcome, Start, Stopped};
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

/// The report of the candidate's fidelity run, in the run's folder.
const FIDELITY_RUN: &str = "fidelity-run.json";

/// The tag of the hash of a base record's `run.json` bytes.
const RECORD_PIN: &str = "nakkash.eval.record";

/// The tag of the hash of a ledger's bytes.
const LEDGER_PIN: &str = "nakkash.eval.ledger";

/// The most a job's drawn frames may take, in GiB a frame, at most
/// [`FRAMES_CAP_GIB`] a job.
const FRAME_CAP_GIB: usize = 1;

/// The most a job's drawn frames may take, in GiB.
const FRAMES_CAP_GIB: usize = 8;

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
    /// How frames become jobs; its order is the mode's.
    pub policy: plan::Policy,
    /// The threads the candidate's prepare, plain run and assembly draw on.
    pub all_threads: usize,
    /// The thread counts of a first-difference run's passes; the policy's
    /// threads when empty.
    pub check_threads: Vec<usize>,
    /// The limits each job runs under.
    pub limits: LimitPolicy,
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
}

/// The processor time of this process's children waited for so far, in
/// seconds.
fn children_core_s() -> f64 {
    let usage = nakkash_machine::children_usage();
    (usage.user + usage.system).as_secs_f64()
}

impl Judge<'_> {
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
        verdict: Verdict::Refused {
            reason: String::new(),
        },
        frames: Frames {
            audit_seed: seed,
            ..Frames::default()
        },
        checked_threads: Vec::new(),
        limits: args.limits,
        time: Time::default(),
        ledger: None,
    };
    let mut judge = Judge {
        args,
        report,
        seed,
        phase: (Instant::now(), children_core_s()),
        began: false,
    };
    let verdict = match judge_run(&mut judge, selector) {
        Ok(verdict) | Err(Stop::Verdict(verdict)) => verdict,
        Err(Stop::Refused(error)) => Verdict::Refused {
            reason: error.to_string(),
        },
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
    report.verdict = verdict;
    // Another run's folder is never written into.
    if began {
        report.write(&args.out)?;
    }
    Ok(report)
}

/// An invalid diagnostic at `path`.
fn invalid(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string()))
}

/// Refuses arguments no run can use.
fn check_args(args: &RunArgs) -> Result<()> {
    let share = (0.0..=1.0).contains(&args.audit_rate);
    let limits = [
        args.limits.time_factor,
        args.limits.time_floor_s,
        args.limits.memory_factor,
    ];
    let wrong = [
        (!share, "the audit rate is a share from 0 to 1"),
        (
            limits.iter().any(|x| !x.is_finite() || *x <= 0.0),
            "the job limits are positive numbers",
        ),
        (
            args.check_threads.contains(&0) || args.all_threads == 0,
            "a thread count is at least 1",
        ),
        (
            args.mode == Mode::Ledger && !args.check_threads.is_empty(),
            "`--check-threads` is a first-difference run's: a ledger run draws once",
        ),
        (
            args.mode == Mode::Ledger && args.time.is_some(),
            "`--time-against` is a first-difference run's",
        ),
    ];
    match wrong.into_iter().find(|(wrong, _)| *wrong) {
        Some((_, message)) => Err(Diagnostic::new(Kind::Invalid, message)),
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
    let base = Base {
        run,
        records,
        pins,
        coverage,
        history,
    };
    Ok((base, pin))
}

/// Runs the candidate binary with `argv`, its output in `log`.
fn run_candidate(bin: &Path, argv: &[OsString], log: &Path) -> Result<ExitStatus> {
    let out = File::create(log).map_err(|e| Diagnostic::io("create", log, &e))?;
    let err = out
        .try_clone()
        .map_err(|e| Diagnostic::io("open", log, &e))?;
    Command::new(bin)
        .args(argv)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()
        .map_err(|e| Diagnostic::io("run", bin, &e))
}

/// The verdict of a candidate process that exited with `status`, unless it
/// exited with one of `ok`.
fn exited(status: ExitStatus, ok: &[i32]) -> Step<()> {
    match status.code() {
        Some(code) if ok.contains(&code) => Ok(()),
        code => Err(Stop::Verdict(Verdict::CandidateFailed {
            sample: None,
            index: None,
            reason: Failure::Exited { code },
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
) -> Option<String> {
    let Some(record) = record else {
        return Some("the base record holds no record of the sample".to_owned());
    };
    let (planned, recorded) = (plan.frames.get(index)?, record.frames.get(index));
    let Some(recorded) = recorded else {
        return Some("the base record holds no such frame".to_owned());
    };
    let checks = [
        (plan.entry != record.entry, "the sample's manifest entry"),
        (plan.replay != record.replay, "the sample's replay"),
        (
            plan.frames.len() != record.frames.len(),
            "the sample's frame count",
        ),
        (planned.file != recorded.file, "the frame's reference file"),
        (
            planned.time.to_bits() != recorded.time.to_bits(),
            "the frame's time",
        ),
        (
            planned.identities != recorded.identities(),
            "the frame's lists",
        ),
    ];
    let what = checks.into_iter().find(|(differs, _)| *differs)?;
    Some(format!(
        "{} differs between the base record and the candidate's plan",
        what.1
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
fn escape(frame: &FrameRef, reason: String, base: &Base, picked: &Picked) -> Verdict {
    Verdict::Escape {
        sample: frame.sample.clone(),
        index: frame.index,
        functions: function_names(&base.coverage, &picked.changed()),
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
    coverage_dir: &Path,
) -> Result<(Vec<Frame>, Vec<FrameRef>)> {
    let mut affected = Vec::new();
    let mut unaffected = Vec::new();
    for (id, reasons) in &picked.samples {
        let record = base.records.get(id);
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
            let cost_s = record
                .and_then(|r| r.frames.get(index))
                .map(plan::history::frame_s);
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
            let priority = order::priority(
                exposure,
                base.history.catches(&frame),
                cost_s.unwrap_or(0.0),
            );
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
            cost_s: (base.records.get(&frame.sample))
                .and_then(|r| r.frames.get(frame.index))
                .map(plan::history::frame_s),
            priority: 0.0,
        })
        .collect()
}

/// Whether the drawn frame `drawn` drew what the base record's `recorded`
/// did: its lists and its three hashes.
fn same_bits(drawn: &nakkash_engine::record::DrawnFrame, recorded: &FrameRecord) -> bool {
    drawn.identities == recorded.identities()
        && drawn.ours_pixels == recorded.ours_pixels
        && drawn.coverage == recorded.coverage
        && drawn.shown_mask == recorded.shown_mask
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
            let same = recorded.is_some_and(|r| same_bits(drawn, r));
            if job.class == Class::Audit {
                if !same {
                    drop(sums);
                    return found(Found::Escape(frame));
                }
                sums.audited += 1;
                continue;
            }
            sums.frames += 1;
            sums.candidate_ms += drawn.ms.draw + drawn.ms.coverage + drawn.ms.shown;
            sums.base_ms += recorded.map_or(0.0, |r| plan::history::frame_s(r) * 1000.0);
            if !same {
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
    /// scene and replay, by the candidate's build.
    fn consistent(&self, job: &PlannedJob, dir: &Path) -> Result<FrameDraws> {
        let draws = FrameDraws::read(dir)?;
        let plan = self
            .plans
            .get(&job.sample)
            .ok_or_else(|| invalid(dir, "no plan"))?;
        let indices: Vec<usize> = draws.frames.iter().map(|f| f.index).collect();
        let same_lists = (draws.frames.iter())
            .all(|f| (plan.frames.get(f.index)).is_some_and(|p| p.identities == f.identities));
        let checks = [
            (draws.sample != job.sample, "they are of another sample"),
            (
                draws.build != self.build,
                "they were drawn by another build",
            ),
            (
                (draws.scene, draws.replay) != (plan.scene, plan.replay),
                "they were drawn from another scene or replay than the plan's",
            ),
            (indices != job.frames, "they are not the frames asked for"),
            (!same_lists, "a frame drew other lists than the plan names"),
        ];
        match checks.into_iter().find(|(wrong, _)| *wrong) {
            Some((_, message)) => Err(invalid(dir, format!("the job's draws: {message}"))),
            None => Ok(draws),
        }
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
            .map(|planned| self.job(planned, folder))
            .collect();
        let finishing = Arc::clone(&checker);
        let finish: jobs::Finish = Arc::new(move |job: &Job| match finishing.by_job.get(&job.id) {
            Some(planned) => finishing.finish(planned, &job.output),
            None => Err(Diagnostic::new(Kind::Invalid, format!("no job {}", job.id))),
        });
        let runner = jobs::Policy {
            slots: policy.slots.max(1),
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

    /// The runner's job drawing `planned` into `folder`.
    fn job(&self, planned: &PlannedJob, folder: &Path) -> Job {
        let args = self.args;
        let dir = folder.join(&planned.sample).join(format!(
            "{:05}",
            planned.frames.first().copied().unwrap_or(0)
        ));
        let list: Vec<String> = planned.frames.iter().map(usize::to_string).collect();
        let cap = (planned.frames.len() * FRAME_CAP_GIB).clamp(1, FRAMES_CAP_GIB);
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
            "--record".into(),
            dir.clone().into(),
            "--record-cap".into(),
            cap.to_string().into(),
        ]);
        Job {
            id: planned.id.clone(),
            argv,
            env: Vec::new(),
            cost: planned.cost_s(),
            peak_mib: planned.peak_mib,
            log: dir.with_extension("log"),
            output: dir,
            limits: limits(planned, &args.limits),
        }
    }
}

/// The limits of `job` under `policy`: its recorded seconds times the
/// factor plus the floor, none when a frame has no recorded time; its
/// admitted memory times the memory factor.
pub fn limits(job: &PlannedJob, policy: &LimitPolicy) -> Limits {
    Limits {
        wall_s: (job.recorded_s).map(|s| s * policy.time_factor + policy.time_floor_s),
        // Whole MiB are enough: the factor is a bound, not a measure.
        resident_mib: Some((job.peak_mib as f64 * policy.memory_factor).ceil() as u64),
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
        let reason = "its hashes differ from the base record's".to_owned();
        return Some(escape(frame, reason, base, picked));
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
    let status = run_candidate(&args.candidate_bin, &argv, &work.join("prepare.log"))?;
    exited(status, &[0, 1])?;
    let plans = read_plans(&manifest, &args.out.join(PREPARE), &build, &base.run)?;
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
        plans: &plans,
    };
    let picked = selector.select(&inputs)?;
    check_shape(&picked, &plans)?;
    for reason in picked.samples.values().flatten() {
        *judge
            .report
            .frames
            .by_reason
            .entry(reason.name().to_owned())
            .or_default() += 1;
    }
    judge.phase("select");
    // 4. Plain.
    if picked.plain {
        return plain(judge, &base, &plans, &picked, &build);
    }
    guard(&picked, &base, &plans)?;
    let (affected, unaffected) = frames(&picked, &base, &args.base.join(COVERAGE_DIR))?;
    let audit = audit::pick(&unaffected, args.audit_rate, args.audit_min, judge.seed);
    judge.report.frames.audit_picked = audit.len();
    let mut drawing = affected.clone();
    drawing.extend(audit_frames(&audit, &base));
    // 5–7. Draw, audit, first difference.
    match args.mode {
        Mode::Ledger => ledger(
            judge,
            &drawing,
            &base,
            &plans,
            &picked,
            &build,
            affected.is_empty(),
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
    judge.report.checked_threads = vec![args.policy.threads];
    let folder = args.out.join(DRAWS);
    let result = judge.draw_pass(drawing, &policy, &folder, plans, base, build)?;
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
    let status = run_candidate(
        &args.candidate_bin,
        &argv,
        &args.out.join(WORK).join("assemble.log"),
    )?;
    exited(status, &[0, 1])?;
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
        judge.report.checked_threads.push(threads);
        drawn.extend(result.drawn.iter().cloned());
        judge.report.frames.drawn = drawn.len();
        judge.report.frames.audited = judge.report.frames.audited.max(result.audited);
        judge.report.time.passes.push(result.pass.clone());
        judge.phase(&format!("draw at {threads} threads"));
        if let Some(verdict) = pass_verdict(&result, Some(threads), base, picked) {
            if let Verdict::PixelsDiffer {
                sample,
                index: Some(index),
                ..
            } = &verdict
            {
                let frame = FrameRef {
                    sample: sample.clone(),
                    index: *index,
                };
                plan::history::record_catch(&args.base, &frame)?;
            }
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
        let timed = time::Timing {
            args: timing,
            candidate: &args.candidate_bin,
            manifest: &args.manifest,
            record: &args.base,
            out: &args.out,
            base_build: &base.run.build,
            platform: &base.run.platform,
            records: &base.records,
            limits: &args.limits,
        };
        let against = time::time_against(&timed, &jobs)?;
        judge.report.checked_threads.push(timing.threads);
        judge.report.time.against = Some(against);
        judge.phase("time against the base binary");
    }
    Ok(Verdict::PixelsIdentical)
}

/// A plain run: the candidate's own `fidelity`, every frame drawn.
fn plain(
    judge: &mut Judge<'_>,
    base: &Base,
    plans: &BTreeMap<String, Prepared>,
    picked: &Picked,
    build: &Build,
) -> Step<Verdict> {
    let args = judge.args;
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
    let status = run_candidate(
        &args.candidate_bin,
        &argv,
        &args.out.join(WORK).join("plain.log"),
    )?;
    exited(status, &[0, 1])?;
    let run = FidelityRun::read(&report).map_err(|e| bad_output(None, None, &e))?;
    judge.report.frames.drawn = judge.report.frames.total;
    judge.report.checked_threads = vec![args.all_threads];
    judge.phase("plain");
    // A plain run draws every frame itself: the reuse path judges nothing.
    let reasons: BTreeMap<String, Vec<Reason>> = picked.samples.clone();
    assemble::check_plain(&report, &run, build, plans, &reasons)?;
    match args.mode {
        Mode::Ledger => {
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
                    let same = ours.identities() == recorded.identities()
                        && ours.ours_pixels == recorded.ours_pixels
                        && ours.coverage == recorded.coverage
                        && ours.shown_mask == recorded.shown_mask;
                    if !same {
                        let frame = FrameRef {
                            sample: id.clone(),
                            index: ours.index,
                        };
                        plan::history::record_catch(&args.base, &frame)?;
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
