//! The order of a first-difference run (design §4 P6): the frames likeliest
//! to show a difference, per second they cost, first. Order changes when
//! the answer comes, never what it is: the frame that ends such a run is
//! always one whose hashes differ.
//!
//! - **Class.** A frame whose lists or sample differ from the base record's
//!   is drawn first: its pixels are the likeliest to differ, as the
//!   candidate already builds it otherwise. Then the frames that run
//!   changed functions, then those every change reaches, then the audit's.
//! - **Within a class**, by [`priority`]: exposure, times one plus the
//!   frame's past catches, over its cost.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::profile::table::{Executed, FnId};

/// What makes a frame drawn, in the order a first-difference run draws
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// Its lists differ from the base record's.
    Identity,
    /// Its sample's entry, replay, frames or times differ.
    Sample,
    /// It runs a changed function.
    Code,
    /// The change reaches every frame.
    Global,
    /// An audit frame: unaffected, drawn to check the selection.
    Audit,
}

/// The least cost a frame is taken to have, in seconds, so a frame with no
/// recorded time does not divide by zero.
pub const LEAST_COST_S: f64 = 1e-3;

/// How much of the change `executed` ran: the sum, over the changed
/// functions it ran, of the log2 bucket of each one's highest counter.
pub fn exposure(executed: &Executed, changed: &BTreeSet<FnId>) -> f64 {
    (executed.0.iter())
        .filter(|(id, _)| changed.contains(id))
        .map(|&(_, bucket)| f64::from(bucket))
        .sum()
}

/// The evidence per second a frame is expected to give: its `exposure`
/// times one plus its past `catches`, over its `cost_s`.
pub fn priority(exposure: f64, catches: u32, cost_s: f64) -> f64 {
    exposure * (1.0 + f64::from(catches)) / cost_s.max(LEAST_COST_S)
}

#[cfg(test)]
#[path = "../../tests/unit/plan/order.rs"]
mod tests;
