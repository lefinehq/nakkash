//! `unseen`: a layer that draws, and that no frame shows ([D531]): its span
//! lies outside its composition's time, its opacity is 0 throughout, or it
//! is off the canvas throughout. Text something covers whole at every frame
//! is found by drawing, in the engine's gates.
//!
//! What is left out of the picture on purpose is not one: a `hidden` layer,
//! and a layer others use, as a parent, a matte or an effect's source.
//!
//! [D531]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D531-a-layer-no-frame-shows-is-reported.md

use crate::report::Unseen;
use crate::rules::draws;
use kurbo::Rect;
use nakkash_format::property::Prop;
use nakkash_scene::{CompGraph, ContentState, Node, NodeContent, Visit};

/// How much of a layer one frame shows, as far as the layer itself decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    /// The frame says nothing of it: it is outside its span, a layer around
    /// it does not show, or it covers no area.
    Away,
    /// Its opacity is 0.
    Clear,
    /// It lies wholly off the canvas.
    Off,
    /// It may show.
    Shown,
}

/// How much of the layer in `visit` shows on `canvas`, the scene's.
pub(crate) fn presence(visit: &Visit<'_>, canvas: Rect) -> Presence {
    if !visit.visible || !draws(visit) {
        return Presence::Away;
    }
    if visit.node.number(Prop::OPACITY) <= 0.0 {
        return Presence::Clear;
    }
    let bounds = visit.bounds();
    if visit.opacity <= 0.0 || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return Presence::Away;
    }
    let inside = bounds.intersect(canvas);
    match inside.width() > 0.0 && inside.height() > 0.0 || spreads(visit) {
        true => Presence::Shown,
        false => Presence::Off,
    }
}

/// Whether the layer in `visit` may draw outside its box: by an effect or a
/// finish, by animators that move its glyphs, or as a collapsed composition.
fn spreads(visit: &Visit<'_>) -> bool {
    let node = visit.node;
    !node.fx.is_empty()
        || !node.finish.is_empty()
        || match &node.content {
            ContentState::Text { glyphs, .. } => !glyphs.is_empty(),
            ContentState::Comp(..) => true,
            _ => false,
        }
}

/// What the rule has seen of one layer.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Scan {
    /// The first and the last frame that said anything of it.
    frames: Option<(u32, u32)>,
    shown: bool,
    /// It was off the canvas at some frame, and not only see-through.
    off: bool,
}

impl Scan {
    /// Reads the layer at `frame`, later than any seen so far.
    pub(crate) fn observe(&mut self, frame: u32, presence: Presence) {
        match presence {
            Presence::Away => return,
            Presence::Clear => {}
            Presence::Off => self.off = true,
            Presence::Shown => self.shown = true,
        }
        self.frames = Some((self.frames.map_or(frame, |(first, _)| first), frame));
    }

    /// Why no frame shows `node`, `depth` compositions deep in `comp`, over
    /// which frames of a scene of `frames`; `None` when one may, or when it
    /// is not there to be seen. Whether others use the node ([`used`]) is
    /// left to the caller, since an edit of another layer changes that.
    ///
    /// A layer inside a composition is judged by what it says itself, not by
    /// what the scene shows of the composition: an instance may play a part
    /// of it, or stand where only some of its layers are on the canvas.
    pub(crate) fn finish(
        self,
        node: &Node,
        comp: &CompGraph,
        depth: usize,
        frames: u32,
    ) -> Option<(u32, u32, Unseen)> {
        if node.hidden || node.adjust || !content_draws(&node.content) {
            return None;
        }
        let whole = (0, frames.saturating_sub(1));
        let end = comp.duration_frames;
        if let Some((first, last)) = node.timing.span {
            let why = match (first >= end, last <= 0.0) {
                (true, _) => Some(Unseen::After { starts: first, end }),
                (_, true) => Some(Unseen::Before { ends: last }),
                _ => None,
            };
            if let Some(why) = why {
                return Some((whole.0, whole.1, why));
            }
        }
        let (first, last) = self.frames.filter(|_| !self.shown)?;
        let why = match self.off {
            true => Unseen::Off,
            false => Unseen::Clear,
        };
        let said = match why {
            Unseen::Clear => depth == 0 || node.tracks[Prop::OPACITY.index()].is_constant(),
            _ => depth == 0,
        };
        said.then_some((first, last, why))
    }
}

/// Whether a layer of `content` draws something of its own.
fn content_draws(content: &NodeContent) -> bool {
    !matches!(
        content,
        NodeContent::Audio(..)
            | NodeContent::Pivot
            | NodeContent::Bone(..)
            | NodeContent::Camera { .. }
            | NodeContent::Light(..)
            | NodeContent::Filter
    )
}

/// Whether a layer of `comp` uses `node`: moves with it, is matted by it,
/// or has an effect that reads it or rests on it.
pub(crate) fn used(node: &Node, comp: &CompGraph) -> bool {
    let Some(at) = comp.nodes.iter().position(|n| n.id == node.id) else {
        return false;
    };
    comp.nodes.iter().any(|n| {
        n.parent == Some(at)
            || n.matte.is_some_and(|(source, _)| source == at)
            || n.inputs.contains(&Some(at))
            || n.pivots
                .iter()
                .flatten()
                .any(|corners| corners.contains(&at))
            || n.along.as_ref().is_some_and(|ride| ride.node == at)
    }) || comp
        .chains
        .iter()
        .any(|chain| chain.target == at || chain.pole == Some(at))
}

#[cfg(test)]
#[path = "../../tests/unit/rules/unseen.rs"]
mod tests;
