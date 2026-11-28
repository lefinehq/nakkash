//! The audit (design §4 P4, Review Focus 5): frames the selection calls
//! unaffected, drawn anyway and held to the base record bit for bit. A
//! mismatch is a selection that missed a frame, never a candidate's fault.
//!
//! It takes `max(min, ceil(rate · n))` of the `n` unaffected frames, all
//! of them when there are fewer. Which ones is a SipHash order keyed by a
//! seed ([`pick`]); the seed comes from the operating system ([`seed`]) and
//! is written into the run's report, so a pick can be made again from it
//! and no candidate can know it beforehand.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use nakkash_hash::ContentHasher;

use super::FrameRef;

/// The tag of the hash that orders the unaffected frames.
const ORDER: &str = "nakkash-eval audit order";

/// The share of the unaffected frames an audit draws by default: 1 %.
pub const RATE: f64 = 0.01;

/// The fewest frames an audit draws by default, unless there are fewer.
pub const MIN: usize = 3;

/// A seed from the operating system's randomness, as the standard
/// library's hash maps seed themselves: no new dependency, and nothing a
/// candidate can read before the run.
pub fn seed() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// How many of `n` unaffected frames an audit draws: `max(min, ceil(rate ·
/// n))`, at most `n`.
pub fn count(n: usize, rate: f64, min: usize) -> usize {
    // The product of a count and a share below one fits a usize, and a
    // share outside [0, 1] is refused where it is read.
    let share = (rate * n as f64).ceil() as usize;
    min.max(share).min(n)
}

/// The place of `frame` in the order `seed` keys.
fn key(seed: u64, frame: &FrameRef) -> u128 {
    ContentHasher::new(ORDER)
        .u64(seed)
        .u64(frame.sample.len() as u64)
        .bytes(frame.sample.as_bytes())
        .u64(frame.index as u64)
        .finish()
}

/// The audit frames among `unaffected`: the first [`count`] of them in the
/// order keyed by `seed`, returned in sample and index order. The same
/// frames and seed always give the same pick.
pub fn pick(unaffected: &[FrameRef], rate: f64, min: usize, seed: u64) -> Vec<FrameRef> {
    let mut keyed: Vec<(u128, &FrameRef)> = unaffected.iter().map(|f| (key(seed, f), f)).collect();
    keyed.sort();
    let mut picked: Vec<FrameRef> = (keyed.into_iter())
        .take(count(unaffected.len(), rate, min))
        .map(|(_, frame)| frame.clone())
        .collect();
    picked.sort();
    picked
}

#[cfg(test)]
#[path = "../../tests/unit/plan/audit.rs"]
mod tests;
