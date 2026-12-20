//! Frames to reasons: for each frame of the candidate's plan, why it must
//! be drawn again, or that it need not be.
//!
//! The reasons, strongest first ([`Reason`]): the whole run is plain; the
//! change reaches every frame; the sample itself differs between the
//! candidate's plan and the base record (its entry, scene, replay, frame
//! count, or a frame's file or time), or one of them is missing; the
//! frame's identities differ; the frame ran an affected function under any
//! run condition; or none of these, and the frame is unaffected.
//!
//! Which functions a frame ran depends on the [`Policy`]: the whole frame
//! process (ruling G1, the default), or only what it ran while drawing.
//! Each frame carries its reason under the other policy too, the evidence
//! G1 is ruled on.

use std::collections::{BTreeMap, BTreeSet};

use nakkash_engine::record::{FramePlan, SampleRecord};
use serde::{Deserialize, Serialize};

use super::Affected;
use crate::cover::store::FrameCoverage;
use crate::profile::table::{Executed, FnId};

/// Which of a frame process's functions count as run by the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Policy {
    /// The whole process: opening the sample, building the lists and
    /// drawing (ruling G1).
    #[default]
    Whole,
    /// Only what ran while drawing; the whole process when the coverage
    /// was taken without phases.
    DrawPhase,
}

impl Policy {
    /// The other policy.
    pub fn other(self) -> Policy {
        match self {
            Policy::Whole => Policy::DrawPhase,
            Policy::DrawPhase => Policy::Whole,
        }
    }

    /// The functions `frame` ran under every condition, as this policy
    /// counts them.
    pub fn executed(self, frame: &FrameCoverage) -> Executed {
        match self {
            Policy::Whole => frame.executed(),
            Policy::DrawPhase => (frame.conditions.iter())
                .fold(Executed::default(), |all, phases| all.union(&phases.draw)),
        }
    }
}

/// Why a frame is drawn again, or that it need not be.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The whole run is plain.
    Plain,
    /// The change reaches every frame.
    Global,
    /// The sample differs between the plan and the record, or one lacks
    /// it.
    Sample,
    /// The frame's identities differ.
    Identity,
    /// The frame ran these affected functions.
    Code(Vec<FnId>),
    /// Nothing the change reaches.
    Unaffected,
}

impl Reason {
    /// Whether the frame is drawn again.
    pub fn affected(&self) -> bool {
        *self != Reason::Unaffected
    }
}

/// One frame's reason under the run's policy and under the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameSelection {
    /// The frame's index among the sample's compared frames.
    pub index: usize,
    /// Its reason under the run's policy.
    pub reason: Reason,
    /// Its reason under the other policy.
    pub other: Reason,
}

/// Each sample's frames with their reasons.
pub type Frames = BTreeMap<String, Vec<FrameSelection>>;

/// Why the sample as a whole is drawn again, if it is: it is missing on a
/// side, or its entry, scene, replay, frame count, or a frame's file or
/// time differs.
fn sample_differs(record: Option<&SampleRecord>, plan: Option<&FramePlan>) -> bool {
    let (Some(record), Some(plan)) = (record, plan) else {
        return true;
    };
    let same_frames = record.frames.len() == plan.frames.len()
        && (record.frames.iter().zip(&plan.frames)).all(|(r, p)| {
            (r.index, &r.file, r.time.to_bits()) == (p.index, &p.file, p.time.to_bits())
        });
    (record.entry, record.scene, record.replay) != (plan.entry, plan.scene, plan.replay)
        || !same_frames
}

/// The affected functions `executed` holds.
fn meets(executed: &Executed, affected: &BTreeSet<FnId>) -> Vec<FnId> {
    (executed.0.iter())
        .map(|(id, _)| *id)
        .filter(|id| affected.contains(id))
        .collect()
}

/// Each frame of each sample, with its reason under `policy` and the
/// other: the samples of the plans and of the base record, the plan's
/// frames when it has the sample. A frame without coverage (a sample
/// without its coverage file, a frame past its end) runs, as far as is
/// known, every function, so it is affected by any code change.
pub fn select(
    base: &BTreeMap<String, SampleRecord>,
    coverage: &BTreeMap<String, Vec<FrameCoverage>>,
    plans: &BTreeMap<String, FramePlan>,
    affected: &Affected,
    policy: Policy,
) -> Frames {
    let ids: BTreeSet<&String> = base.keys().chain(plans.keys()).collect();
    let mut frames = Frames::new();
    for id in ids {
        let (record, plan) = (base.get(id), plans.get(id));
        let count = plan
            .map(|plan| plan.frames.len())
            .or_else(|| record.map(|record| record.frames.len()))
            .unwrap_or(0);
        let whole = match affected {
            Affected::Plain(_) => Some(Reason::Plain),
            Affected::Global(_) => Some(Reason::Global),
            _ if sample_differs(record, plan) => Some(Reason::Sample),
            _ => None,
        };
        let sample: Vec<FrameSelection> = (0..count)
            .map(|index| {
                let reason = |policy: Policy| -> Reason {
                    if let Some(reason) = &whole {
                        return reason.clone();
                    }
                    let identities =
                        (record.and_then(|r| r.frames.get(index))).map(|frame| frame.identities());
                    let planned = plan
                        .and_then(|p| p.frames.get(index))
                        .map(|frame| frame.identities);
                    if identities != planned {
                        return Reason::Identity;
                    }
                    let Affected::Functions(functions) = affected else {
                        return Reason::Unaffected;
                    };
                    let ran = coverage.get(id).and_then(|frames| frames.get(index));
                    match ran {
                        Some(frame) => {
                            let met = meets(&policy.executed(frame), functions);
                            match met.is_empty() {
                                true => Reason::Unaffected,
                                false => Reason::Code(met),
                            }
                        }
                        None if functions.is_empty() => Reason::Unaffected,
                        None => Reason::Code(functions.iter().copied().collect()),
                    }
                };
                FrameSelection {
                    index,
                    reason: reason(policy),
                    other: reason(policy.other()),
                }
            })
            .collect();
        frames.insert(id.clone(), sample);
    }
    frames
}

#[cfg(test)]
#[path = "../../tests/unit/select/frames.rs"]
pub(crate) mod tests;
