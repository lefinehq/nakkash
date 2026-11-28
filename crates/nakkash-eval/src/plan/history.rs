//! What a plan reads from a base record's history (`R/history.json`,
//! [`History`]), and what a run adds to it.
//!
//! - **Memory.** A job is admitted at its sample's peak resident memory at
//!   the job's thread count, else at the highest peak recorded at any
//!   count, else at the default budget for its threads. A sample that hit
//!   its budget is drawn with more ([`super::Policy::big_mem_mib`]).
//! - **Catches.** A frame that showed a difference before is drawn earlier
//!   by a first-difference run ([`super::order`]); a run that finds one
//!   counts it here ([`History::caught`]).
//! - **Times.** The history's core-seconds were measured on a build with
//!   coverage counters, slower by an amount no run measures, so a plan
//!   costs frames by the base record's own draw times instead
//!   ([`frame_s`]): measured on the plain build that made the record.

use nakkash_engine::record::FrameRecord;
use nakkash_format::Result;
use std::path::Path;

use super::FrameRef;
use crate::history::History;

/// A frame's recorded cost, in seconds: the base record's draw, coverage
/// and shown-mask times, measured at the record's thread count.
pub fn frame_s(frame: &FrameRecord) -> f64 {
    (frame.ms.draw + frame.ms.coverage + frame.ms.shown) / 1000.0
}

impl History {
    /// The memory a process drawing frames of `sample` at `threads` is
    /// predicted to peak at, in MiB.
    pub fn peak_mib(&self, sample: &str, threads: usize) -> u64 {
        let recorded = self.samples.get(sample).and_then(|s| {
            (s.peak_rss_mib.get(&threads).copied())
                .or_else(|| s.peak_rss_mib.values().max().copied())
        });
        recorded.unwrap_or_else(|| nakkash_machine::default_budget(threads) / nakkash_machine::MIB)
    }

    /// Whether a frame of `sample` reached the default memory budget.
    pub fn budget_hit(&self, sample: &str) -> bool {
        self.samples.get(sample).is_some_and(|s| s.budget_hit)
    }

    /// How many times `frame` caught a change before.
    pub fn catches(&self, frame: &FrameRef) -> u32 {
        (self.samples.get(&frame.sample))
            .and_then(|s| s.catches.get(&frame.index).copied())
            .unwrap_or(0)
    }

    /// Counts a change `frame` caught.
    pub fn caught(&mut self, frame: &FrameRef) {
        let sample = self.samples.entry(frame.sample.clone()).or_default();
        let catches = sample.catches.entry(frame.index).or_default();
        *catches = catches.saturating_add(1);
    }
}

/// Counts a change `frame` caught in the history of the record in `dir`,
/// written whole; a record without a history gains one holding only it.
///
/// # Errors
/// As [`History::read`] for a history that is not of this form, and
/// [`History::write`].
pub fn record_catch(dir: &Path, frame: &FrameRef) -> Result<()> {
    let mut history = match dir.join(crate::history::HISTORY).exists() {
        true => History::read(dir)?,
        false => History::default(),
    };
    history.caught(frame);
    history.write(dir)
}

#[cfg(test)]
#[path = "../../tests/unit/plan/history.rs"]
mod tests;
