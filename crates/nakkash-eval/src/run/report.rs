//! A run's report (`RUN/report.json`, `nakkash.EvalReport.1`) and its exit
//! code: the boundary a caller outside the repository relies on, so both
//! are pinned in snapshots.
//!
//! | verdict | exit |
//! |---|---|
//! | `ledger-written`, `affects-no-frame`, `pixels-identical` | 0 |
//! | `pixels-differ` | 10 |
//! | `escape` (the selection missed a frame) | 20 |
//! | `refused` (an input or the assembly is not what it must be) | 30 |
//! | `candidate-failed` (a candidate process failed or passed a limit) | 40 |
//!
//! The evaluator's own failure exits 1 and writes no report.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{Build, Hex128, Platform};
use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};

use crate::cover::store::write_whole;
use crate::plan::FrameRef;

/// The file a run's report is in, in the run's folder.
pub const REPORT: &str = "report.json";

/// The form of a run's report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EvalSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.EvalReport.1")]
    V1,
}

/// What a run judges: a ledger, or whether any pixel differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Every frame, through the exact reuse path, into the candidate's
    /// ledger.
    Ledger,
    /// Until the first affected frame whose hashes differ from the base
    /// record's; no ledger.
    FirstDifference,
}

/// What a run found (`nakkash.EvalReport.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvalReport {
    /// The report's form.
    pub schema: EvalSchema,
    /// The evaluator's own build.
    pub evaluator: Build,
    /// What the run judged.
    pub mode: Mode,
    /// The base record, once read.
    #[serde(deserialize_with = "Option::deserialize")]
    pub base: Option<BaseSide>,
    /// The candidate, once its binary named its build.
    #[serde(deserialize_with = "Option::deserialize")]
    pub candidate: Option<CandidateSide>,
    /// What the run found.
    pub verdict: Verdict,
    /// The frames, by what made them drawn or not.
    pub frames: Frames,
    /// Each thread count frames were drawn at and held to the base record
    /// (audit frames, first-difference passes, timing), in order.
    pub checked_threads: Vec<usize>,
    /// The limits each candidate job ran under.
    pub limits: LimitPolicy,
    /// Where the time went.
    pub time: Time,
    /// The ledger the run wrote, if any.
    #[serde(deserialize_with = "Option::deserialize")]
    pub ledger: Option<LedgerFile>,
    /// The frame that differed, which caught the change; also written to
    /// `RUN/catches.json`.
    #[serde(deserialize_with = "Option::deserialize")]
    pub caught: Option<FrameRef>,
}

/// The base record a run judged against.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseSide {
    /// The build that made it.
    pub build: Build,
    /// The machine it was drawn on.
    pub platform: Platform,
    /// The content hash of its `run.json`'s bytes.
    pub record: Hex128,
}

impl PartialEq for BaseSide {
    /// Platforms compare as their parts do, so a test can compare
    /// reports; no verdict rests on it.
    fn eq(&self, other: &BaseSide) -> bool {
        let platform = |p: &Platform| {
            (
                p.target.clone(),
                p.simd.clone(),
                p.system.clone(),
                p.codegen,
            )
        };
        self.build == other.build
            && self.record == other.record
            && platform(&self.platform) == platform(&other.platform)
    }
}

/// The candidate a run judged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateSide {
    /// The build its binary names: its tree's commit and changes.
    pub build: Build,
}

/// What a run found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Verdict {
    /// The candidate's ledger is written, every frame vouched for.
    LedgerWritten,
    /// The change reaches no frame: nothing was drawn but the audit, never
    /// a pass or a speed-up (design §10.3).
    AffectsNoFrame,
    /// Every affected frame drew the base record's bits, at every thread
    /// count checked.
    PixelsIdentical,
    /// A frame of the sample drew other bits; with no index, the sample
    /// itself differs (measured against failed, or another frame count).
    PixelsDiffer {
        /// The sample.
        sample: String,
        /// The frame, when one.
        #[serde(deserialize_with = "Option::deserialize")]
        index: Option<usize>,
        /// The thread count it was drawn at, when drawn.
        #[serde(deserialize_with = "Option::deserialize")]
        threads: Option<usize>,
    },
    /// A frame the selection called unaffected differs from the base
    /// record (P4 missed it): the evaluator's fault, never the candidate's.
    Escape {
        /// The sample.
        sample: String,
        /// The frame.
        index: usize,
        /// Every changed function the selection found, by name.
        functions: Vec<String>,
        /// What differs.
        cause: Cause,
        /// What differs, as the evaluator says it.
        reason: String,
    },
    /// An input, or the assembly, is not what it must be.
    Refused {
        /// The kind of the refusal's diagnostic.
        problem: Kind,
        /// Where, when it says.
        #[serde(deserialize_with = "Option::deserialize")]
        path: Option<String>,
        /// What was expected, when it says.
        #[serde(deserialize_with = "Option::deserialize")]
        expected: Option<String>,
        /// Why, as the evaluator says it.
        reason: String,
    },
    /// A candidate process failed, or passed a limit.
    CandidateFailed {
        /// The sample, when one.
        #[serde(deserialize_with = "Option::deserialize")]
        sample: Option<String>,
        /// The job's first frame, when a draw.
        #[serde(deserialize_with = "Option::deserialize")]
        index: Option<usize>,
        /// How it failed.
        reason: Failure,
    },
}

/// What shows a frame the selection called unaffected to be affected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    /// An audit frame drew other lists or pixels than the base record.
    AuditBits,
    /// The base record holds no record of the sample, or no such frame.
    NoRecord,
    /// The sample's manifest entry differs.
    Entry,
    /// The sample's replay differs.
    Replay,
    /// The sample's frame count differs.
    FrameCount,
    /// The frame's reference file differs.
    File,
    /// The frame's time differs.
    Time,
    /// The frame's lists differ.
    Lists,
}

/// How a candidate process failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Failure {
    /// It ran past its time limit.
    TimedOut,
    /// It held more memory than its limit.
    OverMemory,
    /// It exited with this code; none when a signal ended it.
    Exited {
        /// The code.
        #[serde(deserialize_with = "Option::deserialize")]
        code: Option<i32>,
    },
    /// What it wrote is missing, or not what it was asked to write.
    Output {
        /// What is wrong.
        message: String,
    },
}

impl Verdict {
    /// The refusal of `error`: its kind, place, expected form and text.
    pub fn refused(error: &Diagnostic) -> Verdict {
        Verdict::Refused {
            problem: error.kind,
            path: error.path.as_ref().map(ToString::to_string),
            expected: error.expected.as_ref().map(ToString::to_string),
            reason: error.to_string(),
        }
    }

    /// The code the run exits with.
    pub fn exit_code(&self) -> u8 {
        match self {
            Verdict::LedgerWritten | Verdict::AffectsNoFrame | Verdict::PixelsIdentical => 0,
            Verdict::PixelsDiffer { .. } => 10,
            Verdict::Escape { .. } => 20,
            Verdict::Refused { .. } => 30,
            Verdict::CandidateFailed { .. } => 40,
        }
    }
}

/// The frames of a run.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frames {
    /// The candidate's prepared frames.
    pub total: usize,
    /// How many have each reason, by its name; a sample the base measured
    /// and the candidate could not prepare counts its recorded frames as
    /// `sample`.
    pub by_reason: BTreeMap<String, usize>,
    /// How many would have each reason had only what ran while drawing
    /// counted: the counterfactual of ruling G1, never drawn by.
    pub draw_phase_by_reason: BTreeMap<String, usize>,
    /// How many the candidate drew, audit frames included, counted once
    /// whatever the thread counts.
    pub drawn: usize,
    /// How many audit frames were drawn and matched the base record, by
    /// their jobs or by a plain run that drew the selection whole.
    pub audited: usize,
    /// How many audit frames were picked.
    pub audit_picked: usize,
    /// The seed the audit frames were picked with.
    pub audit_seed: u64,
    /// How many drawn affected frames differ from the base record in
    /// their pixels, or are frames it lacks, in a ledger run: drawn by jobs
    /// or by one plain run, whose frames of a plain change are all
    /// affected. 0 in a first-difference run, whose verdict names the first
    /// such frame.
    pub differing: usize,
    /// Whether a selection drew past the share `--plain-above` names and
    /// was drawn by one plain run, every frame.
    pub drawn_whole: bool,
}

/// The limits a candidate job runs under (C-G6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitPolicy {
    /// A job may take this many times its frames' recorded seconds...
    pub time_factor: f64,
    /// ...plus this many seconds.
    pub time_floor_s: f64,
    /// A job may hold this many times the memory it was admitted at.
    pub memory_factor: f64,
}

/// Where a run's time went.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Time {
    /// Each phase in order: its wall time and its children's processor
    /// time.
    pub phases: Vec<Phase>,
    /// Each draw pass: what its affected frames took, against the base
    /// record.
    pub passes: Vec<Pass>,
    /// The candidate timed against the base binary, when asked.
    #[serde(deserialize_with = "Option::deserialize")]
    pub against: Option<Against>,
}

/// One phase of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    /// Its name.
    pub phase: String,
    /// Its wall time, in seconds.
    pub wall_s: f64,
    /// The user and system time of the processes it ran, in seconds.
    pub core_s: f64,
}

/// One draw pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pass {
    /// The thread count of its jobs; none when heavy frames drew on more.
    #[serde(deserialize_with = "Option::deserialize")]
    pub threads: Option<usize>,
    /// Its jobs.
    pub jobs: usize,
    /// The affected frames drawn, whose times are summed.
    pub frames: usize,
    /// Their draw, coverage and shown-mask milliseconds, as the candidate
    /// reported them.
    pub candidate_ms: f64,
    /// The same frames' milliseconds in the base record.
    pub base_ms: f64,
    /// `candidate_ms / base_ms`; none when the base took no time.
    #[serde(deserialize_with = "Option::deserialize")]
    pub ratio: Option<f64>,
}

/// The candidate timed against the base binary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Against {
    /// The two binaries are the same bytes: nothing was timed.
    SameBinary,
    /// Interleaved rounds.
    Interleaved(Interleaved),
}

/// The candidate and the base binary drawing the same jobs, back to back
/// on one slot, alternating which goes first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interleaved {
    /// The thread count both drew at.
    pub threads: usize,
    /// The rounds.
    pub rounds: usize,
    /// The jobs a round runs, per side.
    pub jobs: usize,
    /// The frames a round draws, per side.
    pub frames: usize,
    /// Each round's sums.
    pub by_round: Vec<Round>,
    /// Each job's sums over every round, so no caller reads a file.
    pub by_job: Vec<JobTiming>,
    /// The candidate-over-base ratio of each job's milliseconds in each
    /// round: its 10th, 50th and 90th percentiles; none when no base took
    /// time.
    #[serde(deserialize_with = "Option::deserialize")]
    pub job_ratio: Option<Percentiles>,
    /// Σ candidate ms over Σ base ms, every round; none when the base took
    /// no time.
    #[serde(deserialize_with = "Option::deserialize")]
    pub ratio: Option<f64>,
    /// Σ candidate core-s over Σ base core-s, every round; none as `ratio`.
    #[serde(deserialize_with = "Option::deserialize")]
    pub core_ratio: Option<f64>,
}

/// One job's sums over every round.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobTiming {
    /// The job's id: its sample and first frame.
    pub job: String,
    /// The sample.
    pub sample: String,
    /// Its frames.
    pub frames: Vec<usize>,
    /// The base binary's frame milliseconds.
    pub base_ms: f64,
    /// The candidate's.
    pub candidate_ms: f64,
    /// `candidate_ms / base_ms`; none when the base took no time.
    #[serde(deserialize_with = "Option::deserialize")]
    pub ratio: Option<f64>,
}

/// One round's sums.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Round {
    /// The base binary's frame milliseconds.
    pub base_ms: f64,
    /// The candidate's.
    pub candidate_ms: f64,
    /// `candidate_ms / base_ms`; none when the base took no time.
    #[serde(deserialize_with = "Option::deserialize")]
    pub ratio: Option<f64>,
    /// The base binary's processes' user and system seconds.
    pub base_core_s: f64,
    /// The candidate's.
    pub candidate_core_s: f64,
    /// `candidate_core_s / base_core_s`; none when the base took none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub core_ratio: Option<f64>,
}

/// Three percentiles, by nearest rank.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Percentiles {
    /// The 10th.
    pub p10: f64,
    /// The 50th.
    pub p50: f64,
    /// The 90th.
    pub p90: f64,
}

impl Percentiles {
    /// The percentiles of `values`, none when there are none.
    pub fn of(values: &[f64]) -> Option<Percentiles> {
        if values.is_empty() {
            return None;
        }
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let at = |p: f64| {
            let rank = (p * sorted.len() as f64).ceil() as usize;
            sorted.get(rank.clamp(1, sorted.len()) - 1).copied()
        };
        Some(Percentiles {
            p10: at(0.1)?,
            p50: at(0.5)?,
            p90: at(0.9)?,
        })
    }
}

/// The ledger a run wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerFile {
    /// Where.
    pub path: PathBuf,
    /// The content hash of its bytes.
    pub hash: Hex128,
}

/// The accepted form of a report.
const EXPECTED: &str = r#"a run's report: {"schema":"nakkash.EvalReport.1","evaluator":{…},"mode":"ledger","base":{…},"candidate":{…},"verdict":{"kind":"ledger-written"},…}"#;

impl EvalReport {
    /// Writes this report as `report.json` in `dir`, whole.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be written.
    pub fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join(REPORT);
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Diagnostic::invalid_file(&path, format!("cannot write it: {e}")))?;
        bytes.push(b'\n');
        write_whole(&path, &bytes)
    }

    /// Reads the report in `dir`.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be read; an invalid one, with its
    /// path, when it is not a report of this form.
    pub fn read(dir: &Path) -> Result<EvalReport> {
        let path = dir.join(REPORT);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| Diagnostic::invalid_file(&path, e.to_string()).expected(EXPECTED))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/run/report.rs"]
mod tests;
