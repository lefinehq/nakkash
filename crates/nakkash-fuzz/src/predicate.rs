//! What a reduction keeps true, and what one test of it answers.
//!
//! A [`Predicate`] is asked about a candidate: a scene the format accepts
//! and the frames to look at. It answers with a [`Verdict`]: it holds, with
//! the [`Signature`] of what it saw, or it does not. A reduction keeps a
//! candidate only when the predicate holds *with the signature it saw on
//! the input*: a different panic, a finding on another rule, is another
//! bug, and a reduction that followed it would lose the one it was given.
//!
//! [`Spec`] is a predicate as a case file writes it; what tests each one is
//! the probe's (D103).

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::exec::Limit;

/// A candidate: a scene the format accepts, and the frames to look at.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// The scene, as written.
    pub scene: &'a Value,
    /// The frames the predicate looks at, ascending.
    pub frames: &'a [u32],
}

/// What a predicate saw, as words a later test must see again: a panic's
/// location and message, a rule and a layer, a relation's name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Signature(pub String);

impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a test of a candidate answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The predicate holds, having seen this.
    Holds(Signature),
    /// It does not hold.
    Fails,
    /// The candidate could not be judged: a probe that ran past its limits
    /// when the predicate is not about limits, for one.
    Unresolved(String),
}

/// What a reduction keeps true.
pub trait Predicate {
    /// Tests `candidate`.
    fn test(&mut self, candidate: Candidate<'_>) -> Verdict;
}

/// Any closure from a candidate to a verdict is a predicate, as tests and
/// callers with a predicate of their own write one.
impl<F: FnMut(Candidate<'_>) -> Verdict> Predicate for F {
    fn test(&mut self, candidate: Candidate<'_>) -> Verdict {
        self(candidate)
    }
}

/// A predicate as a case file writes it (`nakkash.Case.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Spec {
    /// A probe panics, is stopped by a signal, or exits with a code no
    /// diagnostic gives.
    Crash,
    /// The check reports a finding of `rule`, on `layer` when one is given,
    /// over one of the case's frames, and, with a witness, the frames
    /// contradict it there.
    Finding {
        /// The rule's short name, as the check prints it: `offscreen`.
        rule: String,
        /// The layer's address, as the check prints it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
        /// What the frames must show against the finding, for a finding the
        /// check gets wrong; without one a reduction may reach a scene the
        /// finding is right about.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        witness: Option<Witness>,
    },
    /// A metamorphic relation is violated.
    Relation {
        /// The relation's name.
        name: String,
    },
    /// The frames' digests differ between thread counts.
    Threads {
        /// The thread counts compared.
        counts: Vec<usize>,
    },
    /// What two nakkash binaries print differs: the frames' digests, or the
    /// check.
    Builds {
        /// The binary that was right.
        old: PathBuf,
        /// The binary that differs.
        new: PathBuf,
        /// What is compared.
        #[serde(default)]
        compare: Compare,
    },
    /// A probe that checks the scene and draws its frames, in a child, is
    /// stopped by `limit`: its wall time or its resident memory, as the
    /// runner bounds it. What a probe a limit stopped is reduced by.
    Limit {
        /// The limit that must stop it.
        limit: Limit,
        /// The budget the probe draws within (`--mem-mib`), when given.
        #[serde(
            default,
            rename = "budget-mib",
            skip_serializing_if = "Option::is_none"
        )]
        budget_mib: Option<u64>,
    },
    /// A region of a frame differs from a stored frame nakkash drew.
    Region {
        /// The stored frame, a PNG file.
        frame: PathBuf,
        /// The region: left, top, width and height in px.
        rect: [u32; 4],
        /// The largest channel difference allowed, in 8-bit levels.
        max: u8,
    },
}

/// What two builds' outputs a `builds` predicate compares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum Compare {
    /// `render --digest` of the frames.
    #[default]
    Digests,
    /// `check`, its lines and exit code.
    Check,
}

/// What the frames show against a finding, at the first of the case's
/// frames it holds over: what makes it a finding the check gets wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Witness {
    /// The layer shows nowhere: hiding it changes no pixel.
    Unseen,
    /// The layer and `other` both show, and no pixel shows both: hiding
    /// either changes pixels the other's hiding does not.
    Apart {
        /// The other layer's address.
        other: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/predicate.rs"]
mod tests;
