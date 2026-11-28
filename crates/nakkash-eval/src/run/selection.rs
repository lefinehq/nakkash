//! The seam between a run and the selection (Plan B Task 14): what a run
//! asks of it and what it gets back.
//!
//! A run hands a [`Selector`] what it has read and checked ([`Inputs`]: the
//! two trees, the base record, its coverage, the candidate's plans) and
//! gets each prepared frame's [`Reason`] back ([`Picked`]). The selection
//! itself (the change between the trees, the names it reaches, the
//! functions and frames those reach) lives in its own module and is the
//! only implementation the command line uses; tests hand a run fixed
//! selections. Until that module is part of the crate, the command line
//! uses [`Interim`], which makes every run plain: sound, as a plain run
//! trusts nothing a change could reach, and as slow as a full run.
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
use serde::{Deserialize, Serialize};

use crate::cover::store::Coverage;
use crate::profile::table::FnId;
use crate::trees::Tree;

/// Why a frame is drawn, or not (`nakkash.Selection.1`'s reasons).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// The whole run is plain: the change reaches what judges the frames.
    Plain,
    /// The change reaches every frame.
    Global,
    /// The sample's entry, replay, frame count or a time differs between
    /// the candidate's plan and the base record.
    Sample,
    /// The frame's lists differ.
    Identity,
    /// The frame runs these changed functions, under some run condition.
    Code(Vec<FnId>),
    /// Nothing the change reaches runs in the frame.
    Unaffected,
}

impl Reason {
    /// The reason's name, as a report counts it.
    pub fn name(&self) -> &'static str {
        match self {
            Reason::Plain => "plain",
            Reason::Global => "global",
            Reason::Sample => "sample",
            Reason::Identity => "identity",
            Reason::Code(_) => "code",
            Reason::Unaffected => "unaffected",
        }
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
    pub coverage: &'a Coverage,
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

/// The selector the command line uses until the selection is part of the
/// crate: every run plain.
#[derive(Debug, Clone, Copy, Default)]
pub struct Interim;

impl Selector for Interim {
    fn select(&self, inputs: &Inputs<'_>) -> Result<Picked> {
        let samples = (inputs.plans.iter())
            .filter_map(|(id, prepared)| match prepared {
                Prepared::Plan(plan) => Some((id.clone(), vec![Reason::Plain; plan.frames.len()])),
                Prepared::Failed(_) => None,
            })
            .collect();
        Ok(Picked {
            plain: true,
            samples,
        })
    }
}
