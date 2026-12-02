//! Repeater: the copies of what lies above it in its group.
//!
//! Copy `k` of a repeater stands `t = k + offset` steps along: moved by `t`
//! times `position`, turned by `t` times `rotate` and scaled by `scale` to
//! the power `t`, both about `anchor`. The steps do not compound: a copy's
//! move is not turned or scaled by the copies before it. Its opacity runs
//! from `start-opacity` towards `end-opacity` in equal steps of a
//! `copies`-th of the way, so the last copy stops one step short of
//! `end-opacity`. A fractional count draws one more copy, faded by the
//! fraction.
//!
//! With a `stagger`, each copy shows what is above the repeater as it was
//! its delay earlier: its turns, in the copies' `order`, times `stagger`
//! frames ([D108]). The repeater's own values are read at the moment its
//! group is at; only what it copies waits. A copy whose moment lies before
//! the first key of a track, or after its last, holds that key's value,
//! as every track does.
//!
//! [D108]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d108-a-repeaters-copies-may-take-turns-in-time

use kurbo::{Affine, Vec2};
use nakkash_format::item::props;

use crate::animate;
use crate::state::ItemState;

/// One copy a repeater draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Copy {
    /// Its number, 0 for the first.
    pub index: usize,
    /// From the copy's space into its group's.
    pub transform: Affine,
    /// The opacity its paints take.
    pub opacity: f64,
    /// How many frames earlier it shows what is above the repeater; 0
    /// without a stagger, negative for a copy that runs ahead.
    pub delay: f64,
}

/// The copies the repeater `item` draws, top first: the first copy on top
/// with its `composite` `below`, the last with `above`.
pub(crate) fn copies(item: &ItemState) -> Vec<Copy> {
    let count = item.number(props::REPEATER_COPIES).max(0.0);
    let whole = count.ceil();
    // The copy past the whole count shows as much of itself as the count's
    // fraction.
    let part = match count - count.floor() {
        0.0 => 1.0,
        fraction => fraction,
    };
    let offset = item.number(props::REPEATER_OFFSET);
    let (start, end) = (
        item.number(props::REPEATER_START_OPACITY),
        item.number(props::REPEATER_END_OPACITY),
    );
    let n = whole as usize;
    let delays = delays(
        item.setting("order"),
        item.number(props::REPEATER_SEED),
        item.number(props::REPEATER_STAGGER),
        n,
    );
    let copy = |index: usize| {
        let last = index + 1 == n;
        let fade = start + (end - start) * index as f64 / count;
        Copy {
            index,
            transform: step(item, index as f64 + offset),
            opacity: fade * if last { part } else { 1.0 },
            delay: delays[index],
        }
    };
    match item.setting("composite") == "above" {
        true => (0..n).rev().map(copy).collect(),
        false => (0..n).map(copy).collect(),
    }
}

/// How many frames earlier each of `n` copies shows what is above its
/// repeater: its wait in `order` ([`animate::waits`], the turns a text
/// animator's parts take) times `stagger`. Without a stagger every delay is
/// exactly 0 and no order is worked out.
///
/// # Panics
/// If `order` is not one of [`ORDERS`].
///
/// [`ORDERS`]: nakkash_format::item::ORDERS
pub(crate) fn delays(order: &str, seed: f64, stagger: f64, n: usize) -> Vec<f64> {
    match stagger {
        0.0 => vec![0.0; n],
        stagger => animate::waits(order, seed, n)
            .into_iter()
            .map(|wait| wait * stagger)
            .collect(),
    }
}

/// The transform `t` steps along: `t` moves, turns and scalings, the last
/// two about the anchor.
fn step(item: &ItemState, t: f64) -> Affine {
    let [px, py] = item.point(props::REPEATER_POSITION);
    let [ax, ay] = item.point(props::REPEATER_ANCHOR);
    let [sx, sy] = item.point(props::REPEATER_SCALE);
    let anchor = Vec2::new(ax, ay);
    Affine::translate(Vec2::new(px, py) * t + anchor)
        * Affine::rotate((item.number(props::REPEATER_ROTATE) * t).to_radians())
        * Affine::scale_non_uniform(power(sx, t), power(sy, t))
        * Affine::translate(-anchor)
}

/// `factor` to the power `t`. A negative factor mirrors every other whole
/// step, and its size follows its magnitude's power.
fn power(factor: f64, t: f64) -> f64 {
    let size = factor.abs().powf(t);
    match factor < 0.0 && t.round().rem_euclid(2.0) == 1.0 {
        true => -size,
        false => size,
    }
}

#[cfg(test)]
#[path = "../tests/unit/repeater.rs"]
mod tests;
