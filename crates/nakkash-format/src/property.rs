//! Registries of animatable properties: each kind of object (a layer, a shape
//! group, a rectangle, a fill, an effect) has a [`Registry`] that lists its
//! properties. Names live only in the registries; code refers to a property by
//! its row, a [`Prop`], and to a property or one of its components by a [`Target`].

use kurbo::Rect;

use crate::shorthand::{Axis, Position};
use crate::table::{self, Named};
use crate::value::{Value, ValueType};

/// Where a property rests when nothing animates it and the object sets no value.
#[derive(Debug, Clone, PartialEq)]
pub enum Rest {
    /// A fixed value.
    Value(Value),
    /// The point the layer's `at` names on the canvas.
    At,
    /// The centre of the layer's box, in the layer's own coordinates (a text
    /// layer's box may start left of or above its origin).
    BoxCentre,
    /// The zoom of the default camera: a 50 mm lens on 36 mm film, a 39.6°
    /// horizontal view of the box `at` resolves in, `width · 50/36`, 2,666.7
    /// px for 1920.
    Zoom,
    /// The depth of a layer's position: 0, and on a camera minus its zoom,
    /// which [`Layer::rest`](crate::Layer::rest) gives, so a camera that sets
    /// no depth sees a plane at depth 0 at 100 %.
    Depth,
    /// The layer's own time: a layer that neither sets nor animates the
    /// property shows its content at its own time, so the value its track
    /// holds, 0, is never read.
    OwnTime,
}

/// The default camera's focal length over its film width: a 50 mm lens on
/// 36 mm film, a 39.6° horizontal view.
pub const DEFAULT_LENS: f64 = 50.0 / 36.0;

/// The zoom of the default camera for a canvas `width` px wide.
pub fn default_zoom(width: f64) -> f64 {
    width * DEFAULT_LENS
}

/// One animatable property of an object.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertySpec {
    /// The name used in scene files.
    pub name: &'static str,
    /// What sort of value it holds.
    pub ty: ValueType,
    /// Where it rests when nothing says otherwise.
    pub rest: Rest,
    /// The names of its components, which tracks can animate one at a time;
    /// empty for a number.
    pub components: &'static [&'static str],
    /// The allowed values of each component, inclusive, or `None` when
    /// unbounded; an infinite end leaves that side open.
    pub range: Option<(f64, f64)>,
    /// A lone number sets every component (a uniform `scale`).
    pub broadcast: bool,
    /// The value moves along a path in space: one curve times the whole move,
    /// and keys may bend the path with tangents.
    pub spatial: bool,
    /// Effects read its running total over the layer's own time as well as
    /// its value: the integral from time 0, in its units times seconds. Its
    /// value then acts only from each moment on, as a `rate` sets how many
    /// particles are born without touching those alive.
    pub integral: bool,
    /// What the property means, for people and agents.
    pub doc: &'static str,
}

impl PropertySpec {
    /// The resting value on a layer at `at`, which resolves in `extent` (its
    /// parent's box, or the canvas), whose own box is `own`.
    pub fn rest(&self, at: &Position, extent: Rect, own: Rect) -> Value {
        match &self.rest {
            Rest::Value(value) => value.clone(),
            Rest::At => {
                let size = (extent.width(), extent.height());
                Value::Point([
                    extent.x0 + at.resolve(Axis::X, size),
                    extent.y0 + at.resolve(Axis::Y, size),
                ])
            }
            Rest::BoxCentre => Value::Point([own.center().x, own.center().y]),
            Rest::Zoom => Value::Number(default_zoom(extent.width())),
            Rest::Depth | Rest::OwnTime => Value::Number(0.0),
        }
    }
}

impl Named for PropertySpec {
    fn name(&self) -> &str {
        self.name
    }
}

/// The properties of one kind of object, in order.
#[derive(Debug)]
pub struct Registry {
    /// What the object is, for messages: `layer`, `rect`, `fill`.
    pub kind: &'static str,
    /// Its properties.
    pub rows: &'static [PropertySpec],
}

impl Registry {
    /// The property called `name`, if the registry has one.
    pub fn prop(&'static self, name: &str) -> Option<Prop> {
        table::position(self.rows, name).map(|index| Prop {
            registry: self,
            index,
        })
    }

    /// Every property, in order.
    pub fn props(&'static self) -> impl Iterator<Item = Prop> + Clone {
        (0..self.rows.len()).map(move |index| Prop {
            registry: self,
            index,
        })
    }

    /// The property or component called `name`, if the registry has one.
    pub fn target(&'static self, name: &str) -> Option<Target> {
        self.prop(name).map(Target::whole).or_else(|| {
            self.props().find_map(|prop| {
                let at = prop.spec().components.iter().position(|c| *c == name)?;
                Some(Target {
                    prop,
                    component: Some(at),
                })
            })
        })
    }

    /// The property names, in order.
    pub fn names(&'static self) -> impl Iterator<Item = &'static str> + Clone {
        self.rows.iter().map(|spec| spec.name)
    }

    /// Every name a track may animate: properties, then their components.
    pub fn target_names(&'static self) -> impl Iterator<Item = &'static str> + Clone {
        self.names().chain(
            self.rows
                .iter()
                .flat_map(|spec| spec.components.iter().copied()),
        )
    }
}

/// The transform every layer and shape group has, as a row set: position,
/// anchor, scale, rotation and opacity, with where position and anchor rest,
/// then any `extra` rows.
macro_rules! transform {
    ($position:expr, $anchor:expr, $anchor_doc:expr $(, $extra:expr)* $(,)?) => {
        [
            PropertySpec {
                name: "position",
                ty: ValueType::Point,
                rest: $position,
                components: &["x", "y"],
                range: None,
                broadcast: false,
                spatial: true,
                integral: false,
                doc: "where the anchor sits in the parent, in px",
            },
            PropertySpec {
                name: "anchor",
                ty: ValueType::Point,
                rest: $anchor,
                components: &["anchor-x", "anchor-y"],
                range: None,
                broadcast: false,
                spatial: true,
                integral: false,
                doc: $anchor_doc,
            },
            PropertySpec {
                name: "scale",
                ty: ValueType::Point,
                rest: Rest::Value(Value::Point([1.0, 1.0])),
                components: &["scale-x", "scale-y"],
                range: None,
                broadcast: true,
                spatial: false,
                integral: false,
                doc: "size factor on each axis; one number scales both; negative values mirror",
            },
            PropertySpec {
                name: "rotate",
                ty: ValueType::Number,
                rest: Rest::Value(Value::Number(0.0)),
                components: &[],
                range: None,
                broadcast: false,
                spatial: false,
                integral: false,
                doc: "rotation in degrees, clockwise",
            },
            PropertySpec {
                name: "opacity",
                ty: ValueType::Number,
                rest: Rest::Value(Value::Number(1.0)),
                components: &[],
                range: Some((0.0, 1.0)),
                broadcast: false,
                spatial: false,
                integral: false,
                doc: "how opaque it is, 0 (invisible) to 1 (solid)",
            },
                $($extra,)*
        ]
    };
}

const fn number_row(
    name: &'static str,
    rest: f64,
    range: Option<(f64, f64)>,
    doc: &'static str,
) -> PropertySpec {
    PropertySpec {
        name,
        ty: ValueType::Number,
        rest: Rest::Value(Value::Number(rest)),
        components: &[],
        range,
        broadcast: false,
        spatial: false,
        integral: false,
        doc,
    }
}

/// The slant a group's `skew` of `skew` degrees along `skew-axis` `axis`
/// gives: points move along the axis, turned `axis` degrees clockwise from
/// across, in proportion to how far they stand from it, so with the axis at
/// 0 a positive skew leans a top forward (to the right, as an italic does).
/// Projects count the axis the other way, and an import writes its opposite
/// ([D452], [D520]).
///
/// [D452]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D452-what-the-originals-own-frames-of-small-projects-settle.md
/// [D520]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D520-the-skew-axis-of-a-group-and-of-letters-stays-clockwise.md
/// The skew is held within -85 and 85 degrees, where the slant stays finite.
pub fn slant(skew: f64, axis: f64) -> kurbo::Affine {
    if skew == 0.0 {
        return kurbo::Affine::IDENTITY;
    }
    let turn = kurbo::Affine::rotate(axis.to_radians());
    // y grows downwards: a top above the anchor has y below 0, so it moves
    // forward by a negative factor.
    let lean = -skew.clamp(-85.0, 85.0).to_radians().tan();
    turn * kurbo::Affine::skew(lean, 0.0) * turn.inverse()
}

/// The shear the transform effect's `skew` of `skew` degrees across
/// `skew-axis` `axis` gives: across the axis turned `axis` degrees
/// counter-clockwise, points move down the axis's normal in proportion to how
/// far along it they stand, so with the axis at 0 a positive skew moves the
/// right side down. The skew is held within -85 and 85 degrees.
pub fn shear(skew: f64, axis: f64) -> kurbo::Affine {
    if skew == 0.0 {
        return kurbo::Affine::IDENTITY;
    }
    let turn = kurbo::Affine::rotate(axis.to_radians());
    let k = skew.clamp(-85.0, 85.0).to_radians().tan();
    turn.inverse() * kurbo::Affine::skew(0.0, k) * turn
}

/// A layer's rows: its transform, the gain of the sound it plays, then the
/// depth of a 3D layer and what a camera sees ([D58]), then the time of its
/// content ([D62]), how far it rides an outline ([D158]), then a light's
/// rows and a lit 3D layer's material ([D159]).
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
/// [D62]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D062-a-layer-may-remap-the-time-of-its-content.md
/// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
/// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
const LAYER_ROWS: [PropertySpec; 54] = transform!(
    Rest::At,
    Rest::BoxCentre,
    "the point of the layer that sits at `position` and that it scales and turns about, \
     in px of its own box; the box centre by default",
    PropertySpec {
        name: "volume",
        ty: ValueType::Number,
        rest: Rest::Value(Value::Number(1.0)),
        components: &[],
        range: Some((0.0, 4.0)),
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the gain of the sound an audio or `comp` layer plays: 1 as recorded, 0 silent, \
              up to 4 (+12 dB)",
    },
    PropertySpec {
        name: "z",
        ty: ValueType::Number,
        rest: Rest::Depth,
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the depth of `position` on a 3D layer or camera, in px, away from the viewer as \
              it grows; a camera rests at minus its zoom",
    },
    number_row(
        "anchor-z",
        0.0,
        None,
        "the depth of `anchor` on a 3D layer, in px",
    ),
    number_row(
        "scale-z",
        1.0,
        None,
        "the size factor along depth of a 3D layer, which its children's depths feel",
    ),
    number_row(
        "rotate-x",
        0.0,
        None,
        "the turn of a 3D layer about its X axis, in degrees",
    ),
    number_row(
        "rotate-y",
        0.0,
        None,
        "the turn of a 3D layer about its Y axis, in degrees",
    ),
    PropertySpec {
        name: "orient",
        ty: ValueType::Orientation,
        rest: Rest::Value(Value::Orientation([0.0, 0.0, 0.0])),
        components: &["orient-x", "orient-y", "orient-z"],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "how a 3D layer or camera is turned, three angles in degrees applied after its \
              rotations; its keys turn the shortest way between them",
    },
    PropertySpec {
        name: "zoom",
        ty: ValueType::Number,
        rest: Rest::Zoom,
        components: &[],
        range: Some((1.0, f64::INFINITY)),
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "a camera's distance in px at which a plane facing it shows at 100 %; by \
              default a 50 mm lens on 36 mm film, `width · 50/36`",
    },
    PropertySpec {
        name: "target",
        ty: ValueType::Point,
        rest: Rest::At,
        components: &["target-x", "target-y"],
        range: None,
        broadcast: false,
        spatial: true,
        integral: false,
        doc: "the point a camera turns to look at, in its parent's px, when the camera sets \
              or animates it",
    },
    number_row(
        "target-z",
        0.0,
        None,
        "the depth of a camera's `target`, in px",
    ),
    PropertySpec {
        name: "remap",
        ty: ValueType::Number,
        rest: Rest::OwnTime,
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the time a `comp` or video layer shows of its content, in seconds, at each moment \
              of its own time; without it, the layer shows its content at its own time",
    },
    number_row(
        "along-progress",
        0.0,
        None,
        "how far along the outline it rides (`along`) a layer sits, by arc length: 0 at the \
         outline's start, 1 at its end; a closed outline wraps, so 1.25 is a quarter past its \
         start, and an open one holds its ends",
    ),
    PropertySpec {
        name: "color",
        ty: ValueType::Color,
        rest: Rest::Value(Value::Color([1.0, 1.0, 1.0, 1.0])),
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the colour of a light's light, whose alpha is not read, or of a sphere's surface",
    },
    number_row(
        "intensity",
        1.0,
        Some((0.0, f64::INFINITY)),
        "how strong a light is: 1 lights a surface facing it with its whole colour",
    ),
    number_row(
        "radius",
        500.0,
        Some((1.0, f64::INFINITY)),
        "the distance in px a point or spot light's `falloff` is measured against, or a \
         sphere's radius (its `sphere` key gives it at rest)",
    ),
    number_row(
        "cone",
        90.0,
        Some((0.0, 180.0)),
        "the whole angle of a spot light's cone, in degrees",
    ),
    number_row(
        "cone-feather",
        0.0,
        Some((0.0, 180.0)),
        "how many degrees inside its edge a spot light's cone fades in over; 0 cuts it sharp",
    ),
    number_row(
        "ambient",
        1.0,
        Some((0.0, f64::INFINITY)),
        "how much of the ambient lights a lit 3D layer takes",
    ),
    number_row(
        "diffuse",
        1.0,
        Some((0.0, f64::INFINITY)),
        "how much of the light falling on it a lit 3D layer gives back, by the angle it \
         falls at",
    ),
    number_row(
        "specular",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how bright a lit 3D layer's highlights are",
    ),
    number_row(
        "shininess",
        32.0,
        Some((1.0, f64::INFINITY)),
        "how tight a lit 3D layer's highlights are: the higher, the smaller",
    ),
    number_row(
        "metal",
        0.0,
        Some((0.0, 1.0)),
        "how much a lit 3D layer's highlights take its own colour rather than the light's, \
         0 to 1",
    ),
    number_row(
        "rim",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how bright the light from behind a lit 3D layer shows where it is seen at a grazing \
         angle",
    ),
    number_row(
        "rim-power",
        2.0,
        Some((0.1, f64::INFINITY)),
        "how tight a lit 3D layer's rim is to its grazing edge: the higher, the narrower",
    ),
    number_row(
        "bands",
        0.0,
        Some((0.0, 64.0)),
        "how many even steps of light a lit 3D layer's diffuse shading is cut into, rounded \
         to a whole number; 0 leaves it smooth",
    ),
    number_row(
        "band-softness",
        0.0,
        Some((0.0, 1.0)),
        "how much of a step a lit 3D layer's band edges soften over, 0 (sharp) to 1",
    ),
    number_row(
        "extrude",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how deep in px a 3D `rect`, `shapes` or `text` layer's outline is pushed back into a solid \
         with walls; 0 leaves it a plane",
    ),
    number_row(
        "bevel",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far in px a solid's front edge is rounded or cut off (`bevel-shape`), both in \
         from its outline and back into its depth; held within `extrude`",
    ),
    PropertySpec {
        name: "side",
        ty: ValueType::Color,
        rest: Rest::Value(Value::Color([0.0, 0.0, 0.0, 0.0])),
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the colour of a solid's walls and back, laid by its alpha over the colour its \
              front shows at the edge above; transparent at rest, so the walls carry on the \
              front's colours",
    },
    PropertySpec {
        name: "focus-distance",
        ty: ValueType::Number,
        rest: Rest::Zoom,
        components: &[],
        range: Some((0.0, f64::INFINITY)),
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "a camera's distance in px at which 3D planes are sharp; by default the default zoom",
    },
    number_row(
        "aperture",
        0.0,
        Some((0.0, f64::INFINITY)),
        "a camera's lens opening in px for depth of field; 0 draws sharp at every depth",
    ),
    number_row(
        "blur-level",
        1.0,
        Some((0.0, f64::INFINITY)),
        "a multiplier on a camera's depth-of-field blur, 1 by default; 0 draws sharp",
    ),
    number_row(
        "cone-spill",
        0.0,
        Some((0.0, 180.0)),
        "how many degrees past its edge a spot light's cone fades out over, by the cosine of \
         the angle; 0 ends it at its edge",
    ),
    PropertySpec {
        name: "specular-color",
        ty: ValueType::Color,
        rest: Rest::Value(Value::Color([1.0, 1.0, 1.0, 1.0])),
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the colour a lit 3D layer's highlights are of under white light, whose alpha is \
              not read",
    },
    number_row(
        "bevel-depth",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far back into its depth a solid's bevel goes, in px, held within `extrude`; 0 is as \
         far as it goes in from the outline, its `bevel`",
    ),
    PropertySpec {
        name: "side-specular-color",
        ty: ValueType::Color,
        rest: Rest::Value(Value::Color([0.0, 0.0, 0.0, 0.0])),
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the colour the highlights on a lit solid's walls and bevel are of, laid by its \
              alpha over its `specular-color`; transparent at rest",
    },
    number_row(
        "side-shininess",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how tight the highlights on a lit solid's walls and bevel are, as `shininess` says; 0 \
         is as tight as on its front",
    ),
    number_row(
        "bevel-out",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far in px a solid's walls stand out from its outline, its bevel going on out to \
         them, corners sharp, while its front stays as it is drawn",
    ),
    number_row(
        "near",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far in front of a camera, in px along the way it looks, 3D layers start to show: \
         what is nearer is cut away; 0 cuts nothing before the camera",
    ),
    number_row(
        "opaque-at",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far in front of a camera, in px along the way it looks, 3D layers are whole; \
         between there and `clear-at` they fade, on either side of the two they stay as they \
         are there. The same as `clear-at` fades nothing",
    ),
    number_row(
        "clear-at",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far in front of a camera, in px along the way it looks, 3D layers are gone, \
         farther or nearer than `opaque-at`",
    ),
    number_row(
        "roll",
        0.0,
        Some((-360.0, 360.0)),
        "how many degrees round an upright cylinder a 3D layer's width goes: it stays where it \
         was along its middle, its sides go away from the viewer, or towards them below 0; 0 is \
         flat",
    ),
    number_row(
        "bevel-back",
        0.0,
        Some((0.0, f64::INFINITY)),
        "how far forward from a solid's back its back edge is bevelled too, in px, as far across \
         as its front edge is and within `extrude`; 0 leaves the back edge sharp",
    ),
    number_row(
        "shadow",
        0.0,
        Some((0.0, 1.0)),
        "how much of a spot light's light its shadows take, where a sphere or a flat rect \
         stands between it and a lit 3D layer: 1 all of it, 0 casts none",
    ),
    number_row(
        "shadow-softness",
        0.0,
        Some((0.0, 1.0)),
        "how wide the soft edge of a spot light's shadows is, as a share of how wide it shines \
         where they fall, its `cone-spill` included; 0 is sharp",
    ),
    number_row(
        "shadow-bias",
        1.0,
        Some((0.0, 1.0)),
        "how far a surface is let off darkening itself by a soft shadow of a spot light, as a \
         share of how wide it shines there: well below `shadow-softness` a surface that leans \
         away from the light darkens a little, as a drawn shadow map does; 1 never does",
    ),
    number_row(
        "sweep-start",
        0.0,
        None,
        "where the part of a sphere that is drawn starts, in degrees round its Y axis from its \
         right side by way of the side that faces the viewer",
    ),
    number_row(
        "sweep-end",
        360.0,
        None,
        "where the part of a sphere that is drawn ends, in degrees as `sweep-start` is; 360 or \
         more past it is all of the sphere, less opens it to its inside",
    ),
    number_row(
        "two-sided",
        1.0,
        Some((0.0, 1.0)),
        "how far a lit 3D layer seen from behind is lit as its front would be there; at 0 its \
         back, or the inside of a sphere, is as bright as the front it belongs to, dark where \
         that is turned away from the light. A solid's faces are always lit from outside",
    ),
);

const GROUP_ROWS: [PropertySpec; 7] = transform!(
    Rest::Value(Value::Point([0.0, 0.0])),
    Rest::Value(Value::Point([0.0, 0.0])),
    "the point of the group that sits at `position` and that it scales and turns about, \
     in px of the shape's coordinates",
    number_row(
        "skew",
        0.0,
        None,
        "a slant in degrees along `skew-axis`, after the scale and before the turn: with the \
         axis at 0 a positive skew leans the group's top forward, as an italic does; held \
         within -85 and 85",
    ),
    number_row(
        "skew-axis",
        0.0,
        None,
        "the direction `skew` slants along, in degrees clockwise from across",
    ),
);

/// The properties of a layer: its transform and opacity. `position` rests
/// where `at` puts it.
pub static LAYER: Registry = Registry {
    kind: "layer",
    rows: &LAYER_ROWS,
};

/// The properties of a shape group: the same transform, resting at the origin.
pub static GROUP: Registry = Registry {
    kind: "group",
    rows: &GROUP_ROWS,
};

const TRANSFORM_EFFECT_ROWS: [PropertySpec; 7] = transform!(
    Rest::Value(Value::Point([0.0, 0.0])),
    Rest::Value(Value::Point([0.0, 0.0])),
    "the point of the layer's content that sits at `position` and that it scales and turns \
     about, in px of the layer's own coordinates",
    number_row(
        "skew",
        0.0,
        None,
        "a shear in degrees across `skew-axis`, after the turn: with the axis at 0 a positive \
         skew moves the content's right side down; held within -85 and 85",
    ),
    number_row(
        "skew-axis",
        0.0,
        None,
        "the direction `skew` shears across, in degrees counter-clockwise",
    ),
);

/// The properties of the transform effect: a group's transform, applied to
/// everything the layer draws.
pub static TRANSFORM_EFFECT: Registry = Registry {
    kind: "transform effect",
    rows: &TRANSFORM_EFFECT_ROWS,
};

/// Every layer property, in registry order.
pub const PROPERTIES: &[PropertySpec] = &LAYER_ROWS;

/// A property: its registry and the index of its row there, so every `Prop`
/// names a row.
///
/// The constants are the layer properties whose meaning code depends on, such
/// as geometry; the registry stays the source of truth for which exist.
#[derive(Debug, Clone, Copy)]
pub struct Prop {
    registry: &'static Registry,
    index: usize,
}

impl PartialEq for Prop {
    fn eq(&self, other: &Prop) -> bool {
        std::ptr::eq(self.registry, other.registry) && self.index == other.index
    }
}

impl Eq for Prop {}

impl std::hash::Hash for Prop {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.registry.kind.hash(state);
        self.index.hash(state);
    }
}

impl Prop {
    /// Where the anchor sits in the parent.
    pub const POSITION: Prop = Prop::layer(0);
    /// The point the layer turns and scales about.
    pub const ANCHOR: Prop = Prop::layer(1);
    /// Size factor on each axis.
    pub const SCALE: Prop = Prop::layer(2);
    /// Rotation in degrees, clockwise.
    pub const ROTATE: Prop = Prop::layer(3);
    /// Opacity, 0 (invisible) to 1 (solid).
    pub const OPACITY: Prop = Prop::layer(4);
    /// The gain of the sound a layer plays, 1 as recorded.
    pub const VOLUME: Prop = Prop::layer(5);
    /// The depth of `position` on a 3D layer or camera.
    pub const Z: Prop = Prop::layer(6);
    /// The depth of `anchor` on a 3D layer.
    pub const ANCHOR_Z: Prop = Prop::layer(7);
    /// The size factor along depth.
    pub const SCALE_Z: Prop = Prop::layer(8);
    /// The turn about X, in degrees.
    pub const ROTATE_X: Prop = Prop::layer(9);
    /// The turn about Y, in degrees.
    pub const ROTATE_Y: Prop = Prop::layer(10);
    /// The orientation, three angles in degrees.
    pub const ORIENT: Prop = Prop::layer(11);
    /// A camera's zoom, in px.
    pub const ZOOM: Prop = Prop::layer(12);
    /// The point a camera with `aim` looks at.
    pub const TARGET: Prop = Prop::layer(13);
    /// The depth of that point.
    pub const TARGET_Z: Prop = Prop::layer(14);
    /// The time a layer shows of its content, in seconds.
    pub const REMAP: Prop = Prop::layer(15);
    /// How far along the outline it rides a layer sits, by arc length
    /// ([D158]).
    ///
    /// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
    pub const ALONG_PROGRESS: Prop = Prop::layer(16);
    /// The colour of a light ([D159]), or of a sphere's surface ([D160]).
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    pub const COLOR: Prop = Prop::layer(17);
    /// How strong a light is.
    pub const INTENSITY: Prop = Prop::layer(18);
    /// The distance a point or spot light's falloff is measured against, or
    /// a sphere's radius.
    pub const RADIUS: Prop = Prop::layer(19);
    /// The whole angle of a spot light's cone, in degrees.
    pub const CONE: Prop = Prop::layer(20);
    /// How far inside its edge a spot light's cone fades in, in degrees.
    pub const CONE_FEATHER: Prop = Prop::layer(21);
    /// How much of the ambient lights a lit 3D layer takes.
    pub const AMBIENT: Prop = Prop::layer(22);
    /// How much light a lit 3D layer gives back by its angle.
    pub const DIFFUSE: Prop = Prop::layer(23);
    /// How bright a lit 3D layer's highlights are.
    pub const SPECULAR: Prop = Prop::layer(24);
    /// How tight its highlights are.
    pub const SHININESS: Prop = Prop::layer(25);
    /// How much its highlights take its own colour.
    pub const METAL: Prop = Prop::layer(26);
    /// How bright its rim light is.
    pub const RIM: Prop = Prop::layer(27);
    /// How tight its rim is to its grazing edge.
    pub const RIM_POWER: Prop = Prop::layer(28);
    /// How many steps its diffuse shading is cut into.
    pub const BANDS: Prop = Prop::layer(29);
    /// How far its band edges soften, as a share of a step.
    pub const BAND_SOFTNESS: Prop = Prop::layer(30);
    /// How deep a 3D layer's outline is pushed back into a solid ([D161]).
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    pub const EXTRUDE: Prop = Prop::layer(31);
    /// How far a solid's front edge is bevelled.
    pub const BEVEL: Prop = Prop::layer(32);
    /// The colour of a solid's walls and back, over its front's edge.
    pub const SIDE: Prop = Prop::layer(33);
    /// The distance in front of a camera where 3D planes are sharp, in px.
    pub const FOCUS_DISTANCE: Prop = Prop::layer(34);
    /// A camera's lens opening for depth of field, in px; 0 draws sharp.
    pub const APERTURE: Prop = Prop::layer(35);
    /// A multiplier on a camera's depth-of-field blur, 1 by default.
    pub const BLUR_LEVEL: Prop = Prop::layer(36);
    /// How far past its edge a spot light's cone fades out, in degrees
    /// ([D458]).
    ///
    /// [D458]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D458-scenes-of-letters-and-lights-in-space.md
    pub const CONE_SPILL: Prop = Prop::layer(37);
    /// The colour of a lit 3D layer's highlights under white light.
    pub const SPECULAR_COLOR: Prop = Prop::layer(38);
    /// How far back into its depth a solid's bevel goes ([D458]).
    ///
    /// [D458]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D458-scenes-of-letters-and-lights-in-space.md
    pub const BEVEL_DEPTH: Prop = Prop::layer(39);
    /// The colour of the highlights on a solid's walls and bevel.
    pub const SIDE_SPECULAR_COLOR: Prop = Prop::layer(40);
    /// How tight those are.
    pub const SIDE_SHININESS: Prop = Prop::layer(41);
    /// How far a solid's walls stand out from its outline.
    pub const BEVEL_OUT: Prop = Prop::layer(42);
    /// The distance in front of a camera where 3D layers start to show.
    pub const NEAR: Prop = Prop::layer(43);
    /// The distance in front of a camera where they are whole.
    pub const OPAQUE_AT: Prop = Prop::layer(44);
    /// The distance in front of a camera where they are gone.
    pub const CLEAR_AT: Prop = Prop::layer(45);
    /// How far round a cylinder a 3D layer is rolled, in degrees.
    pub const ROLL: Prop = Prop::layer(46);
    /// How far forward from a solid's back its back edge is bevelled.
    pub const BEVEL_BACK: Prop = Prop::layer(47);
    /// How much of a spot light's light its shadows take ([D488]).
    ///
    /// [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md
    pub const SHADOW: Prop = Prop::layer(48);
    /// How wide their soft edge is, as a share of how wide the light shines.
    pub const SHADOW_SOFTNESS: Prop = Prop::layer(49);
    /// How far a surface is let off its own shadow, as such a share.
    pub const SHADOW_BIAS: Prop = Prop::layer(50);
    /// Where the part of a sphere that is drawn starts, in degrees
    /// ([D489]).
    ///
    /// [D489]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md
    pub const SWEEP_START: Prop = Prop::layer(51);
    /// Where it ends.
    pub const SWEEP_END: Prop = Prop::layer(52);
    /// How far a layer seen from behind is lit as its front.
    pub const TWO_SIDED: Prop = Prop::layer(53);

    /// The rows only a 3D layer or a camera may set or animate.
    pub const DEPTH: [Prop; 6] = [
        Prop::Z,
        Prop::ANCHOR_Z,
        Prop::SCALE_Z,
        Prop::ROTATE_X,
        Prop::ROTATE_Y,
        Prop::ORIENT,
    ];

    /// The rows only a camera may set or animate, but for its aim
    /// ([`Prop::AIM`]), which a light that aims takes too.
    pub const CAMERA: [Prop; 9] = [
        Prop::ZOOM,
        Prop::TARGET,
        Prop::TARGET_Z,
        Prop::FOCUS_DISTANCE,
        Prop::APERTURE,
        Prop::BLUR_LEVEL,
        Prop::NEAR,
        Prop::OPAQUE_AT,
        Prop::CLEAR_AT,
    ];

    /// The rows of the point a camera or a light looks at.
    pub const AIM: [Prop; 2] = [Prop::TARGET, Prop::TARGET_Z];

    /// The rows only a light may set or animate; which of them apply to
    /// which kind of light, [`LIGHT_KINDS`](crate::light::LIGHT_KINDS) says.
    pub const LIGHT: [Prop; 9] = [
        Prop::COLOR,
        Prop::INTENSITY,
        Prop::RADIUS,
        Prop::CONE,
        Prop::CONE_FEATHER,
        Prop::CONE_SPILL,
        Prop::SHADOW,
        Prop::SHADOW_SOFTNESS,
        Prop::SHADOW_BIAS,
    ];

    /// The light rows a sphere takes too: its surface's colour and its
    /// radius ([D160]).
    ///
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    pub const SPHERE: [Prop; 2] = [Prop::COLOR, Prop::RADIUS];

    /// The rows only a sphere may set or animate: which part of it is drawn
    /// ([D489]).
    ///
    /// [D489]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md
    pub const SWEEP: [Prop; 2] = [Prop::SWEEP_START, Prop::SWEEP_END];

    /// The rows of a solid ([D161]): only a 3D `rect`, `shapes` or `text` layer
    /// may set or animate them.
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    pub const SOLID: [Prop; 8] = [
        Prop::EXTRUDE,
        Prop::BEVEL,
        Prop::SIDE,
        Prop::BEVEL_DEPTH,
        Prop::SIDE_SPECULAR_COLOR,
        Prop::SIDE_SHININESS,
        Prop::BEVEL_OUT,
        Prop::BEVEL_BACK,
    ];

    /// The material of a 3D layer, how lights shade it: rows only a 3D
    /// layer that draws (not a camera or a light) may set or animate.
    pub const MATERIAL: [Prop; 11] = [
        Prop::AMBIENT,
        Prop::DIFFUSE,
        Prop::SPECULAR,
        Prop::SHININESS,
        Prop::METAL,
        Prop::RIM,
        Prop::RIM_POWER,
        Prop::BANDS,
        Prop::BAND_SOFTNESS,
        Prop::SPECULAR_COLOR,
        Prop::TWO_SIDED,
    ];

    /// The rows only layers that play content may set or animate, each with
    /// the content keys of those layers: the time a composition or a video
    /// shows, the gain of a sound. Validation refuses them on any other
    /// layer; a test keeps the two in step.
    pub const PLAYED: [(Prop, &'static [&'static str]); 2] = [
        (Prop::REMAP, &[crate::key::COMP, crate::key::VIDEO]),
        (Prop::VOLUME, &[crate::key::AUDIO, crate::key::COMP]),
    ];

    const fn layer(index: usize) -> Prop {
        Prop::of(&LAYER, index)
    }

    /// Row `index` of `registry`, for the constants of other registries.
    pub(crate) const fn of(registry: &'static Registry, index: usize) -> Prop {
        assert!(index < registry.rows.len(), "a row of the registry");
        Prop { registry, index }
    }

    /// The layer property called `name`, if there is one.
    pub fn named(name: &str) -> Option<Prop> {
        LAYER.prop(name)
    }

    /// Every layer property, in registry order.
    pub fn all() -> impl Iterator<Item = Prop> {
        LAYER.props()
    }

    /// The property's position in its registry, and in every list kept parallel to it.
    pub fn index(self) -> usize {
        self.index
    }

    /// The registry it belongs to.
    pub fn registry(self) -> &'static Registry {
        self.registry
    }

    /// The property's row.
    pub fn spec(self) -> &'static PropertySpec {
        &self.registry.rows[self.index]
    }

    /// The property's name, as scene files write it.
    pub fn name(self) -> &'static str {
        self.spec().name
    }
}

/// What a track or a preset animates: a whole property, or one component of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Target {
    /// The property.
    pub prop: Prop,
    /// The component, an index into the row's `components`, or `None` for the whole value.
    pub component: Option<usize>,
}

impl Target {
    /// The whole of `prop`.
    pub const fn whole(prop: Prop) -> Target {
        Target {
            prop,
            component: None,
        }
    }

    /// The layer property or component called `name`, if there is one.
    pub fn named(name: &str) -> Option<Target> {
        LAYER.target(name)
    }

    /// The name scene files write: the property's, or its component's.
    pub fn name(self) -> &'static str {
        match self.component {
            None => self.prop.name(),
            Some(i) => self.prop.spec().components[i],
        }
    }

    /// The type of value the target holds: a component is a number.
    pub fn value_type(self) -> ValueType {
        match self.component {
            None => self.prop.spec().ty,
            Some(_) => ValueType::Number,
        }
    }

    /// Whether this target and `other` write the same numbers, so two tracks
    /// on them would fight.
    pub fn overlaps(self, other: Target) -> bool {
        self.prop == other.prop
            && match (self.component, other.component) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }

    /// The value it rests at, out of the property's resting value.
    pub fn rest_of(self, whole: Value) -> Value {
        match self.component {
            None => whole,
            Some(i) => Value::Number(whole.components()[i]),
        }
    }

    /// Whether a lone number sets every component of the target.
    pub fn broadcasts(self) -> bool {
        self.component.is_none() && self.prop.spec().broadcast
    }

    /// Whether the target moves along a path: a spatial property animated whole.
    pub fn moves_in_space(self) -> bool {
        self.component.is_none() && self.prop.spec().spatial
    }
}

/// Every name a layer track may animate: properties, then their components.
pub fn target_names() -> impl Iterator<Item = &'static str> + Clone {
    LAYER.target_names()
}

/// The layer property names in registry order.
pub fn property_names() -> impl Iterator<Item = &'static str> + Clone {
    LAYER.names()
}

#[cfg(test)]
#[path = "../tests/unit/property.rs"]
mod tests;
