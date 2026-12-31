//! A scene as the flat list of layers a draft can hold: plain compositions
//! opened into their layers, and every layer sampled at each frame of the
//! scene, its parents, expressions and springs worked out.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use nakkash_format::property::Prop;
use nakkash_raster::kurbo::{Affine, Point, Rect};
use nakkash_scene::{
    CompGraph, ContentState, FrameState, Node, NodeContent, NodeState, PropertyTrack, SceneGraph,
    TextNode,
};

/// A layer of the draft: the way down to its node, and what of it shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shot {
    /// Its node's index among the scene's own nodes, then among the nodes of
    /// each composition on the way.
    pub(crate) steps: Vec<usize>,
    /// Its address in the scene, as `card/title`.
    pub(crate) address: String,
    /// It is the background of the composition the last step shows, and not
    /// that layer's own drawing.
    pub(crate) backdrop: bool,
}

/// What a shot shows at one frame.
#[derive(Debug, Clone)]
pub(crate) struct Sample {
    /// From the layer's own coordinates to the canvas.
    pub(crate) place: Affine,
    /// Its opacity, times that of every composition around it.
    pub(crate) opacity: f64,
    /// The box its drawing covers, in its own coordinates.
    pub(crate) bounds: Rect,
    /// The frame of its own canvas's clock.
    pub(crate) frame: f64,
    /// How far into its clip a video is, in seconds.
    pub(crate) seconds: f64,
    /// The words a text shows.
    pub(crate) words: Option<Arc<TextNode>>,
}

/// A shot at every frame of the scene.
#[derive(Debug, Default)]
pub(crate) struct Sampled {
    /// One entry a frame, `None` where it does not show.
    pub(crate) samples: Vec<Option<Sample>>,
    /// Its node at the first frame it shows.
    pub(crate) first: Option<NodeState>,
    /// It draws the same at every frame, its place and opacity aside.
    pub(crate) still: bool,
    /// It is a plane, or in one, seen through a camera.
    pub(crate) deep: bool,
    /// A composition around it cuts it at its edge.
    pub(crate) cut: bool,
}

impl SceneAt<'_> {
    /// The node `shot` ends at.
    pub(crate) fn node(&self, shot: &Shot) -> &Node {
        let (index, above) = shot.steps.split_last().expect("a shot has steps");
        &self.canvas(above).nodes[*index]
    }

    /// The canvas reached down `steps`, each a node that shows a composition.
    pub(crate) fn canvas(&self, steps: &[usize]) -> &CompGraph {
        steps.iter().fold(&self.0.root, |canvas, &step| {
            match canvas.nodes[step].content {
                NodeContent::Comp(comp) => &self.0.comps[comp],
                _ => canvas,
            }
        })
    }

    /// Every layer the draft shows, back to front. A composition is opened
    /// into its layers when that loses nothing ([`opens`]) and `drawn`, the
    /// addresses to keep whole, does not name it.
    pub(crate) fn shots(&self, drawn: &[String]) -> Vec<Shot> {
        let mut shots = Vec::new();
        self.collect(&mut Vec::new(), "", drawn, &mut shots);
        shots
    }

    fn collect(&self, above: &mut Vec<usize>, prefix: &str, drawn: &[String], to: &mut Vec<Shot>) {
        let canvas = self.canvas(above);
        for (i, node) in canvas.nodes.iter().enumerate() {
            if node.hidden || draws_nothing(&node.content) {
                continue;
            }
            above.push(i);
            let address = format!("{prefix}{}", node.id);
            let shot = |backdrop| Shot {
                steps: above.clone(),
                address: address.clone(),
                backdrop,
            };
            match node.content {
                NodeContent::Comp(comp)
                    if !drawn.contains(&address) && opens(node, &self.0.comps[comp]) =>
                {
                    if self.0.comps[comp].background[3] > 0.0 {
                        to.push(shot(true));
                    }
                    self.collect(above, &format!("{address}/"), drawn, to);
                }
                _ => to.push(shot(false)),
            }
            above.pop();
        }
    }

    /// Adds what `shot` shows at `state`, the scene's next frame.
    pub(crate) fn sample(&self, shot: &Shot, state: &FrameState, into: &mut Sampled) {
        let sample = self.look(shot, state).map(|(sample, node, deep)| {
            into.cut |= self.cuts(shot, state, &sample);
            into.deep |= deep;
            match &into.first {
                None => {
                    into.still = true;
                    into.first = Some(node.clone());
                }
                Some(first) => {
                    into.still = into.still
                        && first.content == node.content
                        && first.mask == node.mask
                        && first.finish == node.finish
                        && first.fill == node.fill;
                }
            }
            sample
        });
        into.samples.push(sample);
    }

    fn look<'s>(
        &self,
        shot: &Shot,
        state: &'s FrameState,
    ) -> Option<(Sample, &'s NodeState, bool)> {
        let (mut place, mut opacity, mut deep) = (Affine::IDENTITY, 1.0, false);
        let mut canvas = state;
        for (depth, &step) in shot.steps.iter().enumerate() {
            let node = &canvas.nodes[step];
            if !node.visible() {
                return None;
            }
            place *= node.transform;
            opacity *= node.number(Prop::OPACITY).clamp(0.0, 1.0);
            deep |= node.space.is_some();
            let last = depth + 1 == shot.steps.len();
            if last {
                let bounds = match shot.backdrop {
                    true => self.canvas(&shot.steps).canvas(),
                    false => node.local_bounds,
                };
                let (seconds, words) = match &node.content {
                    ContentState::Video { seconds, .. } => (*seconds, None),
                    ContentState::Text { text, .. } => (0.0, Some(Arc::clone(text))),
                    _ => (0.0, None),
                };
                let sample = Sample {
                    place,
                    opacity,
                    bounds,
                    frame: canvas.frame,
                    seconds,
                    words,
                };
                return Some((sample, node, deep));
            }
            let ContentState::Comp(_, Some(inner)) = &node.content else {
                return None;
            };
            canvas = inner;
        }
        None
    }

    /// Whether a composition on the way to `shot` cuts away part of what
    /// `sample` would show on the canvas.
    fn cuts(&self, shot: &Shot, state: &FrameState, sample: &Sample) -> bool {
        let scene = self.0.root.canvas();
        let mut place = Affine::IDENTITY;
        let mut canvas = state;
        for (depth, &step) in shot.steps.iter().enumerate() {
            let node = &canvas.nodes[step];
            place *= node.transform;
            let ContentState::Comp(comp, Some(inner)) = &node.content else {
                return false;
            };
            // The last step's composition is the layer, not around it.
            if depth + 1 == shot.steps.len() {
                return false;
            }
            canvas = inner;
            if place.determinant().abs() < NO_SIZE {
                continue;
            }
            let back = place.inverse();
            let drawn = (back * sample.place).transform_rect_bbox(sample.bounds);
            let seen = drawn.intersect(back.transform_rect_bbox(scene));
            let kept = self.0.comps[*comp].canvas().inflate(EDGE, EDGE);
            if seen.area() > 0.0 && seen.union(kept) != kept {
                return true;
            }
        }
        false
    }

    /// The scene's frames at which `shot`, a parent of it or a composition
    /// around it has a key: where its motion is likely to turn.
    pub(crate) fn hints(&self, shot: &Shot) -> BTreeSet<usize> {
        let mut hints = BTreeSet::new();
        // From a frame of the canvas looked at to one of the scene.
        let (mut shift, mut scale) = (0.0, 1.0);
        for (depth, &step) in shot.steps.iter().enumerate() {
            let canvas = self.canvas(&shot.steps[..depth]);
            let mut mover = Some(step);
            while let Some(node) = mover.map(|i| &canvas.nodes[i]) {
                for frame in keyed(node) {
                    let at = shift + scale * (node.timing.offset + frame * node.timing.stretch);
                    if at.round() >= 0.0 {
                        hints.insert(at.round() as usize);
                    }
                }
                mover = node.parent;
            }
            let node = &canvas.nodes[step];
            if node.timing.remaps {
                break;
            }
            shift += scale * node.timing.offset;
            scale *= node.timing.stretch;
            if let NodeContent::Comp(comp) = node.content {
                scale *= canvas.fps / self.0.comps[comp].fps;
            }
        }
        hints
    }
}

/// A compiled scene, read by the draft.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SceneAt<'g>(pub(crate) &'g SceneGraph);

/// The frames, of the node's own time, its properties have keys at.
fn keyed(node: &Node) -> Vec<f64> {
    node.tracks
        .iter()
        .filter(|track| !track.is_constant())
        .flat_map(|track| match track {
            PropertyTrack::Whole(track) => std::slice::from_ref(track),
            PropertyTrack::Split(tracks) => tracks.as_slice(),
        })
        .flat_map(|track| track.keys().iter().map(|key| key.frame))
        .collect()
}

/// Whether a layer of this content never draws: the sound of an audio layer
/// has tracks of its own, and what the others do to layers is in the motion
/// of those.
pub(crate) fn draws_nothing(content: &NodeContent) -> bool {
    matches!(
        content,
        NodeContent::Pivot
            | NodeContent::Bone(_)
            | NodeContent::Camera { .. }
            | NodeContent::Light(_)
            | NodeContent::Audio(_)
    )
}

/// Whether the layers of `comp` may stand in the draft by themselves instead
/// of `node`, which shows them: nothing is done to them as one picture, and
/// none of them changes what lies below it.
fn opens(node: &Node, comp: &CompGraph) -> bool {
    let drawing = |n: &&Node| !n.hidden && !draws_nothing(&n.content);
    let solid = node.tracks[Prop::OPACITY.index()].is_constant()
        && node.tracks[Prop::OPACITY.index()]
            .sample(0.0, nakkash_format::ValueType::Number)
            .as_number()
            .is_some_and(|o| o >= 1.0);
    let adjusts = |n: &Node| n.adjust || matches!(n.content, NodeContent::Filter);
    !node.three_d
        && !node.adjust
        && node.mask.is_empty()
        && node.fx.is_empty()
        && node.finish.is_empty()
        && node.matte.is_none()
        && node.blend == "normal"
        && (solid || comp.nodes.iter().filter(drawing).count() <= 1)
        && !comp.nodes.iter().filter(drawing).any(adjusts)
}

/// The runs of frames `samples` show in without a break, each with one set
/// of words.
pub(crate) fn runs(samples: &[Option<Sample>]) -> Vec<Range<usize>> {
    let words = |i: usize| {
        samples[i]
            .as_ref()
            .map(|s| s.words.as_ref().map(Arc::as_ptr))
    };
    let mut runs: Vec<Range<usize>> = Vec::new();
    for i in 0..samples.len() {
        let Some(now) = words(i) else { continue };
        match runs.last_mut() {
            Some(run) if run.end == i && words(run.start) == Some(now) => run.end = i + 1,
            _ => runs.push(i..i + 1),
        }
    }
    runs
}

/// Where a flat picture stands at one frame, as a draft says it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    /// Its centre on the canvas, in px from the top left.
    pub(crate) centre: Point,
    /// How much larger it is than in its own coordinates, across and down.
    pub(crate) scale: [f64; 2],
    /// Its turn, clockwise, in degrees, without jumps from frame to frame.
    pub(crate) turn: f64,
}

/// How far from a right angle two sides may stand and still be drawn as one,
/// as the cosine of the angle between them.
const SQUARE: f64 = 2e-3;

/// How far past its composition's edge a layer may reach and count as whole,
/// in px.
const EDGE: f64 = 1.0;

/// Below this a scale is none, and says nothing of a turn.
const NO_SIZE: f64 = 1e-9;

/// The poses of a picture whose centre is at `centre` in its own
/// coordinates, and whether it is mirrored, top to bottom before its turn.
/// `None` when it is slanted, or mirrored in some frames only: a draft has
/// no such picture.
pub(crate) fn poses(samples: &[&Sample], centre: Point) -> Option<(Vec<Pose>, bool)> {
    let mirrored = samples
        .iter()
        .map(|s| s.place.determinant())
        .find(|d| d.abs() > NO_SIZE)
        .is_some_and(|d| d < 0.0);
    let mut turn = 0.0_f64;
    let mut poses = Vec::with_capacity(samples.len());
    for sample in samples {
        let [a, b, c, d, ..] = sample.place.as_coeffs();
        let (across, down) = (a.hypot(b), c.hypot(d));
        let area = a * d - b * c;
        if (area.abs() > NO_SIZE && (area < 0.0) != mirrored)
            || (a * c + b * d).abs() > SQUARE * across * down
        {
            return None;
        }
        let side = if mirrored { -1.0 } else { 1.0 };
        let angle = match (across > NO_SIZE, down > NO_SIZE) {
            (true, _) => Some(b.atan2(a)),
            (false, true) => Some((-c * side).atan2(d * side)),
            (false, false) => None,
        };
        if let Some(angle) = angle.map(f64::to_degrees) {
            // The turn nearest the last frame's.
            turn = angle + ((turn - angle) / 360.0).round() * 360.0;
        }
        poses.push(Pose {
            centre: sample.place * centre,
            scale: [across, down],
            turn,
        });
    }
    Some((poses, mirrored))
}

#[cfg(test)]
#[path = "../../tests/unit/draft/shots.rs"]
mod tests;
