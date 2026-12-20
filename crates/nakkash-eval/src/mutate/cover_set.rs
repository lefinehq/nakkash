//! The cover set (Plan B Task 21): frames of a base record that together
//! ran every function any of its frames ran, a fixed probe set drawn for
//! every mutation.
//!
//! [`pick`] is a greedy weighted set cover: at each step the frame that
//! runs the most functions not yet covered per second it costs, so cheap
//! frames are taken first. Each frame's functions are the union over its
//! run conditions and phases ([`FrameCoverage::executed`]), as the
//! selection's whole-process policy counts them. A frame's gain only falls
//! as others are taken, so a frame is weighed again only when it reaches
//! the top of the queue (a lazy greedy, with the same picks as the plain
//! one). Ties go to the cheaper frame, then to the first by sample and
//! index, so one base always gives one set.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use serde::{Deserialize, Serialize};

use crate::cover::store::FrameCoverage;

/// One frame of a base record: its sample and its index among the
/// sample's compared frames.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRef {
    /// The sample's id.
    pub sample: String,
    /// The frame's index.
    pub index: usize,
}

/// What each frame costs to draw, in seconds, by sample, in index order.
pub type Costs = BTreeMap<String, Vec<f64>>;

/// The cost of a frame whose cost is not known, or not a positive number:
/// far above any frame's, so it is taken only for functions no other
/// frame ran.
const UNKNOWN_COST: f64 = 1e12;

/// The least cost a frame is weighed at, so a frame recorded as free still
/// has a ratio.
const LEAST_COST: f64 = 1e-6;

/// The cost of `frame` in `costs`, as [`pick`] weighs it.
pub fn cost_of(costs: &Costs, frame: &FrameRef) -> f64 {
    match costs.get(&frame.sample).and_then(|c| c.get(frame.index)) {
        Some(cost) if cost.is_finite() && *cost >= 0.0 => cost.max(LEAST_COST),
        _ => UNKNOWN_COST,
    }
}

/// A frame in the queue: what it covered when last weighed, per second.
struct Weighed {
    /// New functions per second, when last weighed.
    ratio: f64,
    /// Its cost.
    cost: f64,
    /// Its place in the frame list, sorted by sample and index.
    at: usize,
}

impl Weighed {
    /// The order of the queue: the highest ratio, then the cheapest, then
    /// the first.
    fn rank(&self, other: &Weighed) -> Ordering {
        (self.ratio.total_cmp(&other.ratio))
            .then_with(|| other.cost.total_cmp(&self.cost))
            .then_with(|| other.at.cmp(&self.at))
    }
}

impl PartialEq for Weighed {
    fn eq(&self, other: &Weighed) -> bool {
        self.rank(other) == Ordering::Equal
    }
}

impl Eq for Weighed {}

impl PartialOrd for Weighed {
    fn partial_cmp(&self, other: &Weighed) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Weighed {
    fn cmp(&self, other: &Weighed) -> Ordering {
        self.rank(other)
    }
}

/// The cover set of `coverage` (each sample's frames, in index order)
/// weighed by `costs`: frames that together ran every function any frame
/// ran, in the order they were picked, each adding at least one.
pub fn pick(coverage: &BTreeMap<String, Vec<FrameCoverage>>, costs: &Costs) -> Vec<FrameRef> {
    let frames: Vec<(FrameRef, Vec<usize>)> = (coverage.iter())
        .flat_map(|(sample, frames)| {
            frames.iter().map(move |frame| {
                let functions = (frame.executed().0.iter())
                    .filter_map(|(id, _)| usize::try_from(id.0).ok())
                    .collect();
                let at = FrameRef {
                    sample: sample.clone(),
                    index: frame.index,
                };
                (at, functions)
            })
        })
        .collect();
    let most = (frames.iter().flat_map(|(_, f)| f.iter().copied())).max();
    let mut covered = vec![false; most.map_or(0, |most| most + 1)];
    let mut queue: BinaryHeap<Weighed> = (frames.iter().enumerate())
        .filter(|(_, (_, functions))| !functions.is_empty())
        .map(|(at, (frame, functions))| {
            let cost = cost_of(costs, frame);
            Weighed {
                ratio: functions.len() as f64 / cost,
                cost,
                at,
            }
        })
        .collect();
    let mut picked = Vec::new();
    while let Some(top) = queue.pop() {
        let (frame, functions) = &frames[top.at];
        let gain = functions.iter().filter(|id| !covered[**id]).count();
        if gain == 0 {
            continue;
        }
        let now = Weighed {
            ratio: gain as f64 / top.cost,
            ..top
        };
        if queue.peek().is_some_and(|next| *next > now) {
            queue.push(now);
            continue;
        }
        for id in functions {
            covered[*id] = true;
        }
        picked.push(frame.clone());
    }
    picked
}

#[cfg(test)]
#[path = "../../tests/unit/mutate/cover_set.rs"]
mod tests;
