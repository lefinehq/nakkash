//! The scene graph: the compiler's output, plain data in pixels and frames.

use nakkash_format::item::ItemKind;
use nakkash_format::property::Prop;
use nakkash_format::units::Time;
use std::sync::Arc;

use kurbo::Rect;
use nakkash_format::shorthand::{Bend, Bone, MatteMode, RectShape};
use nakkash_format::{AudioContent, ImageContent, VideoContent};

use crate::text::{TextKeyNode, TextNode};
use nakkash_format::{Value, ValueType};

use crate::track::{Integral, Track};

/// A compiled scene: its root composition, which is the canvas the scene
/// draws, and the compositions its `comp` nodes draw.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneGraph {
    /// The scene's own canvas, clock and nodes, whose id is
    /// [`SCENE`](nakkash_format::address::SCENE).
    pub root: CompGraph,
    /// Every composition, in the scene's order; [`NodeContent::Comp`] indexes it.
    pub comps: Vec<CompGraph>,
}

/// A compiled composition: its own canvas, clock and nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct CompGraph {
    /// Its id in the scene, or [`SCENE`](nakkash_format::address::SCENE) for the root.
    pub id: String,
    /// Canvas width in pixels.
    pub width: f64,
    /// Canvas height in pixels.
    pub height: f64,
    /// Frames per second of its own timeline.
    pub fps: f64,
    /// Length in its own frames; a node drawing it shows nothing past it.
    pub duration_frames: f64,
    /// The colour behind its nodes, straight RGBA from 0 to 1.
    pub background: [f64; 4],
    /// The shutter its nodes with `mblur` blur over.
    pub shutter: nakkash_format::shorthand::Shutter,
    /// Nodes in paint order: the first is at the back.
    pub nodes: Vec<Node>,
    /// Its two-bone chains, in the order they are solved: each after every
    /// chain whose bones place its target, its pole or its upper bone
    /// ([D127]).
    ///
    /// [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
    pub chains: Vec<Chain>,
}

/// A two-bone chain of a composition, by the indices of its nodes: the
/// solver turns `upper` and `lower` so that the tip of `lower` lands on
/// `target`'s anchor ([D127]).
///
/// [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chain {
    /// The upper bone, the parent of `lower`.
    pub upper: usize,
    /// The lower bone, which wrote the `ik`.
    pub lower: usize,
    /// The node whose anchor the tip reaches for.
    pub target: usize,
    /// The node whose anchor the joint bends towards, if any.
    pub pole: Option<usize>,
    /// Which way the joint bends when no pole decides it.
    pub bend: Bend,
    /// Past its reach, the chain stretches to the target.
    pub stretch: bool,
}

impl CompGraph {
    /// Its canvas, from its top left: what its nodes draw in.
    pub fn canvas(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width, self.height)
    }
}

/// What a node draws.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeContent {
    /// Text, set, and its animators.
    Text {
        /// The words, their style and their layout: its own, which its box
        /// and its anchor's rest follow.
        text: Arc<TextNode>,
        /// The words it shows over time, if they are keyed, in time order;
        /// each frame shows the last key it has reached.
        keys: Vec<TextKeyNode>,
        /// Its animators, in order; hidden ones are left out.
        animators: Vec<ItemNode>,
        /// The colours of its gradient, where they move.
        gradient: Option<Box<ItemNode>>,
        /// The mask of its layer whose outline it stands along, if its
        /// `path` names one ([D302]), kept even when hidden, since a guide
        /// need not cut.
        ///
        /// [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md
        path: Option<Box<ItemNode>>,
    },
    /// A rectangle the size of the node's box.
    Rect(RectShape),
    /// Shape items; the first draws on top.
    Shapes(Vec<ItemNode>),
    /// The composition at this index of [`SceneGraph::comps`].
    Comp(usize),
    /// A picture file stretched over the node's box.
    Image(Arc<ImageContent>),
    /// A video clip played in the node's own time over its box.
    Video(Arc<VideoContent>),
    /// A sound file, played in the node's own time; it draws nothing.
    Audio(Arc<AudioContent>),
    /// Nothing; other nodes move with it.
    Pivot,
    /// Nothing; a pivot that runs for a length along its own X axis, which
    /// a [`Chain`] may turn.
    Bone(Bone),
    /// Nothing; the viewpoint of its composition's 3D nodes.
    Camera {
        /// It turns to look at its `target`.
        aim: bool,
    },
    /// Nothing; a light that shades its composition's 3D nodes ([D159]).
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    Light(nakkash_format::LightContent),
    /// A sphere round the node's origin ([D160]), its radius at rest: the
    /// box it sits in before its `radius` row moves.
    ///
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    Sphere {
        /// Its radius at rest, in px.
        radius: f64,
    },
    /// Nothing of its own; its effects apply to what is below it.
    Filter,
}

/// A compiled shape item or effect: its kind, a track per property of the
/// kind's registry, its settings and a group's items.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemNode {
    /// Its kind.
    pub kind: &'static ItemKind,
    /// Its id, if the scene gave one.
    pub id: Option<String>,
    /// One track per row of the kind's registry, sampled at the node's own frame.
    pub tracks: Vec<PropertyTrack>,
    /// For a drawing effect (`Role::Effect`), how much of its result replaces
    /// what came before it, 0 to 1.
    pub mix: Option<PropertyTrack>,
    /// The choice of each of the kind's settings.
    pub settings: Vec<usize>,
    /// A group's items, or an animator's selectors; the first draws on top.
    pub items: Vec<ItemNode>,
    /// The properties it sets or animates, in registry order.
    pub written: Vec<Prop>,
    /// The running total of each row of the kind's registry that effects
    /// read the integral of ([`PropertySpec::integral`]), in row order.
    ///
    /// [`PropertySpec::integral`]: nakkash_format::property::PropertySpec::integral
    pub integrals: Vec<Arc<Integral>>,
}

/// When a node shows and how its own time runs, in frames of its composition's
/// timeline (parenting moves a layer, not its time).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    /// The frames it shows in, `[start, end)`; when `None`, until its
    /// composition's end, which only a remap to that end reaches.
    pub span: Option<(f64, f64)>,
    /// Where its own frame 0 falls.
    pub offset: f64,
    /// How slowly its own time runs; negative runs backwards from `offset`.
    pub stretch: f64,
    /// Its content plays the time its `remap` gives, not its own time
    /// ([D62](https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D062-a-layer-may-remap-the-time-of-its-content.md)).
    pub remaps: bool,
}

impl Timing {
    /// Always shown, its own time the same as its parent's.
    pub const ALWAYS: Timing = Timing {
        span: None,
        offset: 0.0,
        stretch: 1.0,
        remaps: false,
    };

    /// How close to a whole frame a time reckoned in frames (a held step,
    /// `crate::clock`) counts as on it, in frames: far below any time
    /// meant between frames, far above the noise of frames times a rate.
    /// A time in seconds has its own, [`Time::ON_FRAME_SECONDS`].
    pub const ON_FRAME: f64 = 1e-6;

    /// The node's own frame at the composition's `frame`.
    pub fn local(&self, frame: f64) -> f64 {
        (frame - self.offset) / self.stretch
    }

    /// The frame of its content it shows at its own frame `local`, given
    /// its `remap` value there in seconds and the frame rate of its
    /// composition: its own frame unless it remaps.
    ///
    /// A remapped time is seconds, so it is on a whole frame as any time
    /// in seconds is ([`Time::to_frames`], [D282]): seconds times a rate
    /// lose the last bits, keys written to six decimals of a second lose
    /// more, and a frame's time interpolated from them lands a hair before
    /// or after it (`0.12 × 2/3 × 25` is `1.9999999999999998`), where a
    /// span or a hold key on that frame would not show yet.
    ///
    /// [D282]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D282-seconds-within-a-millionth-of-a-second-of-a-frame-are-on-it.md
    pub fn content(&self, local: f64, remap: f64, fps: f64) -> f64 {
        match self.remaps {
            true => Time::Seconds(remap).to_frames(fps),
            false => local,
        }
    }

    /// Whether it shows at `frame` of a composition `duration` frames
    /// long: within its span, or before the composition's end without
    /// one. Only a remap to a composition's very end draws it at a frame
    /// that is not before its end, where a span that runs past the end
    /// shows and one that ends there does not, matching `.aep` remapping.
    pub fn shows_in(&self, frame: f64, duration: f64) -> bool {
        match self.span {
            Some((start, end)) => frame >= start && frame < end,
            None => frame < duration,
        }
    }

    /// Whether it shows at the composition's `frame`, its end aside (see
    /// [`Timing::shows_in`]).
    pub fn shows_at(&self, frame: f64) -> bool {
        self.span
            .is_none_or(|(start, end)| frame >= start && frame < end)
    }
}

/// How one property moves: as a whole, or one component per track.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyTrack {
    /// One track of the property's type.
    Whole(Track),
    /// One number track per component.
    Split(Vec<Track>),
}

impl PropertyTrack {
    /// The running total of a number property's track at `fps` frames a
    /// second, each value clamped to `range` ([`Track::integral`]).
    ///
    /// # Panics
    /// If the property is not a number, whose track is always whole.
    pub fn integral(&self, fps: f64, range: Option<(f64, f64)>) -> Integral {
        match self {
            PropertyTrack::Whole(track) => track.integral(fps, range),
            PropertyTrack::Split(_) => panic!("a number property's track is whole"),
        }
    }

    /// The value at `frame`.
    pub fn sample(&self, frame: f64, ty: ValueType) -> Value {
        match self {
            PropertyTrack::Whole(track) => track.sample(frame),
            PropertyTrack::Split(tracks) => {
                let components: Vec<f64> = tracks
                    .iter()
                    .map(|t| t.sample(frame).components()[0])
                    .collect();
                Value::from_components(ty, &components)
            }
        }
    }

    /// The value at `frame` as a moment of a shutter open around `anchor`
    /// sees it ([`Track::sample_near`]).
    pub fn sample_near(&self, frame: f64, anchor: f64, ty: ValueType) -> Value {
        match self {
            PropertyTrack::Whole(track) => track.sample_near(frame, anchor),
            PropertyTrack::Split(tracks) => {
                let components: Vec<f64> = tracks
                    .iter()
                    .map(|t| t.sample_near(frame, anchor).components()[0])
                    .collect();
                Value::from_components(ty, &components)
            }
        }
    }

    /// Whether the value is the same at every frame.
    pub fn is_constant(&self) -> bool {
        match self {
            PropertyTrack::Whole(track) => track.is_constant(),
            PropertyTrack::Split(tracks) => tracks.iter().all(Track::is_constant),
        }
    }
}

/// One drawable thing with a resolved box and a track per property.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The layer id this node came from.
    pub id: String,
    /// What the node draws.
    pub content: NodeContent,
    /// The colour of a rect node, straight RGBA from 0 to 1.
    pub fill: [f64; 4],
    /// Its box in its own coordinates: a rect's or a composition's from the
    /// origin, a text layout's bounds, an image's `box`, or empty at the
    /// origin for shapes, pivots and bones.
    pub bounds: Rect,
    /// The index of the node it moves with, if any.
    pub parent: Option<usize>,
    /// When it shows and how its own time runs.
    pub timing: Timing,
    /// One track per property, parallel to `nakkash_format::property::PROPERTIES`,
    /// sampled at the node's own frame.
    pub tracks: Vec<PropertyTrack>,
    /// Whether moving the layer's `at` moves the whole motion on `(x, y)`.
    pub follows_at: (bool, bool),
    /// Masks that cut what it draws, in order; hidden ones are left out.
    pub mask: Vec<ItemNode>,
    /// Effects on what it draws, in order; hidden ones and those that
    /// hold its time ([`clock`](Node::clock)) are left out.
    pub fx: Vec<ItemNode>,
    /// The items of its `fx` that hold its time on steps, in order
    /// (`Role::Clock`, [D134]); hidden ones are left out.
    ///
    /// [D134]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D134-a-layer-may-hold-its-time-on-steps.md
    pub clock: Vec<ItemNode>,
    /// What is laid where it lands, in order; hidden ones are left out
    /// ([D99]).
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    pub finish: Vec<ItemNode>,
    /// Left out of the frame; its children still move with it.
    pub hidden: bool,
    /// Its effects apply to what is below it, where it draws.
    pub adjust: bool,
    /// A composition whose layers draw straight into this node's canvas,
    /// with its effects over that canvas; on a flat shape or text layer,
    /// its effects run after its transform, their points in that canvas's px
    /// ([`pin::collapses`](crate::pin::collapses)).
    pub collapse: bool,
    /// A composition drawn where it lands and not on its own px.
    pub continuous: bool,
    /// The node of its own list whose drawing decides where it shows, and how.
    pub matte: Option<(usize, MatteMode)>,
    /// The sounds its own comes down under ([D536]).
    ///
    /// [D536]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D536-a-sound-ducks-under-others.md
    pub duck: Option<Duck>,
    /// How it blends with what is below it, one of
    /// [`nakkash_format::BLEND_MODES`].
    pub blend: &'static str,
    /// It is blurred along its motion, over its composition's shutter.
    pub mblur: bool,
    /// It is a plane in its composition's 3D space; a camera always is.
    pub three_d: bool,
    /// How it turns by itself, along its path or to face the camera.
    pub auto_orient: nakkash_format::AutoOrient,
    /// The outline it rides, if it rides one ([D158]): its position and
    /// depth add to the point `along-progress` of the way along it.
    ///
    /// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
    pub along: Option<crate::Ride>,
    /// The profile of its bevel when it is a solid ([D161]).
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    pub bevel_shape: &'static nakkash_format::solid::BevelShape,
    /// The cameras of its own list it is seen through ([D133]).
    ///
    /// [D133]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md
    pub seen: Seen,
    /// For each of `fx`, the node of its own list whose drawing it reads,
    /// if it reads one.
    pub inputs: Vec<Option<usize>>,
    /// For each of `fx`, the index in `mask` of the mask whose outline it
    /// follows, if it names one that is shown.
    pub outlines: Vec<Option<usize>>,
    /// For each of `fx`, the nodes of its own list a corner pin's corners
    /// rest on, top left first and clockwise, if it names them ([D89]).
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    pub pivots: Vec<Option<[usize; 4]>>,
}

/// The sounds a node's own comes down under while they are heard ([D536]).
///
/// [D536]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D536-a-sound-ducks-under-others.md
#[derive(Debug, Clone, PartialEq)]
pub struct Duck {
    /// The nodes of its own list it comes down under.
    pub under: Vec<usize>,
    /// How far, in dB.
    pub by: f64,
    /// The level above which they are heard, in dBFS.
    pub above: f64,
    /// How long it takes to come down, in frames of its list's clock.
    pub attack: f64,
    /// The longest pause of theirs it stays down over, in the same frames.
    pub hold: f64,
    /// How long it takes to come back, in the same frames.
    pub release: f64,
    /// When, in order; one may begin before the last is back. A compile leaves it
    /// empty, since this crate reads no sound: the engine fills it in.
    pub dips: Vec<Dip>,
}

/// One time a sound is down, in frames of its list's clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dip {
    /// It begins to come down.
    pub falls: f64,
    /// It is down.
    pub down: f64,
    /// It begins to come back.
    pub rises: f64,
    /// It is back.
    pub back: f64,
}

impl Duck {
    /// What its sound is multiplied by at the list's `frame`: it comes down
    /// and back evenly in dB, as far down as the lowest of the dips there.
    pub fn gain(&self, frame: f64) -> f64 {
        let next = self.dips.partition_point(|dip| dip.back <= frame);
        let share = self.dips[next..]
            .iter()
            .take_while(|dip| dip.falls < frame)
            .map(|dip| {
                if frame < dip.down {
                    (frame - dip.falls) / (dip.down - dip.falls)
                } else if frame <= dip.rises {
                    1.0
                } else {
                    (dip.back - frame) / (dip.back - dip.rises)
                }
            })
            .fold(0.0, f64::max);
        10.0_f64.powf(-self.by * share / 20.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/graph.rs"]
mod tests;

/// The cameras of its own list a node is seen through ([D133]), by their
/// index in the list.
///
/// [D133]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Seen {
    /// Through every camera, and the default view.
    #[default]
    Always,
    /// Through these alone.
    Only(Vec<usize>),
    /// Through every camera but these, and the default view.
    Except(Vec<usize>),
}

impl Seen {
    /// Whether the node is seen while its composition is seen through
    /// `camera`, a node of its list, or through the default view (`None`).
    pub fn through(&self, camera: Option<usize>) -> bool {
        match self {
            Seen::Always => true,
            Seen::Only(cameras) => camera.is_some_and(|c| cameras.contains(&c)),
            Seen::Except(cameras) => camera.is_none_or(|c| !cameras.contains(&c)),
        }
    }
}
