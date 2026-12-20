//! What a plan reads from a base record's history (`R/history.json`,
//! [`History`]), and what a run adds to it.
//!
//! - **Memory.** A job is admitted at its sample's peak resident memory at
//!   the job's thread count, else at the highest peak recorded at any
//!   count, else at the default budget for its threads. A sample that hit
//!   its budget is drawn with more ([`super::Policy::big_mem_mib`]).
//! - **Catches.** A frame that showed a difference before is drawn earlier
//!   by a first-difference run ([`super::order`]). Catches are kept in a
//!   file of their own outside the base record ([`Catches`]): a run never
//!   writes into the record it judges by.
//! - **Times.** The history's core-seconds were measured on a build with
//!   coverage counters, slower by an amount no run measures, so a plan
//!   costs frames by the base record's own draw times instead
//!   ([`frame_s`]): measured on the plain build that made the record.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nakkash_engine::record::FrameRecord;
use nakkash_format::{Diagnostic, Result};
use serde::{Deserialize, Serialize};

use super::FrameRef;
use crate::cover::store::write_whole;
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
}

/// The form of a catches file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CatchesSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.Catches.1")]
    V1,
}

/// The frames that caught a change, and how many times
/// (`nakkash.Catches.1`): a run writes its own catch into its folder, and
/// adds it, at best, to a file kept outside the base record, which later
/// runs read for their order. The base record is never written.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catches {
    /// The file's form.
    pub schema: CatchesSchema,
    /// Each sample's frames that caught a change, by index, with how many
    /// times.
    pub frames: BTreeMap<String, BTreeMap<usize, u32>>,
}

/// The accepted form of a catches file.
const CATCHES: &str =
    r#"frames that caught changes: {"schema":"nakkash.Catches.1","frames":{"m001":{"3":2}}}"#;

impl Catches {
    /// How many times `frame` caught a change.
    pub fn count(&self, frame: &FrameRef) -> u32 {
        (self.frames.get(&frame.sample))
            .and_then(|s| s.get(&frame.index).copied())
            .unwrap_or(0)
    }

    /// Counts a change `frame` caught.
    pub fn add(&mut self, frame: &FrameRef) {
        let sample = self.frames.entry(frame.sample.clone()).or_default();
        let count = sample.entry(frame.index).or_default();
        *count = count.saturating_add(1);
    }

    /// The catches in the file at `path`; none caught when it is absent.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be read; an invalid one, with its
    /// path, when it is not a catches file of this form.
    pub fn read(path: &Path) -> Result<Catches> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Catches::default()),
            Err(e) => return Err(Diagnostic::io("read", path, &e)),
        };
        serde_json::from_slice(&bytes)
            .map_err(|e| Diagnostic::invalid_file(path, e.to_string()).expected(CATCHES))
    }

    /// Writes these catches as the file at `path`, whole.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be written.
    pub fn write(&self, path: &Path) -> Result<()> {
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Diagnostic::invalid_file(path, format!("cannot write it: {e}")))?;
        bytes.push(b'\n');
        write_whole(path, &bytes)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/plan/history.rs"]
mod tests;
