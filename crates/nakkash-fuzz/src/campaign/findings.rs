//! What a run found, filed and deduplicated ([D103]).
//!
//! A violation is first counted by its signature as the probe saw it,
//! which names what it violated: a crash by its panic's file and message,
//! numbers hidden, or its signal; a relation by its name; a limit by which
//! limit stopped the probe. The first few of each are reduced, and the reduced
//! case is filed under `findings/<slug>/` (`case.json` and `scene.json`, a
//! case a test replays, and `finding.json`), keyed by its signature and
//! the kinds of the nodes the reduced scene still holds, so two bugs that
//! share a relation but not a cause are told apart. Every later case with
//! the same key is counted against the first. A violation no predicate can
//! hold, such as a probe a limit stopped, is filed unreduced: its scene
//! and `finding.json`.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::case::{self, Case, Schema, Status};
use crate::generate::Tally;
use crate::oracle::hide_numbers;
use crate::predicate::Spec;
use crate::probe::digest;
use crate::reduce::Reduced;
use crate::tree;

/// What a finding violated.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, strum::Display,
)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum Violated {
    /// A probe panicked, was stopped by a signal, or exited with a code no
    /// diagnostic gives.
    Crash,
    /// A probe ran past its wall time or memory limit.
    Limit,
    /// A metamorphic relation.
    Relation,
    /// The format's tables: the generator drew a key validation refused.
    Table,
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// What it violated.
    pub violated: Violated,
    /// Its signature, as the predicate signs it.
    pub signature: String,
    /// The kinds of the nodes its reduced scene holds; none when it was
    /// not reduced.
    pub nodes: Vec<String>,
    /// Its folder, under the run's `findings/`; none for a table refusal.
    pub folder: Option<String>,
    /// The case it was first seen in.
    pub first: u64,
    /// How many cases were counted against it.
    pub cases: u64,
    /// Whether its scene was reduced.
    pub reduced: bool,
    /// What it shows, or why it was not reduced.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// How one signature was seen, before any reduction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// The cases that showed it.
    pub cases: u64,
    /// The reductions started for it.
    pub reductions: u32,
}

/// What a violation is filed with.
#[derive(Debug)]
pub enum Filed<'a> {
    /// A reduced case, with the predicate it keeps.
    Reduced {
        /// The predicate.
        spec: Spec,
        /// The reduction.
        reduced: &'a Reduced,
    },
    /// A scene no reduction was made of.
    Unreduced {
        /// Its signature.
        signature: &'a str,
        /// Its scene.
        scene: &'a Value,
        /// Why it was not reduced.
        note: String,
    },
}

/// The finding file in a finding's folder.
pub const FINDING: &str = "finding.json";

/// The findings of a run.
#[derive(Debug, Clone)]
pub struct Findings {
    /// The folder findings are filed under.
    dir: PathBuf,
    /// Each finding, by its key.
    found: BTreeMap<String, Finding>,
    /// Each signature as first seen.
    seen: BTreeMap<String, Seen>,
}

impl Findings {
    /// No findings yet, filed under `dir`.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder cannot be made.
    pub fn new(dir: PathBuf) -> Result<Findings> {
        fs::create_dir_all(&dir).map_err(|e| Diagnostic::io("create", &dir, &e))?;
        Ok(Findings {
            dir,
            found: BTreeMap::new(),
            seen: BTreeMap::new(),
        })
    }

    /// Counts a case that showed `signature`, and whether it is to be
    /// reduced: while fewer than `cap` reductions were started for the
    /// signature, one more is. A signature names what it violated
    /// (`relation quality`, `panic …`, `signal 11`, `stopped by …`).
    pub fn saw(&mut self, signature: &str, cap: u32) -> bool {
        let seen = self.seen.entry(signature.to_owned()).or_default();
        seen.cases += 1;
        let reduce = seen.reductions < cap;
        seen.reductions += u32::from(reduce);
        reduce
    }

    /// Files what case `case` violated, or counts it against the finding
    /// of the same key; the key.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder or its files cannot be written;
    /// the format's when a reduced scene is not a scene.
    pub fn file(&mut self, violated: Violated, case: u64, filed: Filed<'_>) -> Result<String> {
        let (signature, nodes) = match &filed {
            Filed::Reduced { reduced, .. } => {
                (reduced.signature.0.clone(), node_kinds(&reduced.scene))
            }
            Filed::Unreduced { signature, .. } => ((*signature).to_owned(), Vec::new()),
        };
        let key = format!("{signature} [{}]", nodes.join(","));
        if let Some(finding) = self.found.get_mut(&key) {
            finding.cases += 1;
            return Ok(key);
        }
        let folder = slug(&signature, &key);
        let dir = self.dir.join(&folder);
        let mut finding = Finding {
            violated,
            signature,
            reduced: matches!(filed, Filed::Reduced { .. }),
            nodes,
            folder: Some(folder),
            first: case,
            cases: 1,
            note: String::new(),
        };
        match filed {
            Filed::Reduced { spec, reduced } => {
                finding.note = format!("found by the fuzz loop in case {case}");
                let case = Case {
                    schema: Schema::V1,
                    status: Status::Open,
                    predicate: spec,
                    frames: reduced.frames.clone(),
                    signature: reduced.signature.clone(),
                    note: finding.note.clone(),
                    reduction: Some(reduced.stats.clone()),
                };
                case::write(&dir, &case, &reduced.scene)?;
            }
            Filed::Unreduced { scene, note, .. } => {
                finding.note = note;
                fs::create_dir_all(&dir).map_err(|e| Diagnostic::io("create", &dir, &e))?;
                case::write_scene(&dir.join(case::SCENE), scene)?;
            }
        }
        let text = serde_json::to_string_pretty(&finding)
            .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
        let path = dir.join(FINDING);
        fs::write(&path, text + "\n").map_err(|e| Diagnostic::io("write", &path, &e))?;
        self.found.insert(key.clone(), finding);
        Ok(key)
    }

    /// Every finding, by key.
    pub fn found(&self) -> &BTreeMap<String, Finding> {
        &self.found
    }

    /// Every signature as first seen.
    pub fn seen(&self) -> &BTreeMap<String, Seen> {
        &self.seen
    }
}

/// The kinds of the nodes `scene` holds, each once, in name order.
pub fn node_kinds(scene: &Value) -> Vec<String> {
    let kinds: BTreeSet<&str> = tree::nodes(scene).iter().map(|n| n.kind.name()).collect();
    kinds.into_iter().map(str::to_owned).collect()
}

/// The table refusals of `tally`, as findings: each key the validation
/// refused, signed by its first refusal, numbers hidden.
pub fn table_findings(tally: &Tally) -> Vec<Finding> {
    tally
        .refused
        .iter()
        .map(|(key, refusal)| Finding {
            violated: Violated::Table,
            signature: format!("{key}: {}", hide_numbers(&refusal.message)),
            nodes: Vec::new(),
            folder: None,
            first: 0,
            cases: refusal.count,
            reduced: false,
            note: String::new(),
        })
        .collect()
}

/// The longest a folder's name is before its hash.
const SLUG: usize = 48;

/// A folder name for a finding: its signature in lower-case letters,
/// digits and dashes, cut short, then the first eight hex digits of the
/// key's digest, so two keys never share a folder.
fn slug(signature: &str, key: &str) -> String {
    let words = signature.to_lowercase();
    let mut name = String::new();
    for c in words.chars() {
        match (c.is_ascii_alphanumeric(), name.ends_with('-')) {
            (true, _) => name.push(c),
            (false, false) => name.push('-'),
            (false, true) => {}
        }
    }
    let name: String = name.trim_matches('-').chars().take(SLUG).collect();
    let hash = digest(key.as_bytes());
    let hex: String = hash.trim_start_matches("sha256:").chars().take(8).collect();
    format!("{}-{hex}", name.trim_end_matches('-'))
}

#[cfg(test)]
#[path = "../../tests/unit/campaign/findings.rs"]
mod tests;
