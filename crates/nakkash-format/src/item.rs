//! Shape items, effects and finishes: the parts a shape layer draws with,
//! the effects any layer applies and the finishes laid where it lands, each
//! one of a kind from a table ([`SHAPES`], [`EFFECTS`], [`FINISH`]). A kind
//! has its own property [`Registry`], so its values and tracks are checked
//! like a layer's, and its fixed settings, such as a stroke's cap, are names
//! from a list.
//!
//! A scene writes an item as an object whose kind's name is a key:
//! `{"rect":[300,100],"round":12}`. That key holds the kind's primary value,
//! here the rectangle's `size`; a group's holds its items.

use crate::anim::AnimTrack;
use crate::path::Path;
use crate::property::{GROUP, Prop, PropertySpec, Registry, Rest, TRANSFORM_EFFECT};
use crate::table::{self, Named};
use crate::value::{Value, ValueType};

/// What an item does with the items around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Holds items of its own, under its own transform and opacity.
    Group,
    /// Adds an outline to its group, which the paints after it in the group draw.
    Geometry,
    /// Draws the outlines before it in its group and in the groups inside it.
    Paint,
    /// Changes the outlines before it in its group and in the groups inside
    /// it, for every paint that draws them.
    Modifier,
    /// Draws everything before it in its group again, outlines and paints
    /// alike, as copies under transforms and opacities of their own.
    Repeater,
    /// Changes the pixels of the layer it is on, after its content is drawn.
    Effect,
    /// Moves, scales, turns, fades or recolours the parts of a text its
    /// selectors choose, by as much as they choose them.
    Animator,
    /// Chooses how much of each character, word or line an animator applies to.
    Selector,
    /// Moves the colours of its text's `gradient` ([D457]).
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    Gradient,
    /// Cuts what the layer it is on draws, before its effects.
    Mask,
    /// One colour of the gradient a paint draws with.
    Stop,
    /// A point a puppet holds or stiffens its mesh at ([D130]).
    ///
    /// [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md
    Pin,
    /// Drawn under its layer where the layer lands, from the layer's alpha
    /// after effects and transform, and laid on what is below by its own
    /// mode: a shadow ([D99]).
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    Under,
    /// Changes its layer's colours where it lands, keeping its alpha: a
    /// colour overlay ([D99]).
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    Over,
    /// Holds its layer's time on steps: the layer, its content, masks,
    /// effects and own transform are evaluated at the last step at or
    /// before each moment, counted on its canvas's clock, while whether it
    /// shows and where its parents and camera are follow the moment itself
    /// ([D134]). It draws
    /// nothing, so it is not among the effects the layer is drawn with.
    ///
    /// [D134]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D134-a-layer-may-hold-its-time-on-steps.md
    Clock,
}

/// What an item's kind key holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primary {
    /// Items of a table: a group's shapes, an animator's selectors.
    Items(&'static [ItemKind]),
    /// The resting value of the property with this name.
    Property(&'static str),
    /// The choice of the setting with this name.
    Setting(&'static str),
}

/// A fixed setting of an item: one name out of a list.
#[derive(Debug)]
pub struct SettingSpec {
    /// The key scene files write.
    pub name: &'static str,
    /// The names it accepts.
    pub choices: &'static [&'static str],
    /// The choice when the item leaves it out; one of `choices`.
    pub default: &'static str,
    /// What it means, for people and agents.
    pub doc: &'static str,
}

impl SettingSpec {
    /// Where `default` is in `choices`.
    pub fn default_index(&self) -> usize {
        self.choices
            .iter()
            .position(|c| *c == self.default)
            .expect("the default is a choice")
    }
}

impl Named for SettingSpec {
    fn name(&self) -> &str {
        self.name
    }
}

/// One kind of item.
pub struct ItemKind {
    /// The key that makes an object an item of this kind.
    pub name: &'static str,
    /// What it does with the items around it.
    pub role: Role,
    /// Its animatable properties.
    pub registry: &'static Registry,
    /// What the kind's key holds.
    pub primary: Primary,
    /// Its fixed settings.
    pub settings: &'static [SettingSpec],
    /// The key that names another layer it reads, and what it reads of
    /// it, if it reads one: the map a displacement follows, the sound a
    /// spectrum shows.
    pub input: Option<Input>,
    /// The key that names one of the layer's masks, by its id, whose
    /// outline it follows, if it may follow one: the path a spectrum's
    /// bands stand along.
    pub outline: Option<&'static str>,
    /// The key that names the layers its corners rest on, if it pins
    /// corners to layers: a corner pin's `pivots` ([`Pivots`]).
    pub pivots: Option<&'static str>,
    /// Whether what it draws or chooses changes with its layer's time on its
    /// own, with no property animated: particles fly on, wiggled outlines
    /// and selector choices wander as time passes. A layer with a timed effect
    /// is drawn afresh at each moment of its motion blur, rather than drawn
    /// once and moved ([D57]).
    ///
    /// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
    pub timed: bool,
    /// What it draws or does, for people and agents.
    pub doc: &'static str,
}

/// A kind is a fixed entry of the catalogue, so an item shows it by its
/// name: written out in full, with its registry, it overflowed the stack
/// of a scene's debug form at a shape group.
impl std::fmt::Debug for ItemKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ItemKind")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Another layer of the same list an effect reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    /// The key that names the layer.
    pub key: &'static str,
    /// What the effect reads of it.
    pub reads: Reads,
}

/// What an effect reads of the layer its input names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    /// Its drawing, with its effects but not its transform: a layer that
    /// draws.
    Drawing,
    /// Its drawing, as [`Reads::Drawing`], laid on the reading layer's
    /// effect box as the effect's `behaviour` setting says: `stretch`ed
    /// over it or `center`ed on it. A layer's effect box is what its
    /// content fills (a rect, an image's or video's frame, a composition's
    /// canvas), or for content without one (shapes, text) a box the size
    /// of the composition it sits in, centred on its origin. With no layer
    /// named, the reading layer's own drawing before any of its effects
    /// run: what it drew, cut by its masks.
    Laid,
    /// The sound it plays, with its volume: an `audio` layer, or a `comp`
    /// layer for everything its composition plays.
    Sound,
}

impl ItemKind {
    /// The property its key holds, if it holds one.
    pub fn primary_prop(&'static self) -> Option<Prop> {
        match self.primary {
            Primary::Property(name) => {
                Some(self.registry.prop(name).expect("the primary is a property"))
            }
            Primary::Items(_) | Primary::Setting(_) => None,
        }
    }

    /// The index of the setting its key holds, if it holds one.
    pub fn primary_setting(&self) -> Option<usize> {
        match self.primary {
            Primary::Setting(name) => {
                Some(table::position(self.settings, name).expect("the primary is a setting"))
            }
            Primary::Items(_) | Primary::Property(_) => None,
        }
    }

    /// The table its key's items come from, if it holds items.
    pub fn items(&self) -> Option<&'static [ItemKind]> {
        match self.primary {
            Primary::Items(kinds) => Some(kinds),
            Primary::Property(_) | Primary::Setting(_) => None,
        }
    }

    /// The name of the property or setting its key holds, if any.
    pub fn primary_name(&self) -> Option<&'static str> {
        match self.primary {
            Primary::Property(name) | Primary::Setting(name) => Some(name),
            Primary::Items(_) => None,
        }
    }

    /// The setting called `name`, if the kind has one.
    pub fn setting(&self, name: &str) -> Option<&'static SettingSpec> {
        table::lookup(self.settings, name)
    }
}

/// A kind is a row of its table, so two kinds are equal when they are the same row.
impl PartialEq for ItemKind {
    fn eq(&self, other: &ItemKind) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for ItemKind {}

impl Named for ItemKind {
    fn name(&self) -> &str {
        self.name
    }
}

/// One shape item or effect, as a scene sets it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Its kind.
    pub kind: &'static ItemKind,
    /// A name to address it by, unique among the layer's items.
    pub id: Option<String>,
    /// Resting values it sets, by property, the primary first.
    pub values: Vec<(Prop, Value)>,
    /// The choice of each of the kind's settings, an index into its
    /// `choices`, in the kind's order.
    pub settings: Vec<usize>,
    /// A group's items, in order: the first draws on top.
    pub items: Vec<Item>,
    /// Its tracks, against the kind's registry.
    pub anim: Vec<AnimTrack>,
    /// Left out of the frame, yet kept in the scene.
    pub hidden: bool,
    /// The id of the layer its kind's input key names, in the same list.
    pub input: Option<String>,
    /// The id of the mask its kind's outline key names, among its layer's.
    pub outline: Option<String>,
    /// The layers its kind's pivots key names, in the same list.
    pub pivots: Option<Pivots>,
}

/// The orders in which the parts of a staggered text animator, or the
/// copies of a staggered repeater, take their turns: from the first, from
/// the last, outward from the middle, inward from both ends, or shuffled
/// by a seed; or by a sequence of numbers that is always the same ([D456]):
/// one after another drawn from those left, or each at a turn of its own,
/// which several may share.
///
/// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
pub const ORDERS: [&str; 7] = [
    "first",
    "last",
    "center",
    "edges",
    "random",
    "drawn",
    "scattered",
];

/// Where a character a text animator changes sits in the room its own
/// character took (the animator's `char-align`): at its start, its middle,
/// its end, or in a room of its own advance (`kerning`).
pub const CHAR_ALIGNS: [&str; 4] = ["left", "center", "right", "kerning"];

/// The suffixes of the four corner pivots `nakkash ml track … --corners`
/// writes after a pivot's id, in corner order: top left, then clockwise
/// ([D88]).
///
/// [D88]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D088-a-track-is-baked-once-and-applied-as-keys-on-pivots.md
pub const CORNER_SUFFIXES: [&str; 4] = ["tl", "tr", "br", "bl"];

/// The four layers a corner pin's corners rest on, as a scene names them
/// ([D89]): each corner rests where its layer's anchor lands.
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pivots {
    /// The corner pivots of the pivot with this id: `<id>-tl`, `<id>-tr`,
    /// `<id>-br` and `<id>-bl` ([`CORNER_SUFFIXES`]).
    Corners(String),
    /// Four layers by id: top left, top right, bottom right, bottom left.
    Each([String; 4]),
}

impl Pivots {
    /// The ids of the four layers, top left first and clockwise.
    pub fn ids(&self) -> [String; 4] {
        match self {
            Pivots::Corners(id) => CORNER_SUFFIXES.map(|suffix| format!("{id}-{suffix}")),
            Pivots::Each(ids) => ids.clone(),
        }
    }
}

impl Item {
    /// The resting value it sets for `prop`, if any.
    pub fn value(&self, prop: Prop) -> Option<&Value> {
        self.values.iter().find(|(p, _)| *p == prop).map(|(_, v)| v)
    }

    /// Where `prop` rests on this item: the value it sets, else the registry's.
    ///
    /// # Panics
    /// If the row rests on a layer's box, which no item property does.
    pub fn rest(&self, prop: Prop) -> Value {
        match (self.value(prop), &prop.spec().rest) {
            (Some(value), _) => value.clone(),
            (None, Rest::Value(value)) => value.clone(),
            (None, rest) => unreachable!("an item property rests at a value, not {rest:?}"),
        }
    }

    /// The choice of the setting called `name`.
    ///
    /// # Panics
    /// If its kind has no setting called `name`.
    pub fn setting(&self, name: &str) -> &'static str {
        let at = table::position(self.kind.settings, name).expect("a setting of the kind");
        self.kind.settings[at].choices[self.settings[at]]
    }
}

const fn number(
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

/// `spec` with its running total read by effects as well as its value
/// ([`PropertySpec::integral`]).
const fn integrated(mut spec: PropertySpec) -> PropertySpec {
    spec.integral = true;
    spec
}

const fn opacity(doc: &'static str) -> PropertySpec {
    number("opacity", 1.0, Some((0.0, 1.0)), doc)
}

const fn color(name: &'static str, rest: [f64; 4], doc: &'static str) -> PropertySpec {
    PropertySpec {
        name,
        ty: ValueType::Color,
        rest: Rest::Value(Value::Color(rest)),
        components: &[],
        range: Some((0.0, 1.0)),
        broadcast: false,
        spatial: false,
        integral: false,
        doc,
    }
}

const fn size(doc: &'static str) -> PropertySpec {
    PropertySpec {
        name: "size",
        ty: ValueType::Point,
        rest: Rest::Value(Value::Point([100.0, 100.0])),
        components: &["width", "height"],
        range: Some((0.0, f64::INFINITY)),
        broadcast: false,
        spatial: false,
        integral: false,
        doc,
    }
}

const fn centre(doc: &'static str) -> PropertySpec {
    PropertySpec {
        name: "position",
        ty: ValueType::Point,
        rest: Rest::Value(Value::Point([0.0, 0.0])),
        components: &["x", "y"],
        range: None,
        broadcast: false,
        spatial: true,
        integral: false,
        doc,
    }
}

const WHITE: [f64; 4] = [1.0, 1.0, 1.0, 1.0];

/// Which way the outline of a rectangle, an ellipse or a star runs.
const DIRECTION: SettingSpec = SettingSpec {
    name: "direction",
    choices: &["clockwise", "counterclockwise"],
    default: "clockwise",
    doc: "which way the outline runs from its first point, which a trim follows",
};

/// The properties of a rectangle.
pub static RECT: Registry = Registry {
    kind: "rect",
    rows: &[
        size("width and height in px"),
        centre("the rectangle's centre, in px of its group"),
        number(
            "round",
            0.0,
            Some((0.0, f64::INFINITY)),
            "corner radius in px; at most half the shorter side takes effect",
        ),
    ],
};

/// The properties of an ellipse.
pub static ELLIPSE: Registry = Registry {
    kind: "ellipse",
    rows: &[
        size("width and height in px"),
        centre("the ellipse's centre, in px of its group"),
    ],
};

/// The properties of a star or a polygon.
pub static STAR: Registry = Registry {
    kind: "star",
    rows: &[
        number(
            "points",
            5.0,
            Some((0.0, 100.0)),
            "how many points a star has, or corners a polygon; the whole part counts",
        ),
        centre("the shape's centre, in px of its group"),
        number(
            "rotate",
            0.0,
            None,
            "how far the shape is turned, clockwise in degrees; at 0 its first point is \
             straight up from `position`",
        ),
        number(
            "outer-radius",
            100.0,
            Some((0.0, f64::INFINITY)),
            "how far the points, or a polygon's corners, are from `position`, in px",
        ),
        number(
            "inner-radius",
            50.0,
            Some((0.0, f64::INFINITY)),
            "how far a star's inner corners, between its points, are from `position`, in px",
        ),
        number(
            "outer-roundness",
            0.0,
            None,
            "how round the points, or a polygon's corners, are: each one's handles run along \
             the circle through it, as long as this share of a quarter of the arc to the next \
             point; negative loops them inwards",
        ),
        number(
            "inner-roundness",
            0.0,
            None,
            "how round a star's inner corners are, as `outer-roundness` is for its points",
        ),
    ],
};

/// The properties of a free path.
pub static PATH: Registry = Registry {
    kind: "path",
    rows: &[PropertySpec {
        name: "path",
        ty: ValueType::Path,
        rest: Rest::Value(Value::Path(Path::EMPTY)),
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc: "the outline, as SVG path data in px of its group; keys of one track \
              may differ in vertex count and closure",
    }],
};

/// The properties of a fill.
pub static FILL: Registry = Registry {
    kind: "fill",
    rows: &[
        color("color", WHITE, "the colour inside the outlines"),
        opacity("how opaque the fill is, 0 to 1"),
    ],
};

/// The properties of a stroke.
pub static STROKE: Registry = Registry {
    kind: "stroke",
    rows: &[
        color("color", WHITE, "the colour along the outlines"),
        opacity("how opaque the stroke is, 0 to 1"),
        number(
            "width",
            2.0,
            Some((0.0, f64::INFINITY)),
            "line width in px, centred on the outline",
        ),
        number(
            "miter",
            4.0,
            Some((1.0, f64::INFINITY)),
            "how far a `miter` join may reach, in line widths, before it is bevelled",
        ),
        dash(
            "dash",
            "the length of the first dash in px; with every length 0 the line is solid",
        ),
        dash("gap", "the length of the gap after the first dash in px"),
        dash("dash-2", "the length of the second dash in px"),
        dash("gap-2", "the length of the gap after the second dash in px"),
        dash("dash-3", "the length of the third dash in px"),
        dash("gap-3", "the length of the gap after the third dash in px"),
        number(
            "dash-offset",
            0.0,
            None,
            "how far into the dashes the line starts, in px; growing, it moves them back along it",
        ),
        taper_length("taper-start-length", "start"),
        taper_length("taper-end-length", "end"),
        taper_width("taper-start-width", "start"),
        taper_width("taper-end-width", "end"),
        taper_ease("taper-start-ease", "start"),
        taper_ease("taper-end-ease", "end"),
        WAVE_AMOUNT,
        WAVELENGTH,
        WAVE_PHASE,
    ],
};

/// How far from one end of each line a stroke draws its taper reaches
/// ([D124]), 0 at rest: no taper.
///
/// [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md
const fn taper_length(name: &'static str, end: &'static str) -> PropertySpec {
    number(
        name,
        0.0,
        Some((0.0, f64::INFINITY)),
        match end.as_bytes() {
            b"start" => {
                "how far from the start of each line the width ramps up, in `taper-units`: a share \
                 of the line's length, 0 to 1, or px"
            }
            _ => {
                "how far from the end of each line the width ramps down, in `taper-units`: a share \
                 of the line's length, 0 to 1, or px"
            }
        },
    )
}

/// The width a stroke's taper narrows one end of each line to, a share of
/// its width, 0 at rest: a point.
const fn taper_width(name: &'static str, end: &'static str) -> PropertySpec {
    number(
        name,
        0.0,
        Some((0.0, 1.0)),
        match end.as_bytes() {
            b"start" => "the width at the start of each line, a share of `width`, 0 to 1",
            _ => "the width at the end of each line, a share of `width`, 0 to 1",
        },
    )
}

/// The ease of a stroke's taper at one end, 0 at rest: a straight ramp.
const fn taper_ease(name: &'static str, end: &'static str) -> PropertySpec {
    number(
        name,
        0.0,
        Some((-1.0, 1.0)),
        match end.as_bytes() {
            b"start" => {
                "the shape of the start's ramp, -1 to 1: 0 straight, towards 1 rounder, towards -1 \
                 more pointed"
            }
            _ => {
                "the shape of the end's ramp, -1 to 1: 0 straight, towards 1 rounder, towards -1 \
                 more pointed"
            }
        },
    )
}

/// How deep a stroke's wave narrows its width, 0 at rest: no wave.
const WAVE_AMOUNT: PropertySpec = number(
    "wave-amount",
    0.0,
    Some((0.0, 1.0)),
    "how deep the wave's troughs narrow the width, a share of it, 0 to 1",
);

/// How long one of a stroke's waves is.
const WAVELENGTH: PropertySpec = number(
    "wavelength",
    50.0,
    Some((0.0, f64::INFINITY)),
    "the length of one wave, in `wave-units`: px, or waves to each line",
);

/// Where along its wave each line a stroke draws starts.
const WAVE_PHASE: PropertySpec = number(
    "wave-phase",
    0.0,
    None,
    "how far into the wave each line starts, in degrees; growing, it moves the crests back \
     towards the start",
);

/// One length of a stroke's dashes, in px, 0 at rest.
const fn dash(name: &'static str, doc: &'static str) -> PropertySpec {
    number(name, 0.0, Some((0.0, f64::INFINITY)), doc)
}

/// The properties of a gradient fill: where its gradient runs. Its colours
/// are its `stop` items.
pub static GRADIENT_FILL: Registry = Registry {
    kind: "gradient-fill",
    rows: &[
        opacity("how opaque the fill is, 0 to 1"),
        point(
            "start",
            [0.0, 0.0],
            &[],
            false,
            "where offset 0 lies, in px of the group: a linear gradient's start, a radial one's centre",
        ),
        point(
            "end",
            [100.0, 0.0],
            &[],
            false,
            "where offset 1 lies, in px of the group: a linear gradient's end, a point on a radial \
             one's outer circle",
        ),
        number(
            "highlight",
            0.0,
            Some((-1.0, 1.0)),
            "a radial gradient's focus: how far out from `start` offset 0 lies, a share of the radius",
        ),
        number(
            "highlight-angle",
            0.0,
            None,
            "the direction of a radial gradient's focus, in degrees clockwise from `start` to `end`",
        ),
    ],
};

/// The properties of a gradient stroke: a stroke's, and where its gradient
/// runs. Its colours are its `stop` items.
pub static GRADIENT_STROKE: Registry = Registry {
    kind: "gradient-stroke",
    rows: &[
        opacity("how opaque the stroke is, 0 to 1"),
        point(
            "start",
            [0.0, 0.0],
            &[],
            false,
            "where offset 0 lies, in px of the group: a linear gradient's start, a radial one's centre",
        ),
        point(
            "end",
            [100.0, 0.0],
            &[],
            false,
            "where offset 1 lies, in px of the group: a linear gradient's end, a point on a radial \
             one's outer circle",
        ),
        number(
            "highlight",
            0.0,
            Some((-1.0, 1.0)),
            "a radial gradient's focus: how far out from `start` offset 0 lies, a share of the radius",
        ),
        number(
            "highlight-angle",
            0.0,
            None,
            "the direction of a radial gradient's focus, in degrees clockwise from `start` to `end`",
        ),
        number(
            "width",
            2.0,
            Some((0.0, f64::INFINITY)),
            "line width in px, centred on the outline",
        ),
        number(
            "miter",
            4.0,
            Some((1.0, f64::INFINITY)),
            "how far a `miter` join may reach, in line widths, before it is bevelled",
        ),
        dash(
            "dash",
            "the length of the first dash in px; with every length 0 the line is solid",
        ),
        dash("gap", "the length of the gap after the first dash in px"),
        dash("dash-2", "the length of the second dash in px"),
        dash("gap-2", "the length of the gap after the second dash in px"),
        dash("dash-3", "the length of the third dash in px"),
        dash("gap-3", "the length of the gap after the third dash in px"),
        number(
            "dash-offset",
            0.0,
            None,
            "how far into the dashes the line starts, in px; growing, it moves them back along it",
        ),
        taper_length("taper-start-length", "start"),
        taper_length("taper-end-length", "end"),
        taper_width("taper-start-width", "start"),
        taper_width("taper-end-width", "end"),
        taper_ease("taper-start-ease", "start"),
        taper_ease("taper-end-ease", "end"),
        WAVE_AMOUNT,
        WAVELENGTH,
        WAVE_PHASE,
    ],
};

/// What a stroke's taper lengths count ([D124]).
///
/// [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md
const TAPER_UNITS: SettingSpec = SettingSpec {
    name: "taper-units",
    choices: &["share", "px"],
    default: "share",
    doc: "what `taper-start-length` and `taper-end-length` count: `share` of each line's length, \
          or `px`",
};

/// What a stroke's lengths are measured in ([D128]).
///
/// [D128]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D128-a-stroke-width-may-be-measured-on-the-screen.md
const WIDTH_SPACE: SettingSpec = SettingSpec {
    name: "width-space",
    choices: &["layer", "screen", "canvas"],
    default: "layer",
    doc: "what the width, dash lengths and px taper and wave lengths are measured in: `layer`, \
          the layer's own units, scaled with it and by a camera's distance; `screen`, px of \
          the frame at any scale or distance; or `canvas`, for a 3D layer px of the \
          composition it sits in at any distance, for a flat one as `layer`",
};

/// Whether a paint draws under or over earlier paints in its group.
const PAINT_COMPOSITE: SettingSpec = SettingSpec {
    name: "composite",
    choices: &["below", "above"],
    default: "below",
    doc: "`below` paints under earlier paints in its group; `above` paints over them",
};

/// How a gradient mixes two stops that are not equally opaque.
const STOP_MIX: SettingSpec = SettingSpec {
    name: "mix",
    choices: &["premultiplied", "straight"],
    default: "premultiplied",
    doc: "what mixes between stops that are not equally opaque: `premultiplied`, each colour \
          weighs as much as it is opaque; `straight`, colour and opacity mix apart, so the colour \
          of a clear stop shows near it",
};

/// What a gradient shows before its start and after its end.
const PAST_ENDS: SettingSpec = SettingSpec {
    name: "past-ends",
    choices: &["hold", "repeat", "mirror"],
    default: "hold",
    doc: "what shows before `start` and after `end`: `hold`, the end colours; `repeat`, the \
          gradient again; `mirror`, again with every other one backwards",
};

/// What a stroke's wavelength counts.
const WAVE_UNITS: SettingSpec = SettingSpec {
    name: "wave-units",
    choices: &["px", "cycles"],
    default: "px",
    doc: "what `wavelength` counts: `px` from crest to crest, or `cycles`, waves to each line",
};

/// The properties of a gradient's colour stop.
pub static STOP: Registry = Registry {
    kind: "stop",
    rows: &[
        color("color", WHITE, "the colour at `offset`"),
        number(
            "offset",
            0.0,
            Some((0.0, 1.0)),
            "where the colour lies, from 0 at the gradient's start to 1 at its end",
        ),
        opacity("how opaque the colour is, 0 to 1"),
    ],
};

/// Every kind of gradient stop.
pub static STOPS: [ItemKind; 1] = [ItemKind {
    name: "stop",
    role: Role::Stop,
    registry: &STOP,
    primary: Primary::Property("color"),
    settings: &[],
    input: None,
    outline: None,
    pivots: None,
    timed: false,
    doc: "one colour of the gradient its paint draws with",
}];

/// The properties of the fill effect.
pub static FILL_EFFECT: Registry = Registry {
    kind: "fill effect",
    rows: &[
        color(
            "color",
            WHITE,
            "the colour every drawn pixel of the layer takes",
        ),
        opacity("how much of the colour shows over the layer, 0 to 1"),
        number(
            "layer-opacity",
            1.0,
            Some((0.0, 1.0)),
            "how opaque the filled layer stays, 0 to 1: the effect's result, colour and alpha, \
             is faded by it, as an imported fill fades its layer by its opacity",
        ),
    ],
};

/// The properties of the solid composite.
pub static SOLID_COMPOSITE: Registry = Registry {
    kind: "solid-composite",
    rows: &[
        number(
            "source-opacity",
            1.0,
            Some((0.0, 1.0)),
            "how opaque the layer is over the solid, 0 to 1",
        ),
        color("color", WHITE, "the solid's colour"),
        opacity("how opaque the solid is, 0 to 1"),
    ],
};

/// How the solid composite lays the layer over its solid, by the names of
/// the rasteriser's operations; the first is the default.
const SOLID_COMPOSITE_MODES: &[&str] = &[
    "normal",
    "add",
    "multiply",
    "screen",
    "overlay",
    "soft-light",
    "hard-light",
    "color-dodge",
    "color-burn",
    "darken",
    "lighten",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
];

/// The properties of the composite-original effect.
pub static COMPOSITE_ORIGINAL: Registry = Registry {
    kind: "composite-original",
    rows: &[opacity(
        "how much of the pre-effect original shows in the composite, 0 to 1",
    )],
};

/// How `composite-original` combines the layer's pre-effect original with the pixels
/// before this effect; the first is the default.
const COMPOSITE_MODES: &[&str] = &[
    "in-front",
    "behind",
    "copy",
    "darken",
    "multiply",
    "linear-burn",
    "color-burn",
    "add",
    "lighten",
    "screen",
    "color-dodge",
    "overlay",
    "soft-light",
    "hard-light",
    "linear-light",
    "vivid-light",
    "pin-light",
    "hard-mix",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "stencil-alpha",
    "stencil-luma",
    "silhouette-alpha",
    "silhouette-luma",
    "alpha-add",
    "premultiplied-over",
];

/// The properties of the tint effect.
pub static TINT: Registry = Registry {
    kind: "tint",
    rows: &[
        color("black", [0.0, 0.0, 0.0, 1.0], "the colour black maps to"),
        color("white", [1.0, 1.0, 1.0, 1.0], "the colour white maps to"),
        number(
            "amount",
            1.0,
            Some((-3.0, 1.0)),
            "how much of the tint replaces the colours, 1 all; below 0 they move away from it",
        ),
    ],
};

/// The properties of `tritone`.
pub static TRITONE: Registry = Registry {
    kind: "tritone",
    rows: &[
        color("shadows", [0.0, 0.0, 0.0, 1.0], "the colour black maps to"),
        color(
            "midtones",
            [0.498_039, 0.392_157, 0.274_51, 1.0],
            "the colour mid grey maps to",
        ),
        color(
            "highlights",
            [1.0, 1.0, 1.0, 1.0],
            "the colour white maps to",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the original colour stays, 0 to 1",
        ),
    ],
};

/// The properties of `posterize`.
pub static POSTERIZE: Registry = Registry {
    kind: "posterize",
    rows: &[number(
        "level",
        7.0,
        Some((2.0, 255.0)),
        "how many levels each colour channel keeps, a whole number",
    )],
};

/// The properties of `add-noise`.
pub static ADD_NOISE: Registry = Registry {
    kind: "add-noise",
    rows: &[
        number(
            "amount",
            0.0,
            Some((0.0, 1.0)),
            "how far noise moves a colour level at most, 0 to 1",
        ),
        number(
            "seed",
            0.0,
            Some((0.0, 100_000.0)),
            "which pattern of draws it takes at each moment; layers with the same seed draw alike",
        ),
    ],
};

/// The properties of particles.
pub static PARTICLES: Registry = Registry {
    kind: "particles",
    rows: &[
        integrated(number(
            "rate",
            40.0,
            Some((0.0, 100_000.0)),
            "how many particles are born a second; it acts on births only, so \
             a rate keyed to 0 stops them and those alive live out their `longevity`",
        )),
        number(
            "longevity",
            2.0,
            Some((0.0, 3_000.0)),
            "how long each lives, in seconds",
        ),
        point(
            "position",
            [0.0, 0.0],
            &[],
            false,
            "the producer's centre, in px of the layer",
        ),
        number(
            "radius-x",
            3.0,
            Some((0.0, 10_000.0)),
            "how far across from `position` particles are born, in px",
        ),
        number(
            "radius-y",
            3.0,
            Some((0.0, 10_000.0)),
            "how far up or down from `position` particles are born, in px",
        ),
        number(
            "velocity",
            100.0,
            None,
            "how fast particles leave, in px a second",
        ),
        number(
            "gravity",
            100.0,
            None,
            "how fast they fall faster, in px a second each second; less than 0 rises",
        ),
        number(
            "resistance",
            0.0,
            Some((0.0, 1_000.0)),
            "how much of their speed they lose, a share each second",
        ),
        number(
            "direction",
            0.0,
            None,
            "where `direction` particles fly, in degrees clockwise from up",
        ),
        number(
            "extra",
            1.0,
            Some((0.0, 100.0)),
            "how far speeds and directions vary",
        ),
        number(
            "birth-size",
            4.0,
            Some((0.0, 10_000.0)),
            "how wide a particle is at birth, in px",
        ),
        number(
            "death-size",
            10.0,
            Some((0.0, 10_000.0)),
            "how wide it is at death, in px",
        ),
        number(
            "size-variation",
            0.5,
            Some((0.0, 1.0)),
            "how far sizes vary, as a share",
        ),
        number(
            "max-opacity",
            0.75,
            Some((0.0, 1.0)),
            "the most a particle shows",
        ),
        color(
            "birth-color",
            [0.98, 0.98, 0.125, 1.0],
            "its colour at birth",
        ),
        color(
            "death-color",
            [0.784, 0.063, 0.063, 1.0],
            "its colour at death",
        ),
        number(
            "seed",
            0.0,
            Some((0.0, 100_000.0)),
            "which particles they are",
        ),
        number(
            "streak",
            1.0 / 24.0,
            Some((0.0, 10.0)),
            "how far back in time a `line` particle reaches along its path, in seconds: \
             one frame of the composition, as imported `.aep` line particles draw",
        ),
        number(
            "inherit-velocity",
            0.0,
            Some((-100.0, 100.0)),
            "share of the producer's velocity inherited by newly born particles",
        ),
    ],
};

/// The properties of a starfield ([D138]).
///
/// [D138]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D138-a-starfield-flies-its-layer-grid-towards-the-viewer.md
pub static STARFIELD: Registry = Registry {
    kind: "starfield",
    rows: &[
        number(
            "scatter",
            100.0,
            Some((-10_000.0, 10_000.0)),
            "how far each star strays from its grid point, in % of a cell",
        ),
        number(
            "speed",
            1.0,
            Some((-100.0, 100.0)),
            "how many passes of the depths the field flies a second, from the layer's \
             plane to a quarter of its depth; below 0 it flies away",
        ),
        number(
            "phase",
            0.0,
            Some((-1_000_000.0, 1_000_000.0)),
            "how far through a pass the field is, in degrees: 360 is one pass",
        ),
        number(
            "spacing",
            4.0,
            Some((0.01, 1_000.0)),
            "how far apart the grid's stars are, in units of 3 px",
        ),
        number(
            "size",
            100.0,
            Some((0.0, 10_000.0)),
            "how large the stars are, in % of 3 px across on the layer's plane",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the layer's own drawing is mixed back in, 0 to 1",
        ),
    ],
};

/// The properties of the displacement map.
pub static DISPLACEMENT_MAP: Registry = Registry {
    kind: "displacement-map",
    rows: &[
        number(
            "horizontal",
            5.0,
            Some((-32_000.0, 32_000.0)),
            "the farthest a pixel moves across, in px",
        ),
        number(
            "vertical",
            5.0,
            Some((-32_000.0, 32_000.0)),
            "the farthest a pixel moves up or down, in px",
        ),
        number(
            "horizontal-rest",
            0.5,
            Some((-100.0, 100.0)),
            "the level of the map that moves nothing across; a clear map is at it",
        ),
        number(
            "vertical-rest",
            0.5,
            Some((-100.0, 100.0)),
            "the level of the map that moves nothing up or down; a clear map is at it",
        ),
        number(
            "zoom",
            0.0,
            Some((-100.0, 100.0)),
            "how much nearer to `center` each pixel is read where the level of `zoom-from` is 1, as \
             a share of how far it is",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the point `zoom` draws the layer out from, in px of the layer",
        ),
    ],
};

/// The properties of `set-matte`: none, its choices are settings.
pub static SET_MATTE: Registry = Registry {
    kind: "set-matte",
    rows: &[],
};

/// The properties of `shift-channels`: none, its choices are settings.
pub static SHIFT_CHANNELS: Registry = Registry {
    kind: "shift-channels",
    rows: &[],
};

/// The levels a channel may be taken from, the channel's own first.
macro_rules! shift_levels {
    ($own:literal, $($other:literal),*) => {
        &[$own, $($other,)* "luminance", "hue", "lightness", "saturation", "full", "off"]
    };
}

/// The levels a matte may be taken from: alpha, the default, then the
/// colours, luminance, hue, lightness and saturation, then fixed full and
/// off.
const MATTE_LEVELS: &[&str] = &[
    "alpha",
    "red",
    "green",
    "blue",
    "luminance",
    "hue",
    "lightness",
    "saturation",
    "full",
    "off",
];

/// The properties every sound-reading effect shares, in order: where it
/// stands, how tall and thick it draws, the window of sound it reads, and
/// its colours.
macro_rules! sound_rows {
    ($($extra:expr),* $(,)?) => {
        &[
            point("start", [0.0, 0.0], &["start-x", "start-y"], false, "where the line starts, \
                   or the circle's centre, in px of the layer"),
            point("end", [200.0, 0.0], &["end-x", "end-y"], false, "where the line ends, or a \
                   point of the circle, in px of the layer"),
            number("height", 480.0, Some((0.0, 32_000.0)), "how far the loudest it draws \
                    reaches from the line, in px"),
            number("duration", 90.0, Some((1.0, 30_000.0)), "how much sound it reads about the \
                    layer's time, in ms"),
            number("offset", 0.0, Some((-30_000.0, 30_000.0)), "how far after the layer's time the \
                    window is centred, in ms"),
            number("thickness", 3.0, Some((0.0, 4_000.0)), "how thick a line, bar or dot is, in px"),
            number("softness", 0.5, Some((0.0, 1.0)), "how much of a line's thickness fades out \
                    at its edges, 0 to 1"),
            color("inside-color", [1.0, 1.0, 1.0, 1.0], "the colour at the line"),
            color("outside-color", [1.0, 1.0, 1.0, 1.0], "the colour at the far ends"),
            $($extra,)*
        ]
    };
}

/// The properties of `audio-spectrum`.
pub static AUDIO_SPECTRUM: Registry = Registry {
    kind: "audio-spectrum",
    rows: sound_rows!(
        number(
            "from",
            20.0,
            Some((1.0, 48_000.0)),
            "the lowest frequency, in Hz"
        ),
        number(
            "to",
            2_000.0,
            Some((1.0, 48_000.0)),
            "the highest frequency, in Hz"
        ),
        number(
            "bands",
            64.0,
            Some((1.0, 4_096.0)),
            "how many frequencies it shows"
        ),
        number(
            "hue",
            0.0,
            None,
            "how far the hue turns from the first band to the last, in \
                degrees"
        ),
    ),
};

/// The properties of `audio-waveform`.
pub static AUDIO_WAVEFORM: Registry = Registry {
    kind: "audio-waveform",
    rows: sound_rows!(number(
        "samples",
        32.0,
        Some((2.0, 4_096.0)),
        "how many points of the wave it draws"
    )),
};

/// The properties of `motion-tile`.
pub static MOTION_TILE: Registry = Registry {
    kind: "motion-tile",
    rows: &[
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "where a tile is centred, in px of the layer",
        ),
        number(
            "tile-width",
            1.0,
            Some((0.0, 1.0)),
            "a tile's width, as a share of the layer's box",
        ),
        number(
            "tile-height",
            1.0,
            Some((0.0, 1.0)),
            "a tile's height, as a share of the layer's box",
        ),
        number(
            "output-width",
            1.0,
            Some((0.0, 300.0)),
            "how wide the tiles reach, as a share of the box, about its middle",
        ),
        number(
            "output-height",
            1.0,
            Some((0.0, 300.0)),
            "how high the tiles reach, as a share of the box, about its middle",
        ),
        number(
            "phase",
            0.0,
            None,
            "how far every other column or row shifts, in degrees; a turn is a tile",
        ),
    ],
};

/// The properties of `wrap`.
pub static WRAP: Registry = Registry {
    kind: "wrap",
    rows: &[
        point(
            "to",
            [0.0, 0.0],
            &[],
            false,
            "where the middle of the layer's box moves to, in px of the layer",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the layer stays as it was",
        ),
    ],
};

/// The properties of `turbulent-displace`.
pub static TURBULENT_DISPLACE: Registry = Registry {
    kind: "turbulent-displace",
    rows: &[
        number(
            "amount",
            50.0,
            Some((-10_000.0, 10_000.0)),
            "how far pixels move, in percent of `size`",
        ),
        number(
            "size",
            100.0,
            Some((2.0, 1_000.0)),
            "how wide the noise's cells are, in px",
        ),
        point(
            "offset",
            [0.0, 0.0],
            &[],
            false,
            "where the noise is centred, in px of the layer",
        ),
        number(
            "complexity",
            1.0,
            Some((1.0, 10.0)),
            "how many octaves the noise sums",
        ),
        number(
            "evolution",
            0.0,
            None,
            "how far the noise has evolved, in degrees; a turn is a cell",
        ),
        number("seed", 0.0, Some((0.0, 100_000.0)), "which noise it is"),
    ],
};

/// The properties of `wave-warp`.
pub static WAVE_WARP: Registry = Registry {
    kind: "wave-warp",
    rows: &[
        number(
            "height",
            10.0,
            Some((-10_000.0, 10_000.0)),
            "how far pixels move from peak to trough, in px of the layer",
        ),
        number(
            "width",
            50.0,
            Some((1.0, 100_000.0)),
            "the wavelength from crest to crest, in px of the layer",
        ),
        number(
            "direction",
            90.0,
            None,
            "the direction the waves travel, in degrees clockwise from straight up",
        ),
        number(
            "speed",
            1.0,
            None,
            "how many wavelengths the waves move each second",
        ),
        number(
            "phase",
            0.0,
            None,
            "where along its wave the layer starts, in degrees",
        ),
    ],
};

/// The properties of `lens`.
pub static LENS: Registry = Registry {
    kind: "lens",
    rows: &[
        number(
            "radius",
            0.0,
            Some((0.0, 100_000.0)),
            "the lens' radius, in px of the layer; at 0 nothing shows",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the lens' centre, in px of the layer",
        ),
        number(
            "convergence",
            1.0,
            Some((-2.0, 1.0)),
            "how strongly it bends: 1 swells the middle as a sphere does, 0 not at all, \
             below 0 squeezes it, -2 the most",
        ),
    ],
};

/// The properties of `spherize`.
pub static SPHERIZE: Registry = Registry {
    kind: "spherize",
    rows: &[
        number(
            "radius",
            0.0,
            Some((0.0, 32_000.0)),
            "the sphere's radius, in px of the layer; at 0 nothing changes",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the sphere's centre, in px of the layer",
        ),
    ],
};

/// The properties of `page-turn`.
pub static PAGE_TURN: Registry = Registry {
    kind: "page-turn",
    rows: &[
        point(
            "position",
            [0.0, 0.0],
            &[],
            false,
            "a point of the fold line, in px of the layer",
        ),
        number(
            "direction",
            0.0,
            None,
            "which way the page turns, in degrees clockwise from up: the side of the \
                fold line it points to lies flat, the other side curls",
        ),
        number(
            "radius",
            50.0,
            Some((0.0, 32_000.0)),
            "the radius of the cylinder the page rolls round, in px of the layer",
        ),
    ],
};

/// The properties of `mirror`.
pub static MIRROR: Registry = Registry {
    kind: "mirror",
    rows: &[
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "a point of the line it reflects across, in px of the layer",
        ),
        number(
            "angle",
            0.0,
            None,
            "which way the reflected side faces, in degrees clockwise: at 0 the \
                line is upright and the right side shows the left",
        ),
    ],
};

/// The properties of `polar-coordinates`.
pub static POLAR_COORDINATES: Registry = Registry {
    kind: "polar-coordinates",
    rows: &[number(
        "interpolation",
        0.0,
        Some((0.0, 1.0)),
        "how far each pixel goes towards where the conversion takes it",
    )],
};

/// The properties of `lens-distortion`.
pub static LENS_DISTORTION: Registry = Registry {
    kind: "lens-distortion",
    rows: &[
        number(
            "field-of-view",
            0.0,
            Some((0.0, 180.0)),
            "how wide the lens sees across the span `field` names, in degrees; 0 bends \
             nothing",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "where the lens's axis meets the layer, in px of the layer",
        ),
    ],
};

/// The properties of `bezier-warp`: its twelve points, each in px it
/// moves from where it rests on the layer's box: the corners, and the
/// handles a third of the way along each side.
pub static BEZIER_WARP: Registry = Registry {
    kind: "bezier-warp",
    rows: &[
        point(
            "top-left",
            [0.0, 0.0],
            &[],
            false,
            "how far the top-left corner moves from where it rests, in px of the layer",
        ),
        point(
            "top-handle-left",
            [0.0, 0.0],
            &[],
            false,
            "how far the top side's handle nearer its left end moves from where it rests, in px of the layer",
        ),
        point(
            "top-handle-right",
            [0.0, 0.0],
            &[],
            false,
            "how far the top side's handle nearer its right end moves from where it rests, in px of the layer",
        ),
        point(
            "top-right",
            [0.0, 0.0],
            &[],
            false,
            "how far the top-right corner moves from where it rests, in px of the layer",
        ),
        point(
            "right-handle-top",
            [0.0, 0.0],
            &[],
            false,
            "how far the right side's handle nearer its top moves from where it rests, in px of the layer",
        ),
        point(
            "right-handle-bottom",
            [0.0, 0.0],
            &[],
            false,
            "how far the right side's handle nearer its bottom moves from where it rests, in px of the layer",
        ),
        point(
            "bottom-right",
            [0.0, 0.0],
            &[],
            false,
            "how far the bottom-right corner moves from where it rests, in px of the layer",
        ),
        point(
            "bottom-handle-right",
            [0.0, 0.0],
            &[],
            false,
            "how far the bottom side's handle nearer its right end moves from where it rests, in px of the layer",
        ),
        point(
            "bottom-handle-left",
            [0.0, 0.0],
            &[],
            false,
            "how far the bottom side's handle nearer its left end moves from where it rests, in px of the layer",
        ),
        point(
            "bottom-left",
            [0.0, 0.0],
            &[],
            false,
            "how far the bottom-left corner moves from where it rests, in px of the layer",
        ),
        point(
            "left-handle-bottom",
            [0.0, 0.0],
            &[],
            false,
            "how far the left side's handle nearer its bottom moves from where it rests, in px of the layer",
        ),
        point(
            "left-handle-top",
            [0.0, 0.0],
            &[],
            false,
            "how far the left side's handle nearer its top moves from where it rests, in px of the layer",
        ),
    ],
};

/// The properties of `corner-pin` ([D89]): its four corners, each in px
/// it moves from where it rests, on the layer's box or on its pivot.
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
pub static CORNER_PIN: Registry = Registry {
    kind: "corner-pin",
    rows: &[
        point(
            "top-left",
            [0.0, 0.0],
            &[],
            false,
            "how far the top-left corner moves from where it rests, in px of the layer",
        ),
        point(
            "top-right",
            [0.0, 0.0],
            &[],
            false,
            "how far the top-right corner moves from where it rests, in px of the layer",
        ),
        point(
            "bottom-right",
            [0.0, 0.0],
            &[],
            false,
            "how far the bottom-right corner moves from where it rests, in px of the layer",
        ),
        point(
            "bottom-left",
            [0.0, 0.0],
            &[],
            false,
            "how far the bottom-left corner moves from where it rests, in px of the layer",
        ),
    ],
};

/// The properties of `swivel-tilt` ([D177]): how far the box turns about
/// its middle lines, in degrees.
///
/// [D177]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D177-swivel-tilt-turns-the-layer-plane-before-a-default-camera.md
pub static SWIVEL_TILT: Registry = Registry {
    kind: "swivel-tilt",
    rows: &[
        number(
            "swivel",
            0.0,
            None,
            "how far the box turns about its upright middle line, in degrees, its right side coming nearer",
        ),
        number(
            "tilt",
            0.0,
            None,
            "how far the box then turns about its level middle line, in degrees, its top side coming nearer",
        ),
    ],
};

/// The properties of `slant` ([D178]): how far the box leans sideways
/// over the floor line it stands on.
///
/// [D178]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D178-slant-shears-the-box-above-its-floor.md
pub static SLANT: Registry = Registry {
    kind: "slant",
    rows: &[
        number(
            "lean",
            0.0,
            None,
            "how far a row moves right for each px it stands above the floor, in px; a row below it moves left",
        ),
        number(
            "floor",
            1.0,
            None,
            "where the line that stays put lies, as a share of the box's height from its top",
        ),
    ],
};

/// The properties of `extrude`: a layer's alpha outline pushed back in depth
/// into a lit solid viewed through a 3D camera.
pub static EXTRUDE: Registry = Registry {
    kind: "extrude",
    rows: &[
        number(
            "depth",
            0.0,
            Some((0.0, 32_000.0)),
            "how deep the layer's outline is pushed back into a solid, in px of the layer",
        ),
        number(
            "rotate-x",
            0.0,
            None,
            "turn about the horizontal axis, in degrees",
        ),
        number(
            "rotate-y",
            0.0,
            None,
            "turn about the upright axis, in degrees",
        ),
        number(
            "rotate-z",
            0.0,
            None,
            "turn about the depth axis, in degrees",
        ),
        point(
            "camera-offset",
            [0.0, 0.0],
            &[],
            false,
            "camera offset from the box's middle, in px of the layer",
        ),
        number(
            "distance",
            0.0,
            None,
            "camera distance from the layer's plane, in px of the layer; 0 matches zoom",
        ),
        number(
            "zoom",
            0.0,
            Some((0.0, 1_000_000.0)),
            "camera focal length, in px of the layer; 0 uses the default camera for the box's width",
        ),
        color(
            "side",
            WHITE,
            "colour used by faces whose mode is color or tinted",
        ),
        opacity("opacity multiplier for faces whose mode applies opacity, 0 to 1"),
        number(
            "ambient",
            1.0,
            Some((0.0, 10.0)),
            "ambient illumination on every face",
        ),
        number(
            "diffuse",
            0.75,
            Some((0.0, 10.0)),
            "diffuse reflection coefficient",
        ),
        number(
            "specular",
            0.0,
            Some((0.0, 10.0)),
            "specular highlight intensity",
        ),
        number(
            "shininess",
            10.0,
            Some((0.0, 1000.0)),
            "specular highlight exponent",
        ),
        number(
            "light-intensity",
            1.0,
            Some((0.0, 100.0)),
            "strength of the effect's light source",
        ),
        color("light-color", WHITE, "colour of the effect's light source"),
        point(
            "light-offset",
            [0.0, 0.0],
            &[],
            false,
            "light offset from the box's middle, in px of the layer",
        ),
        number(
            "light-depth",
            0.0,
            None,
            "light distance in front of the layer's plane, in px of the layer; 0 matches the camera distance",
        ),
    ],
};

/// The properties of `repeat-tile`.
pub static REPEAT_TILE: Registry = Registry {
    kind: "repeat-tile",
    rows: &[
        number(
            "right",
            0.0,
            Some((0.0, 100_000.0)),
            "how far the tiles reach right of the layer's box, in px of the layer",
        ),
        number(
            "left",
            0.0,
            Some((0.0, 100_000.0)),
            "how far the tiles reach left of the layer's box, in px of the layer",
        ),
        number(
            "down",
            0.0,
            Some((0.0, 100_000.0)),
            "how far the tiles reach below the layer's box, in px of the layer",
        ),
        number(
            "up",
            0.0,
            Some((0.0, 100_000.0)),
            "how far the tiles reach above the layer's box, in px of the layer",
        ),
    ],
};

/// The properties of the gradient ramp.
pub static RAMP: Registry = Registry {
    kind: "ramp",
    rows: &[
        point(
            "start",
            [0.0, 0.0],
            &[],
            false,
            "where the ramp starts, in px of the layer",
        ),
        color("start-color", [0.0, 0.0, 0.0, 1.0], "the colour at `start`"),
        point(
            "end",
            [0.0, 100.0],
            &[],
            false,
            "where the ramp ends, in px of the layer",
        ),
        color("end-color", [1.0, 1.0, 1.0, 1.0], "the colour at `end`"),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the layer's own colour stays, 0 to 1",
        ),
        number(
            "scatter",
            0.0,
            Some((0.0, 512.0)),
            "how far the ramp dithers each pixel's place along the gradient, 0 to 512",
        ),
    ],
};

/// The properties of the four-colour gradient.
pub static FOUR_COLOR: Registry = Registry {
    kind: "four-color",
    rows: &[
        point(
            "point-1",
            [0.0, 0.0],
            &[],
            false,
            "where `color-1` is, in px of the layer",
        ),
        color("color-1", [1.0, 1.0, 0.0, 1.0], "the first colour"),
        point("point-2", [100.0, 0.0], &[], false, "where `color-2` is"),
        color("color-2", [0.0, 1.0, 0.0, 1.0], "the second colour"),
        point("point-3", [0.0, 100.0], &[], false, "where `color-3` is"),
        color("color-3", [1.0, 0.0, 1.0, 1.0], "the third colour"),
        point("point-4", [100.0, 100.0], &[], false, "where `color-4` is"),
        color("color-4", [0.0, 0.0, 1.0, 1.0], "the fourth colour"),
        number(
            "blend",
            100.0,
            Some((1.0, 10_000.0)),
            "how far the colours mix; the weights fall with the squared distance plus 100² px² to the power 100 / `blend`",
        ),
        opacity("how much of the gradient shows, 0 to 1"),
    ],
};

/// The properties of `beam`.
pub static BEAM: Registry = Registry {
    kind: "beam",
    rows: &[
        point(
            "start",
            [0.0, 0.0],
            &[],
            false,
            "where the line starts, in px of the layer",
        ),
        point(
            "end",
            [100.0, 0.0],
            &[],
            false,
            "where the line ends, in px of the layer",
        ),
        number(
            "length",
            0.25,
            Some((0.0, 1.0)),
            "how long the beam is, as a share of the line",
        ),
        number(
            "time",
            0.5,
            Some((0.0, 1.0)),
            "how far the beam has travelled: its front is `time × (1 + length)` of the way \
             along the line, so with `length` 1 it spans the line at 0.5",
        ),
        number(
            "start-thickness",
            8.0,
            Some((0.0, 4_000.0)),
            "how thick the beam is at `start`, in px",
        ),
        number(
            "end-thickness",
            8.0,
            Some((0.0, 4_000.0)),
            "how thick the beam is at `end`, in px",
        ),
        number(
            "softness",
            0.5,
            Some((0.0, 1.0)),
            "how much of the half thickness fades out at the edges, 0 to 1",
        ),
        color(
            "inside-color",
            [1.0, 0.75, 0.98, 1.0],
            "the colour along the beam's middle",
        ),
        color(
            "outside-color",
            [1.0, 0.1, 0.1, 1.0],
            "the colour at the beam's edges",
        ),
    ],
};

/// The properties of `path-stroke`.
pub static PATH_STROKE: Registry = Registry {
    kind: "path-stroke",
    rows: &[
        number(
            "size",
            2.0,
            Some((0.0, 200.0)),
            "brush radius along the path, in px of the layer",
        ),
        color(
            "color",
            [1.0, 1.0, 1.0, 1.0],
            "colour of the painted stroke",
        ),
        number(
            "hardness",
            0.75,
            Some((0.0, 1.0)),
            "edge crispness of each brush dab, 0 soft to 1 hard",
        ),
        number(
            "opacity",
            1.0,
            Some((0.0, 1.0)),
            "opacity of the whole stroke, 0 to 1",
        ),
        number(
            "start",
            0.0,
            Some((0.0, 1.0)),
            "where along the path the stroke begins, 0 to 1",
        ),
        number(
            "end",
            1.0,
            Some((0.0, 1.0)),
            "where along the path the stroke ends, 0 to 1",
        ),
        number(
            "spacing",
            0.15,
            Some((0.0, 1.0)),
            "gap between successive brush dabs as a share of the brush diameter, 0 for a continuous stroke",
        ),
    ],
};

/// The properties of `contour-strokes`.
pub static CONTOUR_STROKES: Registry = Registry {
    kind: "contour-strokes",
    rows: &[
        number(
            "threshold",
            0.498039,
            Some((0.0, 1.0)),
            "the level the contours follow, 0 to 1",
        ),
        number(
            "pre-blur",
            0.0,
            Some((0.0, 50.0)),
            "how much the level is blurred before it is traced, as a blurriness",
        ),
        number(
            "tolerance",
            0.5,
            Some((0.0, 5.0)),
            "how far, in px, a traced contour may stray when simplified",
        ),
        number(
            "contour",
            1.0,
            Some((1.0, 1000.0)),
            "which contour `render` `selected` strokes, counting from 1",
        ),
        number(
            "segments",
            32.0,
            Some((1.0, 250.0)),
            "how many strokes each contour takes",
        ),
        number(
            "length",
            1.0,
            Some((0.0, 1.0)),
            "how much of its share of the contour each stroke covers, 0 to 1",
        ),
        number(
            "rotation",
            0.0,
            None,
            "how far round each contour the strokes start, in degrees of a turn",
        ),
        number(
            "seed",
            1.0,
            Some((1.0, 1000.0)),
            "what the random phases are drawn from",
        ),
        color("color", [1.0, 1.0, 0.0, 1.0], "the strokes' colour"),
        number(
            "width",
            2.0,
            Some((0.5, 100.0)),
            "how wide the strokes are, in px",
        ),
        number(
            "hardness",
            0.0,
            Some((0.0, 1.0)),
            "how sharp the strokes' edges are, 0 soft to 1 hard",
        ),
        number(
            "start-opacity",
            1.0,
            Some((0.0, 1.0)),
            "how opaque each stroke is where it starts",
        ),
        number(
            "mid-opacity",
            0.0,
            Some((-1.0, 1.0)),
            "how much more opaque each stroke is at `mid-position` than the straight line from its start to its end",
        ),
        number(
            "mid-position",
            0.5,
            Some((0.0, 1.0)),
            "where along each stroke `mid-opacity` applies, 0 to 1",
        ),
        number(
            "end-opacity",
            0.0,
            Some((0.0, 1.0)),
            "how opaque each stroke is where it ends",
        ),
    ],
};

/// The properties of the grid.
pub static GRID: Registry = Registry {
    kind: "grid",
    rows: &[
        point(
            "anchor",
            [0.0, 0.0],
            &[],
            false,
            "where a corner of the cells is, in px of the layer",
        ),
        point(
            "corner",
            [32.0, 24.0],
            &[],
            false,
            "the opposite corner of the first cell, when `size` is `corner`",
        ),
        number("width", 32.0, Some((1.0, 4_000.0)), "a cell's width, in px"),
        number(
            "height",
            24.0,
            Some((1.0, 4_000.0)),
            "a cell's height, in px, when `size` is `width-height`",
        ),
        number(
            "border",
            5.0,
            Some((0.0, 2_000.0)),
            "how wide the lines are, in px",
        ),
        color("color", [1.0, 1.0, 1.0, 1.0], "the lines' colour"),
        opacity("how much of the grid shows, 0 to 1"),
    ],
};

/// The properties of the venetian blinds.
pub static VENETIAN_BLINDS: Registry = Registry {
    kind: "venetian-blinds",
    rows: &[
        number(
            "completion",
            0.0,
            Some((0.0, 1.0)),
            "how much of each stripe is hidden, 0 to 1",
        ),
        number(
            "direction",
            0.0,
            None,
            "which way the stripes run, in degrees clockwise; 0 stands them upright",
        ),
        number(
            "width",
            20.0,
            Some((1.0, 32_000.0)),
            "how wide each stripe is, in px",
        ),
        number(
            "feather",
            0.0,
            Some((0.0, 32_000.0)),
            "how soft a stripe's edge is, in px",
        ),
    ],
};

/// The properties of `block-dissolve`.
pub static BLOCK_DISSOLVE: Registry = Registry {
    kind: "block-dissolve",
    rows: &[
        number(
            "completion",
            0.0,
            Some((0.0, 1.0)),
            "the share of the blocks hidden, 0 to 1",
        ),
        number(
            "block-width",
            1.0,
            Some((1.0, 32_000.0)),
            "how wide each block is, in px of the layer",
        ),
        number(
            "block-height",
            1.0,
            Some((1.0, 32_000.0)),
            "how tall each block is, in px of the layer",
        ),
    ],
};

/// The properties of `linear-wipe`.
pub static LINEAR_WIPE: Registry = Registry {
    kind: "linear-wipe",
    rows: &[
        number(
            "completion",
            0.0,
            Some((0.0, 1.0)),
            "how far the edge has crossed the layer's box, 0 to 1",
        ),
        number(
            "angle",
            90.0,
            None,
            "which way the edge travels, in degrees clockwise from up; 90 runs left to right",
        ),
        number(
            "feather",
            0.0,
            Some((0.0, 32_000.0)),
            "how wide the edge's fade is, in px",
        ),
    ],
};

/// The properties of `iris-wipe`.
pub static IRIS_WIPE: Registry = Registry {
    kind: "iris-wipe",
    rows: &[
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the middle of the hole, in px of the layer",
        ),
        number(
            "points",
            6.0,
            Some((3.0, 32.0)),
            "how many corners the hole's outline has",
        ),
        number(
            "outer-radius",
            0.0,
            Some((0.0, 32_000.0)),
            "how far its corners are from `center`, in px",
        ),
        number(
            "inner-radius",
            0.0,
            Some((0.0, 32_000.0)),
            "how far every other corner is from `center` with `inner` on, in px",
        ),
        number(
            "rotation",
            0.0,
            None,
            "how far the outline is turned clockwise from a corner straight up, in degrees",
        ),
        number(
            "feather",
            0.0,
            Some((0.0, 32_000.0)),
            "how wide the edge's fade is, inwards, in px",
        ),
    ],
};

/// The properties of `radial-wipe`.
pub static RADIAL_WIPE: Registry = Registry {
    kind: "radial-wipe",
    rows: &[
        number(
            "completion",
            0.0,
            Some((0.0, 1.0)),
            "how far the wedge has opened, 0 to 1 of a full turn",
        ),
        number(
            "start-angle",
            0.0,
            None,
            "where the wedge opens from, in degrees clockwise from up",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the point the wedge turns about, in px of the layer",
        ),
        number(
            "feather",
            0.0,
            Some((0.0, 32_000.0)),
            "how wide the edges' fade is, in px",
        ),
    ],
};

/// The properties of fractal noise.
pub static FRACTAL_NOISE: Registry = Registry {
    kind: "fractal-noise",
    rows: &[
        number(
            "contrast",
            1.0,
            Some((0.0, 100.0)),
            "how far levels spread from mid grey, 1 as they are",
        ),
        number(
            "brightness",
            0.0,
            Some((-100.0, 100.0)),
            "what is added to every level",
        ),
        number("rotation", 0.0, None, "how far the noise turns, in degrees"),
        number(
            "scale",
            1.0,
            Some((0.01, 100.0)),
            "the noise's size; at 1 a cell is 100 px",
        ),
        number(
            "scale-width",
            1.0,
            Some((0.01, 100.0)),
            "the noise's width, times `scale`",
        ),
        number(
            "scale-height",
            1.0,
            Some((0.01, 100.0)),
            "the noise's height, times `scale`",
        ),
        point(
            "offset",
            [0.0, 0.0],
            &[],
            false,
            "where the noise is centred, in px of the layer",
        ),
        number(
            "complexity",
            6.0,
            Some((1.0, 20.0)),
            "how many octaves it sums",
        ),
        number(
            "sub-influence",
            0.7,
            Some((0.0, 100.0)),
            "each octave's weight against the one before",
        ),
        number(
            "sub-scaling",
            0.56,
            Some((0.1, 100.0)),
            "each octave's size against the one before",
        ),
        number(
            "sub-rotation",
            0.0,
            None,
            "how far each octave turns against the one before, in degrees",
        ),
        point(
            "sub-offset",
            [0.0, 0.0],
            &[],
            false,
            "how far each octave moves against the one before, in px",
        ),
        number(
            "evolution",
            0.0,
            None,
            "how far the noise has evolved, in degrees; a turn is a cell",
        ),
        number("seed", 0.0, Some((0.0, 100_000.0)), "which noise it is"),
        opacity("how much of the noise shows, 0 to 1"),
    ],
};

/// The properties of the Gaussian blur.
pub static GAUSSIAN_BLUR: Registry = Registry {
    kind: "gaussian-blur",
    rows: &[number(
        "blurriness",
        0.0,
        Some((0.0, 30_000.0)),
        "how far it blurs, in px; the Gaussian's standard deviation is 0.3 of it",
    )],
};

/// The properties of the box blur.
pub static BOX_BLUR: Registry = Registry {
    kind: "box-blur",
    rows: &[
        number(
            "radius",
            0.0,
            Some((0.0, 30_000.0)),
            "the radius of each box, in px",
        ),
        number(
            "iterations",
            3.0,
            Some((1.0, 50.0)),
            "how many boxes it runs, one after another; three come close to a Gaussian",
        ),
    ],
};

/// The properties of `directional-blur`.
pub static DIRECTIONAL_BLUR: Registry = Registry {
    kind: "directional-blur",
    rows: &[
        number(
            "length",
            0.0,
            Some((0.0, 1_000.0)),
            "how long the stretch each pixel takes its mean over is in all, half each way, in px \
             of the layer",
        ),
        number(
            "direction",
            0.0,
            None,
            "which way it streaks, in degrees clockwise from up: 0 up and down",
        ),
    ],
};

/// The properties of the radial blur.
pub static RADIAL_BLUR: Registry = Registry {
    kind: "radial-blur",
    rows: &[
        number(
            "amount",
            0.0,
            Some((-3_600.0, 3_600.0)),
            "how long the streaks are: a percentage of each pixel's distance from `center` for \
             a zoom, degrees round it for a spin; negative runs them the other way",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the point the streaks run out from or round, in px of the layer",
        ),
    ],
};

/// The properties of `prism`.
pub static PRISM: Registry = Registry {
    kind: "prism",
    rows: &[
        number(
            "distance",
            0.0,
            Some((0.0, 100.0)),
            "how far the light is thrown: a percentage of each pixel's distance from `center`",
        ),
        number(
            "strength",
            1.0,
            Some((0.0, 1.0)),
            "how much of each colour is thrown, 0 to 1",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the point the light is thrown away from, in px of the layer",
        ),
        number(
            "softness",
            0.0,
            Some((0.0, 1_000.0)),
            "how soft the colours are, not the alpha: the standard deviation of a Gaussian, in px",
        ),
    ],
};

/// The properties of the noise on a lattice of simplices.
pub static SIMPLEX_NOISE: Registry = Registry {
    kind: "simplex-noise",
    rows: &[
        number(
            "scale-x",
            960.0,
            Some((0.01, 1_000_000.0)),
            "how wide a cell of the noise is, in px",
        ),
        number(
            "scale-y",
            960.0,
            Some((0.01, 1_000_000.0)),
            "how high a cell of the noise is, in px",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the point the noise is counted from, in px of the layer",
        ),
        number(
            "rotation",
            0.0,
            None,
            "how far the noise is turned, in degrees clockwise",
        ),
        number(
            "depth",
            0.0,
            None,
            "how far through the noise the picture lies, in cells; moving it lets the noise seethe",
        ),
        number(
            "detail",
            2.0,
            Some((0.0, 20.0)),
            "how many layers there are, each half the size and half the weight of the one before; a \
             fraction weighs the last",
        ),
        number(
            "contrast",
            1.0,
            None,
            "how far the layers go from the middle, 1 as they are",
        ),
        number(
            "brightness",
            0.0,
            None,
            "what is added to the noise, 1 from black to white",
        ),
        color(
            "low",
            [0.0, 0.0, 0.0, 1.0],
            "the colour where the noise is 0",
        ),
        color("high", WHITE, "the colour where the noise is 1"),
    ],
};

/// The properties of a sheet in space.
pub static SHEET: Registry = Registry {
    kind: "sheet",
    rows: &[
        number(
            "relief",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how far towards the camera the sheet is pushed where the map is white, in px",
        ),
        number(
            "lift",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how far towards the camera all of the sheet lies, in px",
        ),
        number(
            "twist",
            0.0,
            None,
            "how far the sheet's right end is turned from its left one, in degrees; its foot comes towards the camera on the right",
        ),
        number(
            "scale",
            1.0,
            Some((0.0, 1_000.0)),
            "how many times as large as the layer's box the sheet is",
        ),
        number(
            "distance",
            2_000.0,
            Some((1.0, 1_000_000.0)),
            "how far the camera is from the sheet, in px",
        ),
        number(
            "zoom",
            2_000.0,
            Some((1.0, 1_000_000.0)),
            "how long the camera's lens is, in px; as far as `distance`, a flat sheet looks as the layer does",
        ),
        number(
            "columns",
            100.0,
            Some((1.0, 400.0)),
            "how many flat cells the sheet is made of across",
        ),
        number(
            "rows",
            100.0,
            Some((1.0, 400.0)),
            "how many flat cells the sheet is made of down",
        ),
        number(
            "light-elevation",
            0.0,
            None,
            "how far up the light comes from, in degrees; 0 is from the camera",
        ),
        number(
            "light-azimuth",
            0.0,
            None,
            "how far to the right the light comes from, in degrees; 0 is from the camera",
        ),
        number(
            "ambient",
            0.0,
            Some((0.0, 10.0)),
            "how bright the sheet is where no light falls, 0 to 1",
        ),
        number(
            "diffuse",
            1.0,
            Some((0.0, 10.0)),
            "how bright the sheet is where it faces the light, 1 as the layer is",
        ),
        number(
            "specular",
            0.0,
            Some((0.0, 10.0)),
            "how bright the light shines back from the sheet",
        ),
        number(
            "shininess",
            50.0,
            Some((0.0, 10_000.0)),
            "how small and sharp the shine is",
        ),
        color("light-color", WHITE, "the colour of the light"),
    ],
};

/// The properties of the rows a television slides.
pub static ROW_SLIP: Registry = Registry {
    kind: "row-slip",
    rows: &[
        number(
            "across",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how far every row slides to the right, in px",
        ),
        number(
            "drop",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how far the layer rolls down, in px",
        ),
        number(
            "skew",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how much further to the right the lowest row slides than the topmost, in px",
        ),
        number(
            "amplitude",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how far a wave slides the rows, to either side, in px",
        ),
        number(
            "waves",
            1.0,
            Some((0.0, 1_000.0)),
            "how many waves there are from the top to the bottom",
        ),
        number(
            "phase",
            0.0,
            Some((-100_000.0, 100_000.0)),
            "how far down the waves have run, in waves",
        ),
    ],
};

/// The properties of the fast radial blur.
pub static RADIAL_FAST_BLUR: Registry = Registry {
    kind: "radial-fast-blur",
    rows: &[
        number(
            "amount",
            50.0,
            Some((0.0, 100.0)),
            "how strongly pixels carry outward along each ray from `center`, 0 to 100",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the point the rays run out from, in px of the layer",
        ),
    ],
};

/// The properties of the vector blur.
pub static VECTOR_BLUR: Registry = Registry {
    kind: "vector-blur",
    rows: &[
        number(
            "amount",
            0.0,
            Some((-4_000.0, 4_000.0)),
            "how long the streaks are, in px: at the map's steepest slope, or everywhere with \
             `constant-length`",
        ),
        number(
            "angle",
            0.0,
            None,
            "how far every streak turns from the map's slope, in degrees clockwise",
        ),
        number(
            "ridge-smoothness",
            1.0,
            Some((0.0, 1_000.0)),
            "how much the slope is softened, as a blurriness, so streaks shorten where it turns \
             sharply instead of flipping",
        ),
        number(
            "softness",
            15.0,
            Some((0.0, 1_000.0)),
            "how much the map's level is softened before its slope is taken, as a blurriness",
        ),
    ],
};

/// The properties of the lens blur.
pub static LENS_BLUR: Registry = Registry {
    kind: "lens-blur",
    rows: &[
        number(
            "radius",
            5.0,
            Some((0.0, 4_000.0)),
            "how far each pixel spreads, in px: the radius of the circle the iris's corners lie on",
        ),
        number(
            "roundness",
            0.0,
            Some((0.0, 1.0)),
            "how far the iris's sides bow out towards a circle, 0 to 1",
        ),
        number(
            "aspect",
            1.0,
            Some((0.01, 100.0)),
            "how many times wider than high the iris is",
        ),
        number(
            "rotation",
            0.0,
            None,
            "how far the iris turns, in degrees clockwise",
        ),
        number(
            "focal-distance",
            0.0,
            Some((0.0, 1.0)),
            "the level of `map` that stays sharp; a pixel spreads by `radius` times how far its \
             level is from it",
        ),
    ],
};

/// The properties of `compound-blur`.
pub static COMPOUND_BLUR: Registry = Registry {
    kind: "compound-blur",
    rows: &[number(
        "blurriness",
        20.0,
        Some((0.0, 4_000.0)),
        "the most a pixel spreads, in px each way: where the map's level is 1",
    )],
};

/// The properties of `bevel`.
pub static BEVEL: Registry = Registry {
    kind: "bevel",
    rows: &[
        number(
            "thickness",
            2.0,
            Some((0.0, 200.0)),
            "how far in from the layer's outline its surface rises, in px",
        ),
        number(
            "angle",
            -60.0,
            None,
            "where the light comes from, in degrees clockwise from straight up",
        ),
        color("color", WHITE, "the light's colour"),
        number(
            "intensity",
            0.4,
            Some((0.0, 1.0)),
            "how far a slope facing the light goes towards its colour, and one facing away \
             towards black, 0 to 1",
        ),
    ],
};

/// The properties of `blob`.
pub static BLOB: Registry = Registry {
    kind: "blob",
    rows: &[
        number(
            "softness",
            20.0,
            Some((0.0, 500.0)),
            "how far the blob layer's level is softened, in px: a Gaussian of 0.21 px per unit, as a shadow's",
        ),
        number(
            "cut-away",
            25.0,
            Some((0.0, 100.0)),
            "the softened level, in percent, below which the layer is cut away",
        ),
        number(
            "intensity",
            100.0,
            Some((0.0, 1_000.0)),
            "how strong the light's highlight is, in percent",
        ),
        color("color", WHITE, "the light's colour"),
        number(
            "direction",
            -45.0,
            None,
            "where the light comes from, in degrees clockwise from straight up",
        ),
        number(
            "height",
            65.0,
            Some((-100.0, 100.0)),
            "how high the light stands, in degrees above the layer's plane: 90 is straight in \
             front of it",
        ),
        number(
            "ambient",
            75.0,
            Some((0.0, 200.0)),
            "how much of the layer's colour shows unlit, in percent",
        ),
        number(
            "diffuse",
            25.0,
            Some((0.0, 100.0)),
            "how much light the surface gives back as squarely as it faces the light, in percent",
        ),
        number(
            "specular",
            100.0,
            Some((0.0, 100.0)),
            "how bright the highlight is, in percent",
        ),
        number(
            "roughness",
            0.025,
            Some((0.001, 0.5)),
            "how wide the highlight spreads: the slope spread of the surface's facets",
        ),
        number(
            "metal",
            100.0,
            Some((0.0, 100.0)),
            "how far the highlight takes the layer's colour rather than the light's, in percent",
        ),
    ],
};

/// The properties of the drop shadow.
pub static DROP_SHADOW: Registry = Registry {
    kind: "drop-shadow",
    rows: &[
        color("color", [0.0, 0.0, 0.0, 1.0], "the shadow's colour"),
        opacity("the shadow's opacity, 0 to 1"),
        number(
            "direction",
            135.0,
            None,
            "where the shadow falls, in degrees clockwise from up",
        ),
        number(
            "distance",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the shadow falls, in px",
        ),
        number(
            "softness",
            0.0,
            Some((0.0, 30_000.0)),
            "how far the shadow blurs, in px, as `blurriness` does",
        ),
    ],
};

/// The properties of film grain ([D148]): how strong, how coarse and soft,
/// how coloured, how it follows luma, how often it changes, and which.
///
/// [D148]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D148-grain-is-seeded-white-noise-on-cells-of-the-layer.md
pub static GRAIN: Registry = Registry {
    kind: "grain",
    rows: &[
        number(
            "amount",
            0.08,
            Some((0.0, 1.0)),
            "the grain's standard deviation, in levels from 0 to 1, before it softens",
        ),
        number(
            "size",
            1.0,
            Some((0.1, 100.0)),
            "the side of a grain cell, in px of the layer",
        ),
        number(
            "softness",
            0.0,
            Some((0.0, 10.0)),
            "how far the grain blurs, in cells: the standard deviation of a Gaussian",
        ),
        number(
            "chroma",
            0.0,
            Some((0.0, 1.0)),
            "how much each colour channel has a grain of its own: 0 moves all three together",
        ),
        number(
            "shadows",
            0.5,
            Some((0.0, 2.0)),
            "the share of the grain that shows at black; mid grey shows all of it",
        ),
        number(
            "highlights",
            0.5,
            Some((0.0, 2.0)),
            "the share of the grain that shows at white; mid grey shows all of it",
        ),
        number(
            "rate",
            0.0,
            Some((0.0, 1_000.0)),
            "how many times a second of the layer's time the grain changes; 0 holds it still",
        ),
        number("seed", 0.0, Some((0.0, 100_000.0)), "which grain it is"),
    ],
};

/// The properties of the inner shadow: the drop shadow's, cast inside the
/// layer's outline from the edge moved towards `direction`.
pub static INNER_SHADOW: Registry = Registry {
    kind: "inner-shadow",
    rows: &[
        color("color", [0.0, 0.0, 0.0, 1.0], "the shadow's colour"),
        number(
            "opacity",
            0.75,
            Some((0.0, 1.0)),
            "the shadow's opacity, 0 to 1",
        ),
        number(
            "direction",
            135.0,
            None,
            "where the light comes from the other side of, in degrees clockwise from up: \
             the shadow lies along the edges facing away from it",
        ),
        number(
            "distance",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the outline that casts the shadow is moved, in px",
        ),
        number(
            "softness",
            0.0,
            Some((0.0, 30_000.0)),
            "how far the shadow blurs, in px, as `drop-shadow`'s softness does",
        ),
    ],
};

/// How the inner shadow lays on its layer, by the names of the
/// rasteriser's operations: the layer blend modes that mix two colours,
/// `multiply` first, the default.
const INNER_SHADOW_MODES: &[&str] = &[
    "multiply",
    "normal",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "add",
    "linear-light",
    "subtract",
];

/// How the glow combines with its layer, by the names of the rasteriser's
/// operations; the first is the default.
const GLOW_OPERATIONS: &[&str] = &[
    "add",
    "normal",
    "multiply",
    "dissolve",
    "screen",
    "overlay",
    "soft-light",
    "hard-light",
    "darken",
    "lighten",
    "difference",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "color-dodge",
    "color-burn",
    "exclusion",
    "stencil-alpha",
    "stencil-luma",
    "silhouette-alpha",
    "silhouette-luma",
    "premultiplied-over",
    "alpha-add",
];

/// How a generator draws over its layer, by the names of the rasteriser's
/// operations; the first is the default.
const GENERATOR_MODES: &[&str] = &[
    "replace",
    "over",
    "add",
    "multiply",
    "screen",
    "overlay",
    "soft-light",
    "hard-light",
    "color-dodge",
    "color-burn",
    "darken",
    "lighten",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "stencil-alpha",
];

/// How fractal noise draws over its layer, as [`GENERATOR_MODES`] with
/// `over` first, its default.
const NOISE_MODES: &[&str] = &[
    "over",
    "replace",
    "add",
    "multiply",
    "screen",
    "overlay",
    "soft-light",
    "hard-light",
    "color-dodge",
    "color-burn",
    "darken",
    "lighten",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
    "stencil-alpha",
];

/// The properties of the glow.
pub static GLOW: Registry = Registry {
    kind: "glow",
    rows: &[
        number(
            "threshold",
            0.6,
            Some((0.0, 1.0)),
            "the level below which a colour channel gives no light, or with `based-on` `alpha` \
             a pixel's alpha, 0 to 1",
        ),
        number(
            "radius",
            10.0,
            Some((0.0, 1_000.0)),
            "how far the glow spreads, in px, as `blurriness` does",
        ),
        number(
            "intensity",
            1.0,
            Some((0.0, 255.0)),
            "what the glow's light is multiplied by",
        ),
        color(
            "color-a",
            [1.0, 1.0, 1.0, 1.0],
            "the ramp's colour A, with `colors` `a-and-b`",
        ),
        color(
            "color-b",
            [0.0, 0.0, 0.0, 1.0],
            "the ramp's colour B, with `colors` `a-and-b`",
        ),
        number(
            "loops",
            1.0,
            Some((0.0, 127.0)),
            "how many loops of the ramp, each one way between A and B, the light's levels from 0 \
             to 1 run through",
        ),
        number(
            "phase",
            0.0,
            None,
            "where the ramp begins, in degrees of a loop",
        ),
        number(
            "midpoint",
            0.5,
            Some((0.0, 1.0)),
            "where in a loop from A to B the two colours mix half and half, 0 to 1; lower \
             uses less of A",
        ),
    ],
};

/// The properties of the sharpen effect.
pub static SHARPEN: Registry = Registry {
    kind: "sharpen",
    rows: &[number(
        "amount",
        0.0,
        Some((0.0, 4_000.0)),
        "how far each pixel moves away from its neighbours' mean, in percent of the difference",
    )],
};

/// The properties of `echo`.
pub static ECHO: Registry = Registry {
    kind: "echo",
    rows: &[
        number(
            "count",
            1.0,
            Some((0.0, 30_000.0)),
            "how many copies at offset times are combined with the current moment",
        ),
        number(
            "time",
            -1.0 / 30.0,
            Some((-30_000.0, 30_000.0)),
            "seconds between successive echoes; negative samples earlier moments, positive samples later ones",
        ),
        number(
            "intensity",
            1.0,
            Some((0.0, 1.0)),
            "weight of the current moment and base weight for geometric decay",
        ),
        number(
            "decay",
            1.0,
            Some((0.0, 100.0)),
            "ratio between each echo's weight and the one before it",
        ),
    ],
};

/// The properties of `time-displace`.
pub static TIME_DISPLACE: Registry = Registry {
    kind: "time-displace",
    rows: &[
        number(
            "max-time",
            1.0,
            Some((0.0, 100.0)),
            "the most a pixel is moved in time, in seconds either way: where the map is white or black",
        ),
        number(
            "resolution",
            60.0,
            Some((1.0, 120.0)),
            "how many steps a second the moments a pixel is moved to lie on",
        ),
    ],
};

/// The properties of `posterize-time` ([D134]).
///
/// [D134]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D134-a-layer-may-hold-its-time-on-steps.md
pub static POSTERIZE_TIME: Registry = Registry {
    kind: "posterize-time",
    rows: &[number(
        "frame-rate",
        24.0,
        Some((0.1, 999.0)),
        "how many steps a second the layer's time is held on",
    )],
};

/// The properties of `channel-combiner`: combines or converts channels.
pub static CHANNEL_COMBINER: Registry = Registry {
    kind: "channel-combiner",
    rows: &[],
};

/// The properties of `remove-color-matting`: removes background matte fringe.
pub static REMOVE_COLOR_MATTING: Registry = Registry {
    kind: "remove-color-matting",
    rows: &[color(
        "background",
        [0.0, 0.0, 0.0, 1.0],
        "the matte background colour to remove from partially transparent pixels",
    )],
};

/// The properties of `cross-blur`: combines horizontal and vertical directional blurs.
pub static CROSS_BLUR: Registry = Registry {
    kind: "cross-blur",
    rows: &[
        number(
            "radius-x",
            0.0,
            Some((0.0, 10_000.0)),
            "horizontal blur radius, in px",
        ),
        number(
            "radius-y",
            0.0,
            Some((0.0, 10_000.0)),
            "vertical blur radius, in px",
        ),
    ],
};

/// The properties of `spotlight`: a 3D cone light projected onto the layer.
pub static SPOTLIGHT: Registry = Registry {
    kind: "spotlight",
    rows: &[
        point(
            "from",
            [0.0, 0.0],
            &[],
            false,
            "light source position on the layer plane, in px",
        ),
        point(
            "to",
            [100.0, 100.0],
            &[],
            false,
            "target point on the layer plane aimed at by the cone, in px",
        ),
        number(
            "height",
            50.0,
            Some((0.0, 100.0)),
            "elevation of the light above the layer plane, 0 to 100",
        ),
        number(
            "cone-angle",
            10.0,
            Some((0.0, 360.0)),
            "half-angle of the spotlight cone, in degrees",
        ),
        number(
            "edge-softness",
            0.25,
            Some((0.0, 1.0)),
            "softness share of the cone edge, 0 to 1",
        ),
        color("color", [1.0, 1.0, 1.0, 1.0], "spotlight light colour"),
        number(
            "intensity",
            0.75,
            Some((0.0, 2.0)),
            "spotlight intensity multiplier, 0 to 2",
        ),
    ],
};

/// The properties of `vignette`: a lens's falloff around `center`, or one
/// that follows the layer's box.
pub static VIGNETTE: Registry = Registry {
    kind: "vignette",
    rows: &[
        number(
            "amount",
            1.0,
            Some((-10.0, 10.0)),
            "vignette darkening strength (negative brightens edges)",
        ),
        number(
            "angle-of-view",
            45.0,
            Some((0.0, 120.0)),
            "virtual lens angle of view controlling falloff steepness, in degrees",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "optical axis centre on the layer, in px",
        ),
        number(
            "pin-highlights",
            0.0,
            Some((0.0, 1.0)),
            "share by which bright highlights resist vignetting, 0 to 1",
        ),
        number(
            "midpoint",
            0.5,
            Some((0.0, 1.0)),
            "with `falloff` `frame`, where the light has half fallen: 1 keeps it to the corners",
        ),
        number(
            "roundness",
            0.0,
            Some((-1.0, 1.0)),
            "with `falloff` `frame`, its shape: 0 follows the layer's box as an ellipse, 1 is a \
             circle and -1 the box",
        ),
        number(
            "feather",
            0.5,
            Some((0.0, 1.0)),
            "with `falloff` `frame`, how gradually the light falls; 0 is a hard edge",
        ),
    ],
};

/// The properties of `cartoon`: cel-shaded fill and Sobel ink edges.
pub static CARTOON: Registry = Registry {
    kind: "cartoon",
    rows: &[
        number(
            "detail-radius",
            8.0,
            Some((0.001, 40.0)),
            "pre-smoothing radius before shading and edge detection, in px",
        ),
        number(
            "detail-threshold",
            10.0,
            Some((0.001, 100.0)),
            "detail threshold separating flat fills from preserved edges",
        ),
        number(
            "shading-steps",
            8.0,
            Some((2.0, 30.0)),
            "number of quantised luminance shading bands",
        ),
        number(
            "shading-smoothness",
            0.7,
            Some((0.0, 1.0)),
            "softness of transitions between shading bands, 0 to 1",
        ),
        number(
            "edge-threshold",
            1.6,
            Some((1.0, 10.0)),
            "gradient threshold for drawing ink outlines",
        ),
        number(
            "edge-width",
            1.5,
            Some((0.001, 20.0)),
            "thickness scale of detected ink outlines",
        ),
        number(
            "edge-softness",
            0.6,
            Some((0.0, 1.0)),
            "edge transition softness, 0 to 1",
        ),
        number(
            "edge-opacity",
            1.0,
            Some((0.0, 1.0)),
            "opacity of detected ink outlines, 0 to 1",
        ),
        number(
            "edge-enhancement",
            1.0,
            Some((-100.0, 100.0)),
            "percentage boost or suppression of edge gradients",
        ),
        number(
            "edge-black-level",
            0.0,
            Some((-10.0, 10.0)),
            "offset added to detected edge strength",
        ),
        number(
            "edge-contrast",
            0.5,
            Some((0.0, 5.0)),
            "contrast gain applied to detected edge strength",
        ),
    ],
};

/// The properties of `timecode`: formatted timecode / frame-counter overlay.
pub static TIMECODE: Registry = Registry {
    kind: "timecode",
    rows: &[
        number(
            "time-units",
            30.0,
            Some((1.0, 1000.0)),
            "timebase in frames per second",
        ),
        number(
            "starting-frame",
            0.0,
            Some((-100_000.0, 10_000_000.0)),
            "frame number added at time 0",
        ),
        point(
            "position",
            [0.0, 0.0],
            &[],
            false,
            "centre of the timecode overlay in layer coordinates, in px",
        ),
        number(
            "size",
            36.0,
            Some((8.0, 128.0)),
            "character height in px of the layer",
        ),
        color("color", [1.0, 1.0, 1.0, 1.0], "timecode digit colour"),
        color(
            "box-color",
            [0.0, 0.0, 0.0, 1.0],
            "backing box colour when `show-box` is `on`",
        ),
        number("opacity", 1.0, Some((0.0, 1.0)), "overlay opacity, 0 to 1"),
    ],
};

/// The properties of `simple-choker`.
pub static SIMPLE_CHOKER: Registry = Registry {
    kind: "simple-choker",
    rows: &[number(
        "choke",
        0.0,
        Some((-100.0, 100.0)),
        "how wide across the disc is, in px: the alpha's edge moves in by half of it; below 0 it moves out",
    )],
};

/// The properties of `minimax`.
pub static MINIMAX: Registry = Registry {
    kind: "minimax",
    rows: &[number(
        "radius",
        0.0,
        Some((0.0, 32_000.0)),
        "how far each pixel looks along each active axis, in px",
    )],
};

/// The properties of `roughen-edges`.
pub static ROUGHEN_EDGES: Registry = Registry {
    kind: "roughen-edges",
    rows: &[
        number(
            "border",
            8.0,
            Some((0.0, 500.0)),
            "how far the roughening reaches inward from the alpha edge, in px",
        ),
        color(
            "color",
            [0.6, 0.2, 0.0, 1.0],
            "the colour applied along the edge in colour edge modes",
        ),
        number(
            "sharpness",
            1.0,
            Some((0.0, 10.0)),
            "how crisp the roughened edge transition is",
        ),
        number(
            "influence",
            1.0,
            Some((0.0, 1.0)),
            "how strongly the fractal noise distorts the edge, 0 to 1",
        ),
        number(
            "scale",
            1.0,
            Some((0.01, 100.0)),
            "the noise's size; at 1 a cell is 24 px",
        ),
        number(
            "stretch",
            0.0,
            Some((-1.0, 1.0)),
            "how far the noise stretches horizontally above 0 or vertically below 0",
        ),
        point(
            "offset",
            [0.0, 0.0],
            &[],
            false,
            "where the noise is centred, in px of the layer",
        ),
        number(
            "complexity",
            2.0,
            Some((1.0, 10.0)),
            "how many octaves the fractal noise sums",
        ),
        number(
            "evolution",
            0.0,
            None,
            "how far the noise has evolved, in degrees; a turn is a cell",
        ),
        number("seed", 0.0, Some((0.0, 100_000.0)), "which noise it is"),
    ],
};

/// The properties of `find-edges`.
pub static FIND_EDGES: Registry = Registry {
    kind: "find-edges",
    rows: &[number(
        "blend",
        0.0,
        Some((0.0, 1.0)),
        "how much of the layer as it was shows through the lines, 0 to 1",
    )],
};

/// The properties of `emboss`.
pub static EMBOSS: Registry = Registry {
    kind: "emboss",
    rows: &[
        number(
            "relief",
            1.0,
            Some((0.0, 1000.0)),
            "how far each side of a pixel is sampled along the direction, in px",
        ),
        number(
            "direction",
            45.0,
            None,
            "which way the relief faces, in degrees clockwise from up",
        ),
        number(
            "contrast",
            1.0,
            Some((0.0, 327.67)),
            "how strongly colour differences push away from mid-grey; 1 is neutral scale",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the layer as it was shows through the emboss, 0 to 1",
        ),
    ],
};

/// The properties of the black and white effect: how light each of six
/// hues turns, and a tint.
pub static BLACK_WHITE: Registry = Registry {
    kind: "black-white",
    rows: &[
        number(
            "reds",
            0.4,
            Some((-2.0, 3.0)),
            "the grey reds turn into, as a share of their level",
        ),
        number(
            "yellows",
            0.6,
            Some((-2.0, 3.0)),
            "the grey yellows turn into, as a share of their level",
        ),
        number(
            "greens",
            0.4,
            Some((-2.0, 3.0)),
            "the grey greens turn into, as a share of their level",
        ),
        number(
            "cyans",
            0.6,
            Some((-2.0, 3.0)),
            "the grey cyans turn into, as a share of their level",
        ),
        number(
            "blues",
            0.2,
            Some((-2.0, 3.0)),
            "the grey blues turn into, as a share of their level",
        ),
        number(
            "magentas",
            0.8,
            Some((-2.0, 3.0)),
            "the grey magentas turn into, as a share of their level",
        ),
        number(
            "tint",
            0.0,
            Some((0.0, 1.0)),
            "how much of `tint-color` colours the grey, 0 to 1",
        ),
        color(
            "tint-color",
            [0.882_353, 0.827_451, 0.701_961, 1.0],
            "the colour the grey takes",
        ),
    ],
};

/// The properties of the hue and saturation effect.
pub static HUE_SATURATION: Registry = Registry {
    kind: "hue-saturation",
    rows: &[
        number("hue", 0.0, None, "how far hues turn, in degrees"),
        number(
            "saturation",
            0.0,
            Some((-1.0, 1.0)),
            "-1 takes all colour out, 1 saturates fully",
        ),
        number(
            "lightness",
            0.0,
            Some((-1.0, 1.0)),
            "-1 turns every colour black, 1 white",
        ),
        number(
            "colorize-hue",
            0.0,
            None,
            "the hue every colour takes when colourising, in degrees",
        ),
        number(
            "colorize-saturation",
            0.25,
            Some((0.0, 1.0)),
            "the saturation every colour takes when colourising",
        ),
        number(
            "colorize-lightness",
            0.0,
            Some((-1.0, 1.0)),
            "how far colourising moves lightness towards white (1) or black (-1)",
        ),
    ],
};

/// The properties of the exposure effect.
pub static EXPOSURE: Registry = Registry {
    kind: "exposure",
    rows: &[
        number(
            "exposure",
            0.0,
            Some((-100.0, 100.0)),
            "stops of light: each doubles or halves it",
        ),
        number(
            "offset",
            0.0,
            Some((-2.0, 2.0)),
            "light added after the exposure; negative darkens the shadows",
        ),
        number(
            "gamma",
            1.0,
            Some((0.1, 10.0)),
            "a power of 1/gamma on the result: above 1 brightens the mid-tones",
        ),
    ],
};

/// The properties of the grade: one step's white balance, tones and
/// saturation, in light of gamma 2.4.
pub static GRADE: Registry = Registry {
    kind: "grade",
    rows: &[
        number(
            "exposure",
            0.0,
            Some((-10.0, 10.0)),
            "stops of light; above 0 the brighter a colour the less it gains, so white stays",
        ),
        number(
            "temperature",
            0.0,
            Some((-3.0, 3.0)),
            "warmer above 0, cooler below: at 1 red gains a stop of light and blue loses one, \
             and a grey keeps its luminance",
        ),
        number(
            "magenta",
            0.0,
            Some((-3.0, 3.0)),
            "towards magenta above 0, towards green below: at 1 green loses a stop of light, and a \
             grey keeps its luminance",
        ),
        number(
            "contrast",
            0.0,
            Some((-2.0, 2.0)),
            "how steeply levels cross mid grey, black and white kept; below 0 flatter",
        ),
        number(
            "highlights",
            0.0,
            Some((-1.5, 1.5)),
            "how far bright colours rise or fall, white kept; midtones follow",
        ),
        number(
            "shadows",
            0.0,
            Some((-1.5, 1.5)),
            "how far dark levels rise or fall, black kept",
        ),
        number(
            "whites",
            0.0,
            Some((-1.5, 1.5)),
            "how many stops of light the white point moves by",
        ),
        number(
            "blacks",
            0.0,
            Some((-1.5, 1.5)),
            "how far black is lifted, or cut below 0",
        ),
        number(
            "saturation",
            1.0,
            Some((0.0, 3.0)),
            "how far colours are from grey: 0 takes all colour out; above 1 pure colours gain least",
        ),
        number(
            "vibrance",
            0.0,
            Some((-1.0, 1.0)),
            "saturation that spares the colours that have it already; -1 takes all colour out",
        ),
    ],
};

/// The properties of the light sweep effect.
pub static LIGHT_SWEEP: Registry = Registry {
    kind: "light-sweep",
    rows: &[
        number(
            "intensity",
            0.25,
            Some((0.0, 5.0)),
            "strength of the swept light beam",
        ),
        point(
            "center",
            [0.0, 0.0],
            &["center-x", "center-y"],
            false,
            "a point on the beam's centre line, in layer px",
        ),
        number(
            "direction",
            -30.0,
            None,
            "angle of the beam in degrees clockwise from vertical",
        ),
        number(
            "width",
            50.0,
            Some((0.0, 4000.0)),
            "width of the light beam in layer px",
        ),
        number(
            "edge-intensity",
            0.5,
            Some((0.0, 5.0)),
            "extra brightness added along the layer's alpha edges",
        ),
        number(
            "edge-thickness",
            4.0,
            Some((0.0, 20.0)),
            "thickness of the highlighted edge band in layer px",
        ),
        color(
            "color",
            [1.0, 250.0 / 255.0, 240.0 / 255.0, 1.0],
            "colour of the swept light",
        ),
    ],
};

/// The properties of `sphere-map`.
pub static SPHERE_MAP: Registry = Registry {
    kind: "sphere-map",
    rows: &[
        number(
            "radius",
            200.0,
            Some((0.0, 10_000.0)),
            "radius of the projected sphere in px",
        ),
        point(
            "offset",
            [0.0, 0.0],
            &[],
            false,
            "centre of the projected sphere in px of the layer",
        ),
        number("rotation-x", 0.0, None, "sphere X rotation in degrees"),
        number("rotation-y", 0.0, None, "sphere Y rotation in degrees"),
        number("rotation-z", 0.0, None, "sphere Z rotation in degrees"),
        number(
            "light-intensity",
            1.0,
            Some((0.0, 100.0)),
            "directional light intensity multiplier",
        ),
        color(
            "light-color",
            [1.0, 1.0, 1.0, 1.0],
            "colour of the directional sphere light",
        ),
        number(
            "light-height",
            45.0,
            Some((-90.0, 90.0)),
            "elevation angle of the light above the horizon, in degrees",
        ),
        number(
            "light-direction",
            -45.0,
            None,
            "azimuth angle of the light in degrees",
        ),
        number("ambient", 0.2, Some((0.0, 10.0)), "ambient shading share"),
        number("diffuse", 0.8, Some((0.0, 10.0)), "diffuse shading share"),
        number(
            "specular",
            0.4,
            Some((0.0, 10.0)),
            "specular highlight strength",
        ),
        number(
            "roughness",
            0.05,
            Some((0.0, 1.0)),
            "surface roughness controlling specular spread, 0 to 1",
        ),
        number(
            "metal",
            0.5,
            Some((0.0, 1.0)),
            "how strongly specular reflections tint towards the surface colour, 0 to 1",
        ),
    ],
};

/// The properties of `pixel-polly`: shatters the layer into flying grid shards
/// from `start-time` onward.
pub static PIXEL_POLLY: Registry = Registry {
    kind: "pixel-polly",
    rows: &[
        number(
            "force",
            100.0,
            Some((0.0, 1_000.0)),
            "outward explosion force applied to shards",
        ),
        number(
            "gravity",
            1.0,
            Some((-10.0, 10.0)),
            "vertical acceleration pulling shards downwards",
        ),
        number(
            "spinning",
            0.0,
            Some((0.0, 1_000.0)),
            "angular velocity of tumbling shards, in degrees per second",
        ),
        point(
            "center",
            [0.0, 0.0],
            &["x", "y"],
            false,
            "origin of the outward explosion force, in px of the layer",
        ),
        number(
            "direction-randomness",
            0.2,
            Some((0.0, 1.0)),
            "random angular scatter added to shard launch directions, 0 to 1",
        ),
        number(
            "speed-randomness",
            0.2,
            Some((0.0, 1.0)),
            "random speed spread applied to shards, 0 to 1",
        ),
        number(
            "grid-spacing",
            20.0,
            Some((4.0, 200.0)),
            "size of each grid cell before shattering, in px",
        ),
        number(
            "start-time",
            0.0,
            Some((-600.0, 600.0)),
            "layer time in seconds when the shatter begins",
        ),
    ],
};

/// The properties of `particle-world`: a 3D particle system projected through
/// a virtual camera, drawn in place of what the layer drew.
pub static PARTICLE_WORLD: Registry = Registry {
    kind: "particle-world",
    rows: &[
        integrated(number(
            "rate",
            50.0,
            Some((0.0, 100_000.0)),
            "how many particles are born a second; its running total drives births",
        )),
        number(
            "longevity",
            1.0,
            Some((0.0, 3_000.0)),
            "how long each particle lives, in seconds",
        ),
        number(
            "position-x",
            0.0,
            None,
            "horizontal emitter centre in world units (fraction of layer width)",
        ),
        number(
            "position-y",
            0.0,
            None,
            "vertical emitter centre in world units (fraction of layer width)",
        ),
        number(
            "position-z",
            0.0,
            None,
            "depth of the emitter centre in world units",
        ),
        number(
            "radius-x",
            0.2,
            Some((0.0, 100.0)),
            "horizontal half-axis of the 3D emitter ellipsoid, in world units",
        ),
        number(
            "radius-y",
            0.2,
            Some((0.0, 100.0)),
            "vertical half-axis of the 3D emitter ellipsoid, in world units",
        ),
        number(
            "radius-z",
            0.2,
            Some((0.0, 100.0)),
            "depth half-axis of the 3D emitter ellipsoid, in world units",
        ),
        number(
            "velocity",
            1.0,
            Some((-100.0, 100.0)),
            "initial particle speed in world units per second",
        ),
        number(
            "gravity",
            0.5,
            Some((-100.0, 100.0)),
            "acceleration magnitude along the gravity vector, in world units per second squared",
        ),
        number(
            "gravity-x",
            0.0,
            Some((-10.0, 10.0)),
            "horizontal component of the gravity direction vector",
        ),
        number(
            "gravity-y",
            1.0,
            Some((-10.0, 10.0)),
            "vertical component of the gravity direction vector",
        ),
        number(
            "gravity-z",
            0.0,
            Some((-10.0, 10.0)),
            "depth component of the gravity direction vector",
        ),
        number(
            "resistance",
            0.0,
            Some((0.0, 100.0)),
            "velocity damping factor per second",
        ),
        number(
            "extra",
            1.0,
            Some((-100.0, 100.0)),
            "secondary physics parameter (spread, swirl, or turbulence)",
        ),
        number(
            "extra-angle",
            0.0,
            None,
            "secondary physics angle in degrees",
        ),
        number(
            "axis-x",
            0.0,
            Some((-10.0, 10.0)),
            "horizontal component of the directional emission axis",
        ),
        number(
            "axis-y",
            1.0,
            Some((-10.0, 10.0)),
            "vertical component of the directional emission axis",
        ),
        number(
            "axis-z",
            0.0,
            Some((-10.0, 10.0)),
            "depth component of the directional emission axis",
        ),
        number(
            "birth-size",
            0.25,
            Some((0.0, 100.0)),
            "particle diameter at birth, in world units",
        ),
        number(
            "death-size",
            0.25,
            Some((0.0, 100.0)),
            "particle diameter at death, in world units",
        ),
        number(
            "size-variation",
            0.5,
            Some((0.0, 1.0)),
            "random per-particle size variation, 0 to 1",
        ),
        number(
            "max-opacity",
            0.75,
            Some((0.0, 1.0)),
            "peak particle opacity, 0 to 1",
        ),
        color(
            "birth-color",
            [1.0, 1.0, 0.0, 1.0],
            "particle colour at birth",
        ),
        color(
            "death-color",
            [1.0, 0.0, 0.0, 1.0],
            "particle colour at death",
        ),
        color(
            "custom-birth-color",
            [1.0, 1.0, 1.0, 1.0],
            "custom colour map stop at birth (0 %)",
        ),
        color(
            "custom-25-color",
            [1.0, 1.0, 0.0, 1.0],
            "custom colour map stop at 25 % life",
        ),
        color(
            "custom-50-color",
            [1.0, 0.5, 0.0, 1.0],
            "custom colour map stop at 50 % life",
        ),
        color(
            "custom-75-color",
            [1.0, 0.0, 0.0, 1.0],
            "custom colour map stop at 75 % life",
        ),
        color(
            "custom-death-color",
            [0.0, 0.0, 0.0, 1.0],
            "custom colour map stop at death (100 %)",
        ),
        number(
            "rotation-speed",
            0.0,
            None,
            "particle tumbling rotation speed, in degrees per second",
        ),
        number(
            "initial-rotation",
            0.0,
            None,
            "initial random rotation spread at birth, in degrees",
        ),
        number(
            "camera-distance",
            1.0,
            Some((0.05, 100.0)),
            "distance from the virtual camera to the world origin",
        ),
        number(
            "camera-rotation-x",
            0.0,
            None,
            "virtual camera pitch angle in degrees",
        ),
        number(
            "camera-rotation-y",
            0.0,
            None,
            "virtual camera yaw angle in degrees",
        ),
        number(
            "camera-rotation-z",
            0.0,
            None,
            "virtual camera roll angle in degrees",
        ),
        number(
            "camera-fov",
            45.0,
            Some((5.0, 170.0)),
            "virtual camera horizontal field of view, in degrees",
        ),
        number(
            "seed",
            0.0,
            Some((0.0, 1_000_000.0)),
            "random seed controlling particle trajectories and sizes",
        ),
    ],
};

/// The properties of `shape-warp`.
pub static SHAPE_WARP: Registry = Registry {
    kind: "shape-warp",
    rows: &[
        number(
            "bend",
            0.5,
            Some((-1.0, 1.0)),
            "warp bend strength, -1 to 1",
        ),
        number(
            "h-distort",
            0.0,
            Some((-1.0, 1.0)),
            "horizontal perspective distortion, -1 to 1",
        ),
        number(
            "v-distort",
            0.0,
            Some((-1.0, 1.0)),
            "vertical perspective distortion, -1 to 1",
        ),
    ],
};

/// The properties of `card-wipe`.
pub static CARD_WIPE: Registry = Registry {
    kind: "card-wipe",
    rows: &[
        number(
            "completion",
            0.0,
            Some((0.0, 1.0)),
            "overall card flip transition progress, 0 to 1",
        ),
        number(
            "width",
            0.2,
            Some((0.0, 1.0)),
            "share of the transition duration over which each card flips, 0 to 1",
        ),
        number(
            "rows",
            10.0,
            Some((0.0, 200.0)),
            "number of horizontal card rows",
        ),
        number(
            "columns",
            10.0,
            Some((0.0, 200.0)),
            "number of vertical card columns",
        ),
        number(
            "card-scale",
            1.0,
            Some((0.0, 10.0)),
            "scale factor applied to each card about its centre",
        ),
        number(
            "randomness",
            0.0,
            Some((0.0, 1.0)),
            "timing randomness across cards, 0 to 1",
        ),
        number(
            "seed",
            0.0,
            Some((0.0, 100_000.0)),
            "random seed for per-card timing and flip choices",
        ),
        number(
            "camera-distance",
            2.0,
            Some((0.05, 100.0)),
            "virtual camera distance to the card plane; 2 matches the unscaled layer",
        ),
        number(
            "camera-rotation-x",
            0.0,
            None,
            "virtual camera pitch angle around the card plane, in degrees",
        ),
        number(
            "camera-rotation-y",
            0.0,
            None,
            "virtual camera yaw angle around the card plane, in degrees",
        ),
        number(
            "camera-rotation-z",
            0.0,
            None,
            "virtual camera roll angle around the card plane, in degrees",
        ),
    ],
};

/// The properties of `glass`.
pub static GLASS: Registry = Registry {
    kind: "glass",
    rows: &[
        number(
            "height",
            20.0,
            Some((-1000.0, 1000.0)),
            "bump surface height multiplier",
        ),
        number(
            "softness",
            20.0,
            Some((0.0, 500.0)),
            "Gaussian smoothing radius on the bump height map, in px",
        ),
        number(
            "displacement",
            100.0,
            Some((-1000.0, 1000.0)),
            "refractive displacement strength along surface normals",
        ),
        number(
            "light-intensity",
            1.0,
            Some((0.0, 100.0)),
            "directional light intensity multiplier",
        ),
        color(
            "light-color",
            [1.0, 1.0, 1.0, 1.0],
            "colour of the directional glass light",
        ),
        number(
            "light-height",
            45.0,
            Some((-90.0, 90.0)),
            "elevation angle of the light above the surface, in degrees",
        ),
        number(
            "light-direction",
            -45.0,
            None,
            "azimuth angle of the light in degrees",
        ),
        number("ambient", 0.2, Some((0.0, 10.0)), "ambient shading share"),
        number("diffuse", 0.8, Some((0.0, 10.0)), "diffuse shading share"),
        number(
            "specular",
            0.4,
            Some((0.0, 10.0)),
            "specular highlight strength",
        ),
        number(
            "roughness",
            0.05,
            Some((0.0, 1.0)),
            "surface roughness controlling specular spread, 0 to 1",
        ),
        number(
            "metal",
            0.5,
            Some((0.0, 1.0)),
            "how strongly specular reflections tint towards the surface colour, 0 to 1",
        ),
    ],
};

/// The properties of `image-wipe`.
pub static IMAGE_WIPE: Registry = Registry {
    kind: "image-wipe",
    rows: &[
        number(
            "completion",
            0.0,
            Some((0.0, 1.0)),
            "how much of the layer has been wiped away, 0 to 1",
        ),
        number(
            "softness",
            0.0,
            Some((0.0, 1.0)),
            "width of the soft transition band along the wipe edge, 0 to 1",
        ),
        number(
            "blur",
            0.0,
            Some((0.0, 500.0)),
            "Gaussian blur applied to the wipe gradient map before thresholding, in px",
        ),
    ],
};

/// The properties of `color-threshold`.
pub static COLOR_THRESHOLD: Registry = Registry {
    kind: "color-threshold",
    rows: &[
        number(
            "level",
            0.5,
            Some((0.0, 1.0)),
            "cutoff level below which pixels become black or transparent, 0 to 1",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the original image to keep, 0 to 1",
        ),
    ],
};

/// The properties of `stereo-3d`.
pub static STEREO_3D: Registry = Registry {
    kind: "stereo-3d",
    rows: &[
        number(
            "convergence",
            0.0,
            Some((-10000.0, 10000.0)),
            "horizontal shift per eye between left and right views, in pixels or as a fraction of layer width",
        ),
        number(
            "vertical",
            0.0,
            Some((-10000.0, 10000.0)),
            "vertical shift between left and right views, in pixels or as a fraction of layer height",
        ),
        number(
            "balance",
            0.0,
            Some((0.0, 1.0)),
            "crosstalk reduction balance in balanced anaglyph views, 0 to 1",
        ),
    ],
};

/// The properties of `hex-tile`.
pub static HEX_TILE: Registry = Registry {
    kind: "hex-tile",
    rows: &[
        number(
            "radius",
            100.0,
            Some((0.0, 5000.0)),
            "the circumradius of each hexagonal tile, in px",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the centre of the hexagonal lattice, in px of the layer",
        ),
        number(
            "rotation",
            0.0,
            None,
            "how far the hexagonal lattice rotates, in degrees",
        ),
        number(
            "smearing",
            0.0,
            Some((0.0, 1.0)),
            "edge feathering across tile seams, 0 to 1",
        ),
    ],
};

/// The properties of `bender`.
pub static BENDER: Registry = Registry {
    kind: "bender",
    rows: &[
        number(
            "amount",
            0.0,
            Some((-1000.0, 1000.0)),
            "how far the layer bends sideways perpendicular to the spine: 10 px of the layer a unit at the most bent row",
        ),
        point(
            "top",
            [0.0, 0.0],
            &[],
            false,
            "the top endpoint of the bending spine, in px of the layer",
        ),
        point(
            "base",
            [0.0, 0.0],
            &[],
            false,
            "the anchored base endpoint of the bending spine, in px of the layer",
        ),
    ],
};

/// The properties of `lens-flare`.
pub static LENS_FLARE: Registry = Registry {
    kind: "lens-flare",
    rows: &[
        number(
            "brightness",
            1.0,
            Some((0.0, 30.0)),
            "flare intensity multiplier (1 is 100%)",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the light source position in px of the layer",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the original image to keep, 0 to 1",
        ),
    ],
};

/// The properties of `matte-choker`.
pub static MATTE_CHOKER: Registry = Registry {
    kind: "matte-choker",
    rows: &[
        number(
            "softness-1",
            3.0,
            Some((0.0, 500.0)),
            "first pass geometric alpha softness, in px",
        ),
        number(
            "choke-1",
            0.0,
            Some((-127.0, 127.0)),
            "first pass matte choke (-127 expands, +127 shrinks)",
        ),
        number(
            "gray-softness-1",
            0.5,
            Some((0.0, 1.0)),
            "first pass grey-level transition softness, 0 to 1",
        ),
        number(
            "softness-2",
            3.0,
            Some((0.0, 500.0)),
            "second pass geometric alpha softness, in px",
        ),
        number(
            "choke-2",
            0.0,
            Some((-127.0, 127.0)),
            "second pass matte choke (-127 expands, +127 shrinks)",
        ),
        number(
            "gray-softness-2",
            0.5,
            Some((0.0, 1.0)),
            "second pass grey-level transition softness, 0 to 1",
        ),
        number(
            "iterations",
            1.0,
            Some((0.0, 5.0)),
            "number of choke pass pairs to apply",
        ),
    ],
};

/// The properties of `cell-pattern`.
pub static CELL_PATTERN: Registry = Registry {
    kind: "cell-pattern",
    rows: &[
        number(
            "evolution",
            0.0,
            None,
            "the phase of the cellular pattern, in degrees",
        ),
        number(
            "contrast",
            1.0,
            Some((0.0, 100.0)),
            "how far levels spread from mid grey, 1 as they are",
        ),
        number(
            "disperse",
            1.0,
            Some((0.0, 1.5)),
            "how far cell centres scatter from a regular grid, 0 to 1.5",
        ),
        number(
            "size",
            60.0,
            Some((0.0, 2000.0)),
            "the spacing between neighbouring cells, in px",
        ),
        point(
            "offset",
            [0.0, 0.0],
            &[],
            false,
            "where the cell lattice is anchored, in px of the layer",
        ),
        number(
            "seed",
            0.0,
            Some((0.0, 100_000.0)),
            "picks another cellular layout",
        ),
    ],
};

/// The properties of `toner`.
pub static TONER: Registry = Registry {
    kind: "toner",
    rows: &[
        color("shadows", [0.0, 0.0, 0.0, 1.0], "the colour black maps to"),
        color(
            "darktones",
            [0.250_98, 0.196_078, 0.039_216, 1.0],
            "the colour dark grey (25% luma) maps to in `pentone`",
        ),
        color(
            "midtones",
            [0.501_961, 0.392_157, 0.274_51, 1.0],
            "the colour mid grey maps to",
        ),
        color(
            "brights",
            [0.752_941, 0.666_667, 0.470_588, 1.0],
            "the colour bright grey (75% luma) maps to in `pentone`",
        ),
        color(
            "highlights",
            [1.0, 1.0, 1.0, 1.0],
            "the colour white maps to",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the original colour stays, 0 to 1",
        ),
    ],
};

/// The properties of the tiler effect.
pub static TILER: Registry = Registry {
    kind: "tiler",
    rows: &[
        number(
            "scale",
            1.0,
            Some((0.0, 100.0)),
            "the tile scale relative to the layer size; 0.5 tiles two across",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the centre about which the layer scales and tiles, in px of the layer",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the original image to keep, 0 to 1",
        ),
    ],
};

/// The properties of the channel blur effect.
pub static CHANNEL_BLUR: Registry = Registry {
    kind: "channel-blur",
    rows: &[
        number(
            "red",
            0.0,
            Some((0.0, 30_000.0)),
            "how far the red channel blurs, in px",
        ),
        number(
            "green",
            0.0,
            Some((0.0, 30_000.0)),
            "how far the green channel blurs, in px",
        ),
        number(
            "blue",
            0.0,
            Some((0.0, 30_000.0)),
            "how far the blue channel blurs, in px",
        ),
        number(
            "alpha",
            0.0,
            Some((0.0, 30_000.0)),
            "how far the alpha channel blurs, in px",
        ),
    ],
};

/// The properties of the light burst effect.
pub static LIGHT_BURST: Registry = Registry {
    kind: "light-burst",
    rows: &[
        number(
            "intensity",
            100.0,
            Some((0.0, 30_000.0)),
            "brightness of the light rays in percent; 0 leaves the layer unchanged",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the source point the light rays radiate from, in px of the layer",
        ),
        number(
            "ray-length",
            50.0,
            Some((-1000.0, 1000.0)),
            "length of the light rays radiating from `center`",
        ),
        color(
            "color",
            [1.0, 1.0, 1.0, 1.0],
            "tint colour applied to the rays when `colorize` is `on`",
        ),
    ],
};

/// The properties of the broadcast colors effect.
pub static BROADCAST_COLORS: Registry = Registry {
    kind: "broadcast-colors",
    rows: &[number(
        "max-amplitude",
        110.0,
        Some((0.0, 120.0)),
        "maximum composite broadcast signal amplitude in IRE (0 to 120)",
    )],
};

/// The properties of the median filter effect.
pub static MEDIAN: Registry = Registry {
    kind: "median",
    rows: &[number(
        "radius",
        0.0,
        Some((0.0, 500.0)),
        "half-width of the square neighbourhood in px of the layer; 0 leaves pixels unchanged",
    )],
};

/// The properties of the scale wipe effect.
pub static SCALE_WIPE: Registry = Registry {
    kind: "scale-wipe",
    rows: &[
        number(
            "stretch",
            0.0,
            Some((0.0, 1000.0)),
            "how strongly pixels past the wipe line stretch along `direction`; 0 leaves pixels unchanged",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "a point on the wipe line, in px of the layer",
        ),
        number(
            "direction",
            0.0,
            None,
            "direction of the stretch in degrees clockwise from up",
        ),
    ],
};

/// The properties of the twirl effect.
pub static TWIRL: Registry = Registry {
    kind: "twirl",
    rows: &[
        number(
            "angle",
            0.0,
            None,
            "twirl rotation at the centre, in degrees; 0 leaves pixels unchanged",
        ),
        number(
            "radius",
            20.0,
            Some((0.0, 100.0)),
            "twirl extent as a percentage of the layer's longer side",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the centre of the twirl, in px of the layer",
        ),
    ],
};

/// The properties of the scatter effect.
pub static PIXEL_SCATTER: Registry = Registry {
    kind: "pixel-scatter",
    rows: &[number(
        "amount",
        0.0,
        Some((0.0, 1000.0)),
        "maximum pixel scatter distance in px of the layer; 0 leaves pixels unchanged",
    )],
};

/// The properties of the ripple effect.
pub static RIPPLE: Registry = Registry {
    kind: "ripple",
    rows: &[
        number(
            "radius",
            0.0,
            Some((0.0, 100.0)),
            "extent of the ripple as a percentage of the layer's half-diagonal; 0 draws unchanged",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the centre of the ripples, in px of the layer",
        ),
        number(
            "wave-speed",
            1.0,
            None,
            "how many wave cycles travel outward each second",
        ),
        number(
            "wave-width",
            20.0,
            Some((0.1, 100.0)),
            "relative wavelength of the ripples",
        ),
        number(
            "wave-height",
            20.0,
            Some((0.0, 400.0)),
            "peak-to-trough wave displacement amplitude, in px",
        ),
        number("phase", 0.0, None, "starting wave phase, in degrees"),
    ],
};

/// The properties of the photo filter effect.
pub static PHOTO_FILTER: Registry = Registry {
    kind: "photo-filter",
    rows: &[
        number(
            "density",
            0.25,
            Some((0.0, 1.0)),
            "how strongly the filter tints the layer, 0 to 1",
        ),
        color(
            "color",
            [236.0 / 255.0, 138.0 / 255.0, 0.0, 1.0],
            "the filter's optical colour",
        ),
    ],
};

/// The properties of the brightness and contrast effect.
pub static BRIGHTNESS_CONTRAST: Registry = Registry {
    kind: "brightness-contrast",
    rows: &[
        number(
            "brightness",
            0.0,
            Some((-1.5, 1.5)),
            "how far the levels rise (above 0) or fall: a curve that keeps black and white, or \
             with `legacy` the share of the full range added to every level",
        ),
        number(
            "contrast",
            0.0,
            Some((-1.0, 1.0)),
            "how far the levels move away from mid grey (above 0) or towards it: an S curve that \
             keeps black and white, held at -0.5, or with `legacy` a slope about mid grey that \
             reaches a threshold at 1 and flat grey at -1",
        ),
    ],
};

/// The properties of the levels effect.
pub static LEVELS: Registry = Registry {
    kind: "levels",
    rows: &[
        number(
            "input-black",
            0.0,
            None,
            "the level that becomes `output-black`, 0 to 1",
        ),
        number(
            "input-white",
            1.0,
            None,
            "the level that becomes `output-white`, 0 to 1",
        ),
        number(
            "gamma",
            1.0,
            Some((0.0, 5.0)),
            "the power between: above 1 brightens the mid-tones",
        ),
        number("output-black", 0.0, None, "the darkest level out, 0 to 1"),
        number("output-white", 1.0, None, "the brightest level out, 0 to 1"),
    ],
};

/// The properties of `mosaic`.
pub static MOSAIC: Registry = Registry {
    kind: "mosaic",
    rows: &[
        number(
            "columns",
            10.0,
            Some((1.0, 4000.0)),
            "how many blocks across the layer's box, rounded to a whole number",
        ),
        number(
            "rows",
            10.0,
            Some((1.0, 4000.0)),
            "how many blocks down the layer's box, rounded to a whole number",
        ),
        number(
            "block",
            0.0,
            Some((0.0, 30_000.0)),
            "the side of each block in px, from the box's top left corner, the last ones cut by \
             its edges; 0 counts them by `columns` and `rows`",
        ),
    ],
};

/// The properties of `extract`.
pub static EXTRACT: Registry = Registry {
    kind: "extract",
    rows: &[
        number(
            "black",
            0.0,
            Some((0.0, 255.0)),
            "the lowest 8-bit level kept, 0 to 255: a level rounding to it is kept",
        ),
        number(
            "white",
            255.0,
            Some((0.0, 255.0)),
            "the highest 8-bit level kept, 0 to 255: a level rounding to it is kept",
        ),
        number(
            "black-softness",
            0.0,
            Some((0.0, 255.0)),
            "how many 8-bit levels below the range the alpha takes to fall to nothing",
        ),
        number(
            "white-softness",
            0.0,
            Some((0.0, 255.0)),
            "how many 8-bit levels above the range the alpha takes to fall to nothing",
        ),
    ],
};

/// The properties of `color-key`.
pub static COLOR_KEY: Registry = Registry {
    kind: "color-key",
    rows: &[
        color("color", [0.0, 0.0, 1.0, 1.0], "the key colour"),
        number(
            "tolerance",
            0.0,
            Some((0.0, 1.0)),
            "the distance from the key colour, 0 to 1, within which a colour is keyed entirely",
        ),
        number(
            "softness",
            0.1,
            Some((0.0, 1.0)),
            "how far past `tolerance`, 0 to 1, a colour fades back in",
        ),
    ],
};

/// The properties of the invert effect.
pub static INVERT: Registry = Registry {
    kind: "invert",
    rows: &[number(
        "blend",
        0.0,
        Some((0.0, 1.0)),
        "how much of the original stays, 0 to 1",
    )],
};

/// A path property resting at the empty path.
const fn path(name: &'static str, doc: &'static str) -> PropertySpec {
    PropertySpec {
        name,
        ty: ValueType::Path,
        rest: Rest::Value(Value::Path(Path::EMPTY)),
        components: &[],
        range: None,
        broadcast: false,
        spatial: false,
        integral: false,
        doc,
    }
}

/// The properties of `color-cycle`: the cycle as one curve of the phase
/// per channel, `M x,y L x,y …` from phase to level, both 0 to 1, a point
/// per stop in rising phase, at most 16; then how the phase is moved and
/// how much of the original stays.
pub static COLOR_CYCLE: Registry = Registry {
    kind: "color-cycle",
    rows: &[
        path(
            "red",
            "the cycle's red at each phase; empty, the phase itself",
        ),
        path(
            "green",
            "the cycle's green at each phase; empty, the phase itself",
        ),
        path(
            "blue",
            "the cycle's blue at each phase; empty, the phase itself",
        ),
        path("alpha", "the cycle's alpha at each phase; empty, 1"),
        number(
            "shift",
            0.0,
            None,
            "how far round the cycle the phase is moved, in degrees",
        ),
        number(
            "repetitions",
            1.0,
            Some((0.0, 64.0)),
            "how many times the cycle runs over the phase",
        ),
        number(
            "blend",
            0.0,
            Some((0.0, 1.0)),
            "how much of the original stays, 0 to 1",
        ),
    ],
};

/// The levels a colour cycle's phase is read from.
const PHASES: &[&str] = &[
    "intensity",
    "red",
    "green",
    "blue",
    "hue",
    "lightness",
    "saturation",
    "value",
    "alpha",
    "zero",
];

/// The properties of the curves effect: one curve per channel, each the
/// points `M x,y L x,y …` from input to output level, 0 to 1, in rising `x`,
/// at most 16, joined by a natural cubic spline. An empty path is the
/// straight line, which changes nothing.
pub static CURVES: Registry = Registry {
    kind: "curves",
    rows: &[
        PropertySpec {
            name: "rgb",
            ty: ValueType::Path,
            rest: Rest::Value(Value::Path(Path::EMPTY)),
            components: &[],
            range: None,
            broadcast: false,
            spatial: false,
            integral: false,
            doc: "the curve of red, green and blue alike, after their own",
        },
        PropertySpec {
            name: "red",
            ty: ValueType::Path,
            rest: Rest::Value(Value::Path(Path::EMPTY)),
            components: &[],
            range: None,
            broadcast: false,
            spatial: false,
            integral: false,
            doc: "the curve of red",
        },
        PropertySpec {
            name: "green",
            ty: ValueType::Path,
            rest: Rest::Value(Value::Path(Path::EMPTY)),
            components: &[],
            range: None,
            broadcast: false,
            spatial: false,
            integral: false,
            doc: "the curve of green",
        },
        PropertySpec {
            name: "blue",
            ty: ValueType::Path,
            rest: Rest::Value(Value::Path(Path::EMPTY)),
            components: &[],
            range: None,
            broadcast: false,
            spatial: false,
            integral: false,
            doc: "the curve of blue",
        },
        PropertySpec {
            name: "alpha",
            ty: ValueType::Path,
            rest: Rest::Value(Value::Path(Path::EMPTY)),
            components: &[],
            range: None,
            broadcast: false,
            spatial: false,
            integral: false,
            doc: "the curve of alpha",
        },
    ],
};

/// The channels an effect can work on.
const CHANNELS: &[&str] = &["rgb", "red", "green", "blue", "alpha"];

/// The properties of a trim.
pub static TRIM: Registry = Registry {
    kind: "trim",
    rows: &[
        number(
            "end",
            1.0,
            Some((0.0, 1.0)),
            "where the drawn stretch ends, as a share of the outline's length",
        ),
        number(
            "start",
            0.0,
            Some((0.0, 1.0)),
            "where the drawn stretch starts, as a share of the outline's length",
        ),
        number(
            "offset",
            0.0,
            None,
            "how far the stretch is shifted along the outline, in degrees; 360 is once around",
        ),
    ],
};

/// The properties of a merge: none, its mode is a setting.
pub static MERGE: Registry = Registry {
    kind: "merge",
    rows: &[],
};

/// The properties of round corners.
pub static ROUND_CORNERS: Registry = Registry {
    kind: "round-corners",
    rows: &[number(
        "radius",
        10.0,
        Some((0.0, f64::INFINITY)),
        "how far back along each side a corner is cut, in px, at most half the side",
    )],
};

/// The properties of a puppet ([D130]): the mesh it lays over the outlines
/// above it, whose pins then bend them.
///
/// [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md
pub static PUPPET: Registry = Registry {
    kind: "puppet",
    rows: &[
        number(
            "spacing",
            10.0,
            Some((1.0, f64::INFINITY)),
            "the side of the mesh's triangles, in px of its group: smaller follows the outlines \
             more closely and costs more",
        ),
        number(
            "expansion",
            3.0,
            Some((0.0, f64::INFINITY)),
            "how far past the outlines the mesh reaches, in px, so a stroke drawn along an \
             outline is inside it; at least half the widest stroke",
        ),
    ],
};

/// The properties of a puppet's pin ([D130]).
///
/// [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md
pub static PIN: Registry = Registry {
    kind: "pin",
    rows: &[
        point(
            "at",
            [0.0, 0.0],
            &[],
            false,
            "where the pin holds the mesh at rest, in px of the puppet's group",
        ),
        point(
            "move",
            [0.0, 0.0],
            &["move-x", "move-y"],
            false,
            "how far the pin has moved its point from `at`, in px",
        ),
        number(
            "turn",
            0.0,
            None,
            "how far the pin turns the mesh around it, in degrees, clockwise",
        ),
        number(
            "scale",
            1.0,
            Some((0.0, f64::INFINITY)),
            "how much the pin grows the mesh around it",
        ),
    ],
};

/// The properties of a puppet's starch ([D130]).
///
/// [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md
pub static STARCH: Registry = Registry {
    kind: "starch",
    rows: &[
        point(
            "at",
            [0.0, 0.0],
            &[],
            false,
            "the middle of the stiffened area, in px of the puppet's group",
        ),
        number(
            "amount",
            0.5,
            Some((0.0, 1.0)),
            "how stiff the area is: 0 bends as the rest of the mesh, 1 hardly bends",
        ),
        number(
            "extent",
            20.0,
            Some((0.0, f64::INFINITY)),
            "how far from `at` the stiffening reaches, in px, fading to nothing at its edge",
        ),
    ],
};

/// The properties of a repeater. Copy `k` of `n` takes the transform
/// `k + offset` times over: moved by that many `position`s, turned by that
/// many `rotate`s and scaled by `scale` to that power, both about `anchor`.
/// With a `stagger`, each copy shows what is above the repeater as it was
/// its turns of `stagger` frames earlier, in the turns its `order` sets.
pub static REPEATER: Registry = Registry {
    kind: "repeater",
    rows: &[
        number(
            "copies",
            3.0,
            Some((0.0, f64::INFINITY)),
            "how many copies are drawn, the first in place; a fractional part draws one more, \
             faded by that part",
        ),
        number(
            "offset",
            0.0,
            None,
            "how many steps of the transform every copy takes before its own, fractional or \
             negative",
        ),
        PropertySpec {
            name: "position",
            ty: ValueType::Point,
            rest: Rest::Value(Value::Point([100.0, 0.0])),
            components: &["x", "y"],
            range: None,
            broadcast: false,
            spatial: true,
            integral: false,
            doc: "how far each copy moves from the one before, in px of the group",
        },
        PropertySpec {
            name: "anchor",
            ty: ValueType::Point,
            rest: Rest::Value(Value::Point([0.0, 0.0])),
            components: &["anchor-x", "anchor-y"],
            range: None,
            broadcast: false,
            spatial: true,
            integral: false,
            doc: "the point each copy turns and scales about, in px of the group",
        },
        point(
            "scale",
            [1.0, 1.0],
            &["scale-x", "scale-y"],
            true,
            "the size factor of each copy over the one before, on each axis; one number scales \
             both",
        ),
        number(
            "rotate",
            0.0,
            None,
            "the turn of each copy over the one before, in degrees, clockwise",
        ),
        number(
            "start-opacity",
            1.0,
            Some((0.0, 1.0)),
            "the opacity of the first copy, 0 (invisible) to 1 (solid)",
        ),
        number(
            "end-opacity",
            1.0,
            Some((0.0, 1.0)),
            "the opacity the copies fade towards, one step past the last",
        ),
        number(
            "stagger",
            0.0,
            None,
            "how many frames each copy waits after the one before it in the order, showing what \
             is above the repeater as it was that much earlier; negative runs each ahead",
        ),
        number("seed", 0.0, None, "which shuffle the `random` order takes"),
    ],
};

/// The properties of an expansion.
pub static EXPAND: Registry = Registry {
    kind: "expand",
    rows: &[
        number(
            "amount",
            10.0,
            None,
            "how far the outlines move out, in px; a negative amount moves them in",
        ),
        number(
            "miter",
            4.0,
            Some((1.0, f64::INFINITY)),
            "how far a `miter` join may reach from its corner, in amounts, before it is \
             bevelled",
        ),
        number(
            "copies",
            1.0,
            Some((0.0, f64::INFINITY)),
            "how many expanded outlines each outline becomes, each one amount further out; \
             counts by its whole part",
        ),
        number(
            "copy-offset",
            0.0,
            None,
            "how many amounts every copy moves further out",
        ),
    ],
};

/// The properties of a zigzag modifier.
pub static ZIGZAG: Registry = Registry {
    kind: "zigzag",
    rows: &[
        number(
            "size",
            10.0,
            None,
            "how far each ridge moves off the outline, in px",
        ),
        number(
            "ridges",
            10.0,
            Some((0.0, f64::INFINITY)),
            "how many ridges sit along each segment of the outline",
        ),
    ],
};

/// The properties of a wiggle-paths modifier.
pub static WIGGLE_PATHS: Registry = Registry {
    kind: "wiggle-paths",
    rows: &[
        number(
            "size",
            10.0,
            None,
            "how far each vertex may move from the outline, in px",
        ),
        number(
            "detail",
            10.0,
            Some((0.0, 1000.0)),
            "how many wiggled vertices are placed along each segment",
        ),
        number(
            "wiggles",
            2.0,
            Some((0.0, 1000.0)),
            "how many wiggles occur per second",
        ),
        number(
            "correlation",
            0.5,
            Some((0.0, 1.0)),
            "how closely neighbouring vertices move together, 0 to 1",
        ),
        number(
            "temporal-phase",
            0.0,
            None,
            "starting phase of the temporal wiggle, in degrees",
        ),
        number(
            "spatial-phase",
            0.0,
            None,
            "spatial phase shift along the outline, in degrees",
        ),
        number("seed", 0.0, None, "picks another wiggle pattern"),
    ],
};

/// The properties of a bloat modifier.
pub static BLOAT: Registry = Registry {
    kind: "bloat",
    rows: &[number(
        "amount",
        0.0,
        None,
        "how much of their way to the middle of the outline its points move, as its handles \
         move as much away from it; a negative amount puckers: the points move out and the \
         handles in",
    )],
};

/// The properties of a twist modifier.
pub static TWIST: Registry = Registry {
    kind: "twist",
    rows: &[
        number(
            "angle",
            0.0,
            None,
            "how far points twist per 100 px from `center`, in degrees",
        ),
        point(
            "center",
            [0.0, 0.0],
            &[],
            false,
            "the centre about which the outline twists, in the group's px",
        ),
    ],
};

/// Every kind of shape item.
pub static SHAPES: [ItemKind; 19] = [
    ItemKind {
        name: "group",
        role: Role::Group,
        registry: &GROUP,
        primary: Primary::Items(&SHAPES),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "items under one transform and opacity; paints in it draw the outlines above them, \
              in it and in its groups",
    },
    ItemKind {
        name: "rect",
        role: Role::Geometry,
        registry: &RECT,
        primary: Primary::Property("size"),
        settings: &[DIRECTION],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "a rectangle centred on `position`, with rounded corners",
    },
    ItemKind {
        name: "ellipse",
        role: Role::Geometry,
        registry: &ELLIPSE,
        primary: Primary::Property("size"),
        settings: &[DIRECTION],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "an ellipse centred on `position`",
    },
    ItemKind {
        name: "star",
        role: Role::Geometry,
        registry: &STAR,
        primary: Primary::Property("points"),
        settings: &[
            SettingSpec {
                name: "type",
                choices: &["star", "polygon"],
                default: "star",
                doc: "`star` alternates points and inner corners; `polygon` has only corners, \
                      and leaves `inner-radius` and `inner-roundness` unused",
            },
            DIRECTION,
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "a star or a regular polygon centred on `position`, its first point straight up",
    },
    ItemKind {
        name: "path",
        role: Role::Geometry,
        registry: &PATH,
        primary: Primary::Property("path"),
        settings: &[SettingSpec {
            name: "direction",
            choices: &["forward", "reversed"],
            default: "forward",
            doc: "which way the outline runs, which a trim follows and a `nonzero` fill counts: \
                  as `path` says it, or from its end back",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "a bézier outline, open or closed",
    },
    ItemKind {
        name: "fill",
        role: Role::Paint,
        registry: &FILL,
        primary: Primary::Property("color"),
        settings: &[
            SettingSpec {
                name: "rule",
                choices: &["nonzero", "evenodd"],
                default: "nonzero",
                doc: "which areas count as inside where outlines cross",
            },
            PAINT_COMPOSITE,
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "paints the inside of the outlines above it",
    },
    ItemKind {
        name: "stroke",
        role: Role::Paint,
        registry: &STROKE,
        primary: Primary::Property("color"),
        settings: &[
            SettingSpec {
                name: "cap",
                choices: &["butt", "round", "square"],
                default: "butt",
                doc: "how open ends finish",
            },
            SettingSpec {
                name: "join",
                choices: &["miter", "round", "bevel"],
                default: "miter",
                doc: "how corners finish",
            },
            TAPER_UNITS,
            WAVE_UNITS,
            WIDTH_SPACE,
            PAINT_COMPOSITE,
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "paints a line along the outlines above it",
    },
    ItemKind {
        name: "gradient-fill",
        role: Role::Paint,
        registry: &GRADIENT_FILL,
        primary: Primary::Items(&STOPS),
        settings: &[
            SettingSpec {
                name: "type",
                choices: &["linear", "radial"],
                default: "linear",
                doc: "`linear` runs the colours from `start` to `end`; `radial` rings them about \
                      `start` out to the circle through `end`",
            },
            SettingSpec {
                name: "rule",
                choices: &["nonzero", "evenodd"],
                default: "nonzero",
                doc: "which areas count as inside where outlines cross",
            },
            STOP_MIX,
            PAST_ENDS,
            PAINT_COMPOSITE,
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "paints the inside of the outlines above it with a gradient of its stops",
    },
    ItemKind {
        name: "gradient-stroke",
        role: Role::Paint,
        registry: &GRADIENT_STROKE,
        primary: Primary::Items(&STOPS),
        settings: &[
            SettingSpec {
                name: "type",
                choices: &["linear", "radial"],
                default: "linear",
                doc: "`linear` runs the colours from `start` to `end`; `radial` rings them about \
                      `start` out to the circle through `end`",
            },
            SettingSpec {
                name: "cap",
                choices: &["butt", "round", "square"],
                default: "butt",
                doc: "how open ends finish",
            },
            SettingSpec {
                name: "join",
                choices: &["miter", "round", "bevel"],
                default: "miter",
                doc: "how corners finish",
            },
            TAPER_UNITS,
            WAVE_UNITS,
            WIDTH_SPACE,
            STOP_MIX,
            PAST_ENDS,
            PAINT_COMPOSITE,
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "paints a line along the outlines above it with a gradient of its stops",
    },
    ItemKind {
        name: "trim",
        role: Role::Modifier,
        registry: &TRIM,
        primary: Primary::Property("end"),
        settings: &[SettingSpec {
            name: "mode",
            choices: &["each", "joined"],
            default: "each",
            doc: "`each` cuts every outline the same way on its own; `joined` cuts them as one \
                  line, in order",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "cuts the outlines above it, and those in the groups above it, down to a stretch \
              of their length, for every paint that draws them",
    },
    ItemKind {
        name: "merge",
        role: Role::Modifier,
        registry: &MERGE,
        primary: Primary::Setting("mode"),
        settings: &[
            SettingSpec {
                name: "mode",
                choices: &["merge", "add", "subtract", "intersect", "exclude"],
                default: "merge",
                doc: "`merge` keeps the outlines as they are, one after another; the others combine \
                  the areas inside them, the first outline with each next one in turn: `add` \
                  takes either, `subtract` the first without the next, `intersect` both, \
                  `exclude` one but not both",
            },
            SettingSpec {
                name: "start",
                choices: &["sweep", "foot"],
                default: "sweep",
                doc: "where each outline the areas leave starts and which way it runs, which a \
                  `trim` after it counts from: `sweep`, as combining them leaves it, clockwise; \
                  `foot`, at the end of the first side that rises from its lowest point, \
                  counterclockwise, a hole the other way, and each an outline of its own",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "replaces the outlines above it, and those in the groups above it, by one outline \
              in its group; the paints above it no longer draw them",
    },
    ItemKind {
        name: "round-corners",
        role: Role::Modifier,
        registry: &ROUND_CORNERS,
        primary: Primary::Property("radius"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "rounds the sharp corners of the outlines above it, and of those in the groups \
              above it, for every paint that draws them",
    },
    ItemKind {
        name: "puppet",
        role: Role::Modifier,
        registry: &PUPPET,
        primary: Primary::Items(&PINS),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays a mesh over the outlines above it, and those in the groups above it, and \
              bends them as its pins move, turn and grow it, as rigid as it can, for every \
              paint that draws them",
    },
    ItemKind {
        name: "repeater",
        role: Role::Repeater,
        registry: &REPEATER,
        primary: Primary::Property("copies"),
        settings: &[
            SettingSpec {
                name: "composite",
                choices: &["below", "above"],
                default: "below",
                doc: "`below` draws each copy under the one before, so the first is on top; \
                      `above` draws each over it",
            },
            SettingSpec {
                name: "order",
                choices: &ORDERS,
                default: "first",
                doc: "which copy goes first when it staggers: from the first copy, from the last, \
                      outward from the middle, inward from both ends, shuffled by `seed`, \
                      `drawn` one after another in a shuffle that is always the same, or \
                      `scattered`, each at a turn of its own that others may share",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws everything above it in its group again as copies, outlines and paints \
              alike, each moved, turned, scaled and faded one step further, and with a \
              `stagger` each its turn later",
    },
    ItemKind {
        name: "expand",
        role: Role::Modifier,
        registry: &EXPAND,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "join",
                choices: &["miter", "round", "bevel"],
                default: "miter",
                doc: "how the moved sides meet where the outline turns away from them",
            },
            SettingSpec {
                name: "loops",
                choices: &["keep", "cut"],
                default: "keep",
                doc: "what becomes of the loops the moved sides make where an outline is too narrow \
                  for the amount: `keep` draws them; `cut` moves the area the outline covers, \
                  out by an amount above 0 whichever way it runs, and leaves only what is as \
                  far inside it, or as near to it outside, as the amount says",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves the outlines above it, and those in the groups above it, out by an amount, \
              for every paint that draws them",
    },
    ItemKind {
        name: "zigzag",
        role: Role::Modifier,
        registry: &ZIGZAG,
        primary: Primary::Property("size"),
        settings: &[SettingSpec {
            name: "points",
            choices: &["corner", "smooth"],
            default: "corner",
            doc: "`corner` joins ridges with straight lines; `smooth` curves through them",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns each segment of the outlines above it, and of those in the groups above it, \
              into alternating ridges and valleys, for every paint that draws them",
    },
    ItemKind {
        name: "twist",
        role: Role::Modifier,
        registry: &TWIST,
        primary: Primary::Property("angle"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "rotates each point of the outlines above it about `center` proportionally to its \
              distance from `center`, for every paint that draws them",
    },
    ItemKind {
        name: "wiggle-paths",
        role: Role::Modifier,
        registry: &WIGGLE_PATHS,
        primary: Primary::Property("size"),
        settings: &[SettingSpec {
            name: "points",
            choices: &["corner", "smooth"],
            default: "corner",
            doc: "`corner` joins displaced vertices with straight lines; `smooth` curves through them",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: true,
        doc: "subdivides and displaces outline vertices smoothly over time",
    },
    ItemKind {
        name: "bloat",
        role: Role::Modifier,
        registry: &BLOAT,
        primary: Primary::Property("amount"),
        settings: &[SettingSpec {
            name: "center",
            choices: &["box", "mean"],
            default: "box",
            doc: "what the outline's middle is: `box` the middle of the box around its points, \
                  `mean` the mean of them",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "swells the sides of the outlines above it, and of those in the groups above it, as \
              their points move in, or with a negative amount puckers them, for every paint that \
              draws them",
    },
];

/// Every kind of effect.
pub static EFFECTS: [ItemKind; 115] = [
    ItemKind {
        name: "fill",
        role: Role::Effect,
        registry: &FILL_EFFECT,
        primary: Primary::Property("color"),
        settings: &[
            SettingSpec {
                name: "inverted",
                choices: &["off", "on"],
                default: "off",
                doc: "`on` fills where the layer does not draw instead, inside its box: the colour \
                      takes the layer's transparency as its coverage, and what the layer drew is \
                      cleared",
            },
            SettingSpec {
                name: "masks",
                choices: &["off", "all"],
                default: "off",
                doc: "`all` fills the union of every mask on the layer instead of the layer's own \
                      alpha",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns every drawn pixel of the layer one colour, keeping its coverage; inverted, \
              fills the rest of the layer's box",
    },
    ItemKind {
        name: "solid-composite",
        role: Role::Effect,
        registry: &SOLID_COMPOSITE,
        primary: Primary::Property("color"),
        settings: &[SettingSpec {
            name: "mode",
            choices: SOLID_COMPOSITE_MODES,
            default: "normal",
            doc: "how the layer is laid over the solid: `normal`, `add` or the blend mode of \
                  that name",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays the layer, at `source-opacity`, over a solid of `color` at `opacity` that \
              fills the layer's box",
    },
    ItemKind {
        name: "composite-original",
        role: Role::Effect,
        registry: &COMPOSITE_ORIGINAL,
        primary: Primary::Setting("mode"),
        settings: &[
            SettingSpec {
                name: "mode",
                choices: COMPOSITE_MODES,
                default: "in-front",
                doc: "how the layer's pre-effect original combines with the pixels before this \
                      effect: laid `in-front` or `behind`, `copy`ing it in place, blended by a \
                      blend mode, stencilled or cut out, or `alpha-add` / `premultiplied-over`",
            },
            SettingSpec {
                name: "rgb-only",
                choices: &["on", "off"],
                default: "on",
                doc: "whether to keep the incoming alpha channel (`on`) rather than compositing \
                      alpha too (`off`); ignored by stencil, silhouette, `alpha-add` and \
                      `premultiplied-over` modes",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "composites the layer's own pixels from before any of its effects ran back with \
              the result of the effects before it",
    },
    ItemKind {
        name: "transform",
        role: Role::Effect,
        registry: &TRANSFORM_EFFECT,
        primary: Primary::Property("scale"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves, scales, turns and fades everything the layer draws, inside the layer: \
              `anchor` sits at `position`, both at the origin by default, so a scale or turn \
              on its own is about the origin",
    },
    ItemKind {
        name: "tint",
        role: Role::Effect,
        registry: &TINT,
        primary: Primary::Property("amount"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "maps each colour's luminance from `black` to `white`",
    },
    ItemKind {
        name: "tritone",
        role: Role::Effect,
        registry: &TRITONE,
        primary: Primary::Property("midtones"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "maps each colour's luminance from `shadows` through `midtones` to `highlights`",
    },
    ItemKind {
        name: "posterize",
        role: Role::Effect,
        registry: &POSTERIZE,
        primary: Primary::Property("level"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "cuts each colour channel into `level` bands of equal width, each drawn as one \
              level from black to white",
    },
    ItemKind {
        name: "add-noise",
        role: Role::Effect,
        registry: &ADD_NOISE,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "color",
                choices: &["on", "off"],
                default: "on",
                doc: "`on` moves each colour channel by a draw of its own; `off` moves all three \
                      by one, so the noise is grey",
            },
            SettingSpec {
                name: "clipping",
                choices: &["on", "off"],
                default: "on",
                doc: "`on` holds levels moved past black or white there; `off` brings them round \
                      from the other end",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves each pixel's colour by a random amount up to `amount`, drawn afresh at every \
              moment of the layer's time and for every px of the layer",
    },
    ItemKind {
        name: "hue-saturation",
        role: Role::Effect,
        registry: &HUE_SATURATION,
        primary: Primary::Property("hue"),
        settings: &[SettingSpec {
            name: "mode",
            choices: &["adjust", "colorize"],
            default: "adjust",
            doc: "`adjust` turns hues and changes saturation and lightness; `colorize` gives \
                  every colour the `colorize-` hue and saturation, keeping its lightness",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns hues and changes saturation and lightness",
    },
    ItemKind {
        name: "color-cycle",
        role: Role::Effect,
        registry: &COLOR_CYCLE,
        primary: Primary::Setting("phase-from"),
        settings: &[
            SettingSpec {
                name: "phase-from",
                choices: PHASES,
                default: "intensity",
                doc: "which level of a pixel's straight colour is its phase: `intensity` the mean \
                      of its colours, `value` the largest, `zero` none",
            },
            SettingSpec {
                name: "add-from",
                choices: PHASES,
                default: "intensity",
                doc: "which level of the `add` layer is added to the phase",
            },
            SettingSpec {
                name: "add-mode",
                choices: &["wrap", "clamp", "average", "screen"],
                default: "wrap",
                doc: "how the added level joins the phase: summed and wrapped, summed and held at \
                      1, averaged, or screened",
            },
            SettingSpec {
                name: "modify",
                choices: &[
                    "all",
                    "red",
                    "green",
                    "blue",
                    "red-green",
                    "green-blue",
                    "red-blue",
                    "hue",
                    "lightness",
                    "saturation",
                    "hue-lightness",
                    "lightness-saturation",
                    "hue-saturation",
                    "none",
                ],
                default: "all",
                doc: "which channels the cycle's colour replaces: some of red, green and blue, or \
                      of hue, lightness and saturation, or none",
            },
            SettingSpec {
                name: "interpolate",
                choices: &["on", "off"],
                default: "on",
                doc: "whether the cycle runs straight from point to point (`on`) or holds each \
                      point's colour until the next (`off`)",
            },
            SettingSpec {
                name: "modify-alpha",
                choices: &["on", "off"],
                default: "on",
                doc: "whether the cycle's alpha multiplies the pixel's",
            },
        ],
        input: Some(Input {
            key: "add",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "sends a phase read off each pixel, plus one read off the `add` layer, round a cycle \
              of colours that replace the pixel's",
    },
    ItemKind {
        name: "exposure",
        role: Role::Effect,
        registry: &EXPOSURE,
        primary: Primary::Property("exposure"),
        settings: &[SettingSpec {
            name: "space",
            choices: &["linear", "gamma"],
            default: "linear",
            doc: "`linear` works on light, decoding sRGB first and encoding it again after; \
                  `gamma` works on the values as they are",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "changes exposure in stops, as a camera does",
    },
    ItemKind {
        name: "grade",
        role: Role::Effect,
        registry: &GRADE,
        primary: Primary::Property("exposure"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "grades colour in one step: white balance, tones, saturation and vibrance",
    },
    ItemKind {
        name: "brightness-contrast",
        role: Role::Effect,
        registry: &BRIGHTNESS_CONTRAST,
        primary: Primary::Property("brightness"),
        settings: &[SettingSpec {
            name: "legacy",
            choices: &["off", "on"],
            default: "off",
            doc: "`off` bends the levels by curves that keep black and white; `on` moves them \
                  along a straight line, clipped",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "brightens or darkens the levels and moves them from or towards mid grey",
    },
    ItemKind {
        name: "sphere-map",
        role: Role::Effect,
        registry: &SPHERE_MAP,
        primary: Primary::Property("radius"),
        settings: &[SettingSpec {
            name: "render",
            choices: &["full", "outside", "inside"],
            default: "full",
            doc: "which hemisphere of the sphere to render",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "wraps the layer equirectangularly onto a lit, rotatable 3D sphere",
    },
    ItemKind {
        name: "pixel-polly",
        role: Role::Effect,
        registry: &PIXEL_POLLY,
        primary: Primary::Property("force"),
        settings: &[SettingSpec {
            name: "object",
            choices: &[
                "textured-polygons",
                "textured-squares",
                "polygons",
                "squares",
            ],
            default: "textured-polygons",
            doc: "whether shards are triangles or squares and whether they carry texture",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: true,
        doc: "shatters the layer into flying polygonal or square grid shards over time",
    },
    ItemKind {
        name: "particle-world",
        role: Role::Effect,
        registry: &PARTICLE_WORLD,
        primary: Primary::Property("rate"),
        settings: &[
            SettingSpec {
                name: "animation",
                choices: &[
                    "explosive",
                    "direction-axis",
                    "twirl",
                    "twirly",
                    "vortex",
                    "fire",
                    "jet-sideways",
                    "cone-axis",
                    "viscous",
                    "fractal-explosive",
                    "fractal-omni",
                ],
                default: "explosive",
                doc: "3D motion pattern governing emitted particles",
            },
            SettingSpec {
                name: "shape",
                choices: &[
                    "line",
                    "star",
                    "cube",
                    "sphere",
                    "faded-sphere",
                    "bubble",
                    "lens",
                    "tri-polygon",
                    "quad-polygon",
                    "textured-quad",
                ],
                default: "line",
                doc: "geometric or textured form of each particle",
            },
            SettingSpec {
                name: "color-map",
                choices: &["birth-to-death", "custom", "origin-constant"],
                default: "birth-to-death",
                doc: "how each particle's colour evolves across its lifetime",
            },
            SettingSpec {
                name: "opacity-map",
                choices: &[
                    "fade-in-out",
                    "constant",
                    "fade-out-sharp",
                    "fade-out",
                    "fade-in",
                ],
                default: "fade-in-out",
                doc: "how each particle's opacity evolves across its lifetime",
            },
            SettingSpec {
                name: "transfer",
                choices: &["over", "screen", "add"],
                default: "over",
                doc: "how overlapping particles blend together",
            },
        ],
        input: Some(Input {
            key: "texture",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: true,
        doc: "emits 3D particles from an ellipsoidal producer and projects them through a virtual camera",
    },
    ItemKind {
        name: "shape-warp",
        role: Role::Effect,
        registry: &SHAPE_WARP,
        primary: Primary::Property("bend"),
        settings: &[
            SettingSpec {
                name: "warp-style",
                choices: &[
                    "arc",
                    "arc-lower",
                    "arc-upper",
                    "arch",
                    "bulge",
                    "shell-lower",
                    "shell-upper",
                    "flag",
                    "wave",
                    "fish",
                    "rise",
                    "fisheye",
                    "inflate",
                    "squeeze",
                    "twist",
                ],
                default: "arc",
                doc: "the parametric warp envelope applied across the layer",
            },
            SettingSpec {
                name: "warp-axis",
                choices: &["horizontal", "vertical"],
                default: "horizontal",
                doc: "which axis the warp envelope runs along",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "deforms a layer with parametric arc, arch, bulge, flag, wave, fisheye, or twist envelopes",
    },
    ItemKind {
        name: "card-wipe",
        role: Role::Effect,
        registry: &CARD_WIPE,
        primary: Primary::Property("completion"),
        settings: &[
            SettingSpec {
                name: "flip-axis",
                choices: &["x", "y", "random"],
                default: "x",
                doc: "axis about which each card flips",
            },
            SettingSpec {
                name: "flip-direction",
                choices: &["positive", "negative", "random"],
                default: "positive",
                doc: "direction of card rotation",
            },
            SettingSpec {
                name: "order",
                choices: &[
                    "left-to-right",
                    "right-to-left",
                    "top-to-bottom",
                    "bottom-to-top",
                    "top-left-to-bottom-right",
                    "top-right-to-bottom-left",
                    "bottom-left-to-top-right",
                    "bottom-right-to-top-left",
                    "gradient",
                ],
                default: "left-to-right",
                doc: "order in which cards begin flipping across the grid",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "splits the layer into a grid of cards that flip away in sequence",
    },
    ItemKind {
        name: "glass",
        role: Role::Effect,
        registry: &GLASS,
        primary: Primary::Property("height"),
        settings: &[SettingSpec {
            name: "property",
            choices: &["alpha", "red", "green", "blue", "luminance", "lightness"],
            default: "alpha",
            doc: "which channel supplies the glass bump height map",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "refracts and shades a layer through a smoothed height-map glass surface",
    },
    ItemKind {
        name: "image-wipe",
        role: Role::Effect,
        registry: &IMAGE_WIPE,
        primary: Primary::Property("completion"),
        settings: &[
            SettingSpec {
                name: "auto-softness",
                choices: &["off", "on"],
                default: "off",
                doc: "whether edge softness tapers automatically near 0 and 1 completion",
            },
            SettingSpec {
                name: "property",
                choices: &[
                    "luminance",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "lightness",
                    "hue",
                    "saturation",
                ],
                default: "luminance",
                doc: "which image channel drives the wipe gradient",
            },
            SettingSpec {
                name: "polarity",
                choices: &["normal", "inverted"],
                default: "normal",
                doc: "whether the wipe gradient is inverted",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "wipes away pixels progressively according to a blurred channel gradient map",
    },
    ItemKind {
        name: "color-threshold",
        role: Role::Effect,
        registry: &COLOR_THRESHOLD,
        primary: Primary::Property("level"),
        settings: &[
            SettingSpec {
                name: "channel",
                choices: &["luminance", "rgb", "saturation", "alpha"],
                default: "luminance",
                doc: "which channel or metric is thresholded against `level`",
            },
            SettingSpec {
                name: "polarity",
                choices: &["normal", "inverted"],
                default: "normal",
                doc: "whether the threshold comparison is inverted",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "binarizes luminance, RGB, saturation, or alpha against `level`",
    },
    ItemKind {
        name: "stereo-3d",
        role: Role::Effect,
        registry: &STEREO_3D,
        primary: Primary::Property("convergence"),
        settings: &[
            SettingSpec {
                name: "view",
                choices: &[
                    "stereo-pair",
                    "over-under",
                    "interlace",
                    "difference",
                    "red-green",
                    "red-blue",
                    "balanced-red-green",
                    "balanced-red-blue",
                    "balanced-colored-red-blue",
                ],
                default: "stereo-pair",
                doc: "how left and right views combine into the output image",
            },
            SettingSpec {
                name: "swap",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the left and right views are swapped",
            },
            SettingSpec {
                name: "units",
                choices: &["percent", "pixels"],
                default: "percent",
                doc: "whether `convergence` and `vertical` are measured in pixels or as a fraction of layer dimensions",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "combines shifted left and right stereoscopic views as anaglyph, difference, interlaced, or split views",
    },
    ItemKind {
        name: "hex-tile",
        role: Role::Effect,
        registry: &HEX_TILE,
        primary: Primary::Property("radius"),
        settings: &[
            SettingSpec {
                name: "render",
                choices: &["tile", "fold-aligned", "fold-seamlessly"],
                default: "tile",
                doc: "whether hexagonal tiles repeat directly or mirror across tile boundaries",
            },
            SettingSpec {
                name: "lock-center",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the centre hexagon stays unrotated",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "tiles or folds the layer across a regular hexagonal lattice about `center`",
    },
    ItemKind {
        name: "bender",
        role: Role::Effect,
        registry: &BENDER,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "curve",
                choices: &["bend", "marilyn", "sharp", "boxer"],
                default: "bend",
                doc: "the bending profile along the spine from `base` to `top`",
            },
            SettingSpec {
                name: "proportional",
                choices: &["off", "on"],
                default: "off",
                doc: "whether bend deflection scales with the distance between `base` and `top` over 100 px",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "bends a layer sideways perpendicular to the spine between `base` and `top`",
    },
    ItemKind {
        name: "lens-flare",
        role: Role::Effect,
        registry: &LENS_FLARE,
        primary: Primary::Property("brightness"),
        settings: &[SettingSpec {
            name: "optic",
            choices: &["zoom-50-300", "prime-35", "prime-105"],
            default: "zoom-50-300",
            doc: "the optical lens profile controlling halo tint, diffraction spikes, and ghost rings",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "renders an optical lens flare burst and coaxial ghost rings around `center`",
    },
    ItemKind {
        name: "matte-choker",
        role: Role::Effect,
        registry: &MATTE_CHOKER,
        primary: Primary::Property("softness-1"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "softens and chokes or expands a layer's alpha matte in two iterative passes",
    },
    ItemKind {
        name: "cell-pattern",
        role: Role::Effect,
        registry: &CELL_PATTERN,
        primary: Primary::Property("evolution"),
        settings: &[
            SettingSpec {
                name: "pattern",
                choices: &[
                    "bubbles",
                    "crystals",
                    "plates",
                    "static-plates",
                    "crystallize",
                    "separator",
                    "pillow",
                    "tubular",
                ],
                default: "bubbles",
                doc: "which cellular distance field or Voronoi plate shading to generate",
            },
            SettingSpec {
                name: "polarity",
                choices: &["normal", "inverted"],
                default: "normal",
                doc: "whether the generated levels are inverted before contrast",
            },
            SettingSpec {
                name: "overflow",
                choices: &["clip", "soft-clamp", "wrap-back"],
                default: "clip",
                doc: "how levels outside 0 to 1 come back",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "generates procedural 2D cellular Voronoi noise in cells of `size` px",
    },
    ItemKind {
        name: "toner",
        role: Role::Effect,
        registry: &TONER,
        primary: Primary::Property("midtones"),
        settings: &[SettingSpec {
            name: "tones",
            choices: &["tritone", "duotone", "pentone", "solid"],
            default: "tritone",
            doc: "how many tonal stops luminance maps across (`tritone`: 3, `duotone`: 2, `pentone`: 5, `solid`: flat `midtones`)",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "maps luminance across 2, 3, or 5 tonal colour stops (or a solid tone), blended with the original",
    },
    ItemKind {
        name: "tiler",
        role: Role::Effect,
        registry: &TILER,
        primary: Primary::Property("scale"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "scales the layer about `center` by `scale` and tiles it seamlessly across its bounds",
    },
    ItemKind {
        name: "channel-blur",
        role: Role::Effect,
        registry: &CHANNEL_BLUR,
        primary: Primary::Property("red"),
        settings: &[
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat"],
                default: "transparent",
                doc: "what lies beyond the edges",
            },
            SettingSpec {
                name: "dimensions",
                choices: &["both", "horizontal", "vertical"],
                default: "both",
                doc: "which way each channel blurs",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "blurs each colour and alpha channel independently with a Gaussian",
    },
    ItemKind {
        name: "light-burst",
        role: Role::Effect,
        registry: &LIGHT_BURST,
        primary: Primary::Property("intensity"),
        settings: &[
            SettingSpec {
                name: "burst",
                choices: &["fade", "straight", "center"],
                default: "fade",
                doc: "weighting profile along each light ray",
            },
            SettingSpec {
                name: "halo",
                choices: &["off", "on"],
                default: "off",
                doc: "adds a soft inner halo around `center`",
            },
            SettingSpec {
                name: "colorize",
                choices: &["off", "on"],
                default: "off",
                doc: "tints the light rays by `color`",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns the layer into light rays streaming outward from `center`",
    },
    ItemKind {
        name: "broadcast-colors",
        role: Role::Effect,
        registry: &BROADCAST_COLORS,
        primary: Primary::Property("max-amplitude"),
        settings: &[
            SettingSpec {
                name: "locale",
                choices: &["ntsc", "pal"],
                default: "ntsc",
                doc: "broadcast standard defining pedestal and signal scaling",
            },
            SettingSpec {
                name: "action",
                choices: &[
                    "reduce-luminance",
                    "reduce-saturation",
                    "key-out-unsafe",
                    "key-out-safe",
                ],
                default: "reduce-luminance",
                doc: "how pixels exceeding `max-amplitude` IRE are brought within broadcast limits",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "constrains pixel colours to stay within NTSC or PAL composite broadcast signal limits",
    },
    ItemKind {
        name: "median",
        role: Role::Effect,
        registry: &MEDIAN,
        primary: Primary::Property("radius"),
        settings: &[SettingSpec {
            name: "alpha",
            choices: &["off", "on"],
            default: "off",
            doc: "whether the median filter also replaces the alpha channel",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "replaces each pixel's colour with the median of its square `radius` neighbourhood",
    },
    ItemKind {
        name: "scale-wipe",
        role: Role::Effect,
        registry: &SCALE_WIPE,
        primary: Primary::Property("stretch"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "stretches pixels on the `direction` side of `center` along `direction`",
    },
    ItemKind {
        name: "twirl",
        role: Role::Effect,
        registry: &TWIRL,
        primary: Primary::Property("angle"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "rotates pixels around `center` by `angle` degrees falling off smoothly to `radius`",
    },
    ItemKind {
        name: "pixel-scatter",
        role: Role::Effect,
        registry: &PIXEL_SCATTER,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "dimensions",
                choices: &["both", "horizontal", "vertical"],
                default: "both",
                doc: "which axes pixels scatter along",
            },
            SettingSpec {
                name: "randomize",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the scatter pattern changes each frame from the layer's time",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "randomly displaces pixels within `amount` px along `dimensions` axes",
    },
    ItemKind {
        name: "ripple",
        role: Role::Effect,
        registry: &RIPPLE,
        primary: Primary::Property("radius"),
        settings: &[SettingSpec {
            name: "conversion",
            choices: &["asymmetric", "symmetric"],
            default: "asymmetric",
            doc: "whether the wave displaces asymmetrically across axes or radially from `center`",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "displaces pixels with concentric animated waves radiating from `center`",
    },
    ItemKind {
        name: "photo-filter",
        role: Role::Effect,
        registry: &PHOTO_FILTER,
        primary: Primary::Property("density"),
        settings: &[SettingSpec {
            name: "preserve-luminosity",
            choices: &["on", "off"],
            default: "on",
            doc: "`on` keeps each pixel's original luminosity after filtering; `off` darkens it by \
                  the filter's transmission",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "applies an optical colour filter of `color` at `density`, optionally preserving luminosity",
    },
    ItemKind {
        name: "light-sweep",
        role: Role::Effect,
        registry: &LIGHT_SWEEP,
        primary: Primary::Property("intensity"),
        settings: &[
            SettingSpec {
                name: "shape",
                choices: &["sharp", "smooth", "linear"],
                default: "sharp",
                doc: "falloff profile across the beam's width",
            },
            SettingSpec {
                name: "reception",
                choices: &["add", "composite", "cutout"],
                default: "add",
                doc: "`add` adds light onto the layer; `composite` blends it over; `cutout` outputs \
                      only the swept light",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "sweeps a directional beam of light across the layer and highlights its alpha edges",
    },
    ItemKind {
        name: "levels",
        role: Role::Effect,
        registry: &LEVELS,
        primary: Primary::Property("gamma"),
        settings: &[SettingSpec {
            name: "channel",
            choices: CHANNELS,
            default: "rgb",
            doc: "the channel it works on; `rgb` is each of the three alike",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "maps the levels from `input-black`–`input-white` to `output-black`–`output-white` \
              through `gamma`, clipped to 0 to 1",
    },
    ItemKind {
        name: "particles",
        role: Role::Effect,
        registry: &PARTICLES,
        primary: Primary::Property("rate"),
        settings: &[
            SettingSpec {
                name: "animation",
                choices: &[
                    "explosive",
                    "direction",
                    "twirl",
                    "twirly",
                    "vortex",
                    "fire",
                    "jet-sideways",
                ],
                default: "explosive",
                doc: "how particles leave: every way, towards `direction`, spiralling (`twirl`, \
                      `twirly`), rising (`fire`, and `vortex`, which `extra` swirls), or perpendicular \
                      (`jet-sideways`)",
            },
            SettingSpec {
                name: "shape",
                choices: &[
                    "faded",
                    "disc",
                    "bubble",
                    "line",
                    "star",
                    "motion-polygon",
                    "tri-polygon",
                    "quad-polygon",
                    "cube",
                    "lens-convex",
                    "lens-concave",
                ],
                default: "faded",
                doc: "what a particle looks like: soft/solid/ring/lens dot, streak, star, or \
                      tumbling polygon",
            },
            SettingSpec {
                name: "opacity-map",
                choices: &[
                    "fade-out",
                    "constant",
                    "fade-out-sharp",
                    "fade-in",
                    "fade-in-out",
                ],
                default: "fade-out",
                doc: "how a particle's opacity runs over its life",
            },
            SettingSpec {
                name: "transfer",
                choices: &["over", "screen", "add"],
                default: "over",
                doc: "how particles lay on each other",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: true,
        doc: "draws particles a producer sends out over time, in place of the layer",
    },
    ItemKind {
        name: "starfield",
        role: Role::Effect,
        registry: &STARFIELD,
        primary: Primary::Property("speed"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: true,
        doc: "draws stars on a grid over the layer flying towards the viewer, each the colour of \
              the layer under it, in place of the layer",
    },
    ItemKind {
        name: "displacement-map",
        role: Role::Effect,
        registry: &DISPLACEMENT_MAP,
        primary: Primary::Property("horizontal"),
        settings: &[
            SettingSpec {
                name: "horizontal-from",
                choices: &[
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "half",
                    "off",
                ],
                default: "red",
                doc: "which level of the map moves pixels across; `full`, `half` and `off` are fixed levels",
            },
            SettingSpec {
                name: "vertical-from",
                choices: &[
                    "green",
                    "red",
                    "blue",
                    "alpha",
                    "luminance",
                    "hue",
                    "lightness",
                    "saturation",
                    "full",
                    "half",
                    "off",
                ],
                default: "green",
                doc: "which level of the map moves pixels up or down",
            },
            SettingSpec {
                name: "behaviour",
                choices: &["center", "stretch", "tile"],
                default: "center",
                doc: "how the map's box lies on the layer's: centred, stretched over it, or tiled",
            },
            SettingSpec {
                name: "edges",
                choices: &["clear", "wrap", "repeat"],
                default: "clear",
                doc: "what a pixel moved past the layer's box reads: nothing, its other side or its edge",
            },
            SettingSpec {
                name: "zoom-from",
                choices: &["luminance", "red", "green", "blue", "alpha"],
                default: "luminance",
                doc: "which level of the map `zoom` goes by",
            },
        ],
        input: Some(Input {
            key: "map",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves each pixel by the levels of another layer, the map",
    },
    ItemKind {
        name: "set-matte",
        role: Role::Effect,
        registry: &SET_MATTE,
        primary: Primary::Setting("channel"),
        settings: &[
            SettingSpec {
                name: "channel",
                choices: MATTE_LEVELS,
                default: "alpha",
                doc: "which level of the matte layer becomes the layer's alpha; `full` keeps all \
                      of it and `off` none",
            },
            SettingSpec {
                name: "inverted",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the matte is turned into its opposite, keeping the layer where the \
                      level is low",
            },
            SettingSpec {
                name: "behaviour",
                choices: &["stretch", "center"],
                default: "stretch",
                doc: "how the matte layer's box lies on the layer's when their sizes differ: \
                      stretched over it, or centred on it at its own size",
            },
            SettingSpec {
                name: "composite",
                choices: &["on", "off"],
                default: "on",
                doc: "whether the matte multiplies the layer's own alpha (`on`) or replaces it \
                      inside the layer's box (`off`)",
            },
            SettingSpec {
                name: "premultiply",
                choices: &["on", "off"],
                default: "on",
                doc: "whether the matte layer's colour is read laid over black (`on`), so its \
                      transparent parts read as 0, or as its own colour (`off`)",
            },
            SettingSpec {
                name: "keeps",
                choices: &["color", "light"],
                default: "color",
                doc: "what stays of the layer where its alpha is replaced: its own colour \
                      (`color`), or how much of it was seen (`light`), up to the new alpha",
            },
        ],
        input: Some(Input {
            key: "matte",
            reads: Reads::Laid,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "takes the layer's alpha from a level of another layer, the matte, or of its own \
              drawing before its effects when it names none",
    },
    ItemKind {
        name: "shift-channels",
        role: Role::Effect,
        registry: &SHIFT_CHANNELS,
        primary: Primary::Setting("alpha-from"),
        settings: &[
            SettingSpec {
                name: "alpha-from",
                choices: shift_levels!("alpha", "red", "green", "blue"),
                default: "alpha",
                doc: "which level of the layer's own colour becomes its alpha",
            },
            SettingSpec {
                name: "red-from",
                choices: shift_levels!("red", "alpha", "green", "blue"),
                default: "red",
                doc: "which level becomes its red",
            },
            SettingSpec {
                name: "green-from",
                choices: shift_levels!("green", "alpha", "red", "blue"),
                default: "green",
                doc: "which level becomes its green",
            },
            SettingSpec {
                name: "blue-from",
                choices: shift_levels!("blue", "alpha", "red", "green"),
                default: "blue",
                doc: "which level becomes its blue",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "rebuilds each channel from a level of the layer's straight colour: a channel, \
              luminance, hue, lightness, saturation, or fixed `full` or `off`",
    },
    ItemKind {
        name: "audio-spectrum",
        role: Role::Effect,
        registry: &AUDIO_SPECTRUM,
        primary: Primary::Property("height"),
        settings: &[
            SettingSpec {
                name: "display",
                choices: &["digital", "lines", "dots"],
                default: "digital",
                doc: "how a band shows: a column of squares, a solid bar, or a dot at its top",
            },
            SettingSpec {
                name: "side",
                choices: &["both", "a", "b"],
                default: "both",
                doc: "which side of the line bands rise on: `a` is to the left going from \
                      `start` to `end`, `b` the other, `both` mirrors them",
            },
            SettingSpec {
                name: "path",
                choices: &["line", "circle"],
                default: "line",
                doc: "where bands stand when `along` names no mask: along the line from \
                      `start` to `end`, or round a circle about `start` through `end`",
            },
            SettingSpec {
                name: "average",
                choices: &["off", "on"],
                default: "off",
                doc: "whether each band is averaged over `duration` in short windows, which \
                      steadies it",
            },
            SettingSpec {
                name: "symmetry",
                choices: &["on", "off"],
                default: "on",
                doc: "whether the hue turn of `hue` runs to the middle band and back",
            },
            SettingSpec {
                name: "composite",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the layer's own drawing stays under the bands",
            },
            SettingSpec {
                name: "blend-overlapping",
                choices: &["off", "on"],
                default: "off",
                doc: "whether overlapping bands screen-blend their colours instead of painting over",
            },
        ],
        input: Some(Input {
            key: "audio",
            reads: Reads::Sound,
        }),
        outline: Some("along"),
        pivots: None,
        timed: false,
        doc: "draws the spectrum of another layer's sound at the layer's time: one band a \
              frequency from `from` to `to`, as tall as that frequency is loud; `along` names \
              one of the layer's masks by its id for the bands to stand along its outline",
    },
    ItemKind {
        name: "audio-waveform",
        role: Role::Effect,
        registry: &AUDIO_WAVEFORM,
        primary: Primary::Property("height"),
        settings: &[
            SettingSpec {
                name: "display",
                choices: &["digital", "lines", "dots"],
                default: "digital",
                doc: "how the wave shows: a bar a sample, a line through the samples, or a \
                      dot a sample",
            },
            SettingSpec {
                name: "channel",
                choices: &["mono", "left", "right"],
                default: "mono",
                doc: "which channel the wave follows; `mono` is both, averaged",
            },
            SettingSpec {
                name: "path",
                choices: &["line", "circle"],
                default: "line",
                doc: "where the wave runs when `along` names no mask: along the line from \
                      `start` to `end`, or round a circle about `start` through `end`",
            },
            SettingSpec {
                name: "composite",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the layer's own drawing stays under the wave",
            },
        ],
        input: Some(Input {
            key: "audio",
            reads: Reads::Sound,
        }),
        outline: Some("along"),
        pivots: None,
        timed: false,
        doc: "draws the wave of another layer's sound at the layer's time, `samples` points \
              along the line from `start` to `end`, or along the outline of the layer's mask \
              whose id `along` names",
    },
    ItemKind {
        name: "motion-tile",
        role: Role::Effect,
        registry: &MOTION_TILE,
        primary: Primary::Property("tile-width"),
        settings: &[
            SettingSpec {
                name: "edges",
                choices: &["repeat", "mirror", "hold"],
                default: "repeat",
                doc: "whether the tiles are alike, every other one flips, or there is one, whose \
                      outermost px are drawn out past it",
            },
            SettingSpec {
                name: "shift",
                choices: &["vertical", "horizontal"],
                default: "vertical",
                doc: "whether the phase shifts columns up and down, or rows across",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "repeats the layer in tiles around a point",
    },
    ItemKind {
        name: "wrap",
        role: Role::Effect,
        registry: &WRAP,
        primary: Primary::Property("to"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves the layer's content within its box, wrapping around",
    },
    ItemKind {
        name: "turbulent-displace",
        role: Role::Effect,
        registry: &TURBULENT_DISPLACE,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "displacement",
                choices: &[
                    "turbulent",
                    "turbulent-smoother",
                    "bulge",
                    "bulge-smoother",
                    "twist",
                    "twist-smoother",
                    "horizontal",
                    "vertical",
                    "cross",
                ],
                default: "turbulent",
                doc: "how rough the movement is",
            },
            SettingSpec {
                name: "pinning",
                choices: &["all", "left-right", "top-bottom", "none"],
                default: "all",
                doc: "which edges of the layer's box stay put",
            },
            SettingSpec {
                name: "resize",
                choices: &["off", "on"],
                default: "off",
                doc: "whether displaced pixels may extend past the layer's original box",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves each pixel by a smooth noise",
    },
    ItemKind {
        name: "wave-warp",
        role: Role::Effect,
        registry: &WAVE_WARP,
        primary: Primary::Property("height"),
        settings: &[
            SettingSpec {
                name: "shape",
                choices: &[
                    "sine",
                    "square",
                    "triangle",
                    "sawtooth",
                    "circle",
                    "semicircle",
                    "unpinned",
                    "noise",
                    "smooth-noise",
                ],
                default: "sine",
                doc: "the shape of each wave cycle",
            },
            SettingSpec {
                name: "pinning",
                choices: &[
                    "none",
                    "all",
                    "left",
                    "right",
                    "top",
                    "bottom",
                    "left-right",
                    "top-bottom",
                ],
                default: "none",
                doc: "which edges of the layer's box stay put",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "bends the layer along a periodic wave",
    },
    ItemKind {
        name: "mirror",
        role: Role::Effect,
        registry: &MIRROR,
        primary: Primary::Property("center"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "reflects one side of a line through the layer onto the other",
    },
    ItemKind {
        name: "spherize",
        role: Role::Effect,
        registry: &SPHERIZE,
        primary: Primary::Property("radius"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "wraps a disc of the layer onto a sphere seen from the front: its middle swells, \
              its rim is squeezed",
    },
    ItemKind {
        name: "page-turn",
        role: Role::Effect,
        registry: &PAGE_TURN,
        primary: Primary::Property("position"),
        settings: &[SettingSpec {
            name: "controls",
            choices: &[
                "classic",
                "top-left",
                "top-right",
                "bottom-left",
                "bottom-right",
            ],
            default: "classic",
            doc: "whether the fold follows `direction` (`classic`) or pulls a corner of the \
                  layer's box towards `position`",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns the layer as a page rolled up off a line through `position` round a \
              cylinder of `radius`, and draws its front: the flat part, and the curl's \
              quarter that still faces the front, squeezed towards its rim",
    },
    ItemKind {
        name: "lens",
        role: Role::Effect,
        registry: &LENS,
        primary: Primary::Property("radius"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws a disc of the layer as seen through a round lens that swells or squeezes \
              its middle, and nothing around it",
    },
    ItemKind {
        name: "polar-coordinates",
        role: Role::Effect,
        registry: &POLAR_COORDINATES,
        primary: Primary::Property("interpolation"),
        settings: &[SettingSpec {
            name: "conversion",
            choices: &["rect-to-polar", "polar-to-rect"],
            default: "rect-to-polar",
            doc: "`rect-to-polar` wraps the layer's rows into rings about its middle, its \
                  columns round them; `polar-to-rect` unrolls rings into rows",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns the layer between rows and columns and rings about its middle",
    },
    ItemKind {
        name: "lens-distortion",
        role: Role::Effect,
        registry: &LENS_DISTORTION,
        primary: Primary::Property("field-of-view"),
        settings: &[
            SettingSpec {
                name: "distortion",
                choices: &["add", "remove"],
                default: "add",
                doc: "`add` draws the layer as the lens sees it, drawn in towards its axis; \
                      `remove` undoes the lens, stretching the layer out from its axis",
            },
            SettingSpec {
                name: "field",
                choices: &["horizontal", "vertical", "diagonal"],
                default: "horizontal",
                doc: "the span of the layer's box the field of view covers: its width, its \
                      height or its diagonal",
            },
            SettingSpec {
                name: "grow",
                choices: &["off", "2x", "4x"],
                default: "off",
                doc: "whether the layer's box grows to hold what the lens draws beyond it, \
                      up to twice or four times its width and height about its middle",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "bends the layer about `center` as a lens with a wide field of view draws it, \
              or undoes that bend",
    },
    ItemKind {
        name: "bezier-warp",
        role: Role::Effect,
        registry: &BEZIER_WARP,
        primary: Primary::Property("top-left"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays the layer's box on a patch whose four sides are cubic curves through its \
              corners and handles, each moved from where it rests on the box",
    },
    ItemKind {
        name: "corner-pin",
        role: Role::Effect,
        registry: &CORNER_PIN,
        primary: Primary::Property("top-left"),
        settings: &[],
        input: None,
        outline: None,
        pivots: Some("pivots"),
        timed: false,
        doc: "lays the layer's box onto four corners through the perspective that takes it \
              there, each corner moved from where it rests: the box's corner, or where the \
              layer `pivots` names for it lands",
    },
    ItemKind {
        name: "swivel-tilt",
        role: Role::Effect,
        registry: &SWIVEL_TILT,
        primary: Primary::Property("swivel"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns the layer's box in depth about its middle, by `swivel` about the upright \
              line and then `tilt` about the level one, and lays it where the default camera \
              for a canvas as wide as the box sees it",
    },
    ItemKind {
        name: "slant",
        role: Role::Effect,
        registry: &SLANT,
        primary: Primary::Property("lean"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "leans the layer's box sideways: each row moves right by `lean` px for each px \
              it stands above the `floor` line, which stays put",
    },
    ItemKind {
        name: "extrude",
        role: Role::Effect,
        registry: &EXTRUDE,
        primary: Primary::Property("depth"),
        settings: &[
            SettingSpec {
                name: "front",
                choices: &[
                    "layer",
                    "color",
                    "tinted",
                    "color-opacity",
                    "layer-opacity",
                    "tinted-opacity",
                ],
                default: "layer",
                doc: "what colours the front face: the layer's drawing, `side`, or tinted by `side`, optionally scaled by `opacity`",
            },
            SettingSpec {
                name: "side-mode",
                choices: &[
                    "layer",
                    "color",
                    "tinted",
                    "color-opacity",
                    "layer-opacity",
                    "tinted-opacity",
                ],
                default: "layer",
                doc: "what colours the side walls: the layer's edge drawing, `side`, or tinted by `side`, optionally scaled by `opacity`",
            },
            SettingSpec {
                name: "back",
                choices: &[
                    "layer",
                    "color",
                    "tinted",
                    "color-opacity",
                    "layer-opacity",
                    "tinted-opacity",
                ],
                default: "layer",
                doc: "what colours the back face: the layer's drawing, `side`, or tinted by `side`, optionally scaled by `opacity`",
            },
            SettingSpec {
                name: "order",
                choices: &[
                    "xyz", "xzy", "yxz", "yzx", "zxy", "zyx", "pos-xyz", "pos-xzy", "pos-yxz",
                    "pos-yzx", "pos-zxy", "pos-zyx",
                ],
                default: "xyz",
                doc: "the order in which the three rotation axes and the camera offset apply",
            },
            SettingSpec {
                name: "light-type",
                choices: &["none", "point", "distant"],
                default: "none",
                doc: "the kind of light source shading the solid alongside `ambient`: none, a point light, or a distant directional light",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "pushes the layer's alpha outline back in depth into a lit 3D solid viewed through its camera",
    },
    ItemKind {
        name: "repeat-tile",
        role: Role::Effect,
        registry: &REPEAT_TILE,
        primary: Primary::Setting("tiling"),
        settings: &[SettingSpec {
            name: "tiling",
            choices: &["repeat", "unfold", "brick", "none"],
            default: "repeat",
            doc: "how the tiles lie: all alike, every other column and row flipped so \
                  neighbours meet at their edges, every other row shifted by half a tile, \
                  or none, the box grown with nothing in it for the effects after",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "repeats the layer's box around it, growing the box",
    },
    ItemKind {
        name: "ramp",
        role: Role::Effect,
        registry: &RAMP,
        primary: Primary::Property("blend"),
        settings: &[SettingSpec {
            name: "shape",
            choices: &["linear", "radial"],
            default: "linear",
            doc: "`linear` along the line from `start` to `end`; `radial` around `start`",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "fills the layer with a gradient between two colours",
    },
    ItemKind {
        name: "four-color",
        role: Role::Effect,
        registry: &FOUR_COLOR,
        primary: Primary::Property("opacity"),
        settings: &[SettingSpec {
            name: "mode",
            choices: GENERATOR_MODES,
            default: "replace",
            doc: "`replace` draws it alone where the layer is; `over` lays it over the layer; \
                  the others blend it with the layer by the operation of that name, then lay \
                  that over by its opacity",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "fills the layer with four colours at four points, blended",
    },
    ItemKind {
        name: "beam",
        role: Role::Effect,
        registry: &BEAM,
        primary: Primary::Property("time"),
        settings: &[
            SettingSpec {
                name: "composite",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the layer's own drawing stays under the beam",
            },
            SettingSpec {
                name: "perspective",
                choices: &["off", "on"],
                default: "off",
                doc: "whether beam motion and thickness follow 3D perspective foreshortening",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws a beam `length` of the line from `start` to `end` long, travelling along \
              it with `time`, its thickness running from `start-thickness` to \
              `end-thickness`, in place of the layer, kept to its box",
    },
    ItemKind {
        name: "contour-strokes",
        role: Role::Effect,
        registry: &CONTOUR_STROKES,
        primary: Primary::Property("width"),
        settings: &[
            SettingSpec {
                name: "source",
                choices: &["contours", "outline"],
                default: "contours",
                doc: "what the strokes follow: the contours of the layer's drawing, or the outline of the layer's mask `along` names",
            },
            SettingSpec {
                name: "channel",
                choices: &[
                    "intensity",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "hue",
                    "lightness",
                    "saturation",
                    "value",
                ],
                default: "intensity",
                doc: "the level the contours follow",
            },
            SettingSpec {
                name: "render",
                choices: &["all", "selected"],
                default: "all",
                doc: "whether every contour is stroked or only the `contour`-th",
            },
            SettingSpec {
                name: "shorter",
                choices: &["same", "fewer"],
                default: "same",
                doc: "whether shorter contours take as many strokes as the longest, or fewer in proportion",
            },
            SettingSpec {
                name: "random-phase",
                choices: &["off", "on"],
                default: "off",
                doc: "whether each contour's strokes start a random share further round",
            },
            SettingSpec {
                name: "mode",
                choices: &["transparent", "over", "under", "stencil"],
                default: "transparent",
                doc: "how the strokes and the layer combine: the strokes alone, over or under it, or the layer only where they are",
            },
        ],
        input: Some(Input {
            key: "layer",
            reads: Reads::Drawing,
        }),
        outline: Some("along"),
        pivots: None,
        timed: false,
        doc: "draws strokes along the contours where a level of the layer's drawing, or of the \
              layer `layer` names, crosses `threshold`, or along the outline of its mask `along` \
              names",
    },
    ItemKind {
        name: "path-stroke",
        role: Role::Effect,
        registry: &PATH_STROKE,
        primary: Primary::Property("size"),
        settings: &[
            SettingSpec {
                name: "masks",
                choices: &["selected", "all"],
                default: "selected",
                doc: "whether to stroke the mask `along` names or every mask on the layer",
            },
            SettingSpec {
                name: "sequential",
                choices: &["on", "off"],
                default: "on",
                doc: "whether `start` and `end` span all stroked paths end-to-end (`on`) or each independently (`off`)",
            },
            SettingSpec {
                name: "paint",
                choices: &["on-original", "on-transparent", "reveal"],
                default: "on-original",
                doc: "how the stroke paints onto the layer: over original (`on-original`), alone (`on-transparent`), or revealing original (`reveal`)",
            },
        ],
        input: None,
        outline: Some("along"),
        pivots: None,
        timed: false,
        doc: "paints brush dabs along the layer's masks",
    },
    ItemKind {
        name: "grid",
        role: Role::Effect,
        registry: &GRID,
        primary: Primary::Property("border"),
        settings: &[
            SettingSpec {
                name: "size",
                choices: &["corner", "width", "width-height"],
                default: "corner",
                doc: "what sets a cell's size: `corner`, `width` alone, or `width` and `height`",
            },
            SettingSpec {
                name: "draw",
                choices: &["lines", "cells"],
                default: "lines",
                doc: "whether the lines or the cells between them are drawn",
            },
            SettingSpec {
                name: "mode",
                choices: GENERATOR_MODES,
                default: "replace",
                doc: "`replace` draws it alone where the layer is; `over` lays it over the layer; \
                      the others blend it with the layer by the operation of that name, then lay \
                      that over by its opacity",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws a grid of lines",
    },
    ItemKind {
        name: "venetian-blinds",
        role: Role::Effect,
        registry: &VENETIAN_BLINDS,
        primary: Primary::Property("completion"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "hides the layer in stripes, from one side of each",
    },
    ItemKind {
        name: "block-dissolve",
        role: Role::Effect,
        registry: &BLOCK_DISSOLVE,
        primary: Primary::Property("completion"),
        settings: &[SettingSpec {
            name: "edges",
            choices: &["hard"],
            default: "hard",
            doc: "how a block's edges are drawn: hard, each pixel shown or hidden whole; the \
                  original's soft edges are not drawn yet",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "hides the layer block by block, in an order fixed by each block's place",
    },
    ItemKind {
        name: "linear-wipe",
        role: Role::Effect,
        registry: &LINEAR_WIPE,
        primary: Primary::Property("completion"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "hides the layer behind a straight edge that crosses its box, from 0 (all shown) \
              to 1 (all hidden)",
    },
    ItemKind {
        name: "iris-wipe",
        role: Role::Effect,
        registry: &IRIS_WIPE,
        primary: Primary::Property("outer-radius"),
        settings: &[SettingSpec {
            name: "inner",
            choices: &["off", "on"],
            default: "off",
            doc: "whether every other corner sits at `inner-radius`, making the outline a star",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "cuts a hole in the layer, a polygon or star around `center`",
    },
    ItemKind {
        name: "radial-wipe",
        role: Role::Effect,
        registry: &RADIAL_WIPE,
        primary: Primary::Property("completion"),
        settings: &[SettingSpec {
            name: "direction",
            choices: &["clockwise", "anticlockwise", "both"],
            default: "clockwise",
            doc: "which way the wedge opens from `start-angle`: clockwise, anticlockwise, or \
                  both ways at once, half as far each",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "hides the layer in a wedge that opens about `center`, from 0 (all shown) to 1 \
              (all hidden)",
    },
    ItemKind {
        name: "fractal-noise",
        role: Role::Effect,
        registry: &FRACTAL_NOISE,
        primary: Primary::Property("evolution"),
        settings: &[
            SettingSpec {
                name: "fractal",
                choices: &[
                    "basic",
                    "turbulent-smooth",
                    "turbulent-basic",
                    "turbulent-sharp",
                    "smeary",
                    "swirly",
                    "rocky",
                    "dynamic",
                    "dynamic-progressive",
                    "dynamic-twist",
                    "max",
                    "cloudy",
                    "terrain",
                    "subscale",
                    "small-bumps",
                    "strings",
                    "threads",
                ],
                default: "basic",
                doc: "how octaves sum: basic, turbulent, ridged, warped, max, cloudy, terrain, \
                      subscale, small-bumps, strings, or threads",
            },
            SettingSpec {
                name: "noise",
                choices: &["spline", "soft-linear", "linear", "block"],
                default: "spline",
                doc: "how values between lattice points blend",
            },
            SettingSpec {
                name: "overflow",
                choices: &["clip", "soft-clamp", "wrap-back"],
                default: "clip",
                doc: "how levels outside 0 to 1 come back",
            },
            SettingSpec {
                name: "polarity",
                choices: &["normal", "inverted"],
                default: "normal",
                doc: "whether the levels are inverted",
            },
            SettingSpec {
                name: "mode",
                choices: NOISE_MODES,
                default: "over",
                doc: "`over` lays it over the layer; `replace` draws it alone where the layer is; \
                      the others blend it with the layer by the operation of that name, then lay \
                      that over by its opacity",
            },
            SettingSpec {
                name: "center-subscale",
                choices: &["off", "on"],
                default: "off",
                doc: "whether sub-octaves scale about the layer's centre instead of the noise offset",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "fills the layer with grey noise in octaves",
    },
    ItemKind {
        name: "gaussian-blur",
        role: Role::Effect,
        registry: &GAUSSIAN_BLUR,
        primary: Primary::Property("blurriness"),
        settings: &[
            SettingSpec {
                name: "dimensions",
                choices: &["both", "horizontal", "vertical"],
                default: "both",
                doc: "which way it blurs: both ways, along rows or along columns",
            },
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat", "mirror"],
                default: "transparent",
                doc: "what lies beyond the frame's edges while blurring: nothing, the edge pixels repeated, or the pixels before them mirrored",
            },
            SettingSpec {
                name: "space",
                choices: &["gamma", "linear"],
                default: "gamma",
                doc: "what is averaged: `gamma` the values as they are, `linear` light, decoding sRGB \
                      first and encoding it again after",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "blurs the layer with a Gaussian",
    },
    ItemKind {
        name: "box-blur",
        role: Role::Effect,
        registry: &BOX_BLUR,
        primary: Primary::Property("radius"),
        settings: &[
            SettingSpec {
                name: "dimensions",
                choices: &["both", "horizontal", "vertical"],
                default: "both",
                doc: "which way it blurs: both ways, along rows or along columns",
            },
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat"],
                default: "transparent",
                doc: "what lies beyond the frame's edges while blurring: nothing, or the edge pixels repeated",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "blurs the layer with boxes run one after another",
    },
    ItemKind {
        name: "directional-blur",
        role: Role::Effect,
        registry: &DIRECTIONAL_BLUR,
        primary: Primary::Property("length"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "streaks the layer both ways along `direction`: each pixel the mean of the layer \
              over `length` px of the line through it",
    },
    ItemKind {
        name: "radial-blur",
        role: Role::Effect,
        registry: &RADIAL_BLUR,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "type",
                choices: &["zoom", "spin"],
                default: "zoom",
                doc: "which lines the streaks run along: rays out from `center`, or rings round it",
            },
            SettingSpec {
                name: "stretch",
                choices: &["behind", "across"],
                default: "behind",
                doc: "where along its line each pixel takes its mean: from itself back towards \
                      `center` or clockwise, so the layer streaks outwards or counterclockwise, \
                      or half of it either side",
            },
            SettingSpec {
                name: "fade",
                choices: &["none", "linear"],
                default: "none",
                doc: "how the pixels of a streak weigh: all alike, or from all at the pixel to \
                      none at the streak's end",
            },
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat"],
                default: "transparent",
                doc: "what a streak reads beyond the frame: nothing, so colour fades towards \
                      the edges, or the edge pixels repeated, so it stays solid up to them",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "streaks the layer along rays out from a point, or rings round it",
    },
    ItemKind {
        name: "simplex-noise",
        role: Role::Effect,
        registry: &SIMPLEX_NOISE,
        primary: Primary::Property("depth"),
        settings: &[
            SettingSpec {
                name: "layers",
                choices: &["plain", "folded"],
                default: "plain",
                doc: "whether each layer counts as it is, or as how far it lies from its middle, \
                      which leaves creases",
            },
            SettingSpec {
                name: "polarity",
                choices: &["normal", "inverted"],
                default: "normal",
                doc: "whether the noise is turned over",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "fills the layer with gradient noise, in layers, between two colours",
    },
    ItemKind {
        name: "sheet",
        role: Role::Effect,
        registry: &SHEET,
        primary: Primary::Property("relief"),
        settings: &[SettingSpec {
            name: "lighting",
            choices: &["on", "off"],
            default: "on",
            doc: "whether the light falls on the sheet, or it looks as bright as the layer",
        }],
        input: Some(Input {
            key: "map",
            reads: Reads::Laid,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays the layer on a sheet in space, pushed out where a map is bright, twisted \
              along its length, and lit: ribbons, flags, waves of cloth",
    },
    ItemKind {
        name: "row-slip",
        role: Role::Effect,
        registry: &ROW_SLIP,
        primary: Primary::Property("across"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "slides the layer's rows sideways, by a slant and a wave down it, each by whole px, \
              and brings in at one side what leaves at the other, as a television without hold",
    },
    ItemKind {
        name: "prism",
        role: Role::Effect,
        registry: &PRISM,
        primary: Primary::Property("distance"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "throws the layer's colours out along rays from `center`, each as far as a prism \
              does, so its edges fringe in the colours of the rainbow",
    },
    ItemKind {
        name: "radial-fast-blur",
        role: Role::Effect,
        registry: &RADIAL_FAST_BLUR,
        primary: Primary::Property("amount"),
        settings: &[SettingSpec {
            name: "mode",
            choices: &["standard", "brightest", "darkest"],
            default: "standard",
            doc: "how pixels combine along each ray: exponential average (`standard`), \
                  decayed maximum (`brightest`), or decayed darkest absorption (`darkest`)",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "streaks the layer outward along rays from a point with exponential decay",
    },
    ItemKind {
        name: "vector-blur",
        role: Role::Effect,
        registry: &VECTOR_BLUR,
        primary: Primary::Property("amount"),
        settings: &[
            SettingSpec {
                name: "type",
                choices: &[
                    "natural",
                    "constant-length",
                    "perpendicular",
                    "direction-center",
                    "direction-fading",
                ],
                default: "natural",
                doc: "how each streak follows the slope: both ways and as long as the slope is \
                      steep, always `amount` long, across the slope, or behind the pixel only, \
                      flat or fading",
            },
            SettingSpec {
                name: "map-level",
                choices: &[
                    "lightness",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "luminance",
                    "hue",
                    "saturation",
                ],
                default: "lightness",
                doc: "which level of `map` the slope is taken of",
            },
        ],
        input: Some(Input {
            key: "map",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "smears the layer along the slope of a map's level, its own without one",
    },
    ItemKind {
        name: "lens-blur",
        role: Role::Effect,
        registry: &LENS_BLUR,
        primary: Primary::Property("radius"),
        settings: &[
            SettingSpec {
                name: "iris",
                choices: &[
                    "hexagon", "triangle", "square", "pentagon", "heptagon", "octagon", "nonagon",
                    "decagon",
                ],
                default: "hexagon",
                doc: "the iris's shape: a polygon of three to ten sides, six unless set",
            },
            SettingSpec {
                name: "map-level",
                choices: &["luminance", "red", "green", "blue", "alpha"],
                default: "luminance",
                doc: "which level of `map` sets each pixel's radius",
            },
            SettingSpec {
                name: "placement",
                choices: &["center", "stretch"],
                default: "center",
                doc: "how `map`'s box lies on the layer's: centred on it, or stretched over it",
            },
            SettingSpec {
                name: "inverted",
                choices: &["off", "on"],
                default: "off",
                doc: "whether `map`'s level is taken from 1",
            },
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat"],
                default: "transparent",
                doc: "what lies beyond the frame's edges while blurring: nothing, or the edge pixels repeated",
            },
        ],
        input: Some(Input {
            key: "map",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "spreads each pixel over the shape of a lens's iris, by a map's levels or evenly",
    },
    ItemKind {
        name: "compound-blur",
        role: Role::Effect,
        registry: &COMPOUND_BLUR,
        primary: Primary::Property("blurriness"),
        settings: &[
            SettingSpec {
                name: "placement",
                choices: &["stretch", "center"],
                default: "stretch",
                doc: "how `map`'s box lies on the layer's: stretched over it, or centred on it",
            },
            SettingSpec {
                name: "inverted",
                choices: &["off", "on"],
                default: "off",
                doc: "whether `map`'s luminance is taken from 1, so that dark parts blur most",
            },
        ],
        input: Some(Input {
            key: "map",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "averages each pixel over a square `blurriness` times the luminance of a map \
              there each way, evenly without one",
    },
    ItemKind {
        name: "drop-shadow",
        role: Role::Effect,
        registry: &DROP_SHADOW,
        primary: Primary::Property("distance"),
        settings: &[
            SettingSpec {
                name: "layer",
                choices: &["shown", "hidden"],
                default: "shown",
                doc: "whether the layer is drawn over its shadow, or only the shadow",
            },
            SettingSpec {
                name: "snap",
                choices: &["off", "px"],
                default: "off",
                doc: "whether a shadow without softness moves by whole px of the layer, cut towards 0 on each axis",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws the layer's shape as a soft shadow behind it",
    },
    ItemKind {
        name: "grain",
        role: Role::Effect,
        registry: &GRAIN,
        primary: Primary::Property("amount"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "moves each pixel's colour by a seeded film grain on cells of the layer, still or \
              changing `rate` times a second",
    },
    ItemKind {
        name: "inner-shadow",
        role: Role::Effect,
        registry: &INNER_SHADOW,
        primary: Primary::Property("distance"),
        settings: &[SettingSpec {
            name: "mode",
            choices: INNER_SHADOW_MODES,
            default: "multiply",
            doc: "how the shadow's colour lays on the layer's, one of the blend modes that mix \
                  two colours",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "shades the layer inside its outline, along the edges its moved outline uncovers, \
              as if it were cut into the surface",
    },
    ItemKind {
        name: "blob",
        role: Role::Effect,
        registry: &BLOB,
        primary: Primary::Property("softness"),
        settings: &[SettingSpec {
            name: "level",
            choices: &["alpha", "red", "green", "blue", "luminance", "lightness"],
            default: "alpha",
            doc: "which level of the blob layer is softened into the blob, read over black",
        }],
        input: Some(Input {
            key: "layer",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "cuts the layer to a softened level of another layer, the blob, or of its own \
              drawing when it names none, and lights the level as a raised surface",
    },
    ItemKind {
        name: "bevel",
        role: Role::Effect,
        registry: &BEVEL,
        primary: Primary::Property("thickness"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lights the layer as if its alpha rose from its outline over `thickness` px, \
              from `angle`",
    },
    ItemKind {
        name: "glow",
        role: Role::Effect,
        registry: &GLOW,
        primary: Primary::Property("radius"),
        settings: &[
            SettingSpec {
                name: "dimensions",
                choices: &["both", "horizontal", "vertical"],
                default: "both",
                doc: "which way it blurs: both ways, along rows or along columns",
            },
            SettingSpec {
                name: "composite",
                choices: &["with-original", "glow-only", "behind-original"],
                default: "with-original",
                doc: "`with-original` lays the glow over the layer by `operation`; `glow-only` \
                      draws the glow alone; `behind-original` draws it behind the layer, laid \
                      over it by `operation`",
            },
            SettingSpec {
                name: "operation",
                choices: GLOW_OPERATIONS,
                default: "add",
                doc: "how the glow and the layer combine: `add` sums them; `normal` and the \
                      blend modes of the same names blend them; `dissolve` shows the glow at a \
                      scattered share of the pixels as large as its alpha; `stencil-alpha` and \
                      `stencil-luma` keep the layer where the glow has alpha or brightness, \
                      `silhouette-alpha` and `silhouette-luma` cut it out there; \
                      `premultiplied-over` lays the glow over without holding its colours to its \
                      alpha; `alpha-add` adds their alphas",
            },
            SettingSpec {
                name: "colors",
                choices: &["original", "a-and-b"],
                default: "original",
                doc: "`original` lights each bright channel in its own colour; `a-and-b` lights \
                      in the colour a ramp between `color-a` and `color-b` gives at the light's \
                      level: the luma of its spread colour, or its spread alpha with `based-on` \
                      `alpha`",
            },
            SettingSpec {
                name: "looping",
                choices: &[
                    "triangle-a-b-a",
                    "triangle-b-a-b",
                    "sawtooth-a-b",
                    "sawtooth-b-a",
                ],
                default: "triangle-a-b-a",
                doc: "how the ramp runs through its loops, each one way between A and B: from A \
                      to B and back in the next loop, from B to A and back, from A to B in each, \
                      or from B to A in each",
            },
            SettingSpec {
                name: "based-on",
                choices: &["color-channels", "alpha"],
                default: "color-channels",
                doc: "`color-channels` lights each colour channel at or past `threshold`; \
                      `alpha` lights the whole of each pixel whose alpha is at or past it, so an \
                      opaque layer glows past its edges",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "adds the blurred light of the layer's bright colours to it",
    },
    ItemKind {
        name: "sharpen",
        role: Role::Effect,
        registry: &SHARPEN,
        primary: Primary::Property("amount"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "sharpens edges by moving pixels away from their neighbours",
    },
    ItemKind {
        name: "simple-choker",
        role: Role::Effect,
        registry: &SIMPLE_CHOKER,
        primary: Primary::Property("choke"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "chokes the alpha's edge in: blurred by 0.4 px per unit of `choke`, it keeps its top third, stretched to the whole; or spreads it out below 0, by a disc that many px across",
    },
    ItemKind {
        name: "minimax",
        role: Role::Effect,
        registry: &MINIMAX,
        primary: Primary::Property("radius"),
        settings: &[
            SettingSpec {
                name: "operation",
                choices: &[
                    "maximum",
                    "minimum",
                    "minimum-then-maximum",
                    "maximum-then-minimum",
                ],
                default: "maximum",
                doc: "whether each pixel takes the largest value, the least, least then largest \
                      (opening), or largest then least (closing)",
            },
            SettingSpec {
                name: "channel",
                choices: &["color", "alpha-and-color", "red", "green", "blue", "alpha"],
                default: "color",
                doc: "which straight channel or channels the window acts on",
            },
            SettingSpec {
                name: "dimensions",
                choices: &["both", "horizontal", "vertical"],
                default: "both",
                doc: "which axes the box window runs along: both, rows only, or columns only",
            },
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat"],
                default: "transparent",
                doc: "what lies beyond the frame's edges: transparent black, or the edge pixels \
                      repeated so borders do not shrink",
            },
            SettingSpec {
                name: "window",
                choices: &["box", "disc"],
                default: "box",
                doc: "whether each pixel looks over a box or the disc in it, which rounds what \
                      grows; one direction alone is a line either way",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "replaces each pixel's active channels with the minimum or maximum over a \
              box, or the disc in it, of radius `radius` px",
    },
    ItemKind {
        name: "roughen-edges",
        role: Role::Effect,
        registry: &ROUGHEN_EDGES,
        primary: Primary::Property("border"),
        settings: &[SettingSpec {
            name: "edge",
            choices: &[
                "roughen",
                "roughen-color",
                "cut",
                "spiky",
                "rusty",
                "rusty-color",
                "photocopy",
                "photocopy-color",
            ],
            default: "roughen",
            doc: "the style of roughening and optional edge colouring along the alpha boundary",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "roughens the layer's alpha edges with fractal noise",
    },
    ItemKind {
        name: "find-edges",
        role: Role::Effect,
        registry: &FIND_EDGES,
        primary: Primary::Setting("lines"),
        settings: &[SettingSpec {
            name: "lines",
            choices: &["dark-on-light", "light-on-dark"],
            default: "dark-on-light",
            doc: "whether the edges are dark lines on white or light lines on black",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws where the colours change as lines, by each channel's slope across the \
              pixels around",
    },
    ItemKind {
        name: "emboss",
        role: Role::Effect,
        registry: &EMBOSS,
        primary: Primary::Property("relief"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "shades each channel around mid-grey by its directional difference across relief px",
    },
    ItemKind {
        name: "black-white",
        role: Role::Effect,
        registry: &BLACK_WHITE,
        primary: Primary::Property("tint"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns colours to grey, each hue as light as its share says",
    },
    ItemKind {
        name: "curves",
        role: Role::Effect,
        registry: &CURVES,
        primary: Primary::Property("rgb"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "maps each channel's levels through a curve: first the channel's own, then `rgb`",
    },
    ItemKind {
        name: "extract",
        role: Role::Effect,
        registry: &EXTRACT,
        primary: Primary::Setting("channel"),
        settings: &[
            SettingSpec {
                name: "channel",
                choices: &["luminance", "red", "green", "blue", "alpha"],
                default: "luminance",
                doc: "the level read off each pixel's straight colour; luminance by Rec. 601",
            },
            SettingSpec {
                name: "keep",
                choices: &["inside", "outside"],
                default: "inside",
                doc: "which levels stay: those inside the range, or, inverted, those outside it",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "keeps the layer where a level of its colour lies from `black` to `white`, and \
              makes it transparent elsewhere, with soft ramps beyond either end",
    },
    ItemKind {
        name: "mosaic",
        role: Role::Effect,
        registry: &MOSAIC,
        primary: Primary::Property("columns"),
        settings: &[SettingSpec {
            name: "color",
            choices: &["mean", "center"],
            default: "mean",
            doc: "each block's colour: the mean of its pixels, or the pixel under its centre, \
                  which keeps the image's own hard colours",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "cuts the layer's box into a grid of equal blocks, each filled with one colour",
    },
    ItemKind {
        name: "color-key",
        role: Role::Effect,
        registry: &COLOR_KEY,
        primary: Primary::Property("color"),
        settings: &[
            SettingSpec {
                name: "match",
                choices: &["rgb", "hue", "chroma"],
                default: "rgb",
                doc: "how a colour's distance from the key colour is measured: in RGB, by the turn \
                      between hues, or by chroma, lightness left out",
            },
            SettingSpec {
                name: "operation",
                choices: &["key-out", "keep"],
                default: "key-out",
                doc: "whether the colours near the key colour go, or are all that stays",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "makes the colours near a key colour transparent, fading back in over a softness, \
              or keeps only them",
    },
    ItemKind {
        name: "invert",
        role: Role::Effect,
        registry: &INVERT,
        primary: Primary::Setting("channel"),
        settings: &[SettingSpec {
            name: "channel",
            choices: CHANNELS,
            default: "rgb",
            doc: "the channel it inverts; `rgb` is each of the three",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "turns each level of a channel into its opposite",
    },
    ItemKind {
        name: "echo",
        role: Role::Effect,
        registry: &ECHO,
        primary: Primary::Property("count"),
        settings: &[SettingSpec {
            name: "operator",
            choices: &[
                "add", "maximum", "minimum", "screen", "in-back", "in-front", "blend",
            ],
            default: "add",
            doc: "how the current moment and its echoes combine",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "combines the layer at offset moments in time to create motion trails and ghosts",
    },
    ItemKind {
        name: "time-displace",
        role: Role::Effect,
        registry: &TIME_DISPLACE,
        primary: Primary::Property("max-time"),
        settings: &[SettingSpec {
            name: "placement",
            choices: &["stretch", "center"],
            default: "stretch",
            doc: "how `map`'s box lies on the layer's: stretched over it, or centred on it",
        }],
        input: Some(Input {
            key: "map",
            reads: Reads::Drawing,
        }),
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws each pixel as the layer was or will be at another moment, `max-time` times \
              (2 × the luminance of a map there − 1) seconds away, in steps of 1/`resolution`; \
              the layer's own luminance without a map",
    },
    ItemKind {
        name: "posterize-time",
        role: Role::Clock,
        registry: &POSTERIZE_TIME,
        primary: Primary::Property("frame-rate"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "holds the layer on steps of its own time, `frame-rate` steps a second: its content, \
              masks, effects and own transform change only on a step, as drawn on twos or threes, \
              while its parents and the camera move on",
    },
    ItemKind {
        name: "channel-combiner",
        role: Role::Effect,
        registry: &CHANNEL_COMBINER,
        primary: Primary::Setting("from"),
        settings: &[
            SettingSpec {
                name: "from",
                choices: &[
                    "rgb-to-hls",
                    "hls-to-rgb",
                    "rgb-to-yuv",
                    "yuv-to-rgb",
                    "straight-to-premultiplied",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "hue",
                    "lightness",
                    "luminance",
                    "saturation",
                    "saturation-multiplied",
                    "min-rgb",
                    "max-rgb",
                ],
                default: "rgb-to-hls",
                doc: "source colour-space conversion or channel/level to read",
            },
            SettingSpec {
                name: "to",
                choices: &[
                    "lightness",
                    "red",
                    "green",
                    "blue",
                    "alpha",
                    "hue",
                    "saturation",
                    "red-only",
                    "green-only",
                    "blue-only",
                    "alpha-only",
                    "hue-only",
                    "lightness-only",
                    "saturation-only",
                ],
                default: "lightness",
                doc: "destination channel or colour component for scalar sources",
            },
            SettingSpec {
                name: "inverted",
                choices: &["off", "on"],
                default: "off",
                doc: "whether the combined value is inverted (`1 - v`) before writing",
            },
            SettingSpec {
                name: "solid-alpha",
                choices: &["off", "on"],
                default: "off",
                doc: "whether output alpha is forced to 1 inside the layer's box",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "converts colour spaces or copies a channel/level (such as `max-rgb` or `luminance`) \
              into another channel",
    },
    ItemKind {
        name: "remove-color-matting",
        role: Role::Effect,
        registry: &REMOVE_COLOR_MATTING,
        primary: Primary::Property("background"),
        settings: &[SettingSpec {
            name: "clipping",
            choices: &["on", "off"],
            default: "on",
            doc: "whether un-premultiplied channel values are clamped to `[0, 1]`",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "un-premultiplies a background matte colour from semi-transparent pixels",
    },
    ItemKind {
        name: "cross-blur",
        role: Role::Effect,
        registry: &CROSS_BLUR,
        primary: Primary::Property("radius-x"),
        settings: &[
            SettingSpec {
                name: "transfer",
                choices: &["blend", "add", "screen", "multiply", "lighten", "darken"],
                default: "blend",
                doc: "how the horizontal and vertical blur passes combine",
            },
            SettingSpec {
                name: "edges",
                choices: &["transparent", "repeat"],
                default: "transparent",
                doc: "whether pixels beyond the layer's edge read transparent or repeat edge pixels",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "runs independent horizontal and vertical blurs and combines them into a cross-shaped \
              bloom",
    },
    ItemKind {
        name: "spotlight",
        role: Role::Effect,
        registry: &SPOTLIGHT,
        primary: Primary::Property("intensity"),
        settings: &[SettingSpec {
            name: "render",
            choices: &["light-shadow", "light-only", "light-add", "light-add-plus"],
            default: "light-shadow",
            doc: "how the spotlight cone illumination combines with the layer",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "illuminates the layer with a 3D cone spotlight aimed from `from` to `to`",
    },
    ItemKind {
        name: "vignette",
        role: Role::Effect,
        registry: &VIGNETTE,
        primary: Primary::Property("amount"),
        settings: &[SettingSpec {
            name: "falloff",
            choices: &["lens", "frame"],
            default: "lens",
            doc: "`lens` darkens by cos^4 around `center` as `angle-of-view` says; `frame` \
                  follows the layer's box by `midpoint`, `roundness` and `feather`",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "darkens the layer away from its middle, or brightens it below 0",
    },
    ItemKind {
        name: "cartoon",
        role: Role::Effect,
        registry: &CARTOON,
        primary: Primary::Property("detail-radius"),
        settings: &[SettingSpec {
            name: "render",
            choices: &["fill-and-edges", "fill", "edges"],
            default: "fill-and-edges",
            doc: "whether to render posterised fill, Sobel ink edges, or both",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "simplifies detail into cel-shaded bands and overlays Sobel ink outlines",
    },
    ItemKind {
        name: "timecode",
        role: Role::Effect,
        registry: &TIMECODE,
        primary: Primary::Property("position"),
        settings: &[
            SettingSpec {
                name: "display",
                choices: &["smpte", "frames", "feet-35mm", "feet-16mm"],
                default: "smpte",
                doc: "timecode formatting mode",
            },
            SettingSpec {
                name: "source",
                choices: &["layer", "composition", "custom"],
                default: "layer",
                doc: "time source selection",
            },
            SettingSpec {
                name: "drop-frame",
                choices: &["off", "on"],
                default: "off",
                doc: "whether SMPTE drop-frame punctuation is shown",
            },
            SettingSpec {
                name: "show-box",
                choices: &["on", "off"],
                default: "on",
                doc: "whether a solid backing box is drawn behind the digits",
            },
            SettingSpec {
                name: "composite",
                choices: &["on", "off"],
                default: "on",
                doc: "whether the overlay composites over the layer's original pixels",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: true,
        doc: "renders a formatted timecode or frame counter driven by the layer's time",
    },
];

const fn point(
    name: &'static str,
    rest: [f64; 2],
    components: &'static [&'static str],
    broadcast: bool,
    doc: &'static str,
) -> PropertySpec {
    PropertySpec {
        name,
        ty: ValueType::Point,
        rest: Rest::Value(Value::Point(rest)),
        components,
        range: None,
        broadcast,
        spatial: false,
        integral: false,
        doc,
    }
}

/// What a text animator applies to the parts its selectors choose: each
/// part takes the value scaled by how much it is chosen. An animator
/// applies only the properties it sets or animates.
pub static ANIMATOR: Registry = Registry {
    kind: "animator",
    rows: &[
        point(
            "position",
            [0.0, 0.0],
            &["x", "y"],
            false,
            "how far each part moves, in px",
        ),
        point(
            "anchor",
            [0.0, 0.0],
            &["anchor-x", "anchor-y"],
            false,
            "how far each part's own anchor moves from the middle of its baseline, in px",
        ),
        point(
            "scale",
            [1.0, 1.0],
            &["scale-x", "scale-y"],
            true,
            "the size factor each part grows to; one number scales both axes",
        ),
        number(
            "rotate",
            0.0,
            None,
            "how far each part turns about its anchor, in degrees clockwise",
        ),
        number(
            "skew",
            0.0,
            Some((-85.0, 85.0)),
            "how far each part slants about its anchor, in degrees: positive leans its top \
             forward along `skew-axis`",
        ),
        number(
            "skew-axis",
            0.0,
            None,
            "the direction a part slants along, in degrees clockwise from across",
        ),
        number(
            "opacity",
            1.0,
            Some((0.0, 1.0)),
            "the opacity each part fades to, 0 to 1",
        ),
        color("fill", WHITE, "the colour each part's fill turns to"),
        color("stroke", WHITE, "the colour each part's stroke turns to"),
        number(
            "stroke-width",
            0.0,
            Some((0.0, f64::INFINITY)),
            "the stroke width each part's stroke turns to, in px",
        ),
        number(
            "tracking",
            0.0,
            None,
            "extra space after each part, in thousandths of an em; the parts after it on its line move along",
        ),
        point(
            "blur",
            [0.0, 0.0],
            &["blur-x", "blur-y"],
            true,
            "how much each part blurs across and down, in px of the Gaussian blur's blurriness; \
             one number blurs both ways",
        ),
        number(
            "stagger",
            0.0,
            Some((0.0, f64::INFINITY)),
            "how many frames each part waits after the one before it in the order, seeing the \
             animator as it was that much earlier",
        ),
        number("seed", 0.0, None, "which shuffle the `random` order takes"),
        number(
            "z",
            0.0,
            None,
            "how far each part moves in depth, in px, away from the viewer as it grows: on a 3D \
             layer, each part is a plane of its own, parallel to the layer's and seen through \
             the camera (per-character 3D)",
        ),
        number(
            "char-offset",
            0.0,
            None,
            "how many code points each part's characters move along, rounded once scaled by the \
             choice; `char-range` says whether they wrap within their group",
        ),
        number(
            "char-value",
            0.0,
            Some((0.0, 1_114_111.0)),
            "the code point each part's characters turn into: fully chosen they show it, part \
             chosen they show the code point that far from their own towards it, rounded",
        ),
        number(
            "fill-opacity",
            1.0,
            Some((0.0, 1.0)),
            "the opacity each part's fill fades to, 0 to 1, apart from its stroke; a `fill` \
             colour leaves it as it is",
        ),
        number(
            "stroke-opacity",
            1.0,
            Some((0.0, 1.0)),
            "the opacity each part's stroke fades to, 0 to 1, apart from its fill; a `stroke` \
             colour leaves it as it is",
        ),
        number(
            "line-anchor",
            0.0,
            None,
            "where on its line the space this animator's `tracking` adds is held still, as a \
             fraction of the line's growth: 0 keeps the line's start in place, 0.5 its middle, \
             1 its end; without it the line keeps its paragraph's alignment",
        ),
        point(
            "line-spacing",
            [0.0, 0.0],
            &["line-spacing-x", "line-spacing-y"],
            false,
            "extra offset between successive lines of text, in px: the first line stays in place \
             and each following line shifts cumulatively by its spacing",
        ),
        number(
            "rotate-x",
            0.0,
            None,
            "how far each part pitches about its anchor's x axis, in degrees",
        ),
        number(
            "rotate-y",
            0.0,
            None,
            "how far each part yaws about its anchor's y axis, in degrees",
        ),
    ],
};

/// The properties of a range selector. Start, end and offset are fractions
/// of the parts it counts, 0 before the first and 1 after the last, or in
/// `index` units the parts themselves, `n` after the last of `n`.
pub static RANGE: Registry = Registry {
    kind: "range",
    rows: &[
        number(
            "start",
            0.0,
            None,
            "where the range starts, as a fraction of the parts or, in `index` units, a number of parts",
        ),
        number(
            "end",
            1.0,
            None,
            "where the range ends, as a fraction of the parts or, in `index` units, a number of parts",
        ),
        number(
            "offset",
            0.0,
            None,
            "how far start and end both move, as a fraction of the parts or, in `index` units, \
             a number of parts",
        ),
        number(
            "amount",
            1.0,
            Some((-1.0, 1.0)),
            "how strongly the chosen parts are chosen; negative reverses the animator",
        ),
        number(
            "smooth",
            1.0,
            Some((0.0, 1.0)),
            "for the `square` shape: 1 chooses a part by how much of it the range covers, \
             0 all or nothing by its middle",
        ),
        number(
            "ease-high",
            0.0,
            Some((-1.0, 1.0)),
            "how the choice eases as it nears fully chosen: above 0 it arrives slower, below 0 \
             faster",
        ),
        number(
            "ease-low",
            0.0,
            Some((-1.0, 1.0)),
            "how the choice eases as it leaves not chosen: above 0 it starts slower, below 0 \
             faster",
        ),
        number("seed", 0.0, None, "which shuffle the `random` order takes"),
    ],
};

/// The properties of a wiggly selector: each part's choice wanders between
/// `min` and `max` over time, on a smooth noise of its own seeded by `seed`.
pub static WIGGLY: Registry = Registry {
    kind: "wiggly",
    rows: &[
        number(
            "max",
            1.0,
            Some((-1.0, 1.0)),
            "the most a part is chosen; negative reverses the animator",
        ),
        number(
            "min",
            -1.0,
            Some((-1.0, 1.0)),
            "the least a part is chosen; negative reverses the animator",
        ),
        number(
            "wiggles",
            2.0,
            Some((0.0, f64::INFINITY)),
            "how many times a second the choice wanders; 0 holds each part's choice",
        ),
        number(
            "correlation",
            0.5,
            Some((0.0, 1.0)),
            "how alike neighbouring parts wander: 1 all together, 0 each on its own",
        ),
        number(
            "time-phase",
            0.0,
            None,
            "how far along its wandering every part starts, in degrees: 360 is one wiggle",
        ),
        number(
            "space-phase",
            0.0,
            None,
            "how far the wandering moves across the parts, in degrees: 360 is one part apart \
             at a correlation of 0",
        ),
        number("seed", 0.0, None, "which wandering it takes"),
    ],
};

/// The properties of what moves a text's gradient: none of its own. Its
/// colours are its `stop` items.
pub static TEXT_GRADIENT: Registry = Registry {
    kind: "text gradient",
    rows: &[],
};

/// Every kind of text animator, and what moves the colours of a text's
/// gradient.
pub static ANIMATORS: [ItemKind; 2] = [
    ItemKind {
        name: "animator",
        role: Role::Animator,
        registry: &ANIMATOR,
        primary: Primary::Items(&SELECTORS),
        settings: &[
            SettingSpec {
                name: "by",
                choices: &["char", "char-no-space", "word", "line"],
                default: "char",
                doc: "which parts take turns when it staggers",
            },
            SettingSpec {
                name: "order",
                choices: &ORDERS,
                default: "first",
                doc: "which part goes first when it staggers: in reading order, the reverse, \
                  outward from the middle, inward from both ends, shuffled by `seed`, \
                  `drawn` one after another in a shuffle that is always the same, or \
                  `scattered`, each at a turn of its own that others may share",
            },
            SettingSpec {
                name: "about",
                choices: &["own", "word", "line", "all"],
                default: "own",
                doc: "what a part turns, slants and scales about: what the text's `anchor-by` \
                  says, or the middle of the foot of its word, its line or the whole text, \
                  each of which then moves as one, after what is done to its characters",
            },
            SettingSpec {
                name: "track",
                choices: &["after", "around", "before"],
                default: "after",
                doc: "where a part's `tracking` goes: after it, half towards each neighbour it \
                  has on its line, or before it",
            },
            SettingSpec {
                name: "tracking-units",
                choices: &["em", "px"],
                default: "em",
                doc: "what `tracking` counts: thousandths of an em of each part's size, or px",
            },
            SettingSpec {
                name: "char-range",
                choices: &["case-and-digits", "unicode"],
                default: "case-and-digits",
                doc: "where `char-offset` may take a character: round within its group (capitals, \
                  small letters, digits, each run of symbols, kana, Hangul, Hebrew), leaving \
                  characters of no group as they are, or anywhere in Unicode",
            },
            SettingSpec {
                name: "char-align",
                choices: &CHAR_ALIGNS,
                default: "left",
                doc: "where a changed character sits in the room its own took: at its start, its \
                  middle or its end, or with the room changed to its own advance so the \
                  characters after it on its line move along",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "applies its properties to the parts of the text its selectors choose, each part in \
          its turn when it staggers",
    },
    ItemKind {
        name: "gradient",
        role: Role::Gradient,
        registry: &TEXT_GRADIENT,
        primary: Primary::Items(&STOPS),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "the colours of the text's `gradient` as they move, in place of its `stops`",
    },
];

/// The properties of a `parts` selector: none of its own; each of its parts
/// holds its amount.
pub static PARTS: Registry = Registry {
    kind: "parts",
    rows: &[],
};

/// The properties of one part of a `parts` selector.
pub static PART: Registry = Registry {
    kind: "part",
    rows: &[point(
        "amount",
        [0.0, 0.0],
        &["amount-x", "amount-y"],
        true,
        "how strongly this part is chosen, from -1 to 1, for what the animator moves and \
         scales across and down; one number chooses both, and values of one number take \
         the first; negative reverses the animator",
    )],
};

/// The one kind of item a `parts` selector holds.
pub static PART_KINDS: [ItemKind; 1] = [ItemKind {
    name: "part",
    role: Role::Selector,
    registry: &PART,
    primary: Primary::Property("amount"),
    settings: &[],
    input: None,
    outline: None,
    pivots: None,
    timed: false,
    doc: "how strongly one part is chosen, in the order the selector counts them",
}];

/// Every kind of a puppet's pins ([D130]).
///
/// [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md
pub static PINS: [ItemKind; 2] = [
    ItemKind {
        name: "pin",
        role: Role::Pin,
        registry: &PIN,
        primary: Primary::Property("at"),
        settings: &[SettingSpec {
            name: "holds",
            choices: &["position", "turn", "all"],
            default: "position",
            doc: "what the pin holds: its point where `move` puts it, the turn and scale of \
                  the mesh around it with its point free, or both",
        }],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "holds the mesh at a point: moves it, turns it or grows it there",
    },
    ItemKind {
        name: "starch",
        role: Role::Pin,
        registry: &STARCH,
        primary: Primary::Property("at"),
        settings: &[],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "stiffens the mesh around a point, so it bends less there",
    },
];

/// Every kind of text selector.
pub static SELECTORS: [ItemKind; 3] = [
    ItemKind {
        name: "range",
        role: Role::Selector,
        registry: &RANGE,
        primary: Primary::Setting("by"),
        settings: &[
            SettingSpec {
                name: "by",
                choices: &["char", "char-no-space", "word", "line"],
                default: "char",
                doc: "what it counts: characters, characters other than spaces, words or lines",
            },
            SettingSpec {
                name: "shape",
                choices: &[
                    "square",
                    "ramp-up",
                    "ramp-down",
                    "triangle",
                    "round",
                    "smooth",
                ],
                default: "square",
                doc: "how the choice rises and falls across the range",
            },
            SettingSpec {
                name: "mode",
                choices: &["add", "subtract", "intersect", "min", "max", "difference"],
                default: "add",
                doc: "how it combines with the selectors before it",
            },
            SettingSpec {
                name: "units",
                choices: &["fraction", "index"],
                default: "fraction",
                doc: "what `start`, `end` and `offset` count: fractions of the parts, or parts",
            },
            SettingSpec {
                name: "order",
                choices: &["first", "random"],
                default: "first",
                doc: "the order its range runs over the parts: reading order, or shuffled by \
                      `seed` as an animator's `random` order shuffles them",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "chooses the parts between `start` and `end`, moved by `offset`",
    },
    ItemKind {
        name: "wiggly",
        role: Role::Selector,
        registry: &WIGGLY,
        primary: Primary::Setting("by"),
        settings: &[
            SettingSpec {
                name: "by",
                choices: &["char", "char-no-space", "word", "line"],
                default: "char",
                doc: "what it counts: characters, characters other than spaces, words or lines",
            },
            SettingSpec {
                name: "mode",
                choices: &["add", "subtract", "intersect", "min", "max", "difference"],
                default: "intersect",
                doc: "how it combines with the selectors before it",
            },
            SettingSpec {
                name: "lock",
                choices: &["apart", "together"],
                default: "apart",
                doc: "whether a part's choices across and down wander apart or together",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: true,
        doc: "chooses each part by a smooth noise between `min` and `max` that wanders \
              `wiggles` times a second, neighbours alike by `correlation`",
    },
    ItemKind {
        name: "parts",
        role: Role::Selector,
        registry: &PARTS,
        primary: Primary::Items(&PART_KINDS),
        settings: &[
            SettingSpec {
                name: "by",
                choices: &["char", "char-no-space", "word", "line"],
                default: "char",
                doc: "what it counts: characters, characters other than spaces, words or lines",
            },
            SettingSpec {
                name: "mode",
                choices: &[
                    "add",
                    "subtract",
                    "intersect",
                    "min",
                    "max",
                    "difference",
                    "replace",
                ],
                default: "add",
                doc: "how it combines with the selectors before it (`replace` overwrites them)",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "chooses each part by its own `part` item, the first part by the first item; a part \
          past the last item is not chosen",
    },
];

/// The properties of a mask.
pub static MASK: Registry = Registry {
    kind: "mask",
    rows: &[
        PropertySpec {
            name: "path",
            ty: ValueType::Path,
            rest: Rest::Value(Value::Path(Path::EMPTY)),
            components: &[],
            range: None,
            broadcast: false,
            spatial: false,
            integral: false,
            doc: "the outline it cuts along, as SVG path data in px of the layer; \
                  an open outline closes; keys of one track may differ in vertex count",
        },
        PropertySpec {
            name: "feather",
            ty: ValueType::Point,
            rest: Rest::Value(Value::Point([0.0, 0.0])),
            components: &["feather-x", "feather-y"],
            range: Some((0.0, f64::INFINITY)),
            broadcast: true,
            spatial: false,
            integral: false,
            doc: "how far its edge fades, in px, on each axis; one number fades both",
        },
        opacity("how much it covers, 0 to 1"),
        number(
            "expand",
            0.0,
            None,
            "how far its edge moves out, in px; a negative value moves it in",
        ),
    ],
};

/// The one kind of mask.
pub static MASKS: [ItemKind; 1] = [ItemKind {
    name: "mask",
    role: Role::Mask,
    registry: &MASK,
    primary: Primary::Property("path"),
    settings: &[
        SettingSpec {
            name: "mode",
            choices: &[
                "add",
                "subtract",
                "intersect",
                "lighten",
                "darken",
                "difference",
                "none",
            ],
            default: "add",
            doc: "how it combines with the masks before it",
        },
        SettingSpec {
            name: "keep",
            choices: &["inside", "outside"],
            default: "inside",
            doc: "whether it covers what is inside its outline, or what is outside",
        },
    ],
    input: None,
    outline: None,
    pivots: None,
    timed: false,
    doc: "cuts what the layer draws to an outline, before its effects",
}];

/// The properties of a colour overlay: the colour it lays on its layer and
/// how much of it. Defaults are the original's style's, so an import writes
/// only what a project stores.
pub static OVERLAY: Registry = Registry {
    kind: "overlay",
    rows: &[
        color(
            "color",
            [1.0, 0.0, 0.0, 1.0],
            "the colour it lays on the layer's pixels",
        ),
        opacity("how much of its colour it lays, 0 to 1"),
    ],
};

/// The properties of a shadow. Its lengths are px of the composition the
/// layer sits in, measured where the layer lands, never scaled by the
/// layer's own transform ([D99]).
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
pub static SHADOW: Registry = Registry {
    kind: "shadow",
    rows: &[
        color("color", [0.0, 0.0, 0.0, 1.0], "the shadow's colour"),
        number(
            "opacity",
            0.75,
            Some((0.0, 1.0)),
            "the shadow's opacity, 0 to 1",
        ),
        number(
            "direction",
            150.0,
            None,
            "where the shadow falls, in degrees clockwise from up",
        ),
        number(
            "distance",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the shadow falls from the layer, in px where the layer lands",
        ),
        number(
            "size",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the shadow's edge blurs, in px where the layer lands",
        ),
        number(
            "spread",
            0.0,
            Some((0.0, 1.0)),
            "how much of `size` grows the shadow's outline before it blurs, 0 to 1",
        ),
        number(
            "noise",
            0.0,
            Some((0.0, 1.0)),
            "how much the shadow's opacity jitters, 0 to 1, by a fixed pattern",
        ),
    ],
};

/// The colour a glow finish lays by default, the original styles' pale
/// yellow (255, 255, 190).
const GLOW_COLOR: [f64; 4] = [1.0, 1.0, 190.0 / 255.0, 1.0];

/// The properties of an outline finish ([D226]): a band of `size` px along
/// the layer's edge where it lands, outside, inside or centred on it.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub static OUTLINE: Registry = Registry {
    kind: "outline",
    rows: &[
        number(
            "size",
            3.0,
            Some((0.0, 4_000.0)),
            "how wide the band is, in px where the layer lands",
        ),
        color("color", [1.0, 0.0, 0.0, 1.0], "the band's colour"),
        opacity("the band's opacity, 0 to 1"),
    ],
};

/// The properties of an inset shadow ([D226]): the layer's outside, moved
/// `distance` px towards `direction`, choked and blurred, laid on the layer's
/// own pixels where it lands.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub static INSET_SHADOW: Registry = Registry {
    kind: "inset-shadow",
    rows: &[
        color("color", [0.0, 0.0, 0.0, 1.0], "the shadow's colour"),
        number(
            "opacity",
            0.75,
            Some((0.0, 1.0)),
            "the shadow's opacity, 0 to 1",
        ),
        number(
            "direction",
            150.0,
            None,
            "where the shadow falls, in degrees clockwise from up",
        ),
        number(
            "distance",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the shadow falls inside the layer, in px where the layer lands",
        ),
        number(
            "size",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the shadow's edge blurs, in px where the layer lands",
        ),
        number(
            "choke",
            0.0,
            Some((0.0, 1.0)),
            "how much of `size` grows the shadow's outline before it blurs, 0 to 1",
        ),
        number(
            "noise",
            0.0,
            Some((0.0, 1.0)),
            "how much the shadow's opacity jitters, 0 to 1, by a fixed pattern",
        ),
    ],
};

/// The properties of an inner glow ([D226]): a soft band from the layer's
/// edge inwards, or from its middle outwards, laid on its own pixels.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub static INNER_GLOW: Registry = Registry {
    kind: "inner-glow",
    rows: &[
        number(
            "size",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the glow reaches into the layer, in px where the layer lands",
        ),
        color("color", GLOW_COLOR, "the glow's colour"),
        number(
            "opacity",
            0.75,
            Some((0.0, 1.0)),
            "the glow's opacity, 0 to 1",
        ),
        number(
            "choke",
            0.0,
            Some((0.0, 1.0)),
            "how much of `size` the glow holds at full strength before it fades, 0 to 1",
        ),
        number(
            "noise",
            0.0,
            Some((0.0, 1.0)),
            "how much the glow's opacity jitters, 0 to 1, by a fixed pattern",
        ),
    ],
};

/// The properties of an outer glow ([D226]): the layer's outline, spread and
/// blurred, laid under it where it lands.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub static OUTER_GLOW: Registry = Registry {
    kind: "outer-glow",
    rows: &[
        number(
            "size",
            5.0,
            Some((0.0, 4_000.0)),
            "how far the glow reaches out of the layer, in px where the layer lands",
        ),
        color("color", GLOW_COLOR, "the glow's colour"),
        number(
            "opacity",
            0.75,
            Some((0.0, 1.0)),
            "the glow's opacity, 0 to 1",
        ),
        number(
            "spread",
            0.0,
            Some((0.0, 1.0)),
            "how much of `size` grows the glow's outline before it blurs, 0 to 1",
        ),
        number(
            "noise",
            0.0,
            Some((0.0, 1.0)),
            "how much the glow's opacity jitters, 0 to 1, by a fixed pattern",
        ),
        number(
            "range",
            1.0,
            Some((0.01, 1.0)),
            "share of the blurred edge that already lays at full strength, 0.01 to 1; \
             a glow's range, 1 leaves the blur as it is",
        ),
    ],
};

/// The properties of a bevel and emboss finish. Lengths are px of the
/// composition the layer sits in, measured where the layer lands ([D99]).
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
pub static BEVEL_EMBOSS: Registry = Registry {
    kind: "bevel-emboss",
    rows: &[
        number(
            "size",
            5.0,
            Some((0.0, 250.0)),
            "width of the bevel slope from the layer's edge, in px where the layer lands",
        ),
        number(
            "depth",
            1.0,
            Some((0.0, 10.0)),
            "steepness of the bevel slope, 1 at 100 %",
        ),
        number(
            "soften",
            0.0,
            Some((0.0, 16.0)),
            "blur applied to the bevel height before shading, in px",
        ),
        number(
            "angle",
            120.0,
            None,
            "light azimuth in degrees counter-clockwise from right",
        ),
        number(
            "altitude",
            30.0,
            Some((0.0, 90.0)),
            "light elevation above the layer plane, in degrees",
        ),
        color(
            "highlight-color",
            [1.0, 1.0, 1.0, 1.0],
            "colour laid on bevel slopes facing the light",
        ),
        number(
            "highlight-opacity",
            0.75,
            Some((0.0, 1.0)),
            "strength of the highlight shading, 0 to 1",
        ),
        color(
            "shadow-color",
            [0.0, 0.0, 0.0, 1.0],
            "colour laid on bevel slopes facing away from the light",
        ),
        number(
            "shadow-opacity",
            0.75,
            Some((0.0, 1.0)),
            "strength of the shadow shading, 0 to 1",
        ),
    ],
};

/// The properties of a gradient overlay finish. Laid across the layer's landed
/// bounding box, preserving the layer's alpha ([D99]).
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
pub static GRADIENT_OVERLAY: Registry = Registry {
    kind: "gradient-overlay",
    rows: &[
        opacity("how much of the gradient lays on the layer's pixels, 0 to 1"),
        number(
            "angle",
            90.0,
            None,
            "direction of the gradient ramp in degrees counter-clockwise from right",
        ),
        number(
            "scale",
            1.0,
            Some((0.01, 10.0)),
            "size of the gradient ramp relative to the layer's landed bounds, 1 at 100 %",
        ),
        point(
            "offset",
            [0.0, 0.0],
            &["x", "y"],
            false,
            "shift of the gradient centre as a fraction of the layer's landed bounds",
        ),
    ],
};

/// A finish's `mode`: one of the layer blend modes, [`crate::BLEND_MODES`],
/// from `default`.
const fn finish_mode(default: &'static str, doc: &'static str) -> SettingSpec {
    SettingSpec {
        name: "mode",
        choices: &crate::scene::BLEND_MODES,
        default,
        doc,
    }
}

/// Properties common to every drawing effect (`Role::Effect`), alongside
/// its kind's own registry ([D167]).
///
/// [D167]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D167-an-effect-may-mix-its-result-with-what-came-before-it.md
pub static EFFECT_COMMON: Registry = Registry {
    kind: "effect",
    rows: &[number(
        "mix",
        1.0,
        Some((0.0, 1.0)),
        "how much of the effect's result replaces what came before it, 0 to 1",
    )],
};

/// The kinds of a layer's `finish` ([D99]): what is laid where the layer
/// lands, after its masks, effects and transform. Each kind's role says
/// whether it lies under its layer or over it.
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
pub static FINISH: [ItemKind; 8] = [
    ItemKind {
        name: "overlay",
        role: Role::Over,
        registry: &OVERLAY,
        primary: Primary::Property("color"),
        settings: &[finish_mode(
            "normal",
            "how its colour lays on the layer's pixels, one of the layer blend modes",
        )],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays a colour on the layer's pixels where it lands, keeping its alpha",
    },
    ItemKind {
        name: "shadow",
        role: Role::Under,
        registry: &SHADOW,
        primary: Primary::Property("distance"),
        settings: &[
            finish_mode(
                "multiply",
                "how the shadow lays on what is below the layer, one of the layer blend modes",
            ),
            SettingSpec {
                name: "knockout",
                choices: &["on", "off"],
                default: "on",
                doc: "`on` hides the shadow where the layer covers it, so a see-through \
                      layer does not show its own shadow",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "casts the layer's outline, as it lands, under the layer: moved, blurred, \
              coloured and laid by its own mode",
    },
    ItemKind {
        name: "outer-glow",
        role: Role::Under,
        registry: &OUTER_GLOW,
        primary: Primary::Property("size"),
        settings: &[finish_mode(
            "screen",
            "how the glow lays on what is below the layer, one of the layer blend modes",
        )],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "spreads and blurs the layer's outline, as it lands, under the layer, \
              coloured and laid by its own mode",
    },
    ItemKind {
        name: "inset-shadow",
        role: Role::Over,
        registry: &INSET_SHADOW,
        primary: Primary::Property("distance"),
        settings: &[finish_mode(
            "multiply",
            "how the shadow lays on the layer's pixels, one of the layer blend modes",
        )],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays the layer's outside, moved, choked and blurred, on the layer's pixels \
              where it lands, keeping its alpha",
    },
    ItemKind {
        name: "inner-glow",
        role: Role::Over,
        registry: &INNER_GLOW,
        primary: Primary::Property("size"),
        settings: &[
            finish_mode(
                "screen",
                "how the glow lays on the layer's pixels, one of the layer blend modes",
            ),
            SettingSpec {
                name: "source",
                choices: &["edge", "center"],
                default: "edge",
                doc: "`edge` glows from the layer's edge inwards, `center` from its middle \
                      out to the edge",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays a soft band of colour along the inside of the layer's edge, or out from \
              its middle, on its pixels where it lands, keeping its alpha",
    },
    ItemKind {
        name: "outline",
        role: Role::Over,
        registry: &OUTLINE,
        primary: Primary::Property("size"),
        settings: &[
            finish_mode(
                "normal",
                "how the band lays on the layer, one of the layer blend modes",
            ),
            SettingSpec {
                name: "position",
                choices: &["outside", "inside", "center"],
                default: "outside",
                doc: "where the band lies: outside the layer's edge, inside it, or centred on it",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "draws a band of colour along the layer's edge where it lands, on top of \
              the layer and its other finishes",
    },
    ItemKind {
        name: "bevel-emboss",
        role: Role::Over,
        registry: &BEVEL_EMBOSS,
        primary: Primary::Property("size"),
        settings: &[
            SettingSpec {
                name: "style",
                choices: &["inner-bevel", "outer-bevel", "emboss", "pillow-emboss"],
                default: "inner-bevel",
                doc: "whether the bevel slopes inside, outside, or across the layer's edge",
            },
            SettingSpec {
                name: "direction",
                choices: &["up", "down"],
                default: "up",
                doc: "whether the bevel rises (`up`) or sinks (`down`)",
            },
            SettingSpec {
                name: "highlight-mode",
                choices: &crate::scene::BLEND_MODES,
                default: "screen",
                doc: "how highlight shading lays on the layer's pixels",
            },
            SettingSpec {
                name: "shadow-mode",
                choices: &crate::scene::BLEND_MODES,
                default: "multiply",
                doc: "how shadow shading lays on the layer's pixels",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "shades a raised or recessed bevel along the layer's landed silhouette",
    },
    ItemKind {
        name: "gradient-overlay",
        role: Role::Over,
        registry: &GRADIENT_OVERLAY,
        primary: Primary::Items(&STOPS),
        settings: &[
            finish_mode(
                "normal",
                "how the gradient lays on the layer's pixels, one of the layer blend modes",
            ),
            SettingSpec {
                name: "style",
                choices: &["linear", "radial", "angle", "reflected", "diamond"],
                default: "linear",
                doc: "shape of the gradient ramp across the layer's landed bounds",
            },
            SettingSpec {
                name: "reverse",
                choices: &["off", "on"],
                default: "off",
                doc: "`on` reverses the order of the gradient stops",
            },
        ],
        input: None,
        outline: None,
        pivots: None,
        timed: false,
        doc: "lays a colour gradient across the layer's landed pixels, keeping its alpha",
    },
];

/// The shape item kind called `name`, if there is one.
pub fn shape_kind(name: &str) -> Option<&'static ItemKind> {
    table::lookup(&SHAPES, name)
}

/// The text animator kind called `name`, if there is one.
pub fn animator_kind(name: &str) -> Option<&'static ItemKind> {
    table::lookup(&ANIMATORS, name)
}

/// The effect kind called `name`, if there is one.
pub fn effect_kind(name: &str) -> Option<&'static ItemKind> {
    table::lookup(&EFFECTS, name)
}

/// The finish kind called `name`, if there is one.
pub fn finish_kind(name: &str) -> Option<&'static ItemKind> {
    table::lookup(&FINISH, name)
}

/// The properties code depends on, for the drawing and measuring of items.
pub mod props {
    use super::{
        ANIMATOR, BEVEL_EMBOSS, BLOAT, ECHO, EFFECT_COMMON, ELLIPSE, EXPAND, FILL, FILL_EFFECT,
        GRADIENT_FILL, GRADIENT_OVERLAY, GRADIENT_STROKE, GROUP, INNER_GLOW, INSET_SHADOW, MASK,
        OUTER_GLOW, OUTLINE, OVERLAY, PART, PATH, PIN, POSTERIZE_TIME, PUPPET, Prop, RANGE, RECT,
        REPEATER, ROUND_CORNERS, SHADOW, STAR, STARCH, STOP, STROKE, TIME_DISPLACE,
        TRANSFORM_EFFECT, TRIM, TWIST, WIGGLE_PATHS, WIGGLY, ZIGZAG,
    };

    /// How much of a drawing effect's result replaces what came before it.
    pub const EFFECT_MIX: Prop = Prop::of(&EFFECT_COMMON, 0);

    /// How many copies at offset times `echo` combines with the current moment.
    pub const ECHO_COUNT: Prop = Prop::of(&ECHO, 0);
    /// Seconds between successive `echo` samples.
    pub const ECHO_TIME: Prop = Prop::of(&ECHO, 1);
    /// Base weight of the current moment and geometric decay for `echo`.
    pub const ECHO_INTENSITY: Prop = Prop::of(&ECHO, 2);
    /// Ratio between each successive `echo` weight and the previous one.
    pub const ECHO_DECAY: Prop = Prop::of(&ECHO, 3);

    /// The most `time-displace` moves a pixel in time, in seconds.
    pub const TIME_DISPLACE_MAX: Prop = Prop::of(&TIME_DISPLACE, 0);
    /// How many steps a second `time-displace`'s moments lie on.
    pub const TIME_DISPLACE_RESOLUTION: Prop = Prop::of(&TIME_DISPLACE, 1);

    /// How many steps a second `posterize-time` holds its layer's time on.
    pub const POSTERIZE_FRAME_RATE: Prop = Prop::of(&POSTERIZE_TIME, 0);
    /// The side of a puppet mesh's triangles.
    pub const PUPPET_SPACING: Prop = Prop::of(&PUPPET, 0);
    /// How far a puppet's mesh reaches past its outlines.
    pub const PUPPET_EXPANSION: Prop = Prop::of(&PUPPET, 1);
    /// Where a pin holds the mesh at rest.
    pub const PIN_AT: Prop = Prop::of(&PIN, 0);
    /// How far a pin has moved its point.
    pub const PIN_MOVE: Prop = Prop::of(&PIN, 1);
    /// How far a pin turns the mesh around it.
    pub const PIN_TURN: Prop = Prop::of(&PIN, 2);
    /// How much a pin grows the mesh around it.
    pub const PIN_SCALE: Prop = Prop::of(&PIN, 3);
    /// The middle of a starched area.
    pub const STARCH_AT: Prop = Prop::of(&STARCH, 0);
    /// How stiff a starched area is.
    pub const STARCH_AMOUNT: Prop = Prop::of(&STARCH, 1);
    /// How far a starched area reaches.
    pub const STARCH_EXTENT: Prop = Prop::of(&STARCH, 2);

    /// How far a shape group slants, in degrees.
    pub const GROUP_SKEW: Prop = Prop::of(&GROUP, 5);
    /// The direction a shape group slants along, in degrees.
    pub const GROUP_SKEW_AXIS: Prop = Prop::of(&GROUP, 6);
    /// How far the transform effect shears, in degrees.
    pub const TRANSFORM_SKEW: Prop = Prop::of(&TRANSFORM_EFFECT, 5);
    /// The direction the transform effect shears across, in degrees.
    pub const TRANSFORM_SKEW_AXIS: Prop = Prop::of(&TRANSFORM_EFFECT, 6);
    /// A rectangle's width and height.
    pub const RECT_SIZE: Prop = Prop::of(&RECT, 0);
    /// A rectangle's centre.
    pub const RECT_POSITION: Prop = Prop::of(&RECT, 1);
    /// A rectangle's corner radius.
    pub const RECT_ROUND: Prop = Prop::of(&RECT, 2);
    /// An ellipse's width and height.
    pub const ELLIPSE_SIZE: Prop = Prop::of(&ELLIPSE, 0);
    /// An ellipse's centre.
    pub const ELLIPSE_POSITION: Prop = Prop::of(&ELLIPSE, 1);
    /// How many points a star has, or corners a polygon.
    pub const STAR_POINTS: Prop = Prop::of(&STAR, 0);
    /// A star's centre.
    pub const STAR_POSITION: Prop = Prop::of(&STAR, 1);
    /// How far a star is turned, in degrees.
    pub const STAR_ROTATE: Prop = Prop::of(&STAR, 2);
    /// How far a star's points are from its centre.
    pub const STAR_OUTER_RADIUS: Prop = Prop::of(&STAR, 3);
    /// How far a star's inner corners are from its centre.
    pub const STAR_INNER_RADIUS: Prop = Prop::of(&STAR, 4);
    /// How round a star's points are.
    pub const STAR_OUTER_ROUNDNESS: Prop = Prop::of(&STAR, 5);
    /// How round a star's inner corners are.
    pub const STAR_INNER_ROUNDNESS: Prop = Prop::of(&STAR, 6);
    /// A free path's outline.
    pub const PATH_PATH: Prop = Prop::of(&PATH, 0);
    /// A fill's colour.
    pub const FILL_COLOR: Prop = Prop::of(&FILL, 0);
    /// A fill's opacity.
    pub const FILL_OPACITY: Prop = Prop::of(&FILL, 1);
    /// A stroke's colour.
    pub const STROKE_COLOR: Prop = Prop::of(&STROKE, 0);
    /// A stroke's opacity.
    pub const STROKE_OPACITY: Prop = Prop::of(&STROKE, 1);
    /// A stroke's width.
    pub const STROKE_WIDTH: Prop = Prop::of(&STROKE, 2);
    /// How far a stroke's miter joins reach.
    pub const STROKE_MITER: Prop = Prop::of(&STROKE, 3);
    /// A stroke's dash and gap lengths, in order: dash, gap, dash 2, gap 2,
    /// dash 3, gap 3.
    pub const STROKE_DASHES: [Prop; 6] = [
        Prop::of(&STROKE, 4),
        Prop::of(&STROKE, 5),
        Prop::of(&STROKE, 6),
        Prop::of(&STROKE, 7),
        Prop::of(&STROKE, 8),
        Prop::of(&STROKE, 9),
    ];
    /// How far into its dashes a stroke starts.
    pub const STROKE_DASH_OFFSET: Prop = Prop::of(&STROKE, 10);
    /// A stroke's taper and wave ([D124]): `taper-start-length`,
    /// `taper-end-length`, `taper-start-width`, `taper-end-width`,
    /// `taper-start-ease`, `taper-end-ease`, `wave-amount`, `wavelength` and
    /// `wave-phase`, in that order.
    ///
    /// [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md
    pub const STROKE_TAPER: [Prop; 9] = [
        Prop::of(&STROKE, 11),
        Prop::of(&STROKE, 12),
        Prop::of(&STROKE, 13),
        Prop::of(&STROKE, 14),
        Prop::of(&STROKE, 15),
        Prop::of(&STROKE, 16),
        Prop::of(&STROKE, 17),
        Prop::of(&STROKE, 18),
        Prop::of(&STROKE, 19),
    ];
    /// A gradient fill's opacity.
    pub const GRADIENT_FILL_OPACITY: Prop = Prop::of(&GRADIENT_FILL, 0);
    /// Where a gradient fill's offset 0 lies.
    pub const GRADIENT_FILL_START: Prop = Prop::of(&GRADIENT_FILL, 1);
    /// Where a gradient fill's offset 1 lies.
    pub const GRADIENT_FILL_END: Prop = Prop::of(&GRADIENT_FILL, 2);
    /// How far out a radial gradient fill's focus lies.
    pub const GRADIENT_FILL_HIGHLIGHT: Prop = Prop::of(&GRADIENT_FILL, 3);
    /// Which way a radial gradient fill's focus lies.
    pub const GRADIENT_FILL_HIGHLIGHT_ANGLE: Prop = Prop::of(&GRADIENT_FILL, 4);
    /// A gradient stroke's opacity.
    pub const GRADIENT_STROKE_OPACITY: Prop = Prop::of(&GRADIENT_STROKE, 0);
    /// Where a gradient stroke's offset 0 lies.
    pub const GRADIENT_STROKE_START: Prop = Prop::of(&GRADIENT_STROKE, 1);
    /// Where a gradient stroke's offset 1 lies.
    pub const GRADIENT_STROKE_END: Prop = Prop::of(&GRADIENT_STROKE, 2);
    /// How far out a radial gradient stroke's focus lies.
    pub const GRADIENT_STROKE_HIGHLIGHT: Prop = Prop::of(&GRADIENT_STROKE, 3);
    /// Which way a radial gradient stroke's focus lies.
    pub const GRADIENT_STROKE_HIGHLIGHT_ANGLE: Prop = Prop::of(&GRADIENT_STROKE, 4);
    /// A gradient stroke's width.
    pub const GRADIENT_STROKE_WIDTH: Prop = Prop::of(&GRADIENT_STROKE, 5);
    /// How far a gradient stroke's miter joins reach.
    pub const GRADIENT_STROKE_MITER: Prop = Prop::of(&GRADIENT_STROKE, 6);
    /// A gradient stroke's dash and gap lengths, in the order of
    /// [`STROKE_DASHES`].
    pub const GRADIENT_STROKE_DASHES: [Prop; 6] = [
        Prop::of(&GRADIENT_STROKE, 7),
        Prop::of(&GRADIENT_STROKE, 8),
        Prop::of(&GRADIENT_STROKE, 9),
        Prop::of(&GRADIENT_STROKE, 10),
        Prop::of(&GRADIENT_STROKE, 11),
        Prop::of(&GRADIENT_STROKE, 12),
    ];
    /// How far into its dashes a gradient stroke starts.
    pub const GRADIENT_STROKE_DASH_OFFSET: Prop = Prop::of(&GRADIENT_STROKE, 13);
    /// A gradient stroke's taper and wave, as [`STROKE_TAPER`] lists them.
    pub const GRADIENT_STROKE_TAPER: [Prop; 9] = [
        Prop::of(&GRADIENT_STROKE, 14),
        Prop::of(&GRADIENT_STROKE, 15),
        Prop::of(&GRADIENT_STROKE, 16),
        Prop::of(&GRADIENT_STROKE, 17),
        Prop::of(&GRADIENT_STROKE, 18),
        Prop::of(&GRADIENT_STROKE, 19),
        Prop::of(&GRADIENT_STROKE, 20),
        Prop::of(&GRADIENT_STROKE, 21),
        Prop::of(&GRADIENT_STROKE, 22),
    ];
    /// A gradient stop's colour.
    pub const STOP_COLOR: Prop = Prop::of(&STOP, 0);
    /// Where a gradient stop lies.
    pub const STOP_OFFSET: Prop = Prop::of(&STOP, 1);
    /// A gradient stop's opacity.
    pub const STOP_OPACITY: Prop = Prop::of(&STOP, 2);
    /// Where a trim's stretch ends.
    pub const TRIM_END: Prop = Prop::of(&TRIM, 0);
    /// Where a trim's stretch starts.
    pub const TRIM_START: Prop = Prop::of(&TRIM, 1);
    /// How far a trim's stretch is shifted, in degrees.
    pub const TRIM_OFFSET: Prop = Prop::of(&TRIM, 2);
    /// How far round corners cut back each side of a corner.
    pub const ROUND_CORNERS_RADIUS: Prop = Prop::of(&ROUND_CORNERS, 0);
    /// How many copies a repeater draws.
    pub const REPEATER_COPIES: Prop = Prop::of(&REPEATER, 0);
    /// How many steps of its transform a repeater's copies start along.
    pub const REPEATER_OFFSET: Prop = Prop::of(&REPEATER, 1);
    /// How far each of a repeater's copies moves from the one before.
    pub const REPEATER_POSITION: Prop = Prop::of(&REPEATER, 2);
    /// The point a repeater's copies turn and scale about.
    pub const REPEATER_ANCHOR: Prop = Prop::of(&REPEATER, 3);
    /// The size factor of each of a repeater's copies over the one before.
    pub const REPEATER_SCALE: Prop = Prop::of(&REPEATER, 4);
    /// The turn of each of a repeater's copies over the one before.
    pub const REPEATER_ROTATE: Prop = Prop::of(&REPEATER, 5);
    /// The opacity of a repeater's first copy.
    pub const REPEATER_START_OPACITY: Prop = Prop::of(&REPEATER, 6);
    /// The opacity a repeater's copies fade towards.
    pub const REPEATER_END_OPACITY: Prop = Prop::of(&REPEATER, 7);
    /// How many frames each of a repeater's copies waits after the one
    /// before it in its order.
    pub const REPEATER_STAGGER: Prop = Prop::of(&REPEATER, 8);
    /// Which shuffle a staggered repeater's `random` order takes.
    pub const REPEATER_SEED: Prop = Prop::of(&REPEATER, 9);
    /// How far an expansion moves outlines out, in px.
    pub const EXPAND_AMOUNT: Prop = Prop::of(&EXPAND, 0);
    /// How far an expansion's miter joins may reach, in amounts.
    pub const EXPAND_MITER: Prop = Prop::of(&EXPAND, 1);
    /// How many expanded outlines an expansion makes of each.
    pub const EXPAND_COPIES: Prop = Prop::of(&EXPAND, 2);
    /// How many amounts an expansion's copies move further out.
    pub const EXPAND_COPY_OFFSET: Prop = Prop::of(&EXPAND, 3);
    /// How far a zigzag's ridges move off the outline, in px.
    pub const ZIGZAG_SIZE: Prop = Prop::of(&ZIGZAG, 0);
    /// How many ridges a zigzag places along each segment.
    pub const ZIGZAG_RIDGES: Prop = Prop::of(&ZIGZAG, 1);
    /// How much of their way to the middle a bloat moves an outline's points.
    pub const BLOAT_AMOUNT: Prop = Prop::of(&BLOAT, 0);
    /// How far a twist turns points per 100 px from its centre, in degrees.
    pub const TWIST_ANGLE: Prop = Prop::of(&TWIST, 0);
    /// Where a twist is centred.
    pub const TWIST_CENTER: Prop = Prop::of(&TWIST, 1);
    /// How far a wiggle-paths modifier displaces vertices, in px.
    pub const WIGGLE_PATHS_SIZE: Prop = Prop::of(&WIGGLE_PATHS, 0);
    /// How many subdivisions a wiggle-paths modifier places per segment.
    pub const WIGGLE_PATHS_DETAIL: Prop = Prop::of(&WIGGLE_PATHS, 1);
    /// How many wiggles per second a wiggle-paths modifier runs.
    pub const WIGGLE_PATHS_WIGGLES: Prop = Prop::of(&WIGGLE_PATHS, 2);
    /// How closely neighbouring vertices move together, 0 to 1.
    pub const WIGGLE_PATHS_CORRELATION: Prop = Prop::of(&WIGGLE_PATHS, 3);
    /// Temporal phase of a wiggle-paths modifier, in degrees.
    pub const WIGGLE_PATHS_TEMPORAL_PHASE: Prop = Prop::of(&WIGGLE_PATHS, 4);
    /// Spatial phase of a wiggle-paths modifier, in degrees.
    pub const WIGGLE_PATHS_SPATIAL_PHASE: Prop = Prop::of(&WIGGLE_PATHS, 5);
    /// Random seed of a wiggle-paths modifier.
    pub const WIGGLE_PATHS_SEED: Prop = Prop::of(&WIGGLE_PATHS, 6);
    /// The fill effect's colour.
    pub const FILL_EFFECT_COLOR: Prop = Prop::of(&FILL_EFFECT, 0);
    /// The fill effect's opacity.
    pub const FILL_EFFECT_OPACITY: Prop = Prop::of(&FILL_EFFECT, 1);
    /// How far an animator moves each part.
    pub const ANIMATOR_POSITION: Prop = Prop::of(&ANIMATOR, 0);
    /// How far an animator moves each part's anchor.
    pub const ANIMATOR_ANCHOR: Prop = Prop::of(&ANIMATOR, 1);
    /// The size factor an animator grows each part to.
    pub const ANIMATOR_SCALE: Prop = Prop::of(&ANIMATOR, 2);
    /// How far an animator turns each part.
    pub const ANIMATOR_ROTATE: Prop = Prop::of(&ANIMATOR, 3);
    /// How far an animator slants each part.
    pub const ANIMATOR_SKEW: Prop = Prop::of(&ANIMATOR, 4);
    /// The direction an animator slants each part along.
    pub const ANIMATOR_SKEW_AXIS: Prop = Prop::of(&ANIMATOR, 5);
    /// The opacity an animator fades each part to.
    pub const ANIMATOR_OPACITY: Prop = Prop::of(&ANIMATOR, 6);
    /// The fill colour an animator turns each part to.
    pub const ANIMATOR_FILL: Prop = Prop::of(&ANIMATOR, 7);
    /// The stroke colour an animator turns each part to.
    pub const ANIMATOR_STROKE: Prop = Prop::of(&ANIMATOR, 8);
    /// The stroke width an animator turns each part to.
    pub const ANIMATOR_STROKE_WIDTH: Prop = Prop::of(&ANIMATOR, 9);
    /// The tracking an animator adds after each part.
    pub const ANIMATOR_TRACKING: Prop = Prop::of(&ANIMATOR, 10);
    /// How much an animator blurs each part.
    pub const ANIMATOR_BLUR: Prop = Prop::of(&ANIMATOR, 11);
    /// How many frames each part of a staggered animator waits.
    pub const ANIMATOR_STAGGER: Prop = Prop::of(&ANIMATOR, 12);
    /// Which shuffle a staggered animator's `random` order takes.
    pub const ANIMATOR_SEED: Prop = Prop::of(&ANIMATOR, 13);
    /// How far an animator moves each part in depth, on a 3D layer.
    pub const ANIMATOR_Z: Prop = Prop::of(&ANIMATOR, 14);
    /// How many code points an animator moves each part's characters.
    pub const ANIMATOR_CHAR_OFFSET: Prop = Prop::of(&ANIMATOR, 15);
    /// The code point an animator turns each part's characters into.
    pub const ANIMATOR_CHAR_VALUE: Prop = Prop::of(&ANIMATOR, 16);
    /// The opacity an animator fades each part's fill to.
    pub const ANIMATOR_FILL_OPACITY: Prop = Prop::of(&ANIMATOR, 17);
    /// The opacity an animator fades each part's stroke to.
    pub const ANIMATOR_STROKE_OPACITY: Prop = Prop::of(&ANIMATOR, 18);
    /// Where on its line an animator's tracking is held still.
    pub const ANIMATOR_LINE_ANCHOR: Prop = Prop::of(&ANIMATOR, 19);
    /// Extra offset between successive lines of text, in px.
    pub const ANIMATOR_LINE_SPACING: Prop = Prop::of(&ANIMATOR, 20);
    /// Per-character pitch about each part's anchor x axis, in degrees.
    pub const ANIMATOR_ROTATE_X: Prop = Prop::of(&ANIMATOR, 21);
    /// Per-character yaw about each part's anchor y axis, in degrees.
    pub const ANIMATOR_ROTATE_Y: Prop = Prop::of(&ANIMATOR, 22);
    /// Where a range selector starts.
    pub const RANGE_START: Prop = Prop::of(&RANGE, 0);
    /// Where a range selector ends.
    pub const RANGE_END: Prop = Prop::of(&RANGE, 1);
    /// How far a range selector's range moves.
    pub const RANGE_OFFSET: Prop = Prop::of(&RANGE, 2);
    /// How strongly a range selector chooses.
    pub const RANGE_AMOUNT: Prop = Prop::of(&RANGE, 3);
    /// How smooth a square range selector's edges are.
    pub const RANGE_SMOOTH: Prop = Prop::of(&RANGE, 4);
    /// How a range selector's choice eases near fully chosen.
    pub const RANGE_EASE_HIGH: Prop = Prop::of(&RANGE, 5);
    /// How a range selector's choice eases near not chosen.
    pub const RANGE_EASE_LOW: Prop = Prop::of(&RANGE, 6);
    /// Which shuffle a range selector's `random` order takes.
    pub const RANGE_SEED: Prop = Prop::of(&RANGE, 7);
    /// The most a wiggly selector chooses a part.
    pub const WIGGLY_MAX: Prop = Prop::of(&WIGGLY, 0);
    /// The least a wiggly selector chooses a part.
    pub const WIGGLY_MIN: Prop = Prop::of(&WIGGLY, 1);
    /// How many times a second a wiggly selector's choice wanders.
    pub const WIGGLY_WIGGLES: Prop = Prop::of(&WIGGLY, 2);
    /// How alike neighbouring parts of a wiggly selector wander.
    pub const WIGGLY_CORRELATION: Prop = Prop::of(&WIGGLY, 3);
    /// How far along its wandering a wiggly selector starts, in degrees.
    pub const WIGGLY_TIME_PHASE: Prop = Prop::of(&WIGGLY, 4);
    /// How far a wiggly selector's wandering moves across its parts.
    pub const WIGGLY_SPACE_PHASE: Prop = Prop::of(&WIGGLY, 5);
    /// Which wandering a wiggly selector takes.
    pub const WIGGLY_SEED: Prop = Prop::of(&WIGGLY, 6);
    /// How strongly one part of a `parts` selector is chosen.
    pub const PART_AMOUNT: Prop = Prop::of(&PART, 0);
    /// A mask's outline.
    pub const MASK_PATH: Prop = Prop::of(&MASK, 0);
    /// How far a mask's edge fades.
    pub const MASK_FEATHER: Prop = Prop::of(&MASK, 1);
    /// How much a mask covers.
    pub const MASK_OPACITY: Prop = Prop::of(&MASK, 2);
    /// How far a mask's edge moves out.
    pub const MASK_EXPAND: Prop = Prop::of(&MASK, 3);
    /// An overlay's colour.
    pub const OVERLAY_COLOR: Prop = Prop::of(&OVERLAY, 0);
    /// How much of its colour an overlay lays.
    pub const OVERLAY_OPACITY: Prop = Prop::of(&OVERLAY, 1);
    /// A shadow's colour.
    pub const SHADOW_COLOR: Prop = Prop::of(&SHADOW, 0);
    /// A shadow's opacity.
    pub const SHADOW_OPACITY: Prop = Prop::of(&SHADOW, 1);
    /// Where a shadow falls, in degrees clockwise from up.
    pub const SHADOW_DIRECTION: Prop = Prop::of(&SHADOW, 2);
    /// How far a shadow falls, in px where its layer lands.
    pub const SHADOW_DISTANCE: Prop = Prop::of(&SHADOW, 3);
    /// How far a shadow's edge blurs, in px where its layer lands.
    pub const SHADOW_SIZE: Prop = Prop::of(&SHADOW, 4);
    /// How much of its size grows a shadow's outline before it blurs.
    pub const SHADOW_SPREAD: Prop = Prop::of(&SHADOW, 5);
    /// How much a shadow's opacity jitters.
    pub const SHADOW_NOISE: Prop = Prop::of(&SHADOW, 6);
    /// How wide an outline is, in px where its layer lands.
    pub const OUTLINE_SIZE: Prop = Prop::of(&OUTLINE, 0);
    /// An outline's colour.
    pub const OUTLINE_COLOR: Prop = Prop::of(&OUTLINE, 1);
    /// An outline's opacity.
    pub const OUTLINE_OPACITY: Prop = Prop::of(&OUTLINE, 2);
    /// An inset shadow's colour.
    pub const INSET_SHADOW_COLOR: Prop = Prop::of(&INSET_SHADOW, 0);
    /// An inset shadow's opacity.
    pub const INSET_SHADOW_OPACITY: Prop = Prop::of(&INSET_SHADOW, 1);
    /// Where an inset shadow falls, in degrees clockwise from up.
    pub const INSET_SHADOW_DIRECTION: Prop = Prop::of(&INSET_SHADOW, 2);
    /// How far an inset shadow falls, in px where its layer lands.
    pub const INSET_SHADOW_DISTANCE: Prop = Prop::of(&INSET_SHADOW, 3);
    /// How far an inset shadow's edge blurs, in px where its layer lands.
    pub const INSET_SHADOW_SIZE: Prop = Prop::of(&INSET_SHADOW, 4);
    /// How much of its size grows an inset shadow's outline before it blurs.
    pub const INSET_SHADOW_CHOKE: Prop = Prop::of(&INSET_SHADOW, 5);
    /// How much an inset shadow's opacity jitters.
    pub const INSET_SHADOW_NOISE: Prop = Prop::of(&INSET_SHADOW, 6);
    /// How far an inner glow reaches, in px where its layer lands.
    pub const INNER_GLOW_SIZE: Prop = Prop::of(&INNER_GLOW, 0);
    /// An inner glow's colour.
    pub const INNER_GLOW_COLOR: Prop = Prop::of(&INNER_GLOW, 1);
    /// An inner glow's opacity.
    pub const INNER_GLOW_OPACITY: Prop = Prop::of(&INNER_GLOW, 2);
    /// How much of its size an inner glow holds at full strength.
    pub const INNER_GLOW_CHOKE: Prop = Prop::of(&INNER_GLOW, 3);
    /// How much an inner glow's opacity jitters.
    pub const INNER_GLOW_NOISE: Prop = Prop::of(&INNER_GLOW, 4);
    /// How far an outer glow reaches, in px where its layer lands.
    pub const OUTER_GLOW_SIZE: Prop = Prop::of(&OUTER_GLOW, 0);
    /// An outer glow's colour.
    pub const OUTER_GLOW_COLOR: Prop = Prop::of(&OUTER_GLOW, 1);
    /// An outer glow's opacity.
    pub const OUTER_GLOW_OPACITY: Prop = Prop::of(&OUTER_GLOW, 2);
    /// How much of its size grows an outer glow's outline before it blurs.
    pub const OUTER_GLOW_SPREAD: Prop = Prop::of(&OUTER_GLOW, 3);
    /// How much an outer glow's opacity jitters.
    pub const OUTER_GLOW_NOISE: Prop = Prop::of(&OUTER_GLOW, 4);
    /// Share of an outer glow's blurred edge that already lays at full strength.
    pub const OUTER_GLOW_RANGE: Prop = Prop::of(&OUTER_GLOW, 5);
    /// Width of a bevel finish's slope, in px where its layer lands.
    pub const BEVEL_EMBOSS_SIZE: Prop = Prop::of(&BEVEL_EMBOSS, 0);
    /// Steepness of a bevel finish's slope.
    pub const BEVEL_EMBOSS_DEPTH: Prop = Prop::of(&BEVEL_EMBOSS, 1);
    /// Soften radius of a bevel finish, in px.
    pub const BEVEL_EMBOSS_SOFTEN: Prop = Prop::of(&BEVEL_EMBOSS, 2);
    /// Light azimuth of a bevel finish, in degrees.
    pub const BEVEL_EMBOSS_ANGLE: Prop = Prop::of(&BEVEL_EMBOSS, 3);
    /// Light elevation of a bevel finish, in degrees.
    pub const BEVEL_EMBOSS_ALTITUDE: Prop = Prop::of(&BEVEL_EMBOSS, 4);
    /// Highlight colour of a bevel finish.
    pub const BEVEL_EMBOSS_HIGHLIGHT_COLOR: Prop = Prop::of(&BEVEL_EMBOSS, 5);
    /// Highlight opacity of a bevel finish.
    pub const BEVEL_EMBOSS_HIGHLIGHT_OPACITY: Prop = Prop::of(&BEVEL_EMBOSS, 6);
    /// Shadow colour of a bevel finish.
    pub const BEVEL_EMBOSS_SHADOW_COLOR: Prop = Prop::of(&BEVEL_EMBOSS, 7);
    /// Shadow opacity of a bevel finish.
    pub const BEVEL_EMBOSS_SHADOW_OPACITY: Prop = Prop::of(&BEVEL_EMBOSS, 8);
    /// How much of a gradient overlay lays on its layer.
    pub const GRADIENT_OVERLAY_OPACITY: Prop = Prop::of(&GRADIENT_OVERLAY, 0);
    /// Direction of a gradient overlay, in degrees.
    pub const GRADIENT_OVERLAY_ANGLE: Prop = Prop::of(&GRADIENT_OVERLAY, 1);
    /// Scale of a gradient overlay relative to the layer's landed bounds.
    pub const GRADIENT_OVERLAY_SCALE: Prop = Prop::of(&GRADIENT_OVERLAY, 2);
    /// Centre shift of a gradient overlay as a fraction of the layer's landed bounds.
    pub const GRADIENT_OVERLAY_OFFSET: Prop = Prop::of(&GRADIENT_OVERLAY, 3);
}

#[cfg(test)]
#[path = "../tests/unit/item.rs"]
mod tests;
