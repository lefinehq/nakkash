//! Step 3 (Evaluate), a layer's own time held on steps ([D134]). The items
//! of a layer's `fx` that hold its time (`Role::Clock`: `posterize-time`)
//! are kept apart from the effects it is drawn with ([`Node::clock`]); at
//! each moment they give the time of the layer's own clock that its
//! content, masks, effects and own transform are evaluated at: the last
//! step at or before the moment, counted on the clock of the canvas it sits
//! in, so layers held at one rate step together wherever each starts.
//! Whether it shows, its parents and the camera follow the moment itself.
//!
//! [D134]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D134-a-layer-may-hold-its-time-on-steps.md

use nakkash_format::item::props;

use crate::Timing;
use crate::evaluate::{Moment, items_at};
use crate::graph::Node;

/// How close below a step a time counts as on it, in steps: far below any
/// time between two steps, far above the noise of frames times a rate.
const ON_STEP: f64 = 1e-6;

/// The moment of `node`'s own clock it is evaluated at, for the moment
/// `local` of that clock, on a canvas of `fps` frames a second.
///
/// A node that holds no time is evaluated at `local` itself, bit for bit.
/// A held one, at the step each of its clock items (in order, each read at
/// the frame `local` is a moment of) takes that frame to on its canvas's
/// clock, brought back to its own; every moment of a
/// motion-blur shutter reads its frame's step, as a moment reads what
/// changes by jumps ([`Moment`]), so a held layer does not blur.
pub(crate) fn held(node: &Node, local: Moment, fps: f64) -> Moment {
    if node.clock.is_empty() {
        return local;
    }
    let timing = &node.timing;
    let canvas = local.anchor * timing.stretch + timing.offset;
    let canvas = items_at(&node.clock, Moment::at(local.anchor))
        .iter()
        .fold(canvas, |frame, item| {
            step(frame, fps, item.number(props::POSTERIZE_FRAME_RATE))
        });
    Moment::at(timing.local(canvas))
}

/// The last step of `rate` steps a second at or before `frame`, on a clock
/// of `fps` frames a second, in its frames. A step that falls on a whole
/// frame is that frame exactly, so a key or a jump there reads as it does
/// on the frame.
pub(crate) fn step(frame: f64, fps: f64, rate: f64) -> f64 {
    let steps = (frame * rate / fps + ON_STEP).floor();
    let at = steps * fps / rate;
    match (at - at.round()).abs() < Timing::ON_FRAME {
        true => at.round(),
        false => at,
    }
}

#[cfg(test)]
#[path = "../tests/unit/clock.rs"]
mod tests;
