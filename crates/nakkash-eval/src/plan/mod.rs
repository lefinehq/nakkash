//! The selective plan (design §4 P5–P6, Plan B Task 17): the frames a run
//! draws, grouped into jobs of the candidate's `frames`, and their order.
//!
//! - **Frames.** The affected frames, each with its class
//!   ([`order::Class`]) and recorded cost, and the audit's
//!   ([`audit::pick`]).
//! - **Jobs** ([`jobs`]). A frame costing more than `heavy_cost_s` is a job
//!   alone, drawn on `heavy_threads`. The lighter frames of a sample are
//!   grouped in index order into jobs of at least `quantum_s`, so a sample
//!   is opened fewer times; audit frames are never grouped with affected
//!   ones. A check pass draws every job on exactly its own thread count
//!   ([`Policy::fixed_threads`]). A sample that reached its memory budget
//!   before is drawn with `big_mem_mib`, and admitted for it
//!   ([`history`]).
//! - **Order.** Longest first for a ledger, or, for a first difference, by
//!   class then evidence per second ([`order::priority`]), the audit last.

pub mod audit;
pub mod history;
pub mod order;

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use self::order::Class;
use crate::history::History;

/// One frame of a sample, by the sample's id and its index among the
/// sample's compared frames.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRef {
    /// The sample's id.
    pub sample: String,
    /// The frame's index.
    pub index: usize,
}

/// A frame the run draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Which frame.
    pub frame: FrameRef,
    /// Why it is drawn.
    pub class: Class,
    /// Its recorded cost, in seconds; none for a frame the base record
    /// does not hold.
    pub cost_s: Option<f64>,
    /// Its evidence per second ([`order::priority`]); 0 outside a
    /// first-difference run.
    pub priority: f64,
}

/// The order jobs run in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Order {
    /// Longest first: the run ends soonest (a ledger).
    Longest,
    /// By class, then evidence per second: the first difference comes
    /// soonest (design §4 P6).
    Evidence,
}

/// How a run's frames become jobs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// The most jobs at once.
    pub slots: usize,
    /// The threads a job draws on.
    pub threads: usize,
    /// The threads a heavy frame's job draws on.
    pub heavy_threads: usize,
    /// A frame costing more than this, in recorded seconds, is a job alone.
    pub heavy_cost_s: f64,
    /// Lighter frames of a sample are grouped into jobs of at least this
    /// many recorded seconds.
    pub quantum_s: f64,
    /// The most the running jobs' predicted peaks may sum to, in MiB.
    pub mem_cap_mib: u64,
    /// The budget, in MiB, of a sample that reached its default budget.
    pub big_mem_mib: u64,
    /// Every job, heavy ones too, at exactly this many threads: a check
    /// pass at that count.
    pub fixed_threads: Option<usize>,
    /// The order the jobs run in.
    pub order: Order,
}

/// One job of the plan: frames of one sample, drawn by one process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedJob {
    /// Unique in a pass: the sample and the job's first frame.
    pub id: String,
    /// The sample.
    pub sample: String,
    /// Its frames, in index order.
    pub frames: Vec<usize>,
    /// The threads it draws on.
    pub threads: usize,
    /// Its memory budget, in MiB, when not the default.
    pub mem_mib: Option<u64>,
    /// The sum of its frames' recorded costs, in seconds; none when one of
    /// them has none.
    pub recorded_s: Option<f64>,
    /// The memory it is admitted at, in MiB.
    pub peak_mib: u64,
    /// Its frames' class: the job draws frames of one.
    pub class: Class,
    /// Its evidence per second: its frames' summed evidence over their
    /// summed cost.
    pub priority: f64,
}

impl PlannedJob {
    /// Its cost for ordering, in seconds: unknown costs count as nothing.
    pub fn cost_s(&self) -> f64 {
        self.recorded_s.unwrap_or(0.0)
    }
}

/// A group of frames being made into a job.
#[derive(Default)]
struct Group {
    frames: Vec<usize>,
    cost_s: Option<f64>,
    evidence: f64,
}

impl Group {
    /// Adds `frame`.
    fn add(&mut self, frame: &Frame) {
        let cost = frame.cost_s.unwrap_or(0.0);
        self.cost_s = match (self.frames.is_empty(), self.cost_s, frame.cost_s) {
            (true, _, now) => now,
            (false, Some(sum), Some(now)) => Some(sum + now),
            _ => None,
        };
        self.evidence += frame.priority * cost.max(order::LEAST_COST_S);
        self.frames.push(frame.frame.index);
    }

    /// Its frames' summed cost, unknown costs counted as nothing.
    fn sum_s(&self) -> f64 {
        self.cost_s.unwrap_or(0.0)
    }
}

/// The jobs that draw `frames`, as `policy` groups and orders them, each
/// admitted at the peak `history` predicts.
pub fn jobs(frames: &[Frame], history: &History, policy: &Policy) -> Vec<PlannedJob> {
    let mut by_sample: BTreeMap<(&str, Class), Vec<&Frame>> = BTreeMap::new();
    for frame in frames {
        let key = (frame.frame.sample.as_str(), frame.class);
        by_sample.entry(key).or_default().push(frame);
    }
    let mut jobs = Vec::new();
    for ((sample, class), mut frames) in by_sample {
        frames.sort_by_key(|f| f.frame.index);
        let mut group = Group::default();
        for frame in frames {
            if frame.cost_s.is_some_and(|cost| cost > policy.heavy_cost_s) {
                let mut alone = Group::default();
                alone.add(frame);
                jobs.push(job(
                    sample,
                    class,
                    &alone,
                    policy.heavy_threads,
                    history,
                    policy,
                ));
                continue;
            }
            group.add(frame);
            if group.sum_s() >= policy.quantum_s {
                let full = std::mem::take(&mut group);
                jobs.push(job(sample, class, &full, policy.threads, history, policy));
            }
        }
        if !group.frames.is_empty() {
            jobs.push(job(sample, class, &group, policy.threads, history, policy));
        }
    }
    match policy.order {
        Order::Longest => {
            jobs.sort_by(|a, b| (b.cost_s().total_cmp(&a.cost_s())).then_with(|| a.id.cmp(&b.id)))
        }
        Order::Evidence => jobs.sort_by(by_evidence),
    }
    jobs
}

/// A first-difference run's order: class, then evidence per second, then
/// the cheaper job, then the id.
fn by_evidence(a: &PlannedJob, b: &PlannedJob) -> Ordering {
    (a.class.cmp(&b.class))
        .then_with(|| b.priority.total_cmp(&a.priority))
        .then_with(|| a.cost_s().total_cmp(&b.cost_s()))
        .then_with(|| a.id.cmp(&b.id))
}

/// The job drawing `group` of `sample` at `threads`, or at the policy's
/// fixed count.
fn job(
    sample: &str,
    class: Class,
    group: &Group,
    threads: usize,
    history: &History,
    policy: &Policy,
) -> PlannedJob {
    let threads = policy.fixed_threads.unwrap_or(threads).max(1);
    let big = history.budget_hit(sample);
    let mem_mib = big.then_some(policy.big_mem_mib);
    let peak_mib = match mem_mib {
        Some(mib) => mib,
        None => history.peak_mib(sample, threads),
    };
    let first = group.frames.first().copied().unwrap_or(0);
    PlannedJob {
        id: format!("{sample}/{first:05}"),
        sample: sample.to_owned(),
        frames: group.frames.clone(),
        threads,
        mem_mib,
        recorded_s: group.cost_s,
        peak_mib,
        class,
        priority: group.evidence / group.sum_s().max(order::LEAST_COST_S),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/plan/mod.rs"]
mod tests;
