//! The seam between a run and the selection (Plan B Task 14): what a run
//! asks of it and what it gets back.
//!
//! A run hands a [`Selector`] what it has read and checked ([`Inputs`]: the
//! two trees, the base record, its coverage, the candidate's plans) and
//! gets each prepared frame's [`Reason`] back ([`Picked`]). The command
//! line's selector is [`ByCoverage`], the selection of [`crate::select`]:
//! the change between the trees, the names it reaches, the functions and
//! frames those reach. Tests hand a run fixed selections.
//!
//! The run never takes a selection on trust: frames it calls unaffected
//! are checked against what the run can see itself (the sample's entry,
//! replay, frame count, times and each frame's lists, base against
//! candidate), and the audit draws some of them. Either finding a
//! difference is an escape (exit 20), never a candidate's fault.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nakkash_engine::record::{FidelityRun, FramePlan, SampleRecord, SampleRun};
use nakkash_format::Result;

pub use crate::select::frames::{Policy, Reason};

use crate::change::{Change, Side};
use crate::cover::store::{self, FrameCoverage};
use crate::profile::table::FnId;
use crate::rules::Rules;
use crate::select::{Affected, CompiledPair, affected_by, frames};
use crate::source::cfg::Known;
use crate::trees::Tree;

/// The name of `reason`, as a report counts it.
pub fn name(reason: &Reason) -> &'static str {
    match reason {
        Reason::Plain => "plain",
        Reason::Global => "global",
        Reason::Sample => "sample",
        Reason::Identity => "identity",
        Reason::Code(_) => "code",
        Reason::Unaffected => "unaffected",
    }
}
/// What a selection picked: each prepared sample's frames, in index
/// order, with their reasons.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Picked {
    /// Whether the whole run is plain.
    pub plain: bool,
    /// Each prepared sample's frames' reasons, by id, one per frame of its
    /// plan.
    pub samples: BTreeMap<String, Vec<Reason>>,
    /// The same frames' reasons had only what ran while drawing counted
    /// ([`Policy::DrawPhase`]): evidence for ruling G1, never what the run
    /// draws. Empty from a selector that has no such counterfactual.
    pub draw_phase: BTreeMap<String, Vec<Reason>>,
}

impl Picked {
    /// Every changed function some frame runs: what an escape names.
    pub fn changed(&self) -> BTreeSet<FnId> {
        let reasons = self.samples.values().flatten();
        let functions = reasons.filter_map(|r| match r {
            Reason::Code(functions) => Some(functions.iter().copied()),
            _ => None,
        });
        functions.flatten().collect()
    }
}

/// A sample as the candidate's preparation left it.
#[derive(Debug, Clone)]
pub enum Prepared {
    /// Prepared: what each frame will draw.
    Plan(Box<FramePlan>),
    /// Not prepared, with why.
    Failed(SampleRun),
}

/// What a run hands its selector, every part checked: the trees are the
/// base record's and the candidate binary's, the record and coverage are
/// one build's.
pub struct Inputs<'a> {
    /// The base tree: a clean checkout at the record's commit.
    pub base_tree: &'a Tree,
    /// The candidate tree.
    pub candidate_tree: &'a Tree,
    /// The base record's folder.
    pub record: &'a Path,
    /// The base record's run.
    pub run: &'a FidelityRun,
    /// Each measured sample's record, by id.
    pub records: &'a BTreeMap<String, SampleRecord>,
    /// The base record's coverage.
    pub coverage: &'a store::Coverage,
    /// The folder the coverage was read from.
    pub coverage_dir: &'a Path,
    /// Each sample of the manifest as the candidate prepared it, by id.
    pub plans: &'a BTreeMap<String, Prepared>,
}

/// What picks the frames a change can affect.
pub trait Selector {
    /// Each prepared frame's reason.
    ///
    /// # Errors
    /// A diagnostic when the change cannot be read or modelled.
    fn select(&self, inputs: &Inputs<'_>) -> Result<Picked>;
}

/// The policy a run selects by: the whole frame process (ruling G1). The
/// draw phase alone is reported beside it, never drawn by.
pub const POLICY: Policy = Policy::Whole;

/// The selection of [`crate::select`] under [`POLICY`]: what the change
/// between the two trees affects, in the base's coverage, and each frame
/// of each prepared sample's reason; with the trees' compiled files, as
/// the compiled code decides (D106).
#[derive(Debug, Clone, Default)]
pub struct ByCoverage {
    /// The base's and the candidate's compiled files, when given.
    pub compiled: Option<CompiledPair>,
}

impl Selector for ByCoverage {
    fn select(&self, inputs: &Inputs<'_>) -> Result<Picked> {
        let rules = Rules::compiled()?;
        let base = Side::of(inputs.base_tree.root())?;
        let candidate = Side::of(inputs.candidate_tree.root())?;
        // The source read must be what the binaries were built from: a
        // tree that changed since it was checked is refused.
        inputs.base_tree.unchanged()?;
        inputs.candidate_tree.unchanged()?;
        let change = Change::of(&base, &candidate, &rules, Known::of(&inputs.run.platform))?;
        let (affected, _) = affected_by(
            &change.verdict,
            &base.index,
            &inputs.coverage.table,
            inputs.coverage.source,
            &rules,
            (self.compiled.as_ref()).map(|pair| (pair, inputs.base_tree, inputs.candidate_tree)),
        )?;
        let mut covered: BTreeMap<String, Vec<FrameCoverage>> = BTreeMap::new();
        for id in inputs.coverage.samples.keys() {
            let frames = inputs.coverage.frames(inputs.coverage_dir, id)?;
            covered.insert(id.clone(), frames);
        }
        let plans: BTreeMap<String, FramePlan> = (inputs.plans.iter())
            .filter_map(|(id, prepared)| match prepared {
                Prepared::Plan(plan) => Some((id.clone(), (**plan).clone())),
                Prepared::Failed(_) => None,
            })
            .collect();
        let selected = frames::select(inputs.records, &covered, &plans, &affected, POLICY);
        Ok(picked(&affected, &plans, selected))
    }
}

/// What a run takes of `selected`: the reasons of the prepared samples'
/// frames, in index order; a sample only the base record has is the run's
/// to judge, not the selection's.
fn picked(
    affected: &Affected,
    plans: &BTreeMap<String, FramePlan>,
    selected: frames::Frames,
) -> Picked {
    let (mut samples, mut draw_phase) = (BTreeMap::new(), BTreeMap::new());
    for (id, frames) in selected
        .into_iter()
        .filter(|(id, _)| plans.contains_key(id))
    {
        let (reasons, others) = frames.into_iter().map(|f| (f.reason, f.other)).unzip();
        samples.insert(id.clone(), reasons);
        draw_phase.insert(id, others);
    }
    Picked {
        plain: matches!(affected, Affected::Plain(_)),
        samples,
        draw_phase,
    }
}
