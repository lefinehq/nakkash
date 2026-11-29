//! What `nakkash-eval mutate` writes in its folder `MUT`, each file
//! written whole (to a `.tmp` beside it, flushed, then renamed):
//!
//! - `plan.json` (`nakkash.MutatePlan.1`, [`MutatePlan`]), first: the
//!   base build, the seed and count, the cover set and the mutations. A
//!   run that resumes must plan the same, or it is another run's folder;
//! - `mutations/<index>.json` (`nakkash.Mutation.1`, [`MutationResult`]):
//!   one mutation's outcome, written once it is judged. A result that
//!   reads is not judged again;
//! - `logs/<index>-build.log`: what cargo printed for a mutation that did
//!   not build;
//! - `report.json` (`nakkash.MutateReport.1`, [`MutateReport`]) and
//!   `escapes.json` (`nakkash.Escapes.1`, [`Escapes`]), written again
//!   after each mutation: the counts by operator and crate, and every
//!   frame the selection called unaffected that drew otherwise.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{Build, Hex128};
use nakkash_format::{Diagnostic, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::Mutation;
use super::cover_set::FrameRef;
use super::lab::Ended;
use crate::change::{Cause, Verdict};
use crate::cover::store::write_whole;
use crate::rules::{Operator, RepoPath};
use crate::select::frames::Reason;

/// The run's plan, in its folder.
pub const PLAN: &str = "plan.json";

/// The folder of the mutations' results, in the run's folder.
pub const RESULTS: &str = "mutations";

/// The folder of the logs kept, in the run's folder.
pub const LOGS: &str = "logs";

/// The run's report, in its folder.
pub const REPORT: &str = "report.json";

/// The run's escapes, in its folder.
pub const ESCAPES: &str = "escapes.json";

/// The forms of the files a mutation run writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Schema {
    /// A plan.
    #[serde(rename = "nakkash.MutatePlan.1")]
    Plan,
    /// One mutation's outcome.
    #[serde(rename = "nakkash.Mutation.1")]
    Mutation,
    /// The report.
    #[serde(rename = "nakkash.MutateReport.1")]
    Report,
    /// The escapes.
    #[serde(rename = "nakkash.Escapes.1")]
    Escapes,
}

/// What a run judges: the mutations of a base tree, and the frames drawn
/// for every one of them (`nakkash.MutatePlan.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutatePlan {
    /// The file's form.
    pub schema: Schema,
    /// The base record's build.
    pub base: Build,
    /// The evaluator's own build, whose rules and operators made the plan.
    pub evaluator: Build,
    /// The base's coverage record's folder.
    pub coverage: PathBuf,
    /// The manifest the samples are prepared from.
    pub manifest: PathBuf,
    /// The content hash of its bytes.
    pub manifest_hash: Hex128,
    /// The seed the mutations were drawn with.
    pub seed: u64,
    /// How many were asked for.
    pub count: usize,
    /// The most unaffected frames drawn per mutation for the names it
    /// edits.
    pub name_frames: usize,
    /// The threads each prepare and draw runs on.
    pub draw_threads: usize,
    /// The memory budget each prepare and draw is given (`--mem-mib`).
    pub mem_mib: u64,
    /// How long a prepare may take, in seconds.
    pub prepare_limit_s: u64,
    /// The cover set: frames that together ran every function any frame
    /// of the base ran, cheapest first.
    pub cover_set: Vec<FrameRef>,
    /// The mutations, in the order they are judged.
    pub mutations: Vec<Mutation>,
}

/// Why a frame was drawn for a mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// It is in the cover set, and the selection calls it unaffected.
    Cover,
    /// It ran a function sharing a name with an item the mutation edits,
    /// and the selection calls it unaffected.
    Name,
    /// The audit sample of the frames the selection calls unaffected.
    Audit,
    /// One of the cheapest frames the selection calls affected: whether
    /// the mutation changes anything.
    Affected,
}

/// What a frame drew may differ in from its base record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// The identity of the list our frame drew.
    Ours,
    /// The identity of the bare list.
    Bare,
    /// The identity of the list with the ignored layers shown.
    Shown,
    /// Our pixels.
    OursPixels,
    /// The coverage.
    Coverage,
    /// The shown mask.
    ShownMask,
}

/// How a frame drawn by the mutated binary compares with its base record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Drawn {
    /// It drew what the base record names.
    Same,
    /// It drew otherwise in these fields.
    Differs(Vec<Field>),
    /// Its process failed, or wrote no hashes for it.
    Failed,
    /// Its process ran past its time limit.
    RanPast,
}

/// One frame drawn for a mutation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameDrawn {
    /// The frame.
    pub frame: FrameRef,
    /// Why it was drawn.
    pub why: Vec<Why>,
    /// The selection's reason for it.
    pub reason: Reason,
    /// What it drew.
    pub drawn: Drawn,
}

/// The rule of the selection that let a frame be reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// A changed function reaches only the frames that ran it.
    Fn,
    /// A changed item reaches the functions naming its names, through the
    /// types that hold it.
    Names,
    /// A changed import reaches the functions of the modules in its scope.
    Scopes,
    /// A change to the measure alone redraws nothing.
    Metric,
    /// The change touches nothing that builds the binary: test code,
    /// ignored files, code not compiled on the platform.
    Ignored,
}

/// The rules a verdict lets unaffected frames through by.
pub fn rules_of(verdict: &Verdict) -> Vec<Rule> {
    match verdict {
        Verdict::Plain(_) | Verdict::Global(_) => Vec::new(),
        Verdict::Nothing => vec![Rule::Ignored],
        Verdict::Code {
            fns,
            names,
            modules,
            metric_only,
            ..
        } => {
            let rules = [
                (!fns.is_empty(), Rule::Fn),
                (!names.is_empty(), Rule::Names),
                (!modules.is_empty(), Rule::Scopes),
                (*metric_only, Rule::Metric),
            ];
            (rules.into_iter())
                .filter_map(|(holds, rule)| holds.then_some(rule))
                .collect()
        }
    }
}

/// What a verdict is, as a result keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerdictKind {
    /// A plain full run.
    Plain,
    /// Every frame.
    Global,
    /// The frames of some code.
    Code,
    /// The measure alone.
    MetricOnly,
    /// Nothing.
    Nothing,
}

/// The change's verdict, as a result keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judged {
    /// What it is.
    pub kind: VerdictKind,
    /// The changed functions.
    pub fns: Vec<String>,
    /// The names made suspect.
    pub names: Vec<String>,
    /// The modules whose imports changed.
    pub modules: Vec<String>,
    /// Why the run is plain or global, as the change names it.
    pub causes: Vec<Cause>,
}

impl Judged {
    /// `verdict`, as a result keeps it.
    pub fn of(verdict: &Verdict) -> Judged {
        let empty = |kind| Judged {
            kind,
            fns: Vec::new(),
            names: Vec::new(),
            modules: Vec::new(),
            causes: Vec::new(),
        };
        match verdict {
            Verdict::Plain(found) => Judged {
                causes: found.clone(),
                ..empty(VerdictKind::Plain)
            },
            Verdict::Global(found) => Judged {
                causes: found.clone(),
                ..empty(VerdictKind::Global)
            },
            Verdict::Nothing => empty(VerdictKind::Nothing),
            Verdict::Code {
                fns,
                names,
                modules,
                metric_only,
                ..
            } => Judged {
                fns: fns.iter().map(ToString::to_string).collect(),
                names: names.iter().map(|name| name.as_str().to_owned()).collect(),
                modules: (modules.iter())
                    .map(|scope| {
                        [&[scope.krate.clone()][..], &scope.module]
                            .concat()
                            .join("::")
                    })
                    .collect(),
                ..empty(match metric_only {
                    true => VerdictKind::MetricOnly,
                    false => VerdictKind::Code,
                })
            },
        }
    }
}

/// A frame the selection called unaffected that the mutated binary drew
/// otherwise: a dependence the rules miss.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Escape {
    /// The mutation's index in the plan.
    pub mutation: usize,
    /// Its operator.
    pub operator: Operator,
    /// The package it edits.
    pub package: String,
    /// The file it edits.
    pub file: RepoPath,
    /// The line of its first edit.
    pub line: u32,
    /// The frame.
    pub frame: FrameRef,
    /// The rules that let the frame be reused.
    pub rules: Vec<Rule>,
    /// What it drew.
    pub drawn: Drawn,
}

/// A mutation that built, judged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judgement {
    /// The change's verdict.
    pub verdict: Judged,
    /// The rules that let unaffected frames through.
    pub rules: Vec<Rule>,
    /// How the prepare ended.
    pub prepare: Ended,
    /// The base record's samples the mutated binary did not prepare.
    pub unprepared: Vec<String>,
    /// The frames of the selection.
    pub frames: usize,
    /// How many of them it calls affected.
    pub affected: usize,
    /// The names of the items the mutation edits.
    pub names: Vec<String>,
    /// The unaffected frames that ran a function of those names and were
    /// left out, past the most drawn for names.
    pub name_frames_left_out: usize,
    /// The seed of the audit sample.
    pub audit_seed: u64,
    /// The frames drawn.
    pub drawn: Vec<FrameDrawn>,
    /// Whether the mutation changed what the run shows: an affected frame
    /// drew otherwise, a sample the base measured was not prepared, or the
    /// prepare ran past its limit.
    pub killed: bool,
    /// The unaffected frames that drew otherwise.
    pub escapes: Vec<Escape>,
    /// The seconds the prepare and the draws took.
    pub judge_s: f64,
}

/// What came of one mutation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It did not build: counted, and skipped.
    Unbuilt,
    /// It built, and was judged.
    Built(Box<Judgement>),
}

/// One mutation's outcome (`nakkash.Mutation.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutationResult {
    /// The file's form.
    pub schema: Schema,
    /// The mutation's index in the plan.
    pub index: usize,
    /// The mutation.
    pub mutation: Mutation,
    /// The seconds its build took.
    pub build_s: f64,
    /// What came of it.
    pub outcome: Outcome,
}

impl MutationResult {
    /// The escapes it found.
    pub fn escapes(&self) -> &[Escape] {
        match &self.outcome {
            Outcome::Built(judgement) => &judgement.escapes,
            Outcome::Unbuilt => &[],
        }
    }
}

/// The counts of some mutations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    /// The mutations judged.
    pub mutations: usize,
    /// Those that built.
    pub built: usize,
    /// Those that did not build, skipped.
    pub unbuilt: usize,
    /// Those that changed what the run shows.
    pub killed: usize,
    /// Those with an escape: must be 0.
    pub escaped: usize,
    /// Their escaped frames: must be 0.
    pub escapes: usize,
    /// The frames drawn that the selection called unaffected: the run's
    /// proof, which must not be 0.
    pub unaffected_drawn: usize,
}

impl Counts {
    /// Adds `result`.
    pub fn add(&mut self, result: &MutationResult) {
        self.mutations += 1;
        match &result.outcome {
            Outcome::Unbuilt => self.unbuilt += 1,
            Outcome::Built(judgement) => {
                self.built += 1;
                self.killed += usize::from(judgement.killed);
                self.escaped += usize::from(!judgement.escapes.is_empty());
                self.escapes += judgement.escapes.len();
                self.unaffected_drawn += (judgement.drawn.iter())
                    .filter(|frame| !frame.reason.affected())
                    .count();
            }
        }
    }
}

/// What a mutation run found (`nakkash.MutateReport.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutateReport {
    /// The file's form.
    pub schema: Schema,
    /// The base record's build.
    pub base: Build,
    /// The seed the mutations were drawn with.
    pub seed: u64,
    /// The mutations planned.
    pub planned: usize,
    /// The cover set's size.
    pub cover_set: usize,
    /// All mutations judged.
    pub total: Counts,
    /// By operator.
    pub by_operator: BTreeMap<Operator, Counts>,
    /// By package.
    pub by_crate: BTreeMap<String, Counts>,
}

impl MutateReport {
    /// Whether a frame escaped.
    pub fn escaped(&self) -> bool {
        self.total.escapes > 0
    }

    /// The report of `results`, of `plan`.
    pub fn of<'a>(
        plan: &MutatePlan,
        results: impl IntoIterator<Item = &'a MutationResult>,
    ) -> MutateReport {
        let mut report = MutateReport {
            schema: Schema::Report,
            base: plan.base.clone(),
            seed: plan.seed,
            planned: plan.mutations.len(),
            cover_set: plan.cover_set.len(),
            total: Counts::default(),
            by_operator: BTreeMap::new(),
            by_crate: BTreeMap::new(),
        };
        for result in results {
            report.total.add(result);
            (report.by_operator)
                .entry(result.mutation.operator)
                .or_default()
                .add(result);
            (report.by_crate)
                .entry(result.mutation.package.clone())
                .or_default()
                .add(result);
        }
        report
    }
}

/// Every escape of a run (`nakkash.Escapes.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Escapes {
    /// The file's form.
    pub schema: Schema,
    /// The escapes, by mutation, then frame.
    pub escapes: Vec<Escape>,
}

/// Writes `value` as JSON to `path`, whole.
///
/// # Errors
/// As [`write_whole`].
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| Diagnostic::invalid_file(path, format!("cannot write it: {e}")))?;
    bytes.push(b'\n');
    write_whole(path, &bytes)
}

/// Reads the JSON file at `path`, of the form `expected`.
///
/// # Errors
/// An I/O diagnostic when it cannot be read; an invalid one, with its
/// path, when it is not of this form.
pub fn read_json<T: DeserializeOwned>(path: &Path, expected: &'static str) -> Result<T> {
    let bytes = fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| Diagnostic::invalid_file(path, e.to_string()).expected(expected))
}
