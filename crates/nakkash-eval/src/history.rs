//! What drawing a base record's frames cost, by sample (`R/history.json`,
//! `nakkash.History.1`): the peak resident memory per thread count, each
//! frame's core-seconds per thread count and whether the sample reached its
//! memory budget. A selective run plans its jobs and limits from it (Plan
//! B Task 17).
//!
//! `cover` seeds it from its frame jobs, one process per frame, each
//! reporting its own cost (`frames --record`). Those processes run an
//! instrumented build, whose times are longer than a plain build's
//! ([`History::instrumented`]).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::{Deserialize, Serialize};

use crate::cover::store::write_whole;

/// The file a record's history is in.
pub const HISTORY: &str = "history.json";

/// The form of a history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HistorySchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.History.1")]
    V1,
}

/// What a base record's frames cost to draw, by sample.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// The history's form.
    pub schema: HistorySchema,
    /// Whether its costs were measured on a build with coverage counters,
    /// which runs slower than a plain one.
    pub instrumented: bool,
    /// Each sample's costs, by id.
    pub samples: BTreeMap<String, SampleHistory>,
}

/// What one sample's frames cost.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SampleHistory {
    /// The most memory a process drawing one of its frames held resident,
    /// in MiB, by thread count, at the default budget.
    pub peak_rss_mib: BTreeMap<usize, u64>,
    /// Each frame's core-seconds (user and system), by thread count, in
    /// index order, at the default budget.
    pub frame_core_s: BTreeMap<usize, Vec<f64>>,
    /// Whether a frame reached the default memory budget.
    pub budget_hit: bool,
    /// Left empty: a run counts catches in a file of its own, outside the
    /// record ([`crate::plan::history::Catches`]), and never writes here.
    pub catches: BTreeMap<usize, u32>,
}

/// The accepted form of a history.
const EXPECTED: &str = r#"a history written by `nakkash-eval cover`: {"schema":"nakkash.History.1","instrumented":true,"samples":{"m001":{"peak_rss_mib":{"1":512},"frame_core_s":{"1":[0.4]},"budget_hit":false,"catches":{}}}}"#;

impl History {
    /// Writes this history as `history.json` in `dir`, whole.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be written.
    pub fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join(HISTORY);
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Diagnostic::invalid_file(&path, format!("cannot write it: {e}")))?;
        bytes.push(b'\n');
        write_whole(&path, &bytes)
    }

    /// Reads the history in `dir`.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be read; an invalid one, with its
    /// path, when it is not a history of this form.
    pub fn read(dir: &Path) -> Result<History> {
        let path = dir.join(HISTORY);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        serde_json::from_slice(&bytes).map_err(|e| {
            Diagnostic::new(Kind::Invalid, e.to_string())
                .at(Place::other(path.display().to_string()))
                .expected(EXPECTED)
        })
    }
}
