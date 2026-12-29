//! The result of evaluation: plain values, so checks and renderers never see animation.

use kurbo::{Affine, Rect};
use nakkash_format::item::ItemKind;
use nakkash_format::property::Prop;
use std::sync::Arc;

use nakkash_format::shorthand::RectShape;
use nakkash_format::{ImageContent, Path, Value, VideoContent};

use crate::animate::GlyphState;
use crate::shape::ShapeDraw;
use crate::text::TextNode;
use crate::track::Integral;

/// One node's resolved values at a single frame.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeState {
    /// The layer id this state belongs to.
    pub id: String,
    /// One value per property, parallel to `nakkash_format::property::PROPERTIES`.
    pub values: Vec<Value>,
    /// From the node's own coordinates to the canvas: its transform, then
    /// its parents'. For a 3D node, its plane seen straight on, without the
    /// camera: [`space`](NodeState::space) and the frame's
    /// [`view`](FrameState::view) place it.
    pub transform: Affine,
    /// For a 3D node or camera, from its own coordinates to its
    /// composition's 3D space; `None` for a flat node ([D58]).
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    pub space: Option<glam::DMat4>,
    /// For a 3D node that draws, the projective matrix from its own
    /// coordinates to its composition's canvas through the frame's
    /// [`view`](FrameState::view); `None` for a flat node or a camera.
    pub plane: Option<glam::DMat3>,
    /// Whether the frame falls in the node's span and, for a composition,
    /// in the composition's length.
    pub shown: bool,
    /// Left out of the frame; its children still move with it.
    pub hidden: bool,
    /// What it draws at this frame.
    pub content: ContentState,
    /// Its box in its own coordinates, which `anchor` rests at the centre of.
    pub own_box: Rect,
    /// The box its content covers, in its own coordinates: its box, or for
    /// shapes what they draw.
    pub local_bounds: Rect,
    /// The colour of a rect node, straight RGBA from 0 to 1.
    pub fill: [f64; 4],
    /// Its masks at this frame, in order.
    pub mask: Vec<ItemState>,
    /// Its effects at this frame, in order.
    pub fx: Vec<ItemState>,
    /// What is laid where it lands at this frame, in order ([D99]).
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    pub finish: Vec<ItemState>,
    /// Its own time at this frame, in seconds, which effects that run
    /// over time, such as particles, read.
    pub seconds: f64,
    /// Its corner pins at this frame, one for each `corner-pin` among its
    /// `fx`, in order ([D89]).
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    pub pins: Vec<crate::pin::Pin>,
}

/// What a node draws at one frame.
#[derive(Debug, Clone, PartialEq)]
pub enum ContentState {
    /// Text: its layout, which does not change from frame to frame, and
    /// each glyph's state in the layout's run order, empty when no animator
    /// moves it.
    Text {
        /// The words, their style and their layout.
        text: Arc<TextNode>,
        /// One per glyph under the animators, or none without them.
        glyphs: Vec<GlyphState>,
    },
    /// A rectangle the size of the node's box.
    Rect(RectShape),
    /// Paints and the outlines they cover, back to front.
    Shapes(Vec<ShapeDraw>),
    /// The composition at this index of the graph's comps, evaluated at the
    /// node's time; `None` while the node is not shown.
    Comp(usize, Option<Box<FrameState>>),
    /// A picture file stretched over the node's box.
    Image(Arc<ImageContent>),
    /// A video clip over the node's box, at `seconds` of the node's own
    /// time: the frame showing then, or nothing outside the clip.
    Video {
        /// The clip and its box.
        video: Arc<VideoContent>,
        /// The node's own time, in seconds, which is the clip's.
        seconds: f64,
    },
    /// Sound, which draws nothing; the mix plays it.
    Audio,
    /// Nothing.
    Pivot,
    /// Nothing; a bone, which carries other nodes as a pivot does.
    Bone,
    /// Nothing; a viewpoint, which [`FrameState::view`] is made from when
    /// it is the composition's camera.
    Camera,
    /// Nothing; a light, which [`FrameState::lights`] holds while it shows.
    Light,
    /// A sphere round the node's origin, of the radius its `radius` row
    /// gives at this frame ([D160]).
    ///
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    Sphere,
    /// Nothing of its own; its effects apply to what is below it.
    Filter,
}

/// One shape item or effect at one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemState {
    /// Its kind.
    pub kind: &'static ItemKind,
    /// Its id, if the scene gave one.
    pub id: Option<String>,
    /// One value per row of the kind's registry.
    pub values: Vec<Value>,
    /// For a drawing effect, how much of its result replaces what came before
    /// it, 0 to 1.
    pub mix: f64,
    /// The choice of each of the kind's settings.
    pub settings: Vec<usize>,
    /// A group's items; the first draws on top.
    pub items: Vec<ItemState>,
    /// The running total of each row of the kind's registry that effects
    /// read the integral of, in row order: the same at every frame.
    pub integrals: Vec<Arc<Integral>>,
}

impl ItemState {
    /// The value of `prop`, a row of the item's kind.
    pub fn get(&self, prop: Prop) -> &Value {
        debug_assert!(std::ptr::eq(prop.registry(), self.kind.registry));
        &self.values[prop.index()]
    }

    /// The value of a number property.
    ///
    /// # Panics
    /// If `prop` does not hold a number.
    pub fn number(&self, prop: Prop) -> f64 {
        self.get(prop).as_number().expect("a number property")
    }

    /// The value of a point property.
    ///
    /// # Panics
    /// If `prop` does not hold a point.
    pub fn point(&self, prop: Prop) -> [f64; 2] {
        self.get(prop).as_point().expect("a point property")
    }

    /// The value of a colour property, straight RGBA from 0 to 1.
    ///
    /// # Panics
    /// If `prop` does not hold a colour.
    pub fn color(&self, prop: Prop) -> [f64; 4] {
        match self.get(prop) {
            Value::Color(c) => *c,
            other => panic!("a colour property, not {other:?}"),
        }
    }

    /// The value of a path property.
    ///
    /// # Panics
    /// If `prop` does not hold a path.
    pub fn path(&self, prop: Prop) -> &Path {
        self.get(prop).as_path().expect("a path property")
    }

    /// The choice of the setting called `name`.
    ///
    /// # Panics
    /// If the kind has no setting called `name`.
    pub fn setting(&self, name: &str) -> &'static str {
        let at = self
            .kind
            .settings
            .iter()
            .position(|s| s.name == name)
            .expect("a setting of the kind");
        self.kind.settings[at].choices[self.settings[at]]
    }
}

impl NodeState {
    /// A shown node of a `width` by `height` box at `values`, which draws
    /// nothing: for states built in code, such as tests of rules.
    pub fn of_box(id: impl Into<String>, width: f64, height: f64, values: Vec<Value>) -> NodeState {
        NodeState {
            id: id.into(),
            transform: crate::local_transform(&values),
            space: None,
            plane: None,
            values,
            shown: true,
            hidden: false,
            content: ContentState::Pivot,
            own_box: Rect::new(0.0, 0.0, width, height),
            local_bounds: Rect::new(0.0, 0.0, width, height),
            fill: [1.0; 4],
            mask: Vec::new(),
            fx: Vec::new(),
            finish: Vec::new(),
            seconds: 0.0,
            pins: Vec::new(),
        }
    }

    /// Whether it draws at this frame: shown and not hidden.
    pub fn visible(&self) -> bool {
        self.shown && !self.hidden
    }

    /// The value of `prop`.
    pub fn get(&self, prop: Prop) -> &Value {
        &self.values[prop.index()]
    }

    /// The value of a number property.
    ///
    /// # Panics
    /// If `prop` does not hold a number.
    pub fn number(&self, prop: Prop) -> f64 {
        self.get(prop).as_number().expect("a number property")
    }

    /// The value of a point property.
    ///
    /// # Panics
    /// If `prop` does not hold a point.
    pub fn point(&self, prop: Prop) -> [f64; 2] {
        self.get(prop).as_point().expect("a point property")
    }

    /// The axis-aligned box the node covers on the canvas: what its content
    /// covers through its transform.
    ///
    /// A 3D node covers what its plane shows through the camera; one wholly
    /// behind the camera covers an empty box at its origin's flat place.
    pub fn bounds(&self) -> Rect {
        match self.plane {
            None => box_through(self.transform, self.local_bounds),
            Some(plane) => crate::space::bbox(&crate::space::outline(plane, self.local_bounds))
                .unwrap_or_else(|| {
                    let origin = self.transform * kurbo::Point::ZERO;
                    Rect::from_points(origin, origin)
                }),
        }
    }

    /// The left edge of [`NodeState::bounds`].
    pub fn left(&self) -> f64 {
        self.bounds().x0
    }

    /// The right edge of [`NodeState::bounds`].
    pub fn right(&self) -> f64 {
        self.bounds().x1
    }

    /// The top edge of [`NodeState::bounds`].
    pub fn top(&self) -> f64 {
        self.bounds().y0
    }

    /// The bottom edge of [`NodeState::bounds`].
    pub fn bottom(&self) -> f64 {
        self.bounds().y1
    }
}

/// The state of the whole scene at one point in time.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameState {
    /// The time evaluated, in frames.
    pub frame: f64,
    /// The canvas's frames a second.
    pub fps: f64,
    /// One state per node, in the graph's paint order.
    pub nodes: Vec<NodeState>,
    /// The camera its 3D nodes are seen through: the last camera node that
    /// shows, or the default camera.
    pub view: crate::space::View,
    /// The lights that shade its 3D nodes ([D159]): each light node that
    /// shows and is seen through the camera, in paint order. Empty, its 3D
    /// nodes are drawn unlit.
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    pub lights: Vec<crate::Light>,
    /// What casts shadows in the light of those that cast any ([D488]);
    /// empty where none does.
    ///
    /// [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md
    pub casters: Vec<crate::shadow::Caster>,
}

/// The axis-aligned box `rect` covers through `transform`, with trig dust
/// snapped (cos 90° is 6e-17) so a quarter turn gives exact edges.
pub(crate) fn box_through(transform: Affine, rect: Rect) -> Rect {
    let drawn = transform.transform_rect_bbox(rect);
    let snap = |v: f64| {
        let near = v.round();
        if (v - near).abs() < 1e-9 { near } else { v }
    };
    Rect::new(
        snap(drawn.x0),
        snap(drawn.y0),
        snap(drawn.x1),
        snap(drawn.y1),
    )
}

#[cfg(test)]
#[path = "../tests/unit/state.rs"]
mod tests;
