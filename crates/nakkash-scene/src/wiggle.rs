//! The wiggly selector: each part's choice wanders between a least and a
//! most over time, on a seeded smooth noise, so a frame shows the same
//! choice in every render.
//!
//! The noise runs over a plane: time across it, in wiggles, and the parts
//! down it, each `1 − correlation` from the one before. At a correlation
//! of 1 every part reads the same point and they wander together; at 0
//! each reads its own lattice row and wanders on its own; between, a part
//! wanders like its neighbours. The phases move where on the plane the
//! parts read: the time phase along time, the space phase across the
//! parts, each 360 degrees to one lattice step.

use nakkash_format::item::props;

use crate::random;
use crate::state::ItemState;

/// Which noise lanes a part's choices across and down read, by the
/// selector's `lock`: their own each, or the across one both.
const LOCKS: [(&str, [u64; 2]); 2] = [("apart", [0, 1]), ("together", [0, 0])];

/// How much the wiggly `selector` chooses part `part`, across and down, at
/// `time` seconds of its layer's own time.
pub(crate) fn choice(selector: &ItemState, part: usize, time: f64) -> [f64; 2] {
    let number = |prop| selector.number(prop);
    let along = time * number(props::WIGGLY_WIGGLES) + number(props::WIGGLY_TIME_PHASE) / 360.0;
    #[expect(
        clippy::cast_precision_loss,
        reason = "part counts fit a double exactly"
    )]
    let across = part as f64 * (1.0 - number(props::WIGGLY_CORRELATION))
        + number(props::WIGGLY_SPACE_PHASE) / 360.0;
    let (min, max) = (number(props::WIGGLY_MIN), number(props::WIGGLY_MAX));
    let seed = number(props::WIGGLY_SEED).to_bits();
    let lock = selector.setting("lock");
    let (_, lanes) = LOCKS
        .iter()
        .find(|(name, _)| *name == lock)
        .expect("every lock has its lanes");
    lanes.map(|lane| {
        let wander = random::noise(seed, lane, along, across);
        min + (max - min) * (wander + 1.0) / 2.0
    })
}

#[cfg(test)]
#[path = "../tests/unit/wiggle.rs"]
mod tests;
