//! The mapping tables: for each project group the scene draws, the item kind
//! it becomes and a row per property, saying where the property goes, how its
//! value converts and what it is when the project leaves it out. Adding a
//! supported property is adding a row; a test checks every row's target
//! against the scene format's registries.

use nakkash_format::item::{ANIMATORS, EFFECTS, FINISH, ItemKind, MASKS, SELECTORS, SHAPES};

use super::keys::Convert;
use crate::layered::{own_camera, own_gradient, own_merge, own_offset, own_text};

/// Where a property goes.
#[derive(Debug, Clone, Copy)]
pub(super) enum To {
    /// A property of the item, or one component of it, by its scene name.
    Prop(&'static str),
    /// A 3D vector as two properties: its first two numbers to the point
    /// property named first, through the row's conversion, and its third
    /// to the number property named second, its depth ([`Convert::Depth`]).
    /// A point that moves along a path moves along it in space.
    Split(&'static str, &'static str),
    /// A setting of the item: the project's code for each choice.
    Setting(&'static str, &'static [(i64, &'static str)]),
    /// Several settings of the item from one property: for each of the
    /// project's codes, the choice it makes of each setting. A setting a
    /// code leaves out keeps its default.
    Settings(&'static [Choices]),
    /// The layer the kind's input key names, from a layer parameter.
    Input,
    /// The mask the kind's outline key names, from a path parameter.
    Outline,
    /// The five curves of a curves effect, from the data the project keeps
    /// for them (`aRbp`).
    Curves,
    /// The cycle of a colour cycle effect, its four curves, from the data
    /// the project keeps for its output cycle.
    Cycle,
    /// The five sets of levels of a levels effect, from the data the
    /// project keeps for them in its histogram parameter.
    Levels,
    /// One individual channel control of a levels effect: the channel name
    /// (`"red"`, `"green"`, `"blue"`, or `"alpha"`) and its level property,
    /// written onto that channel's step before the RGB levels item.
    ChannelLevel(&'static str, &'static str),
    /// The master hue, saturation and lightness of a hue/saturation
    /// effect, from the data the project keeps for its channel ranges.
    HueSaturation,
    /// The stops of a gradient paint, from the colour and alpha stops the
    /// project keeps for its gradient: the paint's items.
    Stops,
    /// Nowhere: it changes nothing a frame shows, for this reason.
    Ignore(&'static str),
    /// Nowhere, which is right only at its default; any other value is
    /// reported as unsupported, for this reason.
    OnlyDefault(&'static str),
    /// Nowhere, which is right at its default, and at any value while the
    /// item's property named second holds 0 all the time or is left out:
    /// it only says how that property applies. Otherwise it is reported as
    /// unsupported, for the reason given first.
    OnlyDefaultWith(&'static str, &'static str),
    /// Nowhere, which is right only while the project's menu holds the code
    /// given, whether it stores it or leaves the menu at its default; any
    /// other code is reported as unsupported, for this reason. It names the
    /// one choice of a menu the item draws, where the menu's default is
    /// another.
    OnlyAt(i64, &'static str),
    /// Nowhere, and the item is drawn only while the project's menu holds
    /// the code given, stored or left at its default: at any other code the
    /// item draws something else, so it is left out whole and reported as
    /// unsupported, for this reason.
    #[allow(dead_code)]
    DrawnOnlyAt(i64, &'static str),
}

/// Why a hue/saturation effect's master sliders are not read: they show
/// the channel the panel picks, and the effect draws with the data of its
/// channel ranges ([`To::HueSaturation`]).
const MASTER_SLIDER: &str = "a slider showing what the channel ranges data holds";

/// One code of a [`To::Settings`] row and the choice it makes of each
/// setting, by name.
pub(super) type Choices = (i64, &'static [(&'static str, &'static str)]);

impl To {
    /// The settings and choices `code` makes, for a row that sets
    /// settings: `None` for any other row. `Err` names the setting it is
    /// reported by when the scene has no choice for the code.
    pub(super) fn chosen(
        &self,
        code: Option<i64>,
    ) -> Option<Result<Vec<(&'static str, &'static str)>, &'static str>> {
        match *self {
            To::Setting(setting, choices) => Some(
                choices
                    .iter()
                    .find(|(c, _)| Some(*c) == code)
                    .map(|(_, choice)| vec![(setting, *choice)])
                    .ok_or(setting),
            ),
            To::Settings(codes) => Some(
                codes
                    .iter()
                    .find(|(c, _)| Some(*c) == code)
                    .map(|(_, choices)| choices.to_vec())
                    .ok_or(
                        codes
                            .first()
                            .and_then(|(_, c)| c.first())
                            .map_or("setting", |c| c.0),
                    ),
            ),
            _ => None,
        }
    }
}

/// What a property is when the project leaves it out, in the project's units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Missing {
    /// Nothing to write: the scene's own rest is the same, or an item applies
    /// only what it lists (an animator).
    Absent,
    /// A number.
    Number(f64),
    /// A vector.
    Vector([f64; 2]),
    /// A colour, `[r, g, b, a]`.
    Color([f64; 4]),
    /// The centre of the layer's composition.
    CompCentre,
    /// A camera's zoom: a 50 mm lens on 36 mm film over the composition's
    /// width ([`nakkash_format::property::default_zoom`]).
    CameraZoom,
    /// A camera's position: the composition's centre, as far in front of
    /// it as the default zoom ([`Missing::CameraZoom`]), so it sees the
    /// plane at depth 0 at 100 %.
    CameraPosition,
    /// Where a layer's anchor point rests: the middle of its source, the
    /// top-left corner of a null's, or the origin for a layer without one.
    SourceCentre,
    /// The default the project's effect definition gives.
    Parameter,
}

/// One property of a group.
#[derive(Debug, Clone, Copy)]
pub(super) struct Row {
    /// The property's match name.
    pub match_name: &'static str,
    /// Where it goes.
    pub to: To,
    /// How its value converts.
    pub convert: Convert,
    /// Its default.
    pub default: Missing,
}

/// A shorthand for a row.
pub(super) const fn row(
    match_name: &'static str,
    to: To,
    convert: Convert,
    default: Missing,
) -> Row {
    Row {
        match_name,
        to,
        convert,
        default,
    }
}

/// What a child group of an item holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The item's own items: a shape group's shapes, an animator's selectors.
    Items,
    /// More of the item's own properties.
    Rows,
}

/// One project group that becomes a scene item.
#[derive(Debug)]
pub(super) struct Kind {
    /// The group's match name.
    pub match_name: &'static str,
    /// The scene kind it becomes.
    pub item: &'static str,
    /// The scene table that kind is in.
    pub table: &'static [ItemKind],
    /// Its properties, wherever they sit among its parts.
    pub rows: &'static [Row],
    /// Its child groups by match name, and what each holds.
    pub parts: &'static [(&'static str, Part)],
    /// A checkbox that picks other rows when it is off.
    pub switch: Option<Switch>,
}

/// A property of a kind that changes where other properties go, such as a
/// transform's uniform scale or a range selector's units.
#[derive(Debug)]
pub(super) struct Switch {
    /// The property's match name.
    pub match_name: &'static str,
    /// The code it holds where the project leaves it out.
    pub missing: f64,
    /// Whether a code picks the kind's own rows; any other picks `off_rows`.
    pub on: fn(f64) -> bool,
    /// The kind's rows when it is off.
    pub off_rows: &'static [Row],
}

/// A checkbox, on unless it is 0.
fn checked(code: f64) -> bool {
    code != 0.0
}

impl Kind {
    /// The scene kind.
    pub(super) fn scene_kind(&self) -> &'static ItemKind {
        self.table
            .iter()
            .find(|kind| kind.name == self.item)
            .expect("a mapping table names a scene kind")
    }

    /// Its rows for a group whose properties are `properties`: the ones its
    /// switch picks, if it has one.
    ///
    /// `held` gives the number an expression holds a property at, which
    /// takes the place of its own value.
    pub(super) fn rows_for(
        &self,
        properties: &[&crate::model::Property],
        held: impl Fn(&crate::model::Property) -> Option<f64>,
    ) -> &'static [Row] {
        let Some(switch) = &self.switch else {
            return self.rows;
        };
        let on = properties
            .iter()
            .find(|p| p.match_name == switch.match_name)
            .and_then(|p| {
                held(p).or(match &p.value {
                    crate::model::Stream::Static(crate::model::Value::Number(n)) => Some(*n),
                    _ => None,
                })
            })
            .map_or((switch.on)(switch.missing), switch.on);
        if on { self.rows } else { switch.off_rows }
    }

    /// What the child group `match_name` holds, if it is one of the kind's parts.
    pub(super) fn part(&self, match_name: &str) -> Option<Part> {
        self.parts
            .iter()
            .find(|(name, _)| *name == match_name)
            .map(|(_, part)| *part)
    }
}

/// What to do with a group that is not an item.
#[derive(Debug, Clone, Copy)]
pub(super) enum Policy {
    /// Its children are items or groups of the layer's own: a root vectors
    /// group, an effects parade, a text animators group.
    Through,
    /// It changes nothing a frame shows, for this reason.
    Ignore(&'static str),
    /// It is right only empty; anything in it is unsupported, for this reason.
    OnlyEmpty(&'static str),
    /// Layer styles: each style is a group that is right only switched off.
    Styles,
    /// An expression control: it draws nothing, and expressions read it, so
    /// the report keeps it with its values for live links (D44).
    Control,
    /// An effect the scene does not draw yet that draws something sparse of
    /// its own in place of what its layer draws: the original
    /// keeps none of the layer's pixels, only what the effect draws from
    /// them. The effect is unsupported, and its layer draws nothing rather
    /// than the solid the effect would have covered.
    ///
    /// Effects that fill their layer, such as gradients and noise, are not
    /// this: until the scene draws one, its solid stands closer to what it
    /// draws than nothing does. Nor are those that draw over the layer, such
    /// as a lens flare, which keep its pixels.
    InPlace,
}

/// A mask path, in the mask space until the import knows the layer's.
const MASK_PATH: Convert = Convert::PathIn([1.0, 1.0]);

/// The scene's mask modes by the project's (`PF_MaskMode`).
pub(super) const MASK_MODES: &[(u32, &str)] = &[
    (0, "none"),
    (1, "add"),
    (2, "subtract"),
    (3, "intersect"),
    (4, "lighten"),
    (5, "darken"),
    (6, "difference"),
];

const LINE_CAPS: &[(i64, &str)] = &[(1, "butt"), (2, "round"), (3, "square")];
const LINE_JOINS: &[(i64, &str)] = &[(1, "miter"), (2, "round"), (3, "bevel")];
const ZIGZAG_POINTS: &[(i64, &str)] = &[(1, "corner"), (2, "smooth")];
const FILL_RULES: &[(i64, &str)] = &[(1, "nonzero"), (2, "evenodd")];
const GRADIENT_TYPES: &[(i64, &str)] = &[(1, "linear"), (2, "radial")];
const OFFSET_LOOPS: &[(i64, &str)] = &[(1, "keep"), (2, "cut")];
const MERGE_STARTS: &[(i64, &str)] = &[(1, "sweep"), (2, "foot")];
const PAST_ENDS: &[(i64, &str)] = &[(1, "hold"), (2, "repeat"), (3, "mirror")];

/// The properties that hold one frame of their layer's composition, in
/// seconds, by the scene kind they belong to: what an effect works out over
/// a frame, such as the stretch of path CC Particle Systems II draws a line
/// particle along.
pub(super) const FRAME_TIMES: &[(&str, &str)] = &[("particles", "streak")];

/// The group of a stroke's dashes, whose properties are the stroke's own.
pub(super) const DASHES: &str = "ADBE Vector Stroke Dashes";

/// A stroke's dash and gap lengths, in the order the scene lays them in, by
/// match name and scene name. The project keeps only the lengths it was
/// given, in this order; an odd count repeats, as the dashes of SVG do.
pub(super) const DASH_LENGTHS: [(&str, &str); 6] = [
    ("ADBE Vector Stroke Dash 1", "dash"),
    ("ADBE Vector Stroke Gap 1", "gap"),
    ("ADBE Vector Stroke Dash 2", "dash-2"),
    ("ADBE Vector Stroke Gap 2", "gap-2"),
    ("ADBE Vector Stroke Dash 3", "dash-3"),
    ("ADBE Vector Stroke Gap 3", "gap-3"),
];

/// The rows of a stroke's dashes: its lengths, then its offset.
const DASH_ROWS: [Row; 7] = [
    row(
        DASH_LENGTHS[0].0,
        To::Prop(DASH_LENGTHS[0].1),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        DASH_LENGTHS[1].0,
        To::Prop(DASH_LENGTHS[1].1),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        DASH_LENGTHS[2].0,
        To::Prop(DASH_LENGTHS[2].1),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        DASH_LENGTHS[3].0,
        To::Prop(DASH_LENGTHS[3].1),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        DASH_LENGTHS[4].0,
        To::Prop(DASH_LENGTHS[4].1),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        DASH_LENGTHS[5].0,
        To::Prop(DASH_LENGTHS[5].1),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE Vector Stroke Offset",
        To::Prop("dash-offset"),
        Convert::Number,
        Missing::Absent,
    ),
];
/// The group of a stroke's taper, whose properties are the stroke's own
/// ([D124]).
///
/// [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md
pub(super) const TAPER: &str = "ADBE Vector Stroke Taper";

/// The group of a stroke's wave, whose properties are the stroke's own.
pub(super) const WAVE: &str = "ADBE Vector Stroke Wave";

/// What a stroke's taper lengths count: 1, the default, is percent of each
/// line's length, 2 is px, in the order of the original's menu.
const TAPER_LENGTH_UNITS: &str = "ADBE Vector Taper Length Units";
const LENGTH_UNITS: &[(i64, &str)] = &[(1, "share"), (2, "px")];
/// What a stroke's wavelength counts: 1, the default, is px, 2 cycles.
const WAVE_UNITS: &[(i64, &str)] = &[(1, "px"), (2, "cycles")];

/// The rows of a stroke's taper and wave, its two lengths converted by
/// `lengths`: from percent to shares, or as px.
const fn taper_rows(lengths: Convert) -> [Row; 11] {
    [
        row(
            TAPER_LENGTH_UNITS,
            To::Setting("taper-units", LENGTH_UNITS),
            Number,
            Absent,
        ),
        row(
            "ADBE Vector Taper Start Length",
            To::Prop("taper-start-length"),
            lengths,
            Absent,
        ),
        row(
            "ADBE Vector Taper End Length",
            To::Prop("taper-end-length"),
            lengths,
            Absent,
        ),
        row(
            "ADBE Vector Taper Start Width",
            To::Prop("taper-start-width"),
            Percent,
            Absent,
        ),
        row(
            "ADBE Vector Taper End Width",
            To::Prop("taper-end-width"),
            Percent,
            Absent,
        ),
        row(
            "ADBE Vector Taper Start Ease",
            To::Prop("taper-start-ease"),
            Percent,
            Absent,
        ),
        row(
            "ADBE Vector Taper End Ease",
            To::Prop("taper-end-ease"),
            Percent,
            Absent,
        ),
        row(
            "ADBE Vector Taper Wave Amount",
            To::Prop("wave-amount"),
            Percent,
            Absent,
        ),
        row(
            "ADBE Vector Taper Wave Units",
            To::Setting("wave-units", WAVE_UNITS),
            Number,
            Absent,
        ),
        row(
            "ADBE Vector Taper Wavelength",
            To::Prop("wavelength"),
            Number,
            Absent,
        ),
        row(
            "ADBE Vector Taper Wave Phase",
            To::Prop("wave-phase"),
            Number,
            Absent,
        ),
    ]
}

/// `a`'s rows then `b`'s, as one table of `N`, their two counts together.
const fn joined<const A: usize, const B: usize, const N: usize>(
    a: [Row; A],
    b: [Row; B],
) -> [Row; N] {
    assert!(A + B == N && A > 0, "a joined table holds both tables");
    let mut out = [a[0]; N];
    let mut i = 0;
    while i < N {
        out[i] = if i < A { a[i] } else { b[i - A] };
        i += 1;
    }
    out
}

/// The rows of a stroke that are not its taper's.
const STROKE_OWN: [Row; 15] = [
    row(
        "ADBE Vector Stroke Color",
        To::Prop("color"),
        Color,
        Missing::Color([1.0, 1.0, 1.0, 1.0]),
    ),
    row(
        "ADBE Vector Stroke Opacity",
        To::Prop("opacity"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Vector Stroke Width",
        To::Prop("width"),
        Number,
        Missing::Number(2.0),
    ),
    row(
        "ADBE Vector Stroke Line Cap",
        To::Setting("cap", LINE_CAPS),
        Number,
        Absent,
    ),
    row(
        "ADBE Vector Stroke Line Join",
        To::Setting("join", LINE_JOINS),
        Number,
        Absent,
    ),
    row(
        "ADBE Vector Stroke Miter Limit",
        To::Prop("miter"),
        Number,
        Missing::Number(4.0),
    ),
    row(
        "ADBE Vector Blend Mode",
        To::OnlyDefault("blend mode"),
        Number,
        Missing::Number(1.0),
    ),
    row(
        "ADBE Vector Composite Order",
        To::Setting("composite", COMPOSITES),
        Number,
        Absent,
    ),
    DASH_ROWS[0],
    DASH_ROWS[1],
    DASH_ROWS[2],
    DASH_ROWS[3],
    DASH_ROWS[4],
    DASH_ROWS[5],
    DASH_ROWS[6],
];

/// The rows of a stroke whose taper lengths are in percent, as the project
/// keeps them by default.
const STROKE_IN_SHARES: [Row; 26] = joined(STROKE_OWN, taper_rows(Convert::Percent));

/// The rows of a stroke whose taper lengths are in px.
const STROKE_IN_PX: [Row; 26] = joined(STROKE_OWN, taper_rows(Convert::Number));

/// The rows of a gradient stroke that are not its taper's.
const GRADIENT_STROKE_OWN: [Row; 20] = [
    row(
        "ADBE Vector Grad Type",
        To::Setting("type", GRADIENT_TYPES),
        Number,
        Absent,
    ),
    row(
        "ADBE Vector Grad Start Pt",
        To::Prop("start"),
        Point,
        Absent,
    ),
    row("ADBE Vector Grad End Pt", To::Prop("end"), Point, Absent),
    row(
        "ADBE Vector Grad HiLite Length",
        To::Prop("highlight"),
        Percent,
        Absent,
    ),
    row(
        "ADBE Vector Grad HiLite Angle",
        To::Prop("highlight-angle"),
        Number,
        Absent,
    ),
    row("ADBE Vector Grad Colors", To::Stops, Number, Absent),
    row(
        "ADBE Vector Stroke Opacity",
        To::Prop("opacity"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Vector Stroke Width",
        To::Prop("width"),
        Number,
        Missing::Number(2.0),
    ),
    row(
        "ADBE Vector Stroke Line Cap",
        To::Setting("cap", LINE_CAPS),
        Number,
        Absent,
    ),
    row(
        "ADBE Vector Stroke Line Join",
        To::Setting("join", LINE_JOINS),
        Number,
        Absent,
    ),
    row(
        "ADBE Vector Stroke Miter Limit",
        To::Prop("miter"),
        Number,
        Missing::Number(4.0),
    ),
    row(
        "ADBE Vector Blend Mode",
        To::OnlyDefault("blend mode"),
        Number,
        Missing::Number(1.0),
    ),
    row(
        "ADBE Vector Composite Order",
        To::Setting("composite", COMPOSITES),
        Number,
        Absent,
    ),
    DASH_ROWS[0],
    DASH_ROWS[1],
    DASH_ROWS[2],
    DASH_ROWS[3],
    DASH_ROWS[4],
    DASH_ROWS[5],
    DASH_ROWS[6],
];

/// The rows of a gradient stroke whose taper lengths are in percent, as the project
/// keeps them by default.
const GRADIENT_STROKE_IN_SHARES: [Row; 31] =
    joined(GRADIENT_STROKE_OWN, taper_rows(Convert::Percent));

/// The rows of a gradient stroke whose taper lengths are in px.
const GRADIENT_STROKE_IN_PX: [Row; 31] = joined(GRADIENT_STROKE_OWN, taper_rows(Convert::Number));

/// The levels of a map in a composition of nodes, by their numbers there.
const PLAIN_LEVELS: &[(i64, &str)] = &[
    (0, "red"),
    (1, "green"),
    (2, "blue"),
    (3, "alpha"),
    (4, "luminance"),
];

const STAR_TYPES: &[(i64, &str)] = &[(1, "star"), (2, "polygon")];
/// The direction a shape runs in, whose buttons stand beside the shape's name:
/// its property is stored hidden, and counts all the same.
pub(super) const SHAPE_DIRECTION: &str = "ADBE Vector Shape Direction";
const SHAPE_DIRECTIONS: &[(i64, &str)] = &[
    (1, "clockwise"),
    // The first of the two buttons, pressed.
    (2, "clockwise"),
    (3, "counterclockwise"),
];
/// The same buttons on a path, which has a way it was drawn.
const PATH_DIRECTIONS: &[(i64, &str)] = &[(1, "forward"), (2, "forward"), (3, "reversed")];
/// Trim Multiple Shapes: simultaneously cuts each outline the same way,
/// individually cuts them one after another as one line.
const TRIM_MODES: &[(i64, &str)] = &[(1, "each"), (2, "joined")];
/// Merge Paths' modes, in the editor's order.
const MERGE_MODES: &[(i64, &str)] = &[
    (1, "merge"),
    (2, "add"),
    (3, "subtract"),
    (4, "intersect"),
    (5, "exclude"),
];
const COMPOSITES: &[(i64, &str)] = &[(1, "below"), (2, "above")];
const BASED_ON: &[(i64, &str)] = &[(1, "char"), (2, "char-no-space"), (3, "word"), (4, "line")];
const MODES: &[(i64, &str)] = &[
    (1, "add"),
    (2, "subtract"),
    (3, "intersect"),
    (4, "min"),
    (5, "max"),
    (6, "difference"),
];
const COLORIZE: &[(i64, &str)] = &[(0, "adjust"), (1, "colorize")];
const EXPOSURE_SPACES: &[(i64, &str)] = &[(0, "linear"), (1, "gamma")];
// The scene's particle units per one of CC Particle Systems II's: births
// a second per unit of birth rate, px a second (and a second per second)
// per unit of velocity and gravity, drag a second per unit of resistance,
// px per unit of size and per unit of the producer's radius. Read off the
// corpus's reference frames.
const CC_RATE: f64 = 120.0;
const CC_SPEED: f64 = 800.0;
const CC_GRAVITY: f64 = 250.0;
const CC_RESISTANCE: f64 = 0.138;
const CC_SIZE: f64 = 100.0;
const CC_RADIUS: f64 = 10.0;
// Legacy Gaussian Blur (`ADBE Gaussian Blur`) blurs at ~0.4 px sigma per
// unit of blurriness versus 0.3 px for `ADBE Gaussian Blur 2` and
// `ADBE Fast Blur` (`SIGMA_PER_BLURRINESS = 0.3`).
const LEGACY_GAUSSIAN_BLUR: f64 = 4.0 / 3.0;
const CC_ANIMATIONS: &[(i64, &str)] = &[
    (1, "explosive"),
    (2, "explosive"),
    (3, "twirl"),
    (4, "twirly"),
    (5, "vortex"),
    (6, "fire"),
    (8, "direction"),
    (9, "direction"),
    (11, "jet-sideways"),
];
const CC_SHAPES: &[(i64, &str)] = &[
    (1, "line"),
    (2, "star"),
    (4, "disc"),
    (5, "faded"),
    (6, "faded"),
    (7, "bubble"),
    (9, "motion-polygon"),
    (10, "tri-polygon"),
    (11, "quad-polygon"),
    (12, "cube"),
    (13, "tri-polygon"),
    (17, "lens-convex"),
    (18, "lens-concave"),
    (19, "faded"),
    (20, "faded"),
    (21, "bubble"),
];
const CC_OPACITY_MAPS: &[(i64, &str)] = &[
    (1, "constant"),
    (2, "fade-out-sharp"),
    (3, "fade-out"),
    (4, "fade-in"),
    (5, "fade-in-out"),
];
const CC_WORLD_RATE: f64 = 12.0;
/// The particle world's animations by the project's codes: its menu read
/// in order, each separator taking a code. `Fractal Uni` (14) is not
/// established, so it is reported.
const CC_WORLD_ANIMATIONS: &[(i64, &str)] = &[
    (1, "explosive"),
    (2, "direction-axis"),
    (3, "cone-axis"),
    (5, "viscous"),
    (6, "twirl"),
    (7, "twirly"),
    (8, "vortex"),
    (9, "fire"),
    (11, "jet-sideways"),
    (13, "fractal-omni"),
];
/// The particle world's particle types by the project's codes, its menu
/// read in order, each separator taking a code: the flat polygons as the
/// polygon they show, the lenses as one lens and the textured shapes as a
/// textured quad. `Darken&Faded Sphere` (6) and `Textured TriPolygon` (13)
/// are not established, so they are reported.
const CC_WORLD_SHAPES: &[(i64, &str)] = &[
    (1, "line"),
    (2, "star"),
    (4, "sphere"),
    (5, "faded-sphere"),
    (7, "bubble"),
    (9, "tri-polygon"),
    (10, "quad-polygon"),
    (11, "tri-polygon"),
    (12, "quad-polygon"),
    (14, "textured-quad"),
    (15, "tri-polygon"),
    (16, "cube"),
    (18, "lens"),
    (19, "lens"),
    (20, "lens"),
    (21, "lens"),
    (22, "lens"),
    (24, "textured-quad"),
    (25, "textured-quad"),
    (26, "textured-quad"),
];
/// The particle world's colour maps by the project's codes. `Origin to
/// Death` (3) and `Birth to Origin` (4) are not established, so they are
/// reported.
const CC_WORLD_COLOR_MAPS: &[(i64, &str)] =
    &[(1, "custom"), (2, "birth-to-death"), (5, "origin-constant")];
const CC_TRANSFERS: &[(i64, &str)] = &[(1, "over"), (2, "screen"), (3, "add")];
const MAP_LEVELS: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (5, "luminance"),
    (6, "hue"),
    (7, "lightness"),
    (8, "saturation"),
    (9, "full"),
    (10, "half"),
    (11, "off"),
];
/// The levels a blob is softened from, by the project's codes (its
/// control lists them in this order), each mapped by name: the order of
/// the scene setting's choices does not matter here.
const BLOB_LEVELS: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (5, "luminance"),
    (6, "lightness"),
];
/// The levels a matte is taken from, by the project's codes.
const MATTE_LEVELS: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (5, "luminance"),
    (6, "hue"),
    (7, "lightness"),
    (8, "saturation"),
    (9, "full"),
    (10, "off"),
];
/// What stays of a layer whose alpha is replaced.
const MATTE_KEEPS: &[(i64, &str)] = &[(0, "color"), (1, "light")];
/// The levels a channel is taken from, by the project's codes.
const SHIFT_LEVELS: &[(i64, &str)] = &[
    (1, "alpha"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "luminance"),
    (6, "hue"),
    (7, "lightness"),
    (8, "saturation"),
    (9, "full"),
    (10, "off"),
];
/// A matte's box stretched over the layer's when their sizes differ, or
/// centred on it.
const MATTE_LAYS: &[(i64, &str)] = &[(0, "center"), (1, "stretch")];
/// A blur map's box stretched over the layer's when their sizes differ
/// (the checkbox on), or centred on it.
const MAP_STRETCHES: &[(i64, &str)] = &[(1, "stretch"), (0, "center")];
/// The levels a colour cycle's phase is read from, by the project's codes.
const PHASE_LEVELS: &[(i64, &str)] = &[
    (1, "intensity"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "hue"),
    (6, "lightness"),
    (7, "saturation"),
    (8, "value"),
    (9, "alpha"),
    (10, "zero"),
];
/// How a colour cycle adds a second phase, by the project's codes.
const ADD_MODES: &[(i64, &str)] = &[(1, "wrap"), (2, "clamp"), (3, "average"), (4, "screen")];
/// Which channels a colour cycle changes, by the project's codes.
const CYCLE_MODIFIES: &[(i64, &str)] = &[
    (1, "all"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "red-green"),
    (6, "green-blue"),
    (7, "red-blue"),
    (8, "hue"),
    (9, "lightness"),
    (10, "saturation"),
    (11, "hue-lightness"),
    (12, "lightness-saturation"),
    (13, "hue-saturation"),
    (14, "none"),
];
/// Whether an `ADBE Stroke` effect strokes only the selected mask or all masks.
const STROKE_MASKS: &[(i64, &str)] = &[(0, "selected"), (1, "all")];
/// How `ADBE Stroke` paints its strokes relative to the layer pixels.
const STROKE_PAINT_STYLES: &[(i64, &str)] =
    &[(1, "on-original"), (2, "on-transparent"), (3, "reveal")];
/// A checkbox whose scene setting lists `on` first.
/// `CC Light Sweep`'s falloff profiles, in the popup's order.
const LIGHT_SWEEP_SHAPES: &[(i64, &str)] = &[(1, "linear"), (2, "smooth"), (3, "sharp")];
/// `CC Light Sweep`'s light reception modes, in the popup's order.
const LIGHT_SWEEP_RECEPTION: &[(i64, &str)] = &[(1, "add"), (2, "composite"), (3, "cutout")];

const ON_OFF: &[(i64, &str)] = &[(1, "on"), (0, "off")];
/// Whether a colour cycle runs smoothly between its stops.
const INTERPOLATIONS: &[(i64, &str)] = &[(1, "on"), (0, "off")];
const MAP_BEHAVIOURS: &[(i64, &str)] = &[(1, "center"), (2, "stretch"), (3, "tile")];
const MAP_EDGES: &[(i64, &str)] = &[(0, "clear"), (1, "wrap"), (2, "repeat")];
/// The last is of a composition of nodes (D476).
const TILE_EDGES: &[(i64, &str)] = &[(0, "repeat"), (1, "mirror"), (2, "hold")];
const TILE_SHIFTS: &[(i64, &str)] = &[(0, "vertical"), (1, "horizontal")];
const DISPLACEMENTS: &[(i64, &str)] = &[
    (1, "turbulent"),
    (2, "bulge"),
    (3, "twist"),
    (5, "turbulent-smoother"),
    (6, "bulge-smoother"),
    (7, "twist-smoother"),
    (9, "vertical"),
    (10, "horizontal"),
    (11, "cross"),
];
// Pinning the horizontal edges keeps the top and bottom put.
const PINNINGS: &[(i64, &str)] = &[
    (1, "none"),
    (3, "all"),
    (4, "top-bottom"),
    (5, "left-right"),
];
const WAVE_SHAPES: &[(i64, &str)] = &[
    (1, "sine"),
    (2, "square"),
    (3, "triangle"),
    (4, "sawtooth"),
    (5, "circle"),
    (6, "semicircle"),
    (7, "unpinned"),
    (8, "noise"),
    (9, "smooth-noise"),
];
const WAVE_PINNINGS: &[(i64, &str)] = &[
    (1, "none"),
    (2, "all"),
    (3, "left"),
    (4, "right"),
    (5, "top"),
    (6, "bottom"),
    (7, "left-right"),
    (8, "top-bottom"),
];
const RAMP_SHAPES: &[(i64, &str)] = &[(1, "linear"), (2, "radial")];
const FILL_MASKS: &[(i64, &str)] = &[(0, "off"), (1, "all")];
const PAGE_TURN_CONTROLS: &[(i64, &str)] = &[
    (1, "classic"),
    (3, "top-left"),
    (4, "top-right"),
    (5, "bottom-left"),
    (6, "bottom-right"),
];
const CHANNEL_COMBINER_FROM: &[(i64, &str)] = &[
    (1, "rgb-to-hls"),
    (2, "hls-to-rgb"),
    (3, "rgb-to-yuv"),
    (4, "yuv-to-rgb"),
    (5, "straight-to-premultiplied"),
    (7, "red"),
    (8, "green"),
    (9, "blue"),
    (10, "alpha"),
    (12, "hue"),
    (13, "lightness"),
    (14, "luminance"),
    (15, "saturation"),
    (16, "saturation-multiplied"),
    (18, "min-rgb"),
    (19, "max-rgb"),
];
const CHANNEL_COMBINER_TO: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (6, "hue"),
    (7, "lightness"),
    (8, "saturation"),
    (10, "red-only"),
    (11, "green-only"),
    (12, "blue-only"),
    (13, "alpha-only"),
    (15, "hue-only"),
    (16, "lightness-only"),
    (17, "saturation-only"),
];
const CROSS_BLUR_TRANSFERS: &[(i64, &str)] = &[
    (1, "blend"),
    (2, "add"),
    (3, "screen"),
    (4, "multiply"),
    (5, "lighten"),
    (6, "darken"),
];
const SPOTLIGHT_RENDERS: &[(i64, &str)] = &[
    (1, "light-only"),
    (2, "light-add"),
    (3, "light-add-plus"),
    (4, "light-shadow"),
    (6, "light-only"),
    (7, "light-add"),
    (8, "light-add-plus"),
    (9, "light-shadow"),
];
const CARTOON_RENDERS: &[(i64, &str)] = &[(1, "fill"), (2, "edges"), (3, "fill-and-edges")];
const TIMECODE_DISPLAYS: &[(i64, &str)] = &[
    (1, "smpte"),
    (2, "frames"),
    (3, "feet-35mm"),
    (4, "feet-16mm"),
];
const TIMECODE_SOURCES: &[(i64, &str)] = &[(1, "layer"), (2, "composition"), (3, "custom")];
const OFF_ON: &[(i64, &str)] = &[(0, "off"), (1, "on")];
// A radial wipe's popup counts from 1.
const RADIAL_WIPES: &[(i64, &str)] = &[(1, "clockwise"), (2, "anticlockwise"), (3, "both")];
// Soft edges off; on is reported until soft edges are drawn.
const BLOCK_EDGES: &[(i64, &str)] = &[(0, "hard")];
// An extract's invert keeps the levels outside its range.
const EXTRACT_KEEPS: &[(i64, &str)] = &[(0, "inside"), (1, "outside")];
// The levels an extract reads, its channel popup's codes.
const EXTRACT_CHANNELS: &[(i64, &str)] = &[
    (1, "luminance"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "alpha"),
];
// A mosaic's sharp colours take the pixel under each block's middle.
const BLOCK_COLORS: &[(i64, &str)] = &[(0, "mean"), (1, "center")];
const KEY_MATCHES: &[(i64, &str)] = &[(1, "rgb"), (2, "hue"), (3, "chroma")];
const KEY_OPERATIONS: &[(i64, &str)] = &[(1, "key-out"), (2, "keep")];
const STROKE_SOURCES: &[(i64, &str)] = &[(1, "contours"), (2, "outline")];
const STROKE_CHANNELS: &[(i64, &str)] = &[
    (1, "intensity"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "alpha"),
    (6, "hue"),
    (7, "lightness"),
    (8, "saturation"),
    (9, "value"),
];
const STROKE_RENDERS: &[(i64, &str)] = &[(1, "all"), (2, "selected")];
const STROKE_SHORTER: &[(i64, &str)] = &[(1, "same"), (2, "fewer")];
const STROKE_MODES: &[(i64, &str)] = &[
    (1, "transparent"),
    (2, "over"),
    (3, "under"),
    (4, "stencil"),
];
const AUDIO_PATHS: &[(i64, &str)] = &[(0, "line"), (1, "circle")];
const AUDIO_DISPLAYS: &[(i64, &str)] = &[(1, "digital"), (2, "lines"), (3, "dots")];
const AUDIO_SIDES: &[(i64, &str)] = &[(1, "a"), (2, "b"), (3, "both")];
/// The tilings the scene draws, of the 16 the project offers: the
/// others are reported.
const TILINGS: &[(i64, &str)] = &[(1, "repeat"), (4, "unfold"), (17, "brick"), (11, "none")];
const POLAR_CONVERSIONS: &[(i64, &str)] = &[(1, "rect-to-polar"), (2, "polar-to-rect")];
/// The blending modes of the generators by the project's codes: each
/// generator's menu read in order, each separator taking a code. The
/// noise's menu has no colour mode; the grid's has a stencil third.
const FOUR_COLOR_MODES: &[(i64, &str)] = &[
    (1, "replace"),
    (2, "over"),
    (4, "add"),
    (5, "multiply"),
    (6, "screen"),
    (7, "overlay"),
    (8, "soft-light"),
    (9, "hard-light"),
    (11, "color-dodge"),
    (12, "color-burn"),
    (14, "darken"),
    (15, "lighten"),
    (16, "difference"),
    (17, "exclusion"),
    (19, "hue"),
    (20, "saturation"),
    (21, "color"),
    (22, "luminosity"),
];
const NOISE_MODES: &[(i64, &str)] = &[
    (1, "replace"),
    (2, "over"),
    (4, "add"),
    (5, "multiply"),
    (6, "screen"),
    (7, "overlay"),
    (8, "soft-light"),
    (9, "hard-light"),
    (11, "color-dodge"),
    (12, "color-burn"),
    (14, "darken"),
    (15, "lighten"),
    (16, "difference"),
    (17, "exclusion"),
    (19, "hue"),
    (20, "saturation"),
    (21, "luminosity"),
];
const GRID_MODES: &[(i64, &str)] = &[
    (1, "replace"),
    (2, "over"),
    (3, "stencil-alpha"),
    (5, "add"),
    (6, "multiply"),
    (7, "screen"),
    (8, "overlay"),
    (9, "soft-light"),
    (10, "hard-light"),
    (12, "color-dodge"),
    (13, "color-burn"),
    (15, "darken"),
    (16, "lighten"),
    (17, "difference"),
    (18, "exclusion"),
    (20, "hue"),
    (21, "saturation"),
    (22, "color"),
    (23, "luminosity"),
];

const LENS_DISTORTIONS: &[(i64, &str)] = &[(0, "add"), (1, "remove")];
const LENS_FIELDS: &[(i64, &str)] = &[(1, "horizontal"), (2, "vertical"), (3, "diagonal")];
/// Growth without a limit (4) is left out: the box cannot hold a lens
/// whose field reaches a right angle from its axis.
const LENS_GROWTHS: &[(i64, &str)] = &[(1, "off"), (2, "2x"), (3, "4x")];
const GRID_SIZES: &[(i64, &str)] = &[(1, "corner"), (2, "width"), (3, "width-height")];
const GRID_DRAWS: &[(i64, &str)] = &[(0, "lines"), (1, "cells")];
const SPHERE_RENDER: &[(i64, &str)] = &[(1, "full"), (2, "outside"), (3, "inside")];
const WARP_STYLES: &[(i64, &str)] = &[
    (1, "arc"),
    (2, "arc-lower"),
    (3, "arc-upper"),
    (4, "arch"),
    (5, "bulge"),
    (6, "shell-lower"),
    (7, "shell-upper"),
    (8, "flag"),
    (9, "wave"),
    (10, "fish"),
    (11, "rise"),
    (12, "fisheye"),
    (13, "inflate"),
    (14, "squeeze"),
    (15, "twist"),
];
const WARP_AXES: &[(i64, &str)] = &[(1, "horizontal"), (2, "vertical")];
const CARD_FLIP_AXES: &[(i64, &str)] = &[(1, "x"), (2, "y"), (3, "random")];
const CARD_FLIP_DIRS: &[(i64, &str)] = &[(1, "positive"), (2, "negative"), (3, "random")];
const CARD_FLIP_ORDERS: &[(i64, &str)] = &[
    (1, "left-to-right"),
    (2, "right-to-left"),
    (3, "top-to-bottom"),
    (4, "bottom-to-top"),
    (5, "top-left-to-bottom-right"),
    (6, "top-right-to-bottom-left"),
    (7, "bottom-left-to-top-right"),
    (8, "bottom-right-to-top-left"),
    (9, "gradient"),
];
const GLASS_PROPS: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (5, "luminance"),
    (6, "lightness"),
];
const IMAGE_WIPE_PROPS: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (5, "luminance"),
    (6, "lightness"),
    (7, "hue"),
    (8, "saturation"),
];
const THRESHOLD_CHANNELS: &[(i64, &str)] = &[
    (1, "luminance"),
    (2, "rgb"),
    (3, "saturation"),
    (4, "alpha"),
];
const STEREO_VIEWS: &[(i64, &str)] = &[
    (1, "stereo-pair"),
    (2, "over-under"),
    (3, "interlace"),
    (4, "difference"),
    (6, "red-green"),
    (7, "red-blue"),
    (9, "balanced-red-green"),
    (10, "balanced-red-blue"),
    (12, "balanced-colored-red-blue"),
];
const STEREO_UNITS: &[(i64, &str)] = &[(1, "pixels"), (2, "percent")];
const HEX_RENDER: &[(i64, &str)] = &[(1, "tile"), (2, "fold-aligned"), (3, "fold-seamlessly")];
const BENDER_CURVES: &[(i64, &str)] = &[(1, "bend"), (2, "marilyn"), (3, "sharp"), (4, "boxer")];
const LENS_OPTICS: &[(i64, &str)] = &[(1, "zoom-50-300"), (2, "prime-35"), (3, "prime-105")];
const CELL_PATTERNS: &[(i64, &str)] = &[
    (1, "bubbles"),
    (2, "crystals"),
    (3, "plates"),
    (4, "static-plates"),
    (5, "crystallize"),
    (6, "separator"),
    (7, "pillow"),
    (8, "crystals"),
    (9, "plates"),
    (10, "static-plates"),
    (11, "crystallize"),
    (12, "crystallize"),
    (13, "tubular"),
];
const TONER_TONES: &[(i64, &str)] = &[(1, "duotone"), (2, "tritone"), (3, "pentone"), (5, "solid")];
const FRACTALS: &[(i64, &str)] = &[
    (1, "basic"),
    (3, "turbulent-smooth"),
    (4, "turbulent-basic"),
    (5, "turbulent-sharp"),
    (7, "dynamic"),
    (8, "dynamic-progressive"),
    (9, "dynamic-twist"),
    (11, "max"),
    (12, "smeary"),
    (13, "swirly"),
    (14, "rocky"),
    (15, "cloudy"),
    (16, "terrain"),
    (17, "subscale"),
    (18, "small-bumps"),
    (19, "strings"),
    (20, "threads"),
];
const NOISES: &[(i64, &str)] = &[
    (1, "block"),
    (2, "linear"),
    (3, "soft-linear"),
    (4, "spline"),
];
const INVERTED: &[(i64, &str)] = &[(0, "normal"), (1, "inverted")];
// A result beyond 0 to 1 has nowhere to go in 8 bits, so it clips.
const OVERFLOWS: &[(i64, &str)] = &[
    (1, "clip"),
    (2, "soft-clamp"),
    (3, "wrap-back"),
    (4, "clip"),
];
const DIMENSIONS: &[(i64, &str)] = &[(1, "both"), (2, "horizontal"), (3, "vertical")];

/// What a bloat moves an outline about, which no layered project says: the
/// name is ours, for a format whose player takes another middle.
pub(crate) const BLOAT_CENTER: &str = "Bloat Center";

/// What it says.
const BLOAT_CENTERS: &[(i64, &str)] = &[(0, "box"), (1, "mean")];

/// Whether a shadow without softness moves by whole px. The original's does
/// and no project says so ([D509]): the name is ours, for the formats whose
/// shadows do not.
///
/// [D509]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D509-a-sharp-shadow-may-move-by-whole-px.md
pub(crate) const SHADOW_SNAP: &str = "Shadow Snap";

/// What it says.
const SHADOW_SNAPS: &[(i64, &str)] = &[(0, "off"), (1, "px")];

/// What a blur averages: the values as they are, or light.
const BLUR_SPACES: &[(i64, &str)] = &[(0, "gamma"), (1, "linear")];
const EDGES: &[(i64, &str)] = &[(0, "transparent"), (1, "repeat")];
/// The same of a blur, with the one our own files of timelines need.
const BLUR_EDGES: &[(i64, &str)] = &[(0, "transparent"), (1, "repeat"), (2, "mirror")];
const MINIMAX_OPERATIONS: &[(i64, &str)] = &[
    (1, "minimum"),
    (2, "maximum"),
    (3, "minimum-then-maximum"),
    (4, "maximum-then-minimum"),
];
const MINIMAX_CHANNELS: &[(i64, &str)] = &[
    (1, "color"),
    (2, "alpha-and-color"),
    (3, "red"),
    (4, "green"),
    (5, "blue"),
    (6, "alpha"),
];
const ROUGHEN_EDGES_MODES: &[(i64, &str)] = &[
    (1, "roughen"),
    (2, "roughen-color"),
    (3, "cut"),
    (4, "spiky"),
    (5, "rusty"),
    (6, "rusty-color"),
    (7, "photocopy"),
    (8, "photocopy-color"),
];
const ECHO_OPERATORS: &[(i64, &str)] = &[
    (1, "add"),
    (2, "maximum"),
    (3, "minimum"),
    (4, "screen"),
    (5, "in-back"),
    (6, "in-front"),
    (7, "blend"),
];
/// How a radial blur's samples along a streak, its quality, change what it
/// draws: not at all, as the scene sees it.
const SAMPLED_STREAK: &str =
    "how finely the original samples each streak; the scene takes the mean over the whole streak";
/// The streaks of the second radial blur's types, its separator taking
/// code 4; `Scratch` (6) is not established, so it is reported.
const STREAK_TYPES: &[Choices] = &[
    (
        1,
        &[("type", "zoom"), ("stretch", "behind"), ("fade", "none")],
    ),
    (
        2,
        &[("type", "zoom"), ("stretch", "behind"), ("fade", "linear")],
    ),
    (
        3,
        &[("type", "zoom"), ("stretch", "across"), ("fade", "none")],
    ),
    (
        5,
        &[("type", "spin"), ("stretch", "across"), ("fade", "none")],
    ),
    // Scratch: rings round the centre, the mean taken evenly both ways
    // about the pixel, measured on the Gradient Backgrounds template (D157).
    (
        6,
        &[("type", "spin"), ("stretch", "across"), ("fade", "none")],
    ),
    (
        7,
        &[("type", "spin"), ("stretch", "behind"), ("fade", "linear")],
    ),
];
/// CC Lens' radius per unit of its Size, as a share of the diagonal of the
/// layer's effect space: Size 100 spans that diagonal, so its radius is half
/// of it (D156, D514). The effect space is the layer's source, else its
/// composition, so a shape layer's lens is sized by its composition
/// whatever the shape's own extent.
const LENS_RADIUS_PER_SIZE: f64 = 0.01 / 2.0;

/// CC Radial Blur's Scratch type, a code of its Type menu.
const SCRATCH: f64 = 6.0;

/// Degrees of a Scratch spin per unit of CC Radial Blur's Amount: fitted
/// to the Gradient Backgrounds help video's frames (D157), where Amount
/// 33 spins 49.5°, both ways about the pixel.
const SCRATCH_DEGREES_PER_AMOUNT: f64 = 1.5;

/// Whether a CC Radial Blur type is any but Scratch.
fn not_scratch(code: f64) -> bool {
    code != SCRATCH
}

/// CC Radial Blur's rows, its Amount in the scene's units as `amount`.
const fn cc_radial_blur(amount: f64) -> [Row; 5] {
    [
        row(
            "CC Radial Blur-0000",
            To::Ignore("the layer the effect reads, its own"),
            Number,
            Absent,
        ),
        row(
            "CC Radial Blur-0001",
            To::Settings(STREAK_TYPES),
            Number,
            Parameter,
        ),
        row(
            "CC Radial Blur-0002",
            To::Prop("amount"),
            Times(amount),
            Parameter,
        ),
        row(
            "CC Radial Blur-0003",
            To::Ignore(SAMPLED_STREAK),
            Number,
            Absent,
        ),
        row("CC Radial Blur-0004", To::Prop("center"), Point, Parameter),
    ]
}

/// CC Radial Blur but Scratch: zooms whose stretch is Amount / 2 of the
/// distance, spins of Amount / 2 degrees (aep-evidence R1).
static CC_RADIAL_BLUR: [Row; 5] = cc_radial_blur(0.5);

/// CC Radial Blur's Scratch: a spin of Amount × 1.5 degrees.
static CC_RADIAL_SCRATCH: [Row; 5] = cc_radial_blur(SCRATCH_DEGREES_PER_AMOUNT);

const VECTOR_BLURS: &[(i64, &str)] = &[
    (1, "natural"),
    (2, "constant-length"),
    (3, "perpendicular"),
    (4, "direction-center"),
    (5, "direction-fading"),
];
const VECTOR_MAP_LEVELS: &[(i64, &str)] = &[
    (1, "red"),
    (2, "green"),
    (3, "blue"),
    (4, "alpha"),
    (5, "luminance"),
    (6, "lightness"),
    (7, "hue"),
    (8, "saturation"),
];
const IRISES: &[(i64, &str)] = &[
    (1, "triangle"),
    (2, "square"),
    (3, "pentagon"),
    (4, "hexagon"),
    (5, "heptagon"),
    (6, "octagon"),
    (7, "nonagon"),
    (8, "decagon"),
];
const BLUR_MAP_LEVELS: &[(i64, &str)] = &[
    (1, "luminance"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "alpha"),
];
const BLUR_MAP_PLACEMENTS: &[(i64, &str)] = &[(1, "center"), (2, "stretch")];
/// The lens blur's radius in the scene's px.
const LENS_RADIUS: Convert = Convert::Number;
const SHADOW_ONLY: &[(i64, &str)] = &[(0, "shown"), (1, "hidden")];
const EDGE_LINES: &[(i64, &str)] = &[(0, "dark-on-light"), (1, "light-on-dark")];
// The project's choices say where the original goes: on top of the glow
// (1), behind it (2), or not at all (3).
/// The colours a glow's light takes by the project's codes: its own A
/// and B colours, or the original's. An arbitrary map (3) has no choice
/// and is reported.
const GLOW_COLORS: &[(i64, &str)] = &[(1, "original"), (2, "a-and-b")];
/// The shapes of a glow's colour loops by the project's codes.
const GLOW_LOOPING: &[(i64, &str)] = &[
    (1, "sawtooth-a-b"),
    (2, "sawtooth-b-a"),
    (3, "triangle-a-b-a"),
    (4, "triangle-b-a-b"),
];
/// What a glow's light comes from by the project's codes: the layer's
/// alpha (1) or its colour channels (2).
const GLOW_BASES: &[(i64, &str)] = &[(1, "alpha"), (2, "color-channels")];
const GLOW_COMPOSITE: &[(i64, &str)] = &[
    (1, "behind-original"),
    (2, "with-original"),
    (3, "glow-only"),
];
/// The solid composite's blending modes by the project's codes, its menu
/// read in order, each separator taking a code.
const SOLID_COMPOSITE_MODES: &[(i64, &str)] = &[
    (1, "normal"),
    (3, "add"),
    (4, "multiply"),
    (5, "screen"),
    (6, "overlay"),
    (7, "soft-light"),
    (8, "hard-light"),
    (10, "color-dodge"),
    (11, "color-burn"),
    (13, "darken"),
    (14, "lighten"),
    (15, "difference"),
    (16, "exclusion"),
    (18, "hue"),
    (19, "saturation"),
    (20, "color"),
    (21, "luminosity"),
];
/// The glow's operations by the project's codes, its menu read in order.
/// 1, none, is reported: no sample shows what a glow combined by no
/// operation draws.
const GLOW_OPERATIONS: &[(i64, &str)] = &[
    (2, "normal"),
    (3, "add"),
    (4, "multiply"),
    (5, "dissolve"),
    (6, "screen"),
    (7, "overlay"),
    (8, "soft-light"),
    (9, "hard-light"),
    (10, "darken"),
    (11, "lighten"),
    (12, "difference"),
    (13, "hue"),
    (14, "saturation"),
    (15, "color"),
    (16, "luminosity"),
    (17, "color-dodge"),
    (18, "color-burn"),
    (19, "exclusion"),
    (20, "stencil-alpha"),
    (21, "stencil-luma"),
    (22, "silhouette-alpha"),
    (23, "silhouette-luma"),
    (24, "premultiplied-over"),
    (25, "alpha-add"),
];
/// `CC Composite`'s Composite Original modes by the project's popup codes,
/// skipping separators at 4, 10, 17, 25, 29, 34, and 39.
const COMPOSITE_MODES: &[(i64, &str)] = &[
    (1, "copy"),
    (2, "behind"),
    (3, "in-front"),
    (5, "darken"),
    (6, "multiply"),
    (7, "linear-burn"),
    (8, "color-burn"),
    (9, "color-burn"),
    (11, "add"),
    (12, "lighten"),
    (13, "screen"),
    (14, "add"),
    (15, "color-dodge"),
    (16, "color-dodge"),
    (18, "overlay"),
    (19, "soft-light"),
    (20, "hard-light"),
    (21, "linear-light"),
    (22, "vivid-light"),
    (23, "pin-light"),
    (24, "hard-mix"),
    (26, "difference"),
    (27, "difference"),
    (28, "exclusion"),
    (30, "hue"),
    (31, "saturation"),
    (32, "color"),
    (33, "luminosity"),
    (35, "stencil-alpha"),
    (36, "stencil-luma"),
    (37, "silhouette-alpha"),
    (38, "silhouette-luma"),
    (40, "alpha-add"),
    (41, "premultiplied-over"),
];
/// Why a levels effect's channel menu changes nothing a frame shows.
const PANEL_CHANNEL: &str = "which channel's levels the effect's panel shows";
/// Why a levels effect's sliders change nothing a frame shows.
const PANEL_LEVELS: &str =
    "the panel's view of one channel's levels, which the effect keeps in its histogram data";
const CHANNELS: &[(i64, &str)] = &[
    (1, "rgb"),
    (2, "red"),
    (3, "green"),
    (4, "blue"),
    (5, "alpha"),
];
const SHATTER_FACE_MODES: &[(i64, &str)] = &[
    (1, "color"),
    (2, "layer"),
    (3, "tinted"),
    (4, "color-opacity"),
    (5, "layer-opacity"),
    (6, "tinted-opacity"),
];
const SHATTER_ORDERS: &[(i64, &str)] = &[
    (1, "xyz"),
    (2, "xzy"),
    (3, "yxz"),
    (4, "yzx"),
    (5, "zxy"),
    (6, "zyx"),
    (7, "pos-xyz"),
    (8, "pos-xzy"),
    (9, "pos-yxz"),
    (10, "pos-yzx"),
    (11, "pos-zxy"),
    (12, "pos-zyx"),
];
const SHAPES_OF_RANGE: &[(i64, &str)] = &[
    (1, "square"),
    (2, "ramp-up"),
    (3, "ramp-down"),
    (4, "triangle"),
    (5, "round"),
    (6, "smooth"),
];

use Convert::{
    Angles, Color, FromRest, Less, Level, LightAngle, Number, OfDiagonal, OfWidth, Path, Percent,
    PixelMiddle, Point, PointPercent, Shade, Times,
};
use Missing::{Absent, CameraPosition, CameraZoom, CompCentre, Parameter, SourceCentre};

/// A point the project keeps in fractions of the layer's source, as it
/// keeps the anchor point of a layer with a source: the walk turns it into
/// pixels of the source, or keeps it on a layer without one, whose anchor
/// is in pixels already.
const IN_SOURCE: Convert = Convert::Sized {
    size: [1.0, 1.0],
    origin: [0.0, 0.0],
};

/// The rows of the transform effect that do not depend on whether its scale
/// is uniform. Its points are fractions of the layer's size, which the walk
/// turns into pixels, so they are written as points.
macro_rules! transform_effect_rows {
    ($($scale:expr),+) => {
        [
            row(
                "ADBE Geometry2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Geometry2-0001", To::Prop("anchor"), Point, Parameter),
            row("ADBE Geometry2-0002", To::Prop("position"), Point, Parameter),
            row(
                "ADBE Geometry2-0011",
                To::Ignore("whether the scale is uniform, which decides where it goes"),
                Number,
                Absent,
            ),
            $($scale,)+
            row("ADBE Geometry2-0005", To::Prop("skew"), Number, Absent),
            row("ADBE Geometry2-0006", To::Prop("skew-axis"), Number, Absent),
            row("ADBE Geometry2-0007", To::Prop("rotate"), Number, Absent),
            row("ADBE Geometry2-0008", To::Prop("opacity"), Percent, Absent),
            row(
                "ADBE Geometry2-0009",
                To::Ignore("the shutter of motion blur, which is reported on its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Geometry2-0010",
                To::Ignore("the shutter of motion blur, which is reported on its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Geometry2-0012",
                To::Ignore("how pixels are sampled; the scene samples them bilinearly"),
                Number,
                Absent,
            ),
        ]
    };
}

macro_rules! fractal_noise_rows {
    ($($scale:expr),+) => {
        [
            row(
                "ADBE Fractal Noise-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0001",
                To::Setting("fractal", FRACTALS),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0002",
                To::Setting("noise", NOISES),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0003",
                To::Setting("polarity", INVERTED),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0004",
                To::Prop("contrast"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0005",
                To::Prop("brightness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0006",
                To::Setting("overflow", OVERFLOWS),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0008",
                To::Prop("rotation"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0009",
                To::Ignore("whether the scale is uniform, which decides where it goes"),
                Number,
                Absent,
            ),
            $($scale,)+
            row(
                "ADBE Fractal Noise-0013",
                To::Prop("offset"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0031",
                To::OnlyDefault("a perspective offset"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0015",
                To::Prop("complexity"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0017",
                To::Prop("sub-influence"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0018",
                To::Prop("sub-scaling"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0019",
                To::Prop("sub-rotation"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0020",
                To::Prop("sub-offset"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0021",
                To::Setting("center-subscale", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0022",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0023",
                To::Prop("evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0024",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0025",
                To::OnlyDefault("a cycled evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0026",
                To::Ignore("the cycle of a cycled evolution, which is reported on its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0027",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0028",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fractal Noise-0029",
                To::Prop("opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Fractal Noise-0030",
                To::Setting("mode", NOISE_MODES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ]
    };
}

/// Fractal noise with a uniform scale.
static FRACTAL_NOISE_UNIFORM: [Row; 33] = fractal_noise_rows!(
    row(
        "ADBE Fractal Noise-0010",
        To::Prop("scale"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE Fractal Noise-0011",
        To::Ignore("the width of a uniform scale"),
        Number,
        Absent,
    ),
    row(
        "ADBE Fractal Noise-0012",
        To::Ignore("the height of a uniform scale"),
        Number,
        Absent,
    )
);

/// Fractal noise with a width and height apart.
static FRACTAL_NOISE_APART: [Row; 33] = fractal_noise_rows!(
    row(
        "ADBE Fractal Noise-0010",
        To::Ignore("the scale of a scale apart on each axis"),
        Number,
        Absent,
    ),
    row(
        "ADBE Fractal Noise-0011",
        To::Prop("scale-width"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE Fractal Noise-0012",
        To::Prop("scale-height"),
        Percent,
        Parameter,
    )
);

macro_rules! turbulent_noise_rows {
    ($($scale:expr),+) => {
        [
            row(
                "ADBE AIF Perlin Noise 3D-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0001",
                To::Setting("fractal", FRACTALS),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0002",
                To::Setting("noise", NOISES),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0003",
                To::Setting("polarity", INVERTED),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0004",
                To::Prop("contrast"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0005",
                To::Prop("brightness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0006",
                To::Setting("overflow", OVERFLOWS),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0008",
                To::Prop("rotation"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0009",
                To::Ignore("whether the scale is uniform, which decides where it goes"),
                Number,
                Absent,
            ),
            $($scale,)+
            row(
                "ADBE AIF Perlin Noise 3D-0013",
                To::Prop("offset"),
                Point,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0027",
                To::OnlyDefault("a perspective offset"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0015",
                To::Prop("complexity"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0017",
                To::Prop("sub-influence"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0018",
                To::Prop("sub-scaling"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0019",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0020",
                To::Prop("evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0021",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0022",
                To::Ignore("turbulence evolution factor"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0023",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0024",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0025",
                To::Prop("opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE AIF Perlin Noise 3D-0026",
                To::Setting("mode", NOISE_MODES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ]
    };
}

/// Turbulent noise with a uniform scale.
static TURBULENT_NOISE_UNIFORM: [Row; 29] = turbulent_noise_rows!(
    row(
        "ADBE AIF Perlin Noise 3D-0010",
        To::Prop("scale"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE AIF Perlin Noise 3D-0011",
        To::Ignore("the width of a uniform scale"),
        Number,
        Absent,
    ),
    row(
        "ADBE AIF Perlin Noise 3D-0012",
        To::Ignore("the height of a uniform scale"),
        Number,
        Absent,
    )
);

/// Turbulent noise with a width and height apart.
static TURBULENT_NOISE_APART: [Row; 29] = turbulent_noise_rows!(
    row(
        "ADBE AIF Perlin Noise 3D-0010",
        To::Ignore("the scale of a scale apart on each axis"),
        Number,
        Absent,
    ),
    row(
        "ADBE AIF Perlin Noise 3D-0011",
        To::Prop("scale-width"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE AIF Perlin Noise 3D-0012",
        To::Prop("scale-height"),
        Percent,
        Parameter,
    )
);

/// The transform effect with a uniform scale: its height scales both axes.
static TRANSFORM_EFFECT_UNIFORM: [Row; 13] = transform_effect_rows!(
    row("ADBE Geometry2-0003", To::Prop("scale"), Percent, Absent),
    row(
        "ADBE Geometry2-0004",
        To::Ignore("the width of a uniform scale, which its height sets"),
        Number,
        Absent
    )
);

/// The transform effect with a scale apart on each axis.
static TRANSFORM_EFFECT_APART: [Row; 13] = transform_effect_rows!(
    row("ADBE Geometry2-0003", To::Prop("scale-y"), Percent, Absent),
    row("ADBE Geometry2-0004", To::Prop("scale-x"), Percent, Absent)
);

/// Why the depth and turns out of the screen of a flat layer are ignored.
const FLAT: &str = "depth and turns out of the screen on a flat layer, which only a 3D layer takes";

/// A layer's transform, in `ADBE Transform Group`: `$anchor` and
/// `$position` are where the anchor point and the position go, then the
/// rows for depth, scale and opacity. Layer scale and opacity are
/// fractions in the project already.
macro_rules! layer_transform {
    (
        $anchor:expr,
        $position:expr,
        $depth:expr,
        $scale:expr,
        $orientation:expr,
        $turn_x:expr,
        $turn_y:expr,
        $opacity:expr $(,)?
    ) => {
        [
            $anchor,
            $position,
            row("ADBE Position_0", To::Prop("x"), Number, Absent),
            row("ADBE Position_1", To::Prop("y"), Number, Absent),
            $depth,
            $scale,
            $orientation,
            $turn_x,
            $turn_y,
            row(
                "ADBE Rotate Z",
                To::Prop("rotate"),
                Number,
                Missing::Number(0.0),
            ),
            $opacity,
            row(
                "ADBE Envir Appear in Reflect",
                To::Ignore("environment reflections of 3D layers"),
                Number,
                Absent,
            ),
        ]
    };
}

/// The opacity of a layer that draws.
const OPACITY: Row = row(
    "ADBE Opacity",
    To::Prop("opacity"),
    Number,
    Missing::Number(1.0),
);

/// The position of a 3D layer or a camera, with its depth.
const POSITION_3D: Row = row(
    "ADBE Position",
    To::Split("position", "z"),
    Point,
    CompCentre,
);

/// The depth of a separated position.
const DEPTH: Row = row("ADBE Position_2", To::Prop("z"), Number, Absent);

/// A 3D layer's orientation and its turns about X and Y.
const ORIENTATION: Row = row("ADBE Orientation", To::Prop("orient"), Angles, Absent);
const TURN_X: Row = row(
    "ADBE Rotate X",
    To::Prop("rotate-x"),
    Number,
    Missing::Number(0.0),
);
const TURN_Y: Row = row(
    "ADBE Rotate Y",
    To::Prop("rotate-y"),
    Number,
    Missing::Number(0.0),
);

/// A flat layer's transform: what holds depth or turns out of the screen
/// is ignored, as the original ignores it on a flat layer.
pub(super) static TRANSFORM: [Row; 12] = layer_transform!(
    row(
        "ADBE Anchor Point",
        To::Prop("anchor"),
        IN_SOURCE,
        SourceCentre
    ),
    row("ADBE Position", To::Prop("position"), Point, CompCentre),
    row("ADBE Position_2", To::Ignore(FLAT), Number, Absent),
    row(
        "ADBE Scale",
        To::Prop("scale"),
        Point,
        Missing::Vector([1.0, 1.0]),
    ),
    row("ADBE Orientation", To::Ignore(FLAT), Point, Absent),
    row("ADBE Rotate X", To::Ignore(FLAT), Number, Absent),
    row("ADBE Rotate Y", To::Ignore(FLAT), Number, Absent),
    OPACITY,
);

/// A 3D layer's transform ([D58]): its anchor point, position and scale
/// keep their depth, and it turns about X and Y and by its orientation.
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
pub(super) static TRANSFORM_3D: [Row; 12] = layer_transform!(
    row(
        "ADBE Anchor Point",
        To::Split("anchor", "anchor-z"),
        IN_SOURCE,
        SourceCentre,
    ),
    POSITION_3D,
    DEPTH,
    row(
        "ADBE Scale",
        To::Split("scale", "scale-z"),
        Point,
        Missing::Vector([1.0, 1.0]),
    ),
    ORIENTATION,
    TURN_X,
    TURN_Y,
    OPACITY,
);

/// A camera's or a light's transform: `$anchor` is where its point of
/// interest goes; a camera's scale and opacity change nothing, and a
/// light's position, which the project leaves out, defaults as a layer's.
macro_rules! viewer_transform {
    ($anchor:expr, $position:expr, $why:expr $(,)?) => {
        layer_transform!(
            $anchor,
            $position,
            DEPTH,
            row("ADBE Scale", To::Ignore($why), Point, Absent),
            ORIENTATION,
            TURN_X,
            TURN_Y,
            row("ADBE Opacity", To::Ignore($why), Number, Absent),
        )
    };
}

/// Why a camera's scale and opacity are ignored.
const CAMERA_DRAWS_NOTHING: &str = "the scale and opacity of a camera, which draws nothing";

/// The position of a camera, whose default sees the plane at depth 0 at 100 %.
const CAMERA_POSITION: Row = row(
    "ADBE Position",
    To::Split("position", "z"),
    Point,
    CameraPosition,
);

/// A two-node camera's transform: it turns towards its point of interest,
/// its anchor point, which becomes its `target`. Every camera of the
/// samples stores its point of interest, so its default is unmeasured; it
/// is taken as an anchor point's.
pub(super) static CAMERA_AIMED: [Row; 12] = viewer_transform!(
    row(
        "ADBE Anchor Point",
        To::Split("target", "target-z"),
        Point,
        SourceCentre,
    ),
    CAMERA_POSITION,
    CAMERA_DRAWS_NOTHING,
);

/// A one-node camera's transform: it looks along its own depth axis, and
/// its point of interest changes nothing.
pub(super) static CAMERA_FREE: [Row; 12] = viewer_transform!(
    row(
        "ADBE Anchor Point",
        To::Ignore("the point of interest of a camera that does not turn towards it"),
        Point,
        Absent,
    ),
    CAMERA_POSITION,
    CAMERA_DRAWS_NOTHING,
);

/// A light's transform, for the layers it moves: the light itself draws
/// nothing (reported), and neither does its point of interest.
pub(super) static LIGHT_TRANSFORM: [Row; 12] = viewer_transform!(
    row(
        "ADBE Anchor Point",
        To::Ignore("the point of interest of a light, which is drawn as nothing"),
        Point,
        Absent,
    ),
    POSITION_3D,
    "the scale and opacity of a light, which is drawn as nothing",
);

/// Why the settings of depth of field are ignored when depth of field is off.
const DEPTH_OF_FIELD_OFF: &str = "a setting of depth of field, which is off on this camera";

/// Why the iris shape settings of depth of field are ignored.
const IRIS_SHAPE: &str = "iris aperture shape, drawn as a Gaussian blur";

/// A camera's options when depth of field is off (`ADBE Camera Options Group`).
pub(super) static CAMERA_OPTIONS: [Row; 15] = [
    row("ADBE Camera Zoom", To::Prop("zoom"), Number, CameraZoom),
    row(own_camera::NEAR, To::Prop("near"), Number, Absent),
    row(own_camera::OPAQUE, To::Prop("opaque-at"), Number, Absent),
    row(own_camera::CLEAR, To::Prop("clear-at"), Number, Absent),
    row(
        "ADBE Camera Depth of Field",
        To::OnlyDefault("depth of field (drawn sharp)"),
        Number,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Camera Focus Distance",
        To::Ignore(DEPTH_OF_FIELD_OFF),
        Number,
        Absent,
    ),
    row(
        "ADBE Camera Aperture",
        To::Ignore(DEPTH_OF_FIELD_OFF),
        Number,
        Absent,
    ),
    row(
        "ADBE Camera Blur Level",
        To::Ignore(DEPTH_OF_FIELD_OFF),
        Number,
        Absent,
    ),
    row("ADBE Iris Shape", To::Ignore(IRIS_SHAPE), Number, Absent),
    row("ADBE Iris Rotation", To::Ignore(IRIS_SHAPE), Number, Absent),
    row(
        "ADBE Iris Roundness",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Aspect Ratio",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Diffraction Fringe",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Highlight Gain",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Highlight Threshold",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
];

/// A camera's options when depth of field is on (`ADBE Camera Options Group`).
pub(super) static CAMERA_OPTIONS_DOF: [Row; 15] = [
    row("ADBE Camera Zoom", To::Prop("zoom"), Number, CameraZoom),
    row(own_camera::NEAR, To::Prop("near"), Number, Absent),
    row(own_camera::OPAQUE, To::Prop("opaque-at"), Number, Absent),
    row(own_camera::CLEAR, To::Prop("clear-at"), Number, Absent),
    row(
        "ADBE Camera Depth of Field",
        To::Ignore("enables camera depth of field"),
        Number,
        Absent,
    ),
    row(
        "ADBE Camera Focus Distance",
        To::Prop("focus-distance"),
        Number,
        CameraZoom,
    ),
    row(
        "ADBE Camera Aperture",
        To::Prop("aperture"),
        Number,
        Missing::Number(50.0),
    ),
    row(
        "ADBE Camera Blur Level",
        To::Prop("blur-level"),
        Percent,
        Missing::Number(100.0),
    ),
    row("ADBE Iris Shape", To::Ignore(IRIS_SHAPE), Number, Absent),
    row("ADBE Iris Rotation", To::Ignore(IRIS_SHAPE), Number, Absent),
    row(
        "ADBE Iris Roundness",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Aspect Ratio",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Diffraction Fringe",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Highlight Gain",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
    row(
        "ADBE Iris Highlight Threshold",
        To::Ignore(IRIS_SHAPE),
        Number,
        Absent,
    ),
];

/// A shape group's transform rows, in `ADBE Vector Transform Group`; its
/// opacity and scale are percents.
const VECTOR_TRANSFORM: [Row; 7] = [
    row("ADBE Vector Anchor", To::Prop("anchor"), Point, Absent),
    row("ADBE Vector Position", To::Prop("position"), Point, Absent),
    row(
        "ADBE Vector Scale",
        To::Prop("scale"),
        PointPercent,
        Missing::Vector([100.0, 100.0]),
    ),
    row(
        "ADBE Vector Rotation",
        To::Prop("rotate"),
        Number,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Vector Group Opacity",
        To::Prop("opacity"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Vector Skew",
        To::Prop("skew"),
        Number,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Vector Skew Axis",
        To::Prop("skew-axis"),
        Times(-1.0),
        Absent,
    ),
];

/// The match name of a colour overlay layer style, which becomes a finish.
pub(super) const OVERLAY_STYLE: &str = "solidFill/enabled";

/// The match name of a colour overlay's blend mode, which the import writes
/// only when the file leaves it out (normal).
pub(super) const OVERLAY_STYLE_MODE: &str = "solidFill/mode2";

/// The match name of a drop shadow layer style, which becomes a `shadow` finish.
pub(super) const SHADOW_STYLE: &str = "dropShadow/enabled";

/// The match name of a bevel and emboss layer style, which becomes a `bevel-emboss` finish.
pub(super) const BEVEL_EMBOSS_STYLE: &str = "bevelEmboss/enabled";

/// The match name of a gradient overlay layer style, which becomes a `gradient-overlay` finish.
pub(super) const GRADIENT_OVERLAY_STYLE: &str = "gradientFill/enabled";

/// Layer-style blend mode codes (`1` = Normal, `4` = Multiply, `9` = Screen, etc.).
const SHADOW_STYLE_MODES: &[(i64, &str)] = &[
    (1, "normal"),
    (3, "darken"),
    (4, "multiply"),
    (5, "color-burn"),
    (8, "lighten"),
    (9, "screen"),
    (10, "color-dodge"),
    (11, "add"),
    (13, "overlay"),
    (14, "soft-light"),
    (15, "hard-light"),
    (17, "linear-light"),
    (20, "difference"),
    (21, "exclusion"),
    (22, "hue"),
    (23, "saturation"),
    (24, "color"),
    (25, "luminosity"),
];

/// Bevel and emboss style codes (`bevelEmboss/bevelStyle`).
const BEVEL_STYLE_CHOICES: &[(i64, &str)] = &[
    (1, "outer-bevel"),
    (2, "inner-bevel"),
    (3, "emboss"),
    (4, "pillow-emboss"),
];

/// Bevel and emboss direction codes (`bevelEmboss/bevelDirection`).
const BEVEL_DIRECTION_CHOICES: &[(i64, &str)] = &[(1, "up"), (2, "down")];

/// Gradient overlay style codes (`gradientFill/type`).
const GRADIENT_OVERLAY_STYLES: &[(i64, &str)] = &[
    (1, "linear"),
    (2, "radial"),
    (3, "angle"),
    (4, "reflected"),
    (5, "diamond"),
];

/// Common rows of `bevelEmboss/enabled` shared between global and local light modes.
macro_rules! bevel_emboss_rows {
    ($angle:expr, $altitude:expr) => {
        &[
            row(
                "bevelEmboss/bevelStyle",
                To::Setting("style", BEVEL_STYLE_CHOICES),
                Number,
                Absent,
            ),
            row(
                "bevelEmboss/bevelTechnique",
                To::Ignore("bevel technique uses smooth shading"),
                Number,
                Absent,
            ),
            row(
                "bevelEmboss/strengthRatio",
                To::Prop("depth"),
                Percent,
                Absent,
            ),
            row(
                "bevelEmboss/bevelDirection",
                To::Setting("direction", BEVEL_DIRECTION_CHOICES),
                Number,
                Absent,
            ),
            row("bevelEmboss/blur", To::Prop("size"), Number, Absent),
            row("bevelEmboss/softness", To::Prop("soften"), Number, Absent),
            row(
                "bevelEmboss/useGlobalAngle",
                To::Ignore(
                    "global light angle uses the scene default (120° azimuth, 30° altitude)",
                ),
                Number,
                Absent,
            ),
            $angle,
            $altitude,
            row(
                "bevelEmboss/highlightMode",
                To::Setting("highlight-mode", SHADOW_STYLE_MODES),
                Number,
                Absent,
            ),
            row(
                "bevelEmboss/highlightColor",
                To::Prop("highlight-color"),
                Color,
                Absent,
            ),
            row(
                "bevelEmboss/highlightOpacity",
                To::Prop("highlight-opacity"),
                Percent,
                Absent,
            ),
            row(
                "bevelEmboss/shadowMode",
                To::Setting("shadow-mode", SHADOW_STYLE_MODES),
                Number,
                Absent,
            ),
            row(
                "bevelEmboss/shadowColor",
                To::Prop("shadow-color"),
                Color,
                Absent,
            ),
            row(
                "bevelEmboss/shadowOpacity",
                To::Prop("shadow-opacity"),
                Percent,
                Absent,
            ),
        ]
    };
}

const BEVEL_EMBOSS_GLOBAL: &[Row] = bevel_emboss_rows!(
    row(
        "bevelEmboss/localLightingAngle",
        To::Ignore("overridden by global lighting angle"),
        Number,
        Absent,
    ),
    row(
        "bevelEmboss/localLightingAltitude",
        To::Ignore("overridden by global lighting altitude"),
        Number,
        Absent,
    )
);

const BEVEL_EMBOSS_LOCAL: &[Row] = bevel_emboss_rows!(
    row(
        "bevelEmboss/localLightingAngle",
        To::Prop("angle"),
        Number,
        Absent
    ),
    row(
        "bevelEmboss/localLightingAltitude",
        To::Prop("altitude"),
        Number,
        Absent
    )
);

/// Layer-style knockout (`layerConceals`) codes.
const SHADOW_KNOCKOUT: &[(i64, &str)] = &[(0, "off"), (1, "on")];

/// Common rows of `dropShadow/enabled` shared between global and local lighting
/// angle modes.
macro_rules! shadow_style_rows {
    ($angle:expr) => {
        &[
            row(
                "dropShadow/mode2",
                To::Setting("mode", SHADOW_STYLE_MODES),
                Number,
                Absent,
            ),
            row("dropShadow/color", To::Prop("color"), Color, Absent),
            row("dropShadow/opacity", To::Prop("opacity"), Percent, Absent),
            row(
                "dropShadow/useGlobalAngle",
                To::Ignore("global light angle uses the scene default (150° shadow direction)"),
                Number,
                Absent,
            ),
            $angle,
            row("dropShadow/distance", To::Prop("distance"), Number, Absent),
            row("dropShadow/chokeMatte", To::Prop("spread"), Percent, Absent),
            row("dropShadow/blur", To::Prop("size"), Number, Absent),
            row("dropShadow/noise", To::Prop("noise"), Percent, Absent),
            row(
                "dropShadow/layerConceals",
                To::Setting("knockout", SHADOW_KNOCKOUT),
                Number,
                Absent,
            ),
        ]
    };
}

/// Drop shadow rows when `dropShadow/useGlobalAngle` is checked: ignores any
/// local angle and keeps the default global angle (`150°` shadow direction).
const SHADOW_STYLE_GLOBAL: &[Row] = shadow_style_rows!(row(
    "dropShadow/localLightingAngle",
    To::Ignore("overridden by global lighting angle"),
    LightAngle,
    Absent,
));

/// Drop shadow rows when `dropShadow/useGlobalAngle` is off or omitted: maps
/// `dropShadow/localLightingAngle` to `direction` (`270 - angle`).
const SHADOW_STYLE_LOCAL: &[Row] = shadow_style_rows!(row(
    "dropShadow/localLightingAngle",
    To::Prop("direction"),
    LightAngle,
    Absent,
));

/// The match names of the other layer styles that become finishes ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub(super) const STYLE_FINISHES: &[&str] = &[
    "innerShadow/enabled",
    "outerGlow/enabled",
    "innerGlow/enabled",
    "frameFX/enabled",
];

/// The blend modes of a layer style by the project's codes: the style's
/// menu read in order, each separator taking a code, as the generators'
/// menus are read ([D226]). `1` (normal) is measured in D171 and `5`
/// (multiply) in D226; the rest follow the menu. Modes the scene has no
/// name for (dissolve, the linear and vivid burns and lights, pin light,
/// hard mix, divide, darker and lighter colour) are reported.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
const STYLE_MODES: &[(i64, &str)] = &[
    (1, "normal"),
    (4, "darken"),
    (5, "multiply"),
    (6, "color-burn"),
    (10, "lighten"),
    (11, "screen"),
    (12, "color-dodge"),
    (13, "add"),
    (16, "overlay"),
    (17, "soft-light"),
    (18, "hard-light"),
    (20, "linear-light"),
    (24, "difference"),
    (25, "exclusion"),
    (26, "subtract"),
    (29, "hue"),
    (30, "saturation"),
    (31, "color"),
    (32, "luminosity"),
];

/// Where an inner glow starts, by the project's codes: its menu, centre
/// then edge.
const GLOW_SOURCES: &[(i64, &str)] = &[(1, "center"), (2, "edge")];

/// Where an outline lies, by the project's codes: its menu, outside,
/// inside, centre.
const OUTLINE_POSITIONS: &[(i64, &str)] = &[(1, "outside"), (2, "inside"), (3, "center")];

/// Common rows of an inset shadow, the angle row given.
macro_rules! inset_style_rows {
    ($angle:expr) => {
        &[
            row(
                "innerShadow/mode2",
                To::Setting("mode", STYLE_MODES),
                Number,
                Absent,
            ),
            row("innerShadow/color", To::Prop("color"), Color, Absent),
            row("innerShadow/opacity", To::Prop("opacity"), Percent, Absent),
            row(
                "innerShadow/useGlobalAngle",
                To::Ignore("global light angle uses the scene default (150° shadow direction)"),
                Number,
                Absent,
            ),
            $angle,
            row("innerShadow/distance", To::Prop("distance"), Number, Absent),
            row("innerShadow/chokeMatte", To::Prop("choke"), Percent, Absent),
            row("innerShadow/blur", To::Prop("size"), Number, Absent),
            row("innerShadow/noise", To::Prop("noise"), Percent, Absent),
        ]
    };
}

/// Inset shadow rows when the style follows the global light angle.
const INSET_STYLE_GLOBAL: &[Row] = inset_style_rows!(row(
    "innerShadow/localLightingAngle",
    To::Ignore("overridden by global lighting angle"),
    LightAngle,
    Absent,
));

/// Inset shadow rows when the style keeps its own angle.
const INSET_STYLE_LOCAL: &[Row] = inset_style_rows!(row(
    "innerShadow/localLightingAngle",
    To::Prop("direction"),
    LightAngle,
    Absent,
));

/// The groups that become scene items, by match name.
pub(super) static KINDS: &[Kind] = &[
    // A colour overlay, the layer style, as a finish laid where the layer
    // lands (D99). The file keeps its opacity in percent, unlike a layer's,
    // and its colour as the style's swatch. Its blend mode, `solidFill/mode2`,
    // is kept apart: the import writes an overlay only by normal, which the
    // style takes when the file leaves the mode out.
    Kind {
        match_name: OVERLAY_STYLE,
        item: "overlay",
        table: &FINISH,
        rows: &[
            row("solidFill/color", To::Prop("color"), Color, Absent),
            row("solidFill/opacity", To::Prop("opacity"), Percent, Absent),
        ],
        parts: &[],
        switch: None,
    },
    // A drop shadow layer style becomes a `shadow` finish laid where the
    // layer lands (D99, D171).
    Kind {
        match_name: SHADOW_STYLE,
        item: "shadow",
        table: &FINISH,
        rows: SHADOW_STYLE_GLOBAL,
        parts: &[],
        switch: Some(Switch {
            match_name: "dropShadow/useGlobalAngle",
            missing: 0.0,
            on: checked,
            off_rows: SHADOW_STYLE_LOCAL,
        }),
    },
    // The other layer styles a finish draws ([D226]): an inset shadow, an
    // outer and an inner glow, and an outline. Their colours, sizes and
    // shares map as the drop shadow's do; a glow's gradient, technique and
    // range are left to the report.
    Kind {
        match_name: "innerShadow/enabled",
        item: "inset-shadow",
        table: &FINISH,
        rows: INSET_STYLE_GLOBAL,
        parts: &[],
        switch: Some(Switch {
            match_name: "innerShadow/useGlobalAngle",
            missing: 0.0,
            on: checked,
            off_rows: INSET_STYLE_LOCAL,
        }),
    },
    Kind {
        match_name: "outerGlow/enabled",
        item: "outer-glow",
        table: &FINISH,
        rows: &[
            row(
                "outerGlow/mode2",
                To::Setting("mode", STYLE_MODES),
                Number,
                Absent,
            ),
            row("outerGlow/color", To::Prop("color"), Color, Absent),
            row("outerGlow/opacity", To::Prop("opacity"), Percent, Absent),
            row("outerGlow/noise", To::Prop("noise"), Percent, Absent),
            row("outerGlow/chokeMatte", To::Prop("spread"), Percent, Absent),
            row("outerGlow/blur", To::Prop("size"), Number, Absent),
            // The share of the blurred edge laid at full strength: the
            // glow's coverage over it, capped at 1 (D316). 50 % when the
            // project leaves it at its default.
            row(
                "outerGlow/range",
                To::Prop("range"),
                Percent,
                Missing::Number(50.0),
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "innerGlow/enabled",
        item: "inner-glow",
        table: &FINISH,
        rows: &[
            row(
                "innerGlow/mode2",
                To::Setting("mode", STYLE_MODES),
                Number,
                Absent,
            ),
            row("innerGlow/color", To::Prop("color"), Color, Absent),
            row("innerGlow/opacity", To::Prop("opacity"), Percent, Absent),
            row("innerGlow/noise", To::Prop("noise"), Percent, Absent),
            row(
                "innerGlow/innerGlowSource",
                To::Setting("source", GLOW_SOURCES),
                Number,
                Absent,
            ),
            row("innerGlow/chokeMatte", To::Prop("choke"), Percent, Absent),
            row("innerGlow/blur", To::Prop("size"), Number, Absent),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "frameFX/enabled",
        item: "outline",
        table: &FINISH,
        rows: &[
            row(
                "frameFX/mode2",
                To::Setting("mode", STYLE_MODES),
                Number,
                Absent,
            ),
            row("frameFX/color", To::Prop("color"), Color, Absent),
            row("frameFX/size", To::Prop("size"), Number, Absent),
            row("frameFX/opacity", To::Prop("opacity"), Percent, Absent),
            row(
                "frameFX/style",
                To::Setting("position", OUTLINE_POSITIONS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // A bevel and emboss layer style becomes a `bevel-emboss` finish laid
    // where the layer lands.
    Kind {
        match_name: BEVEL_EMBOSS_STYLE,
        item: "bevel-emboss",
        table: &FINISH,
        rows: BEVEL_EMBOSS_GLOBAL,
        parts: &[],
        switch: Some(Switch {
            match_name: "bevelEmboss/useGlobalAngle",
            missing: 0.0,
            on: checked,
            off_rows: BEVEL_EMBOSS_LOCAL,
        }),
    },
    // A gradient overlay layer style becomes a `gradient-overlay` finish laid
    // across the layer's landed bounding box.
    Kind {
        match_name: GRADIENT_OVERLAY_STYLE,
        item: "gradient-overlay",
        table: &FINISH,
        rows: &[
            row(
                "gradientFill/mode2",
                To::Setting("mode", SHADOW_STYLE_MODES),
                Number,
                Absent,
            ),
            row("gradientFill/opacity", To::Prop("opacity"), Percent, Absent),
            row("gradientFill/gradient", To::Stops, Number, Absent),
            row(
                "gradientFill/gradientSmoothness",
                To::Ignore("gradient stops interpolate smoothly"),
                Number,
                Absent,
            ),
            row("gradientFill/angle", To::Prop("angle"), Number, Absent),
            row(
                "gradientFill/type",
                To::Setting("style", GRADIENT_OVERLAY_STYLES),
                Number,
                Absent,
            ),
            row(
                "gradientFill/reverse",
                To::Setting("reverse", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "gradientFill/align",
                To::Ignore("gradient aligns to the layer's landed bounds"),
                Number,
                Absent,
            ),
            row("gradientFill/scale", To::Prop("scale"), Percent, Absent),
            row(
                "gradientFill/offset",
                To::Prop("offset"),
                PointPercent,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // A mask: its path in the mask space, which the import scales to the
    // layer's px; its mode and side come from its `mkif`. Its opacity is a
    // fraction in the file, as a layer's is (`0.8` for 80 %), not percent
    // as the effects' and shape items' opacities are.
    Kind {
        match_name: "ADBE Mask Atom",
        item: "mask",
        table: &MASKS,
        rows: &[
            row("ADBE Mask Shape", To::Prop("path"), MASK_PATH, Absent),
            row(
                "ADBE Mask Feather",
                To::Prop("feather"),
                Point,
                Missing::Vector([0.0, 0.0]),
            ),
            row(
                "ADBE Mask Opacity",
                To::Prop("opacity"),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "ADBE Mask Offset",
                To::Prop("expand"),
                Number,
                Missing::Number(0.0),
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Group",
        item: "group",
        table: &SHAPES,
        rows: &VECTOR_TRANSFORM,
        parts: &[
            ("ADBE Vectors Group", Part::Items),
            ("ADBE Vector Transform Group", Part::Rows),
        ],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Shape - Rect",
        item: "rect",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Rect Size",
                To::Prop("size"),
                Point,
                Missing::Vector([100.0, 100.0]),
            ),
            row(
                "ADBE Vector Rect Position",
                To::Prop("position"),
                Point,
                Absent,
            ),
            row(
                "ADBE Vector Rect Roundness",
                To::Prop("round"),
                Number,
                Absent,
            ),
            row(
                SHAPE_DIRECTION,
                To::Setting("direction", SHAPE_DIRECTIONS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Shape - Ellipse",
        item: "ellipse",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Ellipse Size",
                To::Prop("size"),
                Point,
                Missing::Vector([100.0, 100.0]),
            ),
            row(
                "ADBE Vector Ellipse Position",
                To::Prop("position"),
                Point,
                Absent,
            ),
            row(
                SHAPE_DIRECTION,
                To::Setting("direction", SHAPE_DIRECTIONS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Shape - Star",
        item: "star",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Star Type",
                To::Setting("type", STAR_TYPES),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Star Points",
                To::Prop("points"),
                Number,
                Missing::Number(5.0),
            ),
            row(
                "ADBE Vector Star Position",
                To::Prop("position"),
                Point,
                Absent,
            ),
            row(
                "ADBE Vector Star Rotation",
                To::Prop("rotate"),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Star Inner Radius",
                To::Prop("inner-radius"),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Star Outer Radius",
                To::Prop("outer-radius"),
                Number,
                Absent,
            ),
            // The project's match names spell roundness without its second n.
            row(
                "ADBE Vector Star Inner Roundess",
                To::Prop("inner-roundness"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Vector Star Outer Roundess",
                To::Prop("outer-roundness"),
                Percent,
                Absent,
            ),
            row(
                SHAPE_DIRECTION,
                To::Setting("direction", SHAPE_DIRECTIONS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Shape - Group",
        item: "path",
        table: &SHAPES,
        rows: &[
            row("ADBE Vector Shape", To::Prop("path"), Path, Absent),
            row(
                SHAPE_DIRECTION,
                To::Setting("direction", PATH_DIRECTIONS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Graphic - Fill",
        item: "fill",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Fill Color",
                To::Prop("color"),
                Color,
                Missing::Color([1.0, 0.0, 0.0, 1.0]),
            ),
            row(
                "ADBE Vector Fill Opacity",
                To::Prop("opacity"),
                Percent,
                Missing::Number(100.0),
            ),
            row(
                "ADBE Vector Fill Rule",
                To::Setting("rule", FILL_RULES),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Blend Mode",
                To::OnlyDefault("blend mode"),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "ADBE Vector Composite Order",
                To::Setting("composite", COMPOSITES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Graphic - Stroke",
        item: "stroke",
        table: &SHAPES,
        rows: &STROKE_IN_SHARES,
        parts: &[
            (DASHES, Part::Rows),
            (TAPER, Part::Rows),
            (WAVE, Part::Rows),
        ],
        switch: Some(Switch {
            match_name: TAPER_LENGTH_UNITS,
            missing: 1.0,
            on: in_percent,
            off_rows: &STROKE_IN_PX,
        }),
    },
    Kind {
        match_name: "ADBE Vector Graphic - G-Fill",
        item: "gradient-fill",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Grad Type",
                To::Setting("type", GRADIENT_TYPES),
                Number,
                Absent,
            ),
            row(
                own_gradient::PAST_ENDS,
                To::Setting("past-ends", PAST_ENDS),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Grad Start Pt",
                To::Prop("start"),
                Point,
                Absent,
            ),
            row("ADBE Vector Grad End Pt", To::Prop("end"), Point, Absent),
            row(
                "ADBE Vector Grad HiLite Length",
                To::Prop("highlight"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Vector Grad HiLite Angle",
                To::Prop("highlight-angle"),
                Number,
                Absent,
            ),
            row("ADBE Vector Grad Colors", To::Stops, Number, Absent),
            row(
                "ADBE Vector Fill Opacity",
                To::Prop("opacity"),
                Percent,
                Missing::Number(100.0),
            ),
            row(
                "ADBE Vector Fill Rule",
                To::Setting("rule", FILL_RULES),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Blend Mode",
                To::OnlyDefault("blend mode"),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "ADBE Vector Composite Order",
                To::Setting("composite", COMPOSITES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Graphic - G-Stroke",
        item: "gradient-stroke",
        table: &SHAPES,
        rows: &GRADIENT_STROKE_IN_SHARES,
        parts: &[
            (DASHES, Part::Rows),
            (TAPER, Part::Rows),
            (WAVE, Part::Rows),
        ],
        switch: Some(Switch {
            match_name: TAPER_LENGTH_UNITS,
            missing: 1.0,
            on: in_percent,
            off_rows: &GRADIENT_STROKE_IN_PX,
        }),
    },
    Kind {
        match_name: "ADBE Vector Filter - Trim",
        item: "trim",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Trim Start",
                To::Prop("start"),
                Percent,
                Missing::Number(0.0),
            ),
            row(
                "ADBE Vector Trim End",
                To::Prop("end"),
                Percent,
                Missing::Number(100.0),
            ),
            row(
                "ADBE Vector Trim Offset",
                To::Prop("offset"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "ADBE Vector Trim Type",
                To::Setting("mode", TRIM_MODES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - Merge",
        item: "merge",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Merge Type",
                To::Setting("mode", MERGE_MODES),
                Number,
                Absent,
            ),
            row(
                own_merge::START,
                To::Setting("start", MERGE_STARTS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - RC",
        item: "round-corners",
        table: &SHAPES,
        rows: &[row(
            "ADBE Vector RoundCorner Radius",
            To::Prop("radius"),
            Number,
            Missing::Number(10.0),
        )],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - Repeater",
        item: "repeater",
        table: &SHAPES,
        rows: &[
            row(own_text::STAGGER, To::Prop("stagger"), Number, Absent),
            row(
                "ADBE Vector Repeater Copies",
                To::Prop("copies"),
                Number,
                Missing::Number(3.0),
            ),
            row(
                "ADBE Vector Repeater Offset",
                To::Prop("offset"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "ADBE Vector Repeater Order",
                To::Setting("composite", COMPOSITES),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Repeater Anchor",
                To::Prop("anchor"),
                Point,
                Missing::Vector([0.0, 0.0]),
            ),
            // The editor gives a new repeater a position of [100, 0] and
            // stores it; a project that leaves the position out holds the
            // origin (evidence R3).
            row(
                "ADBE Vector Repeater Position",
                To::Prop("position"),
                Point,
                Missing::Vector([0.0, 0.0]),
            ),
            row(
                "ADBE Vector Repeater Scale",
                To::Prop("scale"),
                PointPercent,
                Missing::Vector([100.0, 100.0]),
            ),
            row(
                "ADBE Vector Repeater Rotation",
                To::Prop("rotate"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "ADBE Vector Repeater Opacity 1",
                To::Prop("start-opacity"),
                Percent,
                Missing::Number(100.0),
            ),
            row(
                "ADBE Vector Repeater Opacity 2",
                To::Prop("end-opacity"),
                Percent,
                Missing::Number(100.0),
            ),
        ],
        parts: &[("ADBE Vector Repeater Transform", Part::Rows)],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - Roughen",
        item: "wiggle-paths",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Roughen Size",
                To::Prop("size"),
                Number,
                Missing::Number(10.0),
            ),
            row(
                "ADBE Vector Roughen Detail",
                To::Prop("detail"),
                Number,
                Missing::Number(10.0),
            ),
            row(
                "ADBE Vector Roughen Points",
                To::Setting("points", ZIGZAG_POINTS),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Temporal Freq",
                To::Prop("wiggles"),
                Number,
                Missing::Number(2.0),
            ),
            row(
                "ADBE Vector Correlation",
                To::Prop("correlation"),
                Percent,
                Missing::Number(50.0),
            ),
            row(
                "ADBE Vector Temporal Phase",
                To::Prop("temporal-phase"),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Spatial Phase",
                To::Prop("spatial-phase"),
                Number,
                Absent,
            ),
            row("ADBE Vector Random Seed", To::Prop("seed"), Number, Absent),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - Twist",
        item: "twist",
        table: &SHAPES,
        rows: &[
            row("ADBE Vector Twist Angle", To::Prop("angle"), Number, Absent),
            row(
                "ADBE Vector Twist Center",
                To::Prop("center"),
                Point,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - Zigzag",
        item: "zigzag",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Zigzag Size",
                To::Prop("size"),
                Number,
                Missing::Number(5.0),
            ),
            row(
                "ADBE Vector Zigzag Detail",
                To::Prop("ridges"),
                Number,
                Missing::Number(5.0),
            ),
            row(
                "ADBE Vector Zigzag Points",
                To::Setting("points", ZIGZAG_POINTS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - PB",
        item: "bloat",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector PuckerBloat Amount",
                To::Prop("amount"),
                Percent,
                Absent,
            ),
            row(
                BLOAT_CENTER,
                To::Setting("center", BLOAT_CENTERS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Vector Filter - Offset",
        item: "expand",
        table: &SHAPES,
        rows: &[
            row(
                "ADBE Vector Offset Amount",
                To::Prop("amount"),
                Number,
                Missing::Number(10.0),
            ),
            row(
                "ADBE Vector Offset Line Join",
                To::Setting("join", LINE_JOINS),
                Number,
                Absent,
            ),
            row(
                own_offset::LOOPS,
                To::Setting("loops", OFFSET_LOOPS),
                Number,
                Absent,
            ),
            row(
                "ADBE Vector Offset Miter Limit",
                To::Prop("miter"),
                Number,
                Missing::Number(4.0),
            ),
            row(
                "ADBE Vector Offset Copies",
                To::Prop("copies"),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "ADBE Vector Offset Copy Offset",
                To::Prop("copy-offset"),
                Number,
                Missing::Number(0.0),
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Fill",
        item: "fill",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Fill-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fill-0001",
                To::OnlyDefault("filling only inside a mask"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fill-0007",
                To::Setting("masks", FILL_MASKS),
                Number,
                Parameter,
            ),
            row("ADBE Fill-0002", To::Prop("color"), Color, Parameter),
            row(
                "ADBE Fill-0006",
                To::Setting("inverted", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fill-0003",
                To::OnlyDefault("horizontal feather"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fill-0004",
                To::OnlyDefault("vertical feather"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fill-0005",
                To::Prop("layer-opacity"),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Solid Composite",
        item: "solid-composite",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Solid Composite-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Solid Composite-0001",
                To::Prop("source-opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Solid Composite-0002",
                To::Prop("color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Solid Composite-0003",
                To::Prop("opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Solid Composite-0004",
                To::Setting("mode", SOLID_COMPOSITE_MODES),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Composite",
        item: "composite-original",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Composite-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Composite-0001", To::Prop("opacity"), Percent, Parameter),
            row(
                "CC Composite-0002",
                To::Setting("mode", COMPOSITE_MODES),
                Number,
                Parameter,
            ),
            row(
                "CC Composite-0003",
                To::Setting("rgb-only", ON_OFF),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Text Animator",
        item: "animator",
        table: &ANIMATORS,
        rows: &[
            row("ADBE Text Position 3D", To::Prop("position"), Point, Absent),
            row(
                "ADBE Text Anchor Point 3D",
                To::Prop("anchor"),
                Point,
                Absent,
            ),
            row(
                "ADBE Text Scale 3D",
                To::Prop("scale"),
                PointPercent,
                Absent,
            ),
            row("ADBE Text Rotation", To::Prop("rotate"), Number, Absent),
            row("ADBE Text Rotation X", To::Prop("rotate-x"), Number, Absent),
            row("ADBE Text Rotation Y", To::Prop("rotate-y"), Number, Absent),
            row("ADBE Text Skew", To::Prop("skew"), Number, Absent),
            row(
                "ADBE Text Skew Axis",
                To::Prop("skew-axis"),
                Times(-1.0),
                Absent,
            ),
            row("ADBE Text Blur", To::Prop("blur"), Point, Absent),
            row("ADBE Text Opacity", To::Prop("opacity"), Percent, Absent),
            row("ADBE Text Fill Color", To::Prop("fill"), Color, Absent),
            row(
                "ADBE Text Fill Opacity",
                To::Prop("fill-opacity"),
                Percent,
                Absent,
            ),
            row("ADBE Text Stroke Color", To::Prop("stroke"), Color, Absent),
            row(
                "ADBE Text Stroke Opacity",
                To::Prop("stroke-opacity"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Text Stroke Width",
                To::Prop("stroke-width"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Tracking Amount",
                To::Prop("tracking"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Line Anchor",
                To::Prop("line-anchor"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Text Line Spacing",
                To::Prop("line-spacing"),
                Point,
                Absent,
            ),
            row(
                "ADBE Text Track Type",
                To::OnlyDefaultWith("tracking before and after", "ADBE Text Tracking Amount"),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "ADBE Text Character Change Type",
                To::Setting("char-align", CHARACTER_ALIGNMENTS),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Character Range",
                To::Setting("char-range", CHARACTER_RANGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Character Replace",
                To::Prop("char-value"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Character Offset",
                To::Prop("char-offset"),
                Number,
                Absent,
            ),
            row(own_text::STAGGER, To::Prop("stagger"), Number, Absent),
            row(own_text::TURNS, To::Setting("order", TURNS), Number, Absent),
            row(own_text::ABOUT, To::Setting("about", ABOUT), Number, Absent),
        ],
        parts: &[
            ("ADBE Text Selectors", Part::Items),
            ("ADBE Text Animator Properties", Part::Rows),
        ],
        switch: None,
    },
    Kind {
        match_name: "ADBE Text Selector",
        item: "range",
        table: &SELECTORS,
        rows: &RANGE_IN_PERCENT,
        parts: &[("ADBE Text Range Advanced", Part::Rows)],
        switch: Some(Switch {
            match_name: "ADBE Text Range Units",
            missing: 1.0,
            on: in_percent,
            off_rows: &RANGE_IN_INDEX,
        }),
    },
    Kind {
        match_name: "ADBE Text Wiggly Selector",
        item: "wiggly",
        table: &SELECTORS,
        rows: &[
            row(
                "ADBE Text Selector Mode",
                To::Setting("mode", MODES),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Wiggly Max Amount",
                To::Prop("max"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Text Wiggly Min Amount",
                To::Prop("min"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Text Range Type2",
                To::Setting("by", BASED_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Temporal Freq",
                To::Prop("wiggles"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Character Correlation",
                To::Prop("correlation"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Text Temporal Phase",
                To::Prop("time-phase"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Spatial Phase",
                To::Prop("space-phase"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Wiggly Lock Dim",
                To::Setting("lock", WIGGLY_LOCKS),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Wiggly Random Seed",
                To::Prop("seed"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Text Expressible Selector",
        item: "parts",
        table: &SELECTORS,
        rows: &[
            row(
                "ADBE Text Expressible Amount",
                To::Ignore("written as the selector's parts, one per part of the text"),
                Number,
                Absent,
            ),
            row(
                "ADBE Text Range Type2",
                To::Setting("by", BASED_ON),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Geometry2",
        item: "transform",
        table: &EFFECTS,
        rows: &TRANSFORM_EFFECT_UNIFORM,
        parts: &[],
        switch: Some(Switch {
            match_name: "ADBE Geometry2-0011",
            missing: 1.0,
            on: checked,
            off_rows: &TRANSFORM_EFFECT_APART,
        }),
    },
    // An editing tool's picture in greys, which has no parameters: a tint
    // from black to white, as the scene's rests.
    Kind {
        match_name: "ADBE Black & White",
        item: "tint",
        table: &EFFECTS,
        rows: &[],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Tint",
        item: "tint",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Tint-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Tint-0001", To::Prop("black"), Color, Parameter),
            row("ADBE Tint-0002", To::Prop("white"), Color, Parameter),
            row("ADBE Tint-0003", To::Prop("amount"), Percent, Parameter),
            row(
                "ADBE Tint-0004",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Tritone: the three colours luminance runs through, and how much of
    // the original stays.
    Kind {
        match_name: "ADBE Tritone",
        item: "tritone",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Tritone-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Tritone-0001",
                To::Prop("highlights"),
                Color,
                Parameter,
            ),
            row("ADBE Tritone-0002", To::Prop("midtones"), Color, Parameter),
            row("ADBE Tritone-0003", To::Prop("shadows"), Color, Parameter),
            row("ADBE Tritone-0004", To::Prop("blend"), Percent, Parameter),
        ],
        parts: &[],
        switch: None,
    },
    // Posterize: its levels as they are (D154).
    Kind {
        match_name: "ADBE Posterize",
        item: "posterize",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Posterize-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Posterize-0001", To::Prop("level"), Number, Parameter),
        ],
        parts: &[],
        switch: None,
    },
    // Noise: its amount in percent as a share; Use Color Noise and Clip
    // Result Values as settings, both on unless the project says (D153).
    Kind {
        match_name: "ADBE Noise2",
        item: "add-noise",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Noise2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Noise2-0001", To::Prop("amount"), Percent, Parameter),
            row(
                "ADBE Noise2-0002",
                To::Setting("color", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Noise2-0003",
                To::Setting("clipping", OFF_ON),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Noise (legacy): amount in percent as a share; colour-noise and clipping
    // checkboxes, both on unless the project says (D153, D210).
    Kind {
        match_name: "ADBE Noise",
        item: "add-noise",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Noise-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Noise-0001", To::Prop("amount"), Percent, Parameter),
            row(
                "ADBE Noise-0002",
                To::Setting("color", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Noise-0003",
                To::Setting("clipping", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE HUE SATURATION",
        item: "hue-saturation",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE HUE SATURATION-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0002",
                To::OnlyDefault("hue and saturation of one colour range"),
                Number,
                Parameter,
            ),
            row(
                "ADBE HUE SATURATION-0003",
                To::HueSaturation,
                Number,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0004",
                To::Ignore(MASTER_SLIDER),
                Number,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0005",
                To::Ignore(MASTER_SLIDER),
                Percent,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0006",
                To::Ignore(MASTER_SLIDER),
                Percent,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0007",
                To::Setting("mode", COLORIZE),
                Number,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0008",
                To::Prop("colorize-hue"),
                Number,
                Absent,
            ),
            row(
                "ADBE HUE SATURATION-0009",
                To::Prop("colorize-saturation"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE HUE SATURATION-0010",
                To::Prop("colorize-lightness"),
                Percent,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Color Balance (HLS): legacy master Hue/Lightness/Saturation sliders
    // mapped to `hue-saturation` (D207).
    Kind {
        match_name: "ADBE Color Balance (HLS)",
        item: "hue-saturation",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Color Balance (HLS)-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Color Balance (HLS)-0001",
                To::Prop("hue"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Color Balance (HLS)-0002",
                To::Prop("lightness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Color Balance (HLS)-0003",
                To::Prop("saturation"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "APC Colorama",
        item: "color-cycle",
        table: &EFFECTS,
        rows: &[
            row(
                "APC Colorama-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0003",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0002",
                To::Setting("phase-from", PHASE_LEVELS),
                Number,
                Absent,
            ),
            row("APC Colorama-0004", To::Input, Number, Absent),
            row(
                "APC Colorama-0006",
                To::Setting("add-from", PHASE_LEVELS),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0040",
                To::Setting("add-mode", ADD_MODES),
                Number,
                Absent,
            ),
            row("APC Colorama-0008", To::Prop("shift"), Number, Parameter),
            row(
                "APC Colorama-0015",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0017",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0010",
                To::Ignore(
                    "the preset the stored cycle came from; the stored stops are what draws",
                ),
                Number,
                Absent,
            ),
            row("APC Colorama-0012", To::Cycle, Number, Absent),
            row(
                "APC Colorama-0038",
                To::Prop("repetitions"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0014",
                To::Setting("interpolate", INTERPOLATIONS),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0027",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0029",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0016",
                To::Setting("modify", CYCLE_MODIFIES),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0018",
                To::Setting("modify-alpha", ON_OFF),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0034",
                To::OnlyDefault("a colour cycle that colours the pixels its layer left empty"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0037",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0039",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0020",
                To::OnlyDefault("a colour cycle kept to the pixels near a matching colour"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0022",
                To::OnlyDefault("a colour cycle kept to the pixels near a matching colour"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0024",
                To::OnlyDefault("a colour cycle kept to the pixels near a matching colour"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0026",
                To::OnlyDefault("a colour cycle kept to the pixels near a matching colour"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0049",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0051",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0028",
                To::OnlyDefault("a colour cycle masked by another layer"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "APC Colorama-0030",
                To::OnlyDefault("a colour cycle masked by another layer"),
                Number,
                Parameter,
            ),
            row(
                "APC Colorama-0057",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Colorama-0032",
                To::OnlyDefault("a colour cycle drawn in place of its layer, not over it"),
                Number,
                Parameter,
            ),
            row("APC Colorama-0036", To::Prop("blend"), Percent, Parameter),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE PhotoFilterPS",
        item: "photo-filter",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE PhotoFilterPS-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE PhotoFilterPS-0001",
                To::Ignore("filter preset mirrored in its colour"),
                Number,
                Absent,
            ),
            row(
                "ADBE PhotoFilterPS-0002",
                To::Prop("color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE PhotoFilterPS-0003",
                To::Prop("density"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE PhotoFilterPS-0004",
                To::Setting("preserve-luminosity", ON_OFF),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Light Sweep",
        item: "light-sweep",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Light Sweep-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Light Sweep-0001", To::Prop("center"), Point, Parameter),
            row(
                "CC Light Sweep-0002",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "CC Light Sweep-0003",
                To::Setting("shape", LIGHT_SWEEP_SHAPES),
                Number,
                Parameter,
            ),
            row("CC Light Sweep-0004", To::Prop("width"), Number, Parameter),
            row(
                "CC Light Sweep-0005",
                To::Prop("intensity"),
                Percent,
                Parameter,
            ),
            row(
                "CC Light Sweep-0006",
                To::Prop("edge-intensity"),
                Percent,
                Parameter,
            ),
            row(
                "CC Light Sweep-0007",
                To::Prop("edge-thickness"),
                Number,
                Parameter,
            ),
            row("CC Light Sweep-0008", To::Prop("color"), Color, Parameter),
            row(
                "CC Light Sweep-0009",
                To::Setting("reception", LIGHT_SWEEP_RECEPTION),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Brightness & Contrast 2",
        item: "brightness-contrast",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Brightness & Contrast 2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Brightness & Contrast 2-0001",
                To::Prop("brightness"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Brightness & Contrast 2-0002",
                To::Prop("contrast"),
                Percent,
                Absent,
            ),
            row(
                "ADBE Brightness & Contrast 2-0003",
                To::Setting("legacy", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Exposure2",
        item: "exposure",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Exposure2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0001",
                To::OnlyDefault("exposure per channel"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Exposure2-0002",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0006",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0011",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0012",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0017",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0021",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("ADBE Exposure2-0003", To::Prop("exposure"), Number, Absent),
            row("ADBE Exposure2-0004", To::Prop("offset"), Number, Absent),
            row("ADBE Exposure2-0005", To::Prop("gamma"), Number, Absent),
            row(
                "ADBE Exposure2-0008",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0009",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0010",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0013",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0014",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0015",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0018",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0019",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0020",
                To::Ignore("a channel's own exposure, which the master channel does not use"),
                Number,
                Absent,
            ),
            row(
                "ADBE Exposure2-0022",
                To::Setting("space", EXPOSURE_SPACES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Easy Levels2",
        item: "levels",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Easy Levels2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0001",
                To::Ignore(PANEL_CHANNEL),
                Number,
                Absent,
            ),
            row("ADBE Easy Levels2-0002", To::Levels, Number, Absent),
            row(
                "ADBE Easy Levels2-0003",
                To::Ignore(PANEL_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0004",
                To::Ignore(PANEL_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0005",
                To::Ignore(PANEL_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0006",
                To::Ignore(PANEL_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0007",
                To::Ignore(PANEL_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0008",
                To::Ignore("clipping, which an 8-bit project does and the scene always does"),
                Number,
                Absent,
            ),
            row(
                "ADBE Easy Levels2-0009",
                To::Ignore("clipping, which an 8-bit project does and the scene always does"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Pro Levels2",
        item: "levels",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Pro Levels2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0001",
                To::Ignore(PANEL_CHANNEL),
                Number,
                Absent,
            ),
            row("ADBE Pro Levels2-0002", To::Levels, Number, Absent),
            row(
                "ADBE Pro Levels2-0003",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0004",
                To::Prop("input-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0005",
                To::Prop("input-white"),
                Number,
                Absent,
            ),
            row("ADBE Pro Levels2-0006", To::Prop("gamma"), Number, Absent),
            row(
                "ADBE Pro Levels2-0007",
                To::Prop("output-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0008",
                To::Prop("output-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0009",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0010",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0011",
                To::ChannelLevel("red", "input-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0012",
                To::ChannelLevel("red", "input-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0013",
                To::ChannelLevel("red", "gamma"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0014",
                To::ChannelLevel("red", "output-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0015",
                To::ChannelLevel("red", "output-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0017",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0018",
                To::ChannelLevel("green", "input-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0019",
                To::ChannelLevel("green", "input-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0020",
                To::ChannelLevel("green", "gamma"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0021",
                To::ChannelLevel("green", "output-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0022",
                To::ChannelLevel("green", "output-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0023",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0024",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0025",
                To::ChannelLevel("blue", "input-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0026",
                To::ChannelLevel("blue", "input-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0027",
                To::ChannelLevel("blue", "gamma"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0028",
                To::ChannelLevel("blue", "output-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0029",
                To::ChannelLevel("blue", "output-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0030",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0031",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0032",
                To::ChannelLevel("alpha", "input-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0033",
                To::ChannelLevel("alpha", "input-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0034",
                To::ChannelLevel("alpha", "gamma"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0035",
                To::ChannelLevel("alpha", "output-black"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0036",
                To::ChannelLevel("alpha", "output-white"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0037",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0038",
                To::Ignore("clipping, which an 8-bit project does and the scene always does"),
                Number,
                Absent,
            ),
            row(
                "ADBE Pro Levels2-0039",
                To::Ignore("clipping, which an 8-bit project does and the scene always does"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Mosaic",
        item: "mosaic",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Mosaic-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Mosaic-0001", To::Prop("columns"), Number, Parameter),
            row("ADBE Mosaic-0002", To::Prop("rows"), Number, Parameter),
            row(
                "ADBE Mosaic-0003",
                To::Setting("color", BLOCK_COLORS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Extract",
        item: "extract",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Extract-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Extract-0001",
                To::Ignore("the histogram the panel shows"),
                Number,
                Absent,
            ),
            row(
                "ADBE Extract-0002",
                To::Setting("channel", EXTRACT_CHANNELS),
                Number,
                Absent,
            ),
            row("ADBE Extract-0003", To::Prop("black"), Number, Parameter),
            row("ADBE Extract-0004", To::Prop("white"), Number, Parameter),
            row(
                "ADBE Extract-0005",
                To::Prop("black-softness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Extract-0006",
                To::Prop("white-softness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Extract-0007",
                To::Setting("keep", EXTRACT_KEEPS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Linear Color Key2",
        item: "color-key",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Linear Color Key2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Linear Color Key2-0001",
                To::Ignore("a thumbnail of the key in the effect's panel"),
                Number,
                Absent,
            ),
            row(
                "ADBE Linear Color Key2-0002",
                To::OnlyDefault("a view of the source or the matte alone, for setting the key up"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Linear Color Key2-0003",
                To::Prop("color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Linear Color Key2-0004",
                To::Setting("match", KEY_MATCHES),
                Number,
                Absent,
            ),
            row(
                "ADBE Linear Color Key2-0005",
                To::Prop("tolerance"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Linear Color Key2-0006",
                To::Prop("softness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Linear Color Key2-0007",
                To::Setting("operation", KEY_OPERATIONS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Invert",
        item: "invert",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Invert-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Invert-0001",
                To::Setting("channel", CHANNELS),
                Number,
                Absent,
            ),
            row("ADBE Invert-0002", To::Prop("blend"), Percent, Absent),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Star Burst",
        item: "starfield",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Star Burst-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Star Burst-0001", To::Prop("scatter"), Number, Parameter),
            row("CC Star Burst-0002", To::Prop("speed"), Number, Parameter),
            row("CC Star Burst-0003", To::Prop("phase"), Number, Parameter),
            row("CC Star Burst-0004", To::Prop("spacing"), Number, Parameter),
            row("CC Star Burst-0005", To::Prop("size"), Number, Parameter),
            row("CC Star Burst-0006", To::Prop("blend"), Number, Parameter),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Particle Systems II",
        item: "particles",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Particle Systems II-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0001",
                To::Prop("rate"),
                Times(CC_RATE),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0002",
                To::Prop("longevity"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0003",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0004",
                To::Prop("position"),
                Point,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0005",
                To::Prop("radius-x"),
                Times(CC_RADIUS),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0006",
                To::Prop("radius-y"),
                Times(CC_RADIUS),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0008",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0009",
                To::Setting("animation", CC_ANIMATIONS),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0010",
                To::Prop("velocity"),
                Times(CC_SPEED),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0011",
                To::Prop("inherit-velocity"),
                Percent,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0012",
                To::Prop("gravity"),
                Times(CC_GRAVITY),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0013",
                To::Prop("resistance"),
                Times(CC_RESISTANCE),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0014",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0015",
                To::Prop("extra"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0017",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            // Left out, it is the effect's default, Line (1).
            row(
                "CC Particle Systems II-0018",
                To::Setting("shape", CC_SHAPES),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "CC Particle Systems II-0019",
                To::Prop("birth-size"),
                Times(CC_SIZE),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0020",
                To::Prop("death-size"),
                Times(CC_SIZE),
                Parameter,
            ),
            row(
                "CC Particle Systems II-0021",
                To::Prop("size-variation"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0022",
                To::Setting("opacity-map", CC_OPACITY_MAPS),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0023",
                To::Prop("max-opacity"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0029",
                To::OnlyDefault("volume shading of particles"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0024",
                To::OnlyDefault("a colour map other than birth to death"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0025",
                To::Prop("birth-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0026",
                To::Prop("death-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle Systems II-0028",
                To::Setting("transfer", CC_TRANSFERS),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0027",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle Systems II-0030",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Channel Combiner",
        item: "channel-combiner",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Channel Combiner-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Channel Combiner-0001",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Channel Combiner-0002",
                To::OnlyDefault("a second source layer in channel combiner"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Combiner-0003",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Channel Combiner-0004",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Channel Combiner-0005",
                To::Setting("from", CHANNEL_COMBINER_FROM),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Combiner-0006",
                To::Setting("to", CHANNEL_COMBINER_TO),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Combiner-0007",
                To::Setting("inverted", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Combiner-0008",
                To::Setting("solid-alpha", OFF_ON),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Remove Color Matting",
        item: "remove-color-matting",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Remove Color Matting-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Remove Color Matting-0001",
                To::Prop("background"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Remove Color Matting-0002",
                To::Setting("clipping", ON_OFF),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CS CrossBlur",
        item: "cross-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "CS CrossBlur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CS CrossBlur-0001", To::Prop("radius-x"), Number, Parameter),
            row("CS CrossBlur-0002", To::Prop("radius-y"), Number, Parameter),
            row(
                "CS CrossBlur-0003",
                To::Setting("transfer", CROSS_BLUR_TRANSFERS),
                Number,
                Parameter,
            ),
            row(
                "CS CrossBlur-0004",
                To::Setting("edges", EDGES),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Spotlight",
        item: "spotlight",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Spotlight-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Spotlight-0001", To::Prop("from"), Point, Parameter),
            row("CC Spotlight-0002", To::Prop("to"), Point, Parameter),
            row("CC Spotlight-0003", To::Prop("height"), Number, Parameter),
            row(
                "CC Spotlight-0004",
                To::Prop("cone-angle"),
                Number,
                Parameter,
            ),
            row(
                "CC Spotlight-0005",
                To::Prop("edge-softness"),
                Number,
                Parameter,
            ),
            row("CC Spotlight-0006", To::Prop("color"), Color, Parameter),
            row(
                "CC Spotlight-0007",
                To::Prop("intensity"),
                Percent,
                Parameter,
            ),
            row(
                "CC Spotlight-0008",
                To::Setting("render", SPOTLIGHT_RENDERS),
                Number,
                Parameter,
            ),
            row("CC Spotlight-0009", To::Ignore("gel layer"), Number, Absent),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CS Vignette",
        item: "vignette",
        table: &EFFECTS,
        rows: &[
            row(
                "CS Vignette-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CS Vignette-0001", To::Prop("amount"), Percent, Parameter),
            row(
                "CS Vignette-0002",
                To::Prop("angle-of-view"),
                Number,
                Parameter,
            ),
            row("CS Vignette-0003", To::Prop("center"), Point, Parameter),
            row(
                "CS Vignette-0005",
                To::Prop("pin-highlights"),
                Percent,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Cartoonify",
        item: "cartoon",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Cartoonify-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cartoonify-0001",
                To::Setting("render", CARTOON_RENDERS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0002",
                To::Prop("detail-radius"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0003",
                To::Prop("detail-threshold"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0004",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cartoonify-0005",
                To::Prop("shading-steps"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0006",
                To::Prop("shading-smoothness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cartoonify-0008",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cartoonify-0009",
                To::Prop("edge-threshold"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0010",
                To::Prop("edge-width"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0011",
                To::Prop("edge-softness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0012",
                To::Prop("edge-opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0013",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cartoonify-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cartoonify-0015",
                To::Prop("edge-enhancement"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0016",
                To::Prop("edge-black-level"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0017",
                To::Prop("edge-contrast"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cartoonify-0018",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Timecode",
        item: "timecode",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Timecode-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Timecode-0002",
                To::Setting("display", TIMECODE_DISPLAYS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Timecode-0009",
                To::Setting("source", TIMECODE_SOURCES),
                Number,
                Parameter,
            ),
            row(
                "ADBE Timecode-0013",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Timecode-0003",
                To::Prop("time-units"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Timecode-0008",
                To::Setting("drop-frame", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Timecode-0004",
                To::Prop("starting-frame"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Timecode-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("ADBE Timecode-0005", To::Prop("position"), Point, Parameter),
            row("ADBE Timecode-0006", To::Prop("size"), Number, Parameter),
            row("ADBE Timecode-0007", To::Prop("color"), Color, Parameter),
            row(
                "ADBE Timecode-0010",
                To::Setting("show-box", ON_OFF),
                Number,
                Parameter,
            ),
            row(
                "ADBE Timecode-0011",
                To::Prop("box-color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Timecode-0012",
                To::Prop("opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Timecode-0015",
                To::Setting("composite", ON_OFF),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Particle World",
        item: "particle-world",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Particle World-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0003",
                To::Ignore("floor plane position"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0004",
                To::Prop("rate"),
                Times(CC_WORLD_RATE),
                Parameter,
            ),
            row(
                "CC Particle World-0005",
                To::Prop("longevity"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0006",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0007",
                To::Prop("position-x"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0008",
                To::Prop("position-y"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0009",
                To::Prop("position-z"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0010",
                To::Prop("radius-x"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0011",
                To::Prop("radius-y"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0012",
                To::Prop("radius-z"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0013",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0015",
                To::Setting("animation", CC_WORLD_ANIMATIONS),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0016",
                To::Prop("velocity"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0017",
                To::Ignore("producer motion inheritance uses static birth velocity"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0018",
                To::Prop("gravity"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0019",
                To::Prop("extra"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0020",
                To::Prop("extra-angle"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0021",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0022",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0023",
                To::Setting("shape", CC_WORLD_SHAPES),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0024",
                To::Prop("birth-size"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0025",
                To::Prop("death-size"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0026",
                To::Prop("size-variation"),
                Percent,
                Parameter,
            ),
            row(
                "CC Particle World-0027",
                To::Prop("max-opacity"),
                Percent,
                Parameter,
            ),
            row(
                "CC Particle World-0028",
                To::Setting("color-map", CC_WORLD_COLOR_MAPS),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0029",
                To::Prop("birth-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0030",
                To::Prop("death-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0031",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0032",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0033",
                To::Prop("camera-distance"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0034",
                To::Prop("camera-rotation-x"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0035",
                To::Prop("camera-rotation-y"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0036",
                To::Prop("camera-rotation-z"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0037",
                To::Prop("camera-fov"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0038",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0039",
                To::Setting("transfer", CC_TRANSFERS),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0040",
                To::Ignore("approximate volume shading uses unshaded particles"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0041",
                To::Prop("resistance"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0042",
                To::Prop("initial-rotation"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0043",
                To::Prop("rotation-speed"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0044",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("CC Particle World-0045", To::Input, Number, Absent),
            row(
                "CC Particle World-0046",
                To::Ignore("texture scatter uses particle centre"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0047",
                To::Ignore("texture samples current frame"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0048",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0049",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0050",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0051",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0052",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0053",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0054",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0055",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0056",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0057",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0058",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0059",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0060",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0061",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0062",
                To::Ignore("viewport grid and guides"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0063",
                To::Ignore("floor options group"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0064",
                To::Ignore("particle visibility option"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0065",
                To::Ignore("render animation option"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0066",
                To::Ignore("floor action option"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0067",
                To::Ignore("floor bounciness option"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0068",
                To::Ignore("floor random bounciness option"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0069",
                To::Ignore("floor bounce spread option"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0070",
                To::Ignore("floor options group"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0071",
                To::Ignore("rotation axis mode"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0072",
                To::Ignore("opacity map curve uses default envelope"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0073",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0074",
                To::Prop("custom-birth-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0075",
                To::Prop("custom-25-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0076",
                To::Prop("custom-50-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0077",
                To::Prop("custom-75-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0078",
                To::Prop("custom-death-color"),
                Color,
                Parameter,
            ),
            row(
                "CC Particle World-0079",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0080",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0081",
                To::Ignore("depth cue options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0082",
                To::Ignore("depth cue options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0083",
                To::Ignore("depth cue options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0084",
                To::Ignore("depth cue options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0085",
                To::Ignore("depth cue options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0086",
                To::Ignore("light direction options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0087",
                To::Ignore("light direction options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0088",
                To::Ignore("light direction options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0089",
                To::Ignore("light direction options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0090",
                To::Ignore("light direction options"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0091",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0092",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0093",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0094",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0095",
                To::Prop("axis-x"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0096",
                To::Prop("axis-y"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0097",
                To::Prop("axis-z"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0098",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0099",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0100",
                To::Prop("gravity-x"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0101",
                To::Prop("gravity-y"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0102",
                To::Prop("gravity-z"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0103",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Particle World-0104",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
            row(
                "CC Particle World-0105",
                To::Ignore("disabled parameter separator"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Displacement Map",
        item: "displacement-map",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Displacement Map-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Displacement Map-0001", To::Input, Number, Absent),
            row(
                "ADBE Displacement Map-0002",
                To::Setting("horizontal-from", MAP_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Displacement Map-0003",
                To::Prop("horizontal"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Displacement Map-0004",
                To::Setting("vertical-from", MAP_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Displacement Map-0005",
                To::Prop("vertical"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Displacement Map-0006",
                To::Setting("behaviour", MAP_BEHAVIOURS),
                Number,
                Absent,
            ),
            row(
                "ADBE Displacement Map-0007",
                To::Setting("edges", MAP_EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Displacement Map-0008",
                To::Ignore(
                    "whether the layer grows to hold what moves past it; the frame holds it",
                ),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Blobbylize",
        item: "blob",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Blobbylize-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Blobbylize-0001",
                To::Ignore("a heading of its controls"),
                Number,
                Absent,
            ),
            row("CC Blobbylize-0002", To::Input, Number, Absent),
            row(
                "CC Blobbylize-0003",
                To::Setting("level", BLOB_LEVELS),
                Number,
                Parameter,
            ),
            row(
                "CC Blobbylize-0004",
                To::Prop("softness"),
                Number,
                Parameter,
            ),
            row(
                "CC Blobbylize-0005",
                To::Prop("cut-away"),
                Number,
                Parameter,
            ),
            row(
                "CC Blobbylize-0006",
                To::Ignore("a heading of its controls"),
                Number,
                Absent,
            ),
            row(
                "CC Blobbylize-0007",
                To::Ignore("a heading of its controls"),
                Number,
                Absent,
            ),
            row(
                "CC Blobbylize-0022",
                To::OnlyDefault("the composition's lights instead of the effect's own"),
                Number,
                Parameter,
            ),
            row(
                "CC Blobbylize-0008",
                To::Prop("intensity"),
                Number,
                Parameter,
            ),
            row("CC Blobbylize-0009", To::Prop("color"), Color, Parameter),
            row(
                "CC Blobbylize-0010",
                To::OnlyDefault("a light at a point rather than a distant one"),
                Number,
                Parameter,
            ),
            row("CC Blobbylize-0011", To::Prop("height"), Number, Parameter),
            row(
                "CC Blobbylize-0012",
                To::Ignore("where a light at a point stands; the light is distant"),
                Number,
                Absent,
            ),
            row(
                "CC Blobbylize-0013",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "CC Blobbylize-0014",
                To::Ignore("a heading of its controls"),
                Number,
                Absent,
            ),
            row(
                "CC Blobbylize-0015",
                To::Ignore("a heading of its controls"),
                Number,
                Absent,
            ),
            row("CC Blobbylize-0016", To::Prop("ambient"), Number, Parameter),
            row("CC Blobbylize-0017", To::Prop("diffuse"), Number, Parameter),
            row(
                "CC Blobbylize-0018",
                To::Prop("specular"),
                Number,
                Parameter,
            ),
            row(
                "CC Blobbylize-0019",
                To::Prop("roughness"),
                Number,
                Parameter,
            ),
            row("CC Blobbylize-0020", To::Prop("metal"), Number, Parameter),
            row(
                "CC Blobbylize-0021",
                To::Ignore("a heading of its controls"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Set Matte3",
        item: "set-matte",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Set Matte3-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Set Matte3-0001", To::Input, Number, Absent),
            row(
                "ADBE Set Matte3-0002",
                To::Setting("channel", MATTE_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Set Matte3-0003",
                To::Setting("inverted", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE Set Matte3-0004",
                To::Setting("behaviour", MATTE_LAYS),
                Number,
                Absent,
            ),
            row(
                "ADBE Set Matte3-0005",
                To::Setting("composite", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE Set Matte3-0006",
                To::Setting("premultiply", OFF_ON),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Shift Channels",
        item: "shift-channels",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Shift Channels-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Shift Channels-0001",
                To::Setting("alpha-from", SHIFT_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Shift Channels-0002",
                To::Setting("red-from", SHIFT_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Shift Channels-0003",
                To::Setting("green-from", SHIFT_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Shift Channels-0004",
                To::Setting("blue-from", SHIFT_LEVELS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE AudSpect",
        item: "audio-spectrum",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE AudSpect-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE AudSpect-0001", To::Input, Number, Absent),
            row("ADBE AudSpect-0002", To::Prop("start"), Point, Parameter),
            row("ADBE AudSpect-0003", To::Prop("end"), Point, Parameter),
            row("ADBE AudSpect-0004", To::Outline, Number, Absent),
            row(
                "ADBE AudSpect-0005",
                To::Setting("path", AUDIO_PATHS),
                Number,
                Absent,
            ),
            row("ADBE AudSpect-0006", To::Prop("from"), Number, Parameter),
            row("ADBE AudSpect-0007", To::Prop("to"), Number, Parameter),
            row("ADBE AudSpect-0008", To::Prop("bands"), Number, Parameter),
            row("ADBE AudSpect-0009", To::Prop("height"), Number, Parameter),
            row(
                "ADBE AudSpect-0010",
                To::Prop("duration"),
                Number,
                Parameter,
            ),
            row("ADBE AudSpect-0011", To::Prop("offset"), Number, Parameter),
            row(
                "ADBE AudSpect-0012",
                To::Prop("thickness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AudSpect-0013",
                To::Prop("softness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE AudSpect-0014",
                To::Prop("inside-color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE AudSpect-0015",
                To::Prop("outside-color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE AudSpect-0016",
                To::Setting("blend-overlapping", OFF_ON),
                Number,
                Missing::Number(0.0),
            ),
            row("ADBE AudSpect-0017", To::Prop("hue"), Number, Parameter),
            row(
                "ADBE AudSpect-0018",
                To::OnlyDefault("a hue that starts at the loudest band"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "ADBE AudSpect-0019",
                To::Setting("symmetry", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE AudSpect-0020",
                To::Setting("display", AUDIO_DISPLAYS),
                Number,
                Absent,
            ),
            row(
                "ADBE AudSpect-0021",
                To::Setting("side", AUDIO_SIDES),
                Number,
                Absent,
            ),
            row(
                "ADBE AudSpect-0022",
                To::Setting("average", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE AudSpect-0023",
                To::Setting("composite", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Tile",
        item: "motion-tile",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Tile-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Tile-0001", To::Prop("center"), Point, Parameter),
            row("ADBE Tile-0002", To::Prop("tile-width"), Percent, Parameter),
            row(
                "ADBE Tile-0003",
                To::Prop("tile-height"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Tile-0004",
                To::Prop("output-width"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Tile-0005",
                To::Prop("output-height"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Tile-0006",
                To::Setting("edges", TILE_EDGES),
                Number,
                Absent,
            ),
            row("ADBE Tile-0007", To::Prop("phase"), Number, Parameter),
            row(
                "ADBE Tile-0008",
                To::Setting("shift", TILE_SHIFTS),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Offset",
        item: "wrap",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Offset-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Offset-0001", To::Prop("to"), Point, Parameter),
            row("ADBE Offset-0002", To::Prop("blend"), Number, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Turbulent Displace",
        item: "turbulent-displace",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Turbulent Displace-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Turbulent Displace-0001",
                To::Setting("displacement", DISPLACEMENTS),
                Number,
                Absent,
            ),
            row(
                "ADBE Turbulent Displace-0002",
                To::Prop("amount"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0003",
                To::Prop("size"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0004",
                To::Prop("offset"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0005",
                To::Prop("complexity"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0006",
                To::Prop("evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Turbulent Displace-0008",
                To::OnlyDefault("a cycled evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0009",
                To::Ignore("the cycle of a cycled evolution, which is reported on its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Turbulent Displace-0010",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0011",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Turbulent Displace-0012",
                To::Setting("pinning", PINNINGS),
                Number,
                Absent,
            ),
            row(
                "ADBE Turbulent Displace-0013",
                To::Setting("resize", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Turbulent Displace-0014",
                To::Ignore("antialiasing; the scene reads between pixels"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Light Burst 2.5",
        item: "light-burst",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Light Burst 2.5-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Light Burst 2.5-0001",
                To::Prop("center"),
                Point,
                Parameter,
            ),
            row(
                "CC Light Burst 2.5-0002",
                To::Prop("intensity"),
                Number,
                Parameter,
            ),
            row(
                "CC Light Burst 2.5-0003",
                To::Prop("ray-length"),
                Number,
                Parameter,
            ),
            row(
                "CC Light Burst 2.5-0004",
                To::Setting("burst", &[(1, "straight"), (2, "fade"), (3, "center")]),
                Number,
                Absent,
            ),
            row(
                "CC Light Burst 2.5-0005",
                To::Setting("halo", &[(0, "off"), (1, "on")]),
                Number,
                Absent,
            ),
            row(
                "CC Light Burst 2.5-0006",
                To::Setting("colorize", &[(0, "off"), (1, "on")]),
                Number,
                Absent,
            ),
            row(
                "CC Light Burst 2.5-0007",
                To::Prop("color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Broadcast Colors",
        item: "broadcast-colors",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Broadcast Colors-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Broadcast Colors-0001",
                To::Setting("locale", &[(1, "ntsc"), (2, "pal")]),
                Number,
                Absent,
            ),
            row(
                "ADBE Broadcast Colors-0002",
                To::Setting(
                    "action",
                    &[
                        (1, "reduce-luminance"),
                        (2, "reduce-saturation"),
                        (3, "key-out-unsafe"),
                        (4, "key-out-safe"),
                    ],
                ),
                Number,
                Absent,
            ),
            row(
                "ADBE Broadcast Colors-0003",
                To::Prop("max-amplitude"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Median",
        item: "median",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Median-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Median-0001", To::Prop("radius"), Number, Parameter),
            row(
                "ADBE Median-0002",
                To::Setting("alpha", &[(0, "off"), (1, "on")]),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Scale Wipe",
        item: "scale-wipe",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Scale Wipe-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Scale Wipe-0001", To::Prop("stretch"), Number, Parameter),
            row("CC Scale Wipe-0002", To::Prop("center"), Point, Parameter),
            row(
                "CC Scale Wipe-0003",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Twirl",
        item: "twirl",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Twirl-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Twirl-0001", To::Prop("angle"), Number, Parameter),
            row("ADBE Twirl-0002", To::Prop("radius"), Number, Parameter),
            row("ADBE Twirl-0003", To::Prop("center"), Point, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Scatter",
        item: "pixel-scatter",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Scatter-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Scatter-0001", To::Prop("amount"), Number, Parameter),
            row(
                "ADBE Scatter-0002",
                To::Setting(
                    "dimensions",
                    &[(1, "both"), (2, "horizontal"), (3, "vertical")],
                ),
                Number,
                Absent,
            ),
            row(
                "ADBE Scatter-0003",
                To::Setting("randomize", &[(0, "off"), (1, "on")]),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Ripple",
        item: "ripple",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Ripple-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Ripple-0001", To::Prop("radius"), Number, Parameter),
            row("ADBE Ripple-0002", To::Prop("center"), Point, Parameter),
            row(
                "ADBE Ripple-0003",
                To::Setting("conversion", &[(1, "asymmetric"), (2, "symmetric")]),
                Number,
                Absent,
            ),
            row(
                "ADBE Ripple-0004",
                To::Prop("wave-speed"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Ripple-0005",
                To::Prop("wave-width"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Ripple-0006",
                To::Prop("wave-height"),
                Number,
                Parameter,
            ),
            row("ADBE Ripple-0007", To::Prop("phase"), Number, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Wave Warp",
        item: "wave-warp",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Wave Warp-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Wave Warp-0001",
                To::Setting("shape", WAVE_SHAPES),
                Number,
                Absent,
            ),
            row("ADBE Wave Warp-0002", To::Prop("height"), Number, Parameter),
            row("ADBE Wave Warp-0003", To::Prop("width"), Number, Parameter),
            row(
                "ADBE Wave Warp-0004",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row("ADBE Wave Warp-0005", To::Prop("speed"), Number, Parameter),
            row(
                "ADBE Wave Warp-0006",
                To::Setting("pinning", WAVE_PINNINGS),
                Number,
                Absent,
            ),
            row("ADBE Wave Warp-0007", To::Prop("phase"), Number, Parameter),
            row(
                "ADBE Wave Warp-0008",
                To::Ignore("antialiasing; the scene reads between pixels"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Mirror",
        item: "mirror",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Mirror-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Mirror-0001", To::Prop("center"), Point, Parameter),
            row("ADBE Mirror-0002", To::Prop("angle"), Number, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Spherize: a radius in px and the sphere's centre, a point of the layer.
    Kind {
        match_name: "ADBE Spherize",
        item: "spherize",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Spherize-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Spherize-0001", To::Prop("radius"), Number, Parameter),
            row("ADBE Spherize-0002", To::Prop("center"), Point, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // CC Lens: its centre a point of the layer, its Size a radius in px of
    // the layer's effect space, its convergence in percent as a share
    // (D156).
    Kind {
        match_name: "CC Lens",
        item: "lens",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Lens-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Lens-0001", To::Prop("center"), Point, Parameter),
            row(
                "CC Lens-0002",
                To::Prop("radius"),
                OfDiagonal(LENS_RADIUS_PER_SIZE),
                Parameter,
            ),
            row("CC Lens-0003", To::Prop("convergence"), Percent, Parameter),
        ],
        parts: &[],
        switch: None,
    },
    // CC Page Turn, as its Classic UI sets it: the fold line through Fold
    // Position across Fold Direction, the curl's radius in px of the layer,
    // and only the front of the page drawn (D230).
    Kind {
        match_name: "CC Page Turn",
        item: "page-turn",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Page Turn-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Page Turn-0008",
                To::Setting("controls", PAGE_TURN_CONTROLS),
                Number,
                Parameter,
            ),
            row("CC Page Turn-0001", To::Prop("position"), Point, Parameter),
            row(
                "CC Page Turn-0002",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row("CC Page Turn-0003", To::Prop("radius"), Number, Parameter),
            row(
                "CC Page Turn-0004",
                To::Ignore("the light on the curl, which the scene leaves unlit"),
                Number,
                Absent,
            ),
            row(
                "CC Page Turn-0007",
                To::OnlyAt(3, "the back of a turned page (drawn as nothing)"),
                Number,
                Parameter,
            ),
            row(
                "CC Page Turn-0005",
                To::Ignore("the back of the page, which only its front is drawn without"),
                Number,
                Absent,
            ),
            row(
                "CC Page Turn-0009",
                To::Ignore("the back of the page, which only its front is drawn without"),
                Number,
                Absent,
            ),
            row(
                "CC Page Turn-0006",
                To::Ignore("the back of the page, which only its front is drawn without"),
                Color,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Polar Coordinates",
        item: "polar-coordinates",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Polar Coordinates-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Polar Coordinates-0001",
                To::Prop("interpolation"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Polar Coordinates-0002",
                To::Setting("conversion", POLAR_CONVERSIONS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Optics Compensation",
        item: "lens-distortion",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Optics Compensation-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Optics Compensation-0001",
                To::Prop("field-of-view"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Optics Compensation-0002",
                To::Setting("distortion", LENS_DISTORTIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Optics Compensation-0003",
                To::Setting("field", LENS_FIELDS),
                Number,
                Absent,
            ),
            row(
                "ADBE Optics Compensation-0004",
                To::Prop("center"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Optics Compensation-0005",
                To::OnlyDefault("a lens fitted to keep the most pixels"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Optics Compensation-0006",
                To::Setting("grow", LENS_GROWTHS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE BEZMESH",
        item: "bezier-warp",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE BEZMESH-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE BEZMESH-0001",
                To::Prop("top-left"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0002",
                To::Prop("top-handle-left"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0003",
                To::Prop("top-handle-right"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0004",
                To::Prop("top-right"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0005",
                To::Prop("right-handle-top"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0006",
                To::Prop("right-handle-bottom"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0007",
                To::Prop("bottom-right"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0008",
                To::Prop("bottom-handle-right"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0009",
                To::Prop("bottom-handle-left"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0010",
                To::Prop("bottom-left"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0011",
                To::Prop("left-handle-bottom"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0012",
                To::Prop("left-handle-top"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE BEZMESH-0014",
                To::Ignore(
                    "how finely the warp is cut into flat pieces; the scene draws it smooth",
                ),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Corner pin ([D89]): each corner a point of the layer's effect space,
    // taken as the px it moves from where it rests; the project lists the
    // lower left before the lower right.
    //
    // [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    // CC Slant ([D178]): the layer's box leant sideways over its bottom
    // edge, the top moving right by the slant as a share of the height.
    //
    // [D178]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D178-slant-shears-the-box-above-its-floor.md
    Kind {
        match_name: "CC Slant",
        item: "slant",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Slant-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Slant-0001", To::Prop("lean"), Percent, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Basic 3D ([D177]): the layer's box turned by its swivel, then its
    // tilt, seen from the default camera. Its distance to the image moves
    // the plane along the view, read only at its rest.
    //
    // [D177]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D177-swivel-tilt-turns-the-layer-plane-before-a-default-camera.md
    Kind {
        match_name: "ADBE Basic 3D",
        item: "swivel-tilt",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Basic 3D-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Basic 3D-0001", To::Prop("swivel"), Number, Parameter),
            row("ADBE Basic 3D-0002", To::Prop("tilt"), Number, Parameter),
            row(
                "ADBE Basic 3D-0003",
                To::OnlyDefault("a distance to the image other than the default camera's"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "ADBE Basic 3D-0004",
                To::OnlyDefault("a specular highlight"),
                Number,
                Missing::Number(0.0),
            ),
            row(
                "ADBE Basic 3D-0005",
                To::Ignore("a wireframe drawn only in draft previews"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Corner Pin",
        item: "corner-pin",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Corner Pin-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Corner Pin-0001",
                To::Prop("top-left"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE Corner Pin-0002",
                To::Prop("top-right"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE Corner Pin-0003",
                To::Prop("bottom-left"),
                FromRest,
                Parameter,
            ),
            row(
                "ADBE Corner Pin-0004",
                To::Prop("bottom-right"),
                FromRest,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC RepeTile",
        item: "repeat-tile",
        table: &EFFECTS,
        rows: &[
            row(
                "CC RepeTile-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC RepeTile-0001", To::Prop("right"), Number, Parameter),
            row("CC RepeTile-0002", To::Prop("left"), Number, Parameter),
            row("CC RepeTile-0003", To::Prop("down"), Number, Parameter),
            row("CC RepeTile-0004", To::Prop("up"), Number, Parameter),
            row(
                "CC RepeTile-0005",
                To::Setting("tiling", TILINGS),
                Number,
                Absent,
            ),
            row(
                "CC RepeTile-0006",
                To::OnlyDefault("tiles blended across their borders"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Ramp",
        item: "ramp",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Ramp-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Ramp-0001", To::Prop("start"), Point, Parameter),
            row("ADBE Ramp-0002", To::Prop("start-color"), Color, Parameter),
            row("ADBE Ramp-0003", To::Prop("end"), Point, Parameter),
            row("ADBE Ramp-0004", To::Prop("end-color"), Color, Parameter),
            row(
                "ADBE Ramp-0005",
                To::Setting("shape", RAMP_SHAPES),
                Number,
                Absent,
            ),
            row("ADBE Ramp-0006", To::Prop("scatter"), Number, Parameter),
            row("ADBE Ramp-0007", To::Prop("blend"), Number, Parameter),
            row(
                "ADBE Ramp-0008",
                To::Ignore("a button that swaps the colours"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE 4ColorGradient",
        item: "four-color",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE 4ColorGradient-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE 4ColorGradient-0011",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE 4ColorGradient-0001",
                To::Prop("point-1"),
                Point,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0002",
                To::Prop("color-1"),
                Color,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0003",
                To::Prop("point-2"),
                Point,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0004",
                To::Prop("color-2"),
                Color,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0005",
                To::Prop("point-3"),
                Point,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0006",
                To::Prop("color-3"),
                Color,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0007",
                To::Prop("point-4"),
                Point,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0008",
                To::Prop("color-4"),
                Color,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0012",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE 4ColorGradient-0009",
                To::Prop("blend"),
                Number,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0010",
                To::OnlyDefault("jitter, a dither of the gradient"),
                Number,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0013",
                To::Prop("opacity"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE 4ColorGradient-0014",
                To::Setting("mode", FOUR_COLOR_MODES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Laser",
        item: "beam",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Laser-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Laser-0001", To::Prop("start"), Point, Parameter),
            row("ADBE Laser-0002", To::Prop("end"), Point, Parameter),
            row("ADBE Laser-0003", To::Prop("length"), Number, Parameter),
            row("ADBE Laser-0004", To::Prop("time"), Number, Parameter),
            row(
                "ADBE Laser-0005",
                To::Prop("start-thickness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Laser-0006",
                To::Prop("end-thickness"),
                Number,
                Parameter,
            ),
            row("ADBE Laser-0007", To::Prop("softness"), Number, Parameter),
            row(
                "ADBE Laser-0008",
                To::Prop("inside-color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Laser-0009",
                To::Prop("outside-color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Laser-0010",
                To::Setting("perspective", OFF_ON),
                Number,
                Parameter,
            ),
            row(
                "ADBE Laser-0011",
                To::Setting("composite", OFF_ON),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Pixel Polly",
        item: "pixel-polly",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Pixel Polly-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Pixel Polly-0001", To::Prop("force"), Number, Parameter),
            row(
                "CC Pixel Polly-0002",
                To::Prop("gravity"),
                Number,
                Parameter,
            ),
            row(
                "CC Pixel Polly-0003",
                To::Prop("spinning"),
                Number,
                Parameter,
            ),
            row("CC Pixel Polly-0004", To::Prop("center"), Point, Parameter),
            row(
                "CC Pixel Polly-0005",
                To::Prop("direction-randomness"),
                Percent,
                Parameter,
            ),
            row(
                "CC Pixel Polly-0006",
                To::Prop("speed-randomness"),
                Percent,
                Parameter,
            ),
            row(
                "CC Pixel Polly-0007",
                To::Prop("grid-spacing"),
                Number,
                Parameter,
            ),
            row(
                "CC Pixel Polly-0008",
                To::Setting(
                    "object",
                    &[
                        (1, "textured-polygons"),
                        (2, "textured-squares"),
                        (3, "polygons"),
                        (4, "squares"),
                    ],
                ),
                Number,
                Absent,
            ),
            row(
                "CC Pixel Polly-0010",
                To::Prop("start-time"),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "APC Vegas",
        item: "contour-strokes",
        table: &EFFECTS,
        rows: &[
            row(
                "APC Vegas-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0052",
                To::Setting("source", STROKE_SOURCES),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0054",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("APC Vegas-0002", To::Input, Number, Absent),
            row(
                "APC Vegas-0004",
                To::OnlyDefault("a checkbox the definition leaves unnamed, beside the input layer"),
                Number,
                Parameter,
            ),
            row(
                "APC Vegas-0006",
                To::OnlyDefault("an input layer stretched to fit the layer's box"),
                Number,
                Parameter,
            ),
            row(
                "APC Vegas-0010",
                To::Setting("channel", STROKE_CHANNELS),
                Number,
                Absent,
            ),
            row("APC Vegas-0012", To::Prop("threshold"), Level, Parameter),
            row("APC Vegas-0014", To::Prop("pre-blur"), Number, Parameter),
            row("APC Vegas-0016", To::Prop("tolerance"), Number, Parameter),
            row(
                "APC Vegas-0044",
                To::Setting("render", STROKE_RENDERS),
                Number,
                Absent,
            ),
            row("APC Vegas-0046", To::Prop("contour"), Number, Parameter),
            row(
                "APC Vegas-0048",
                To::Setting("shorter", STROKE_SHORTER),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0027",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0056",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("APC Vegas-0050", To::Outline, Number, Absent),
            row(
                "APC Vegas-0033",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0035",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("APC Vegas-0028", To::Prop("segments"), Number, Parameter),
            row("APC Vegas-0024", To::Prop("length"), Number, Parameter),
            row(
                "APC Vegas-0026",
                To::OnlyDefault("strokes bunched together round their contour"),
                Number,
                Parameter,
            ),
            row("APC Vegas-0030", To::Prop("rotation"), Number, Parameter),
            row(
                "APC Vegas-0032",
                To::Setting("random-phase", OFF_ON),
                Number,
                Absent,
            ),
            row("APC Vegas-0034", To::Prop("seed"), Number, Parameter),
            row(
                "APC Vegas-0049",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0051",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Vegas-0008",
                To::Setting("mode", STROKE_MODES),
                Number,
                Parameter,
            ),
            row("APC Vegas-0018", To::Prop("color"), Color, Parameter),
            row("APC Vegas-0020", To::Prop("width"), Number, Parameter),
            row("APC Vegas-0022", To::Prop("hardness"), Number, Parameter),
            row(
                "APC Vegas-0036",
                To::Prop("start-opacity"),
                Number,
                Parameter,
            ),
            row("APC Vegas-0038", To::Prop("mid-opacity"), Number, Parameter),
            row(
                "APC Vegas-0040",
                To::Prop("mid-position"),
                Number,
                Parameter,
            ),
            row("APC Vegas-0042", To::Prop("end-opacity"), Number, Parameter),
            row(
                "APC Vegas-0069",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Grid",
        item: "grid",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Grid-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Grid-0001", To::Prop("anchor"), PixelMiddle, Parameter),
            row(
                "ADBE Grid-0002",
                To::Setting("size", GRID_SIZES),
                Number,
                Absent,
            ),
            row("ADBE Grid-0003", To::Prop("corner"), PixelMiddle, Parameter),
            row("ADBE Grid-0004", To::Prop("width"), Number, Parameter),
            row("ADBE Grid-0005", To::Prop("height"), Number, Parameter),
            row("ADBE Grid-0006", To::Prop("border"), Less(1.0), Parameter),
            row(
                "ADBE Grid-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Grid-0008",
                To::OnlyDefault("a feathered grid"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Grid-0009",
                To::OnlyDefault("a feathered grid"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Grid-0010",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Grid-0011",
                To::Setting("draw", GRID_DRAWS),
                Number,
                Absent,
            ),
            row("ADBE Grid-0012", To::Prop("color"), Color, Parameter),
            row("ADBE Grid-0013", To::Prop("opacity"), Percent, Parameter),
            row(
                "ADBE Grid-0014",
                To::Setting("mode", GRID_MODES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Block Dissolve: its completion a share and its blocks in px, soft
    // edges off as `edges` `hard`. A feather or soft edges are reported:
    // blocks here have hard edges.
    Kind {
        match_name: "ADBE Block Dissolve",
        item: "block-dissolve",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Block Dissolve-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Block Dissolve-0001",
                To::Prop("completion"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Block Dissolve-0002",
                To::Prop("block-width"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Block Dissolve-0003",
                To::Prop("block-height"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Block Dissolve-0004",
                To::OnlyDefault("a feather softening the blocks' edges"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Block Dissolve-0005",
                To::Setting("edges", BLOCK_EDGES),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Venetian Blinds",
        item: "venetian-blinds",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Venetian Blinds-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Venetian Blinds-0001",
                To::Prop("completion"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Venetian Blinds-0002",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Venetian Blinds-0003",
                To::Prop("width"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Venetian Blinds-0004",
                To::Prop("feather"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Linear Wipe",
        item: "linear-wipe",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Linear Wipe-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Linear Wipe-0001",
                To::Prop("completion"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Linear Wipe-0002",
                To::Prop("angle"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Linear Wipe-0003",
                To::Prop("feather"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Radial Wipe",
        item: "radial-wipe",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Radial Wipe-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Radial Wipe-0001",
                To::Prop("completion"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Radial Wipe-0002",
                To::Prop("start-angle"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Radial Wipe-0003",
                To::Prop("center"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Radial Wipe-0004",
                To::Setting("direction", RADIAL_WIPES),
                Number,
                Parameter,
            ),
            row(
                "ADBE Radial Wipe-0005",
                To::Prop("feather"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE IRIS_WIPE",
        item: "iris-wipe",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE IRIS_WIPE-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE IRIS_WIPE-0001", To::Prop("center"), Point, Parameter),
            // The definition stores a default of 3 below its own least
            // of 6; a project leaves the count out at the 6 it shows.
            row(
                "ADBE IRIS_WIPE-0002",
                To::Prop("points"),
                Number,
                Missing::Number(6.0),
            ),
            row(
                "ADBE IRIS_WIPE-0003",
                To::Prop("outer-radius"),
                Number,
                Parameter,
            ),
            row(
                "ADBE IRIS_WIPE-0004",
                To::Setting("inner", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE IRIS_WIPE-0005",
                To::Prop("inner-radius"),
                Number,
                Parameter,
            ),
            row(
                "ADBE IRIS_WIPE-0006",
                To::Prop("rotation"),
                Number,
                Parameter,
            ),
            row(
                "ADBE IRIS_WIPE-0007",
                To::Prop("feather"),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Fractal Noise",
        item: "fractal-noise",
        table: &EFFECTS,
        rows: &FRACTAL_NOISE_UNIFORM,
        parts: &[],
        switch: Some(Switch {
            match_name: "ADBE Fractal Noise-0009",
            missing: 1.0,
            on: checked,
            off_rows: &FRACTAL_NOISE_APART,
        }),
    },
    Kind {
        match_name: "ADBE AIF Perlin Noise 3D",
        item: "fractal-noise",
        table: &EFFECTS,
        rows: &TURBULENT_NOISE_UNIFORM,
        parts: &[],
        switch: Some(Switch {
            match_name: "ADBE AIF Perlin Noise 3D-0009",
            missing: 1.0,
            on: checked,
            off_rows: &TURBULENT_NOISE_APART,
        }),
    },
    Kind {
        match_name: "CC Sphere",
        item: "sphere-map",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Sphere-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0001",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("CC Sphere-0002", To::Prop("rotation-x"), Number, Parameter),
            row("CC Sphere-0003", To::Prop("rotation-y"), Number, Parameter),
            row("CC Sphere-0004", To::Prop("rotation-z"), Number, Parameter),
            row(
                "CC Sphere-0026",
                To::Ignore("rotation order"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0005",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("CC Sphere-0006", To::Prop("radius"), Number, Parameter),
            row("CC Sphere-0007", To::Prop("offset"), Point, SourceCentre),
            row(
                "CC Sphere-0008",
                To::Setting("render", SPHERE_RENDER),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0009",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0010",
                To::Prop("light-intensity"),
                Percent,
                Parameter,
            ),
            row("CC Sphere-0011", To::Prop("light-color"), Color, Parameter),
            row(
                "CC Sphere-0012",
                To::Prop("light-height"),
                Number,
                Parameter,
            ),
            row(
                "CC Sphere-0013",
                To::Prop("light-direction"),
                Number,
                Parameter,
            ),
            row(
                "CC Sphere-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0015",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("CC Sphere-0016", To::Prop("ambient"), Percent, Parameter),
            row("CC Sphere-0017", To::Prop("diffuse"), Percent, Parameter),
            row("CC Sphere-0018", To::Prop("specular"), Percent, Parameter),
            row("CC Sphere-0019", To::Prop("roughness"), Number, Parameter),
            row("CC Sphere-0020", To::Prop("metal"), Percent, Parameter),
            row(
                "CC Sphere-0021",
                To::Ignore("reflective share"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0022",
                To::Ignore("reflection map layer"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0023",
                To::Ignore("internal shadows"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0024",
                To::Ignore("transparency falloff"),
                Number,
                Absent,
            ),
            row(
                "CC Sphere-0025",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE WRPMESH",
        item: "shape-warp",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE WRPMESH-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE WRPMESH-0001",
                To::Setting("warp-style", WARP_STYLES),
                Number,
                Absent,
            ),
            row(
                "ADBE WRPMESH-0002",
                To::Setting("warp-axis", WARP_AXES),
                Number,
                Absent,
            ),
            row("ADBE WRPMESH-0003", To::Prop("bend"), Percent, Parameter),
            row(
                "ADBE WRPMESH-0004",
                To::Prop("h-distort"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE WRPMESH-0005",
                To::Prop("v-distort"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "APC CardWipeCam",
        item: "card-wipe",
        table: &EFFECTS,
        rows: &[
            row(
                "APC CardWipeCam-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0002",
                To::Prop("completion"),
                Percent,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0004",
                To::Prop("width"),
                Percent,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0006",
                To::Ignore("back layer"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0008",
                To::Ignore("rows and columns link"),
                Number,
                Absent,
            ),
            row("APC CardWipeCam-0010", To::Prop("rows"), Number, Parameter),
            row(
                "APC CardWipeCam-0012",
                To::Prop("columns"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0014",
                To::Prop("card-scale"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0016",
                To::Setting("flip-axis", CARD_FLIP_AXES),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0018",
                To::Setting("flip-direction", CARD_FLIP_DIRS),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0020",
                To::Setting("order", CARD_FLIP_ORDERS),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0022",
                To::Ignore("gradient layer"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0024",
                To::Prop("randomness"),
                Number,
                Parameter,
            ),
            row("APC CardWipeCam-0026", To::Prop("seed"), Number, Parameter),
            row(
                "APC CardWipeCam-0028",
                To::Ignore("camera system"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0098",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0030",
                To::Prop("camera-rotation-x"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0032",
                To::Prop("camera-rotation-y"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0034",
                To::Prop("camera-rotation-z"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0036",
                To::Ignore("camera XY position"),
                Point,
                Absent,
            ),
            row(
                "APC CardWipeCam-0038",
                To::Prop("camera-distance"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0040",
                To::Ignore("camera focal length"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0042",
                To::Ignore("camera transform order"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0047",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0100",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0044",
                To::Ignore("upper left corner pin"),
                Point,
                Absent,
            ),
            row(
                "APC CardWipeCam-0046",
                To::Ignore("upper right corner pin"),
                Point,
                Absent,
            ),
            row(
                "APC CardWipeCam-0048",
                To::Ignore("lower left corner pin"),
                Point,
                Absent,
            ),
            row(
                "APC CardWipeCam-0050",
                To::Ignore("lower right corner pin"),
                Point,
                Absent,
            ),
            row(
                "APC CardWipeCam-0052",
                To::Ignore("auto focal length"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0054",
                To::Ignore("corner pin focal length"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0063",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0102",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0064",
                To::Ignore("light type"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0056",
                To::Ignore("light intensity"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0058",
                To::Ignore("light color"),
                Color,
                Absent,
            ),
            row(
                "APC CardWipeCam-0060",
                To::Ignore("light position"),
                Point,
                Absent,
            ),
            row(
                "APC CardWipeCam-0062",
                To::Ignore("light depth"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0066",
                To::Ignore("ambient light"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0079",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0104",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0068",
                To::Ignore("diffuse reflection"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0070",
                To::Ignore("specular reflection"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0072",
                To::Ignore("highlight sharpness"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0089",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0091",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0074",
                To::OnlyDefault("card X jitter amount"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0076",
                To::Ignore("X jitter speed"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0078",
                To::OnlyDefault("card Y jitter amount"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0080",
                To::Ignore("Y jitter speed"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0082",
                To::OnlyDefault("card Z jitter amount"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0084",
                To::Ignore("Z jitter speed"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0105",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0107",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0086",
                To::OnlyDefault("card X rotation jitter amount"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0088",
                To::Ignore("X rot jitter speed"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0090",
                To::OnlyDefault("card Y rotation jitter amount"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0092",
                To::Ignore("Y rot jitter speed"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0094",
                To::OnlyDefault("card Z rotation jitter amount"),
                Number,
                Parameter,
            ),
            row(
                "APC CardWipeCam-0096",
                To::Ignore("Z rot jitter speed"),
                Number,
                Absent,
            ),
            row(
                "APC CardWipeCam-0121",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Glass",
        item: "glass",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Glass-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0001",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0002",
                To::Ignore("the bump map layer, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0003",
                To::Setting("property", GLASS_PROPS),
                Number,
                Absent,
            ),
            row("CC Glass-0004", To::Prop("softness"), Number, Parameter),
            row("CC Glass-0005", To::Prop("height"), Number, Parameter),
            row("CC Glass-0006", To::Prop("displacement"), Number, Parameter),
            row(
                "CC Glass-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0008",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0023",
                To::Ignore("light source selection"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0009",
                To::Prop("light-intensity"),
                Percent,
                Parameter,
            ),
            row("CC Glass-0010", To::Prop("light-color"), Color, Parameter),
            row("CC Glass-0011", To::Ignore("light type"), Number, Absent),
            row("CC Glass-0012", To::Prop("light-height"), Number, Parameter),
            row(
                "CC Glass-0013",
                To::Ignore("point light position"),
                Point,
                Absent,
            ),
            row(
                "CC Glass-0014",
                To::Prop("light-direction"),
                Number,
                Parameter,
            ),
            row(
                "CC Glass-0015",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Glass-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("CC Glass-0017", To::Prop("ambient"), Percent, Parameter),
            row("CC Glass-0018", To::Prop("diffuse"), Percent, Parameter),
            row("CC Glass-0019", To::Prop("specular"), Percent, Parameter),
            row("CC Glass-0020", To::Prop("roughness"), Number, Parameter),
            row("CC Glass-0021", To::Prop("metal"), Percent, Parameter),
            row(
                "CC Glass-0022",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Image Wipe",
        item: "image-wipe",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Image Wipe-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Image Wipe-0001",
                To::Prop("completion"),
                Percent,
                Parameter,
            ),
            row(
                "CC Image Wipe-0002",
                To::Prop("softness"),
                Percent,
                Parameter,
            ),
            row(
                "CC Image Wipe-0003",
                To::Setting("auto-softness", ON_OFF),
                Number,
                Absent,
            ),
            row("CC Image Wipe-0004", To::Prop("blur"), Number, Parameter),
            row(
                "CC Image Wipe-0005",
                To::Ignore("the gradient layer, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Image Wipe-0006",
                To::Setting("property", IMAGE_WIPE_PROPS),
                Number,
                Absent,
            ),
            row(
                "CC Image Wipe-0007",
                To::Setting("polarity", INVERTED),
                Number,
                Absent,
            ),
            row(
                "CC Image Wipe-0008",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "CC Image Wipe-0009",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Threshold",
        item: "color-threshold",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Threshold-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Threshold-0001", To::Prop("level"), Number, Parameter),
            row(
                "CC Threshold-0002",
                To::Setting("channel", THRESHOLD_CHANNELS),
                Number,
                Absent,
            ),
            row(
                "CC Threshold-0003",
                To::Setting("polarity", INVERTED),
                Number,
                Absent,
            ),
            row("CC Threshold-0004", To::Prop("blend"), Percent, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE 3D Glasses2",
        item: "stereo-3d",
        table: &EFFECTS,
        rows: &STEREO_3D_PIXELS,
        parts: &[],
        switch: Some(Switch {
            match_name: "ADBE 3D Glasses2-0008",
            missing: 1.0,
            on: in_pixels,
            off_rows: &STEREO_3D_PERCENT,
        }),
    },
    Kind {
        match_name: "CS HexTile",
        item: "hex-tile",
        table: &EFFECTS,
        rows: &[
            row(
                "CS HexTile-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CS HexTile-0001",
                To::Setting("render", HEX_RENDER),
                Number,
                Absent,
            ),
            row("CS HexTile-0002", To::Prop("radius"), Number, Parameter),
            row("CS HexTile-0003", To::Prop("center"), Point, SourceCentre),
            row(
                "CS HexTile-0004",
                To::Setting("lock-center", ON_OFF),
                Number,
                Absent,
            ),
            row("CS HexTile-0005", To::Prop("rotation"), Number, Parameter),
            row("CS HexTile-0006", To::Prop("smearing"), Percent, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Bender",
        item: "bender",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Bender-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Bender-0001", To::Prop("amount"), Number, Parameter),
            row(
                "CC Bender-0002",
                To::Setting("curve", BENDER_CURVES),
                Number,
                Absent,
            ),
            row(
                "CC Bender-0003",
                To::Setting("proportional", ON_OFF),
                Number,
                Absent,
            ),
            row("CC Bender-0004", To::Prop("top"), Point, Parameter),
            row("CC Bender-0005", To::Prop("base"), Point, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Lens Flare",
        item: "lens-flare",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Lens Flare-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Lens Flare-0001",
                To::Prop("center"),
                Point,
                SourceCentre,
            ),
            row(
                "ADBE Lens Flare-0002",
                To::Prop("brightness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Lens Flare-0003",
                To::Prop("blend"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Lens Flare-0004",
                To::Setting("optic", LENS_OPTICS),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Matte Choker",
        item: "matte-choker",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Matte Choker-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Matte Choker-0001",
                To::Prop("softness-1"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Matte Choker-0002",
                To::Prop("choke-1"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Matte Choker-0003",
                To::Prop("gray-softness-1"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Matte Choker-0004",
                To::Prop("softness-2"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Matte Choker-0005",
                To::Prop("choke-2"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Matte Choker-0006",
                To::Prop("gray-softness-2"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Matte Choker-0007",
                To::Prop("iterations"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Cell Pattern",
        item: "cell-pattern",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Cell Pattern-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0001",
                To::Setting("pattern", CELL_PATTERNS),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0002",
                To::Setting("polarity", INVERTED),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0003",
                To::Prop("contrast"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0004",
                To::Setting("overflow", OVERFLOWS),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0005",
                To::Prop("disperse"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0006",
                To::Prop("size"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0007",
                To::Prop("offset"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0008",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0009",
                To::OnlyDefault("a tiled cell pattern"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0010",
                To::Ignore("horizontal cell count when tiled"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0011",
                To::Ignore("vertical cell count when tiled"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0012",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0013",
                To::Prop("evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0014",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0015",
                To::OnlyDefault("a cycled evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0016",
                To::Ignore("the cycle of a cycled evolution"),
                Number,
                Absent,
            ),
            row(
                "ADBE Cell Pattern-0017",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Cell Pattern-0018",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Toner",
        item: "toner",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Toner-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Toner-0001", To::Prop("highlights"), Color, Parameter),
            row("CC Toner-0002", To::Prop("midtones"), Color, Parameter),
            row("CC Toner-0003", To::Prop("shadows"), Color, Parameter),
            row("CC Toner-0004", To::Prop("blend"), Percent, Parameter),
            row(
                "CC Toner-0005",
                To::Setting("tones", TONER_TONES),
                Number,
                Absent,
            ),
            row("CC Toner-0006", To::Prop("brights"), Color, Parameter),
            row("CC Toner-0007", To::Prop("darktones"), Color, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Tiler",
        item: "tiler",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Tiler-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("CC Tiler-0001", To::Prop("scale"), Number, Parameter),
            row("CC Tiler-0002", To::Prop("center"), Point, SourceCentre),
            row("CC Tiler-0003", To::Prop("blend"), Percent, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Channel Blur",
        item: "channel-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Channel Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Channel Blur-0001", To::Prop("red"), Number, Parameter),
            row(
                "ADBE Channel Blur-0002",
                To::Prop("green"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Blur-0003",
                To::Prop("blue"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Blur-0004",
                To::Prop("alpha"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Channel Blur-0005",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Channel Blur-0006",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Gaussian Blur 2",
        item: "gaussian-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Gaussian Blur 2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Gaussian Blur 2-0001",
                To::Prop("blurriness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Gaussian Blur 2-0002",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Gaussian Blur 2-0003",
                To::Setting("edges", BLUR_EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // The blur of a web player, which averages light: the match name is
    // ours, for no effect of a layered project does.
    Kind {
        match_name: "LightBlur",
        item: "gaussian-blur",
        table: &EFFECTS,
        rows: &[
            row("LightBlur-0001", To::Prop("blurriness"), Number, Parameter),
            row(
                "LightBlur-0002",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "LightBlur-0003",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "LightBlur-Space",
                To::Setting("space", BLUR_SPACES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // The grain of a composition of nodes, which no effect of a layered
    // project is: the match name is ours, after the tool's (D404).
    Kind {
        match_name: "FilmGrain",
        item: "grain",
        table: &EFFECTS,
        rows: &[
            row("FilmGrain-Strength", To::Prop("amount"), Number, Absent),
            row("FilmGrain-Colour", To::Prop("chroma"), Number, Absent),
            row("FilmGrain-Shadows", To::Prop("shadows"), Number, Absent),
            row(
                "FilmGrain-Highlights",
                To::Prop("highlights"),
                Number,
                Absent,
            ),
            row("FilmGrain-Rate", To::Prop("rate"), Number, Absent),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Fast Blur",
        item: "gaussian-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Fast Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Fast Blur-0001",
                To::Prop("blurriness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Fast Blur-0002",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Fast Blur-0003",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Gaussian Blur",
        item: "gaussian-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Gaussian Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Gaussian Blur-0001",
                To::Prop("blurriness"),
                Times(LEGACY_GAUSSIAN_BLUR),
                Parameter,
            ),
            row(
                "ADBE Gaussian Blur-0002",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Gaussian Blur-0003",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Box Blur",
        item: "box-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Box Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Box Blur-0001", To::Prop("radius"), Number, Parameter),
            row(
                "ADBE Box Blur-0002",
                To::Prop("iterations"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Box Blur-0003",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Box Blur-0004",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Box Blur2",
        item: "box-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Box Blur2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Box Blur2-0001", To::Prop("radius"), Number, Parameter),
            row(
                "ADBE Box Blur2-0002",
                To::Prop("iterations"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Box Blur2-0003",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Box Blur2-0004",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Directional Blur, whose match name is that of the effect it once
    // was: its direction in degrees and its length in px, as they are
    // (D155).
    Kind {
        match_name: "ADBE Motion Blur",
        item: "directional-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Motion Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Motion Blur-0001",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Motion Blur-0002",
                To::Prop("length"),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Of a composition of nodes: one that throws light, and one of blocks
    // of a size (D460).
    Kind {
        match_name: "PrismBlur",
        item: "prism",
        table: &EFFECTS,
        rows: &[
            row("PrismBlur-Distance", To::Prop("distance"), Number, Absent),
            row("PrismBlur-Strength", To::Prop("strength"), Number, Absent),
            row("PrismBlur-Center", To::Prop("center"), Point, Absent),
            row("PrismBlur-Softness", To::Prop("softness"), Number, Absent),
        ],
        parts: &[],
        switch: None,
    },
    // Of a composition of nodes: the alpha of another picture (D490).
    Kind {
        match_name: "AlphaOf",
        item: "set-matte",
        table: &EFFECTS,
        rows: &[
            row("AlphaOf-Picture", To::Input, Number, Absent),
            row(
                "AlphaOf-Times",
                To::Setting("composite", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "AlphaOf-Keeps",
                To::Setting("keeps", MATTE_KEEPS),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Of a composition of nodes: a move by a map (D466).
    Kind {
        match_name: "MapMove",
        item: "displacement-map",
        table: &EFFECTS,
        rows: &[
            row("MapMove-Map", To::Input, Number, Absent),
            row("MapMove-Across", To::Prop("horizontal"), Number, Absent),
            row("MapMove-Down", To::Prop("vertical"), Number, Absent),
            row(
                "MapMove-AcrossRest",
                To::Prop("horizontal-rest"),
                Number,
                Absent,
            ),
            row(
                "MapMove-DownRest",
                To::Prop("vertical-rest"),
                Number,
                Absent,
            ),
            row(
                "MapMove-AcrossFrom",
                To::Setting("horizontal-from", PLAIN_LEVELS),
                Number,
                Absent,
            ),
            row(
                "MapMove-DownFrom",
                To::Setting("vertical-from", PLAIN_LEVELS),
                Number,
                Absent,
            ),
            row("MapMove-Zoom", To::Prop("zoom"), Number, Absent),
            row("MapMove-Center", To::Prop("center"), Point, Absent),
            row(
                "MapMove-ZoomFrom",
                To::Setting("zoom-from", PLAIN_LEVELS),
                Number,
                Absent,
            ),
            row(
                "MapMove-Edges",
                To::Setting("edges", MAP_EDGES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Of a composition of nodes: a sheet in space (D474).
    Kind {
        match_name: "Sheet",
        item: "sheet",
        table: &EFFECTS,
        rows: &[
            row("Sheet-Map", To::Input, Number, Absent),
            row("Sheet-Relief", To::Prop("relief"), Number, Absent),
            row("Sheet-Lift", To::Prop("lift"), Number, Absent),
            row("Sheet-Twist", To::Prop("twist"), Number, Absent),
            row("Sheet-Scale", To::Prop("scale"), Number, Absent),
            row("Sheet-Distance", To::Prop("distance"), Number, Absent),
            row("Sheet-Zoom", To::Prop("zoom"), Number, Absent),
            row("Sheet-Columns", To::Prop("columns"), Number, Absent),
            row("Sheet-Rows", To::Prop("rows"), Number, Absent),
            row("Sheet-Up", To::Prop("light-elevation"), Number, Absent),
            row("Sheet-Right", To::Prop("light-azimuth"), Number, Absent),
            row("Sheet-Diffuse", To::Prop("diffuse"), Number, Absent),
            row("Sheet-Shine", To::Prop("specular"), Number, Absent),
            row("Sheet-Sharp", To::Prop("shininess"), Number, Absent),
            row("Sheet-Light", To::Prop("light-color"), Color, Absent),
            row(
                "Sheet-Lighting",
                To::Setting("lighting", &[(0, "on"), (1, "off")]),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    // Of a composition of nodes: a noise (D465).
    Kind {
        match_name: "SimplexNoise",
        item: "simplex-noise",
        table: &EFFECTS,
        rows: &[
            row("SimplexNoise-Width", To::Prop("scale-x"), Number, Absent),
            row("SimplexNoise-Height", To::Prop("scale-y"), Number, Absent),
            row("SimplexNoise-Center", To::Prop("center"), Point, Absent),
            row("SimplexNoise-Turn", To::Prop("rotation"), Number, Absent),
            row("SimplexNoise-Depth", To::Prop("depth"), Number, Absent),
            row("SimplexNoise-Detail", To::Prop("detail"), Number, Absent),
            row(
                "SimplexNoise-Contrast",
                To::Prop("contrast"),
                Number,
                Absent,
            ),
            row(
                "SimplexNoise-Brightness",
                To::Prop("brightness"),
                Number,
                Absent,
            ),
            row("SimplexNoise-Low", To::Prop("low"), Shade, Absent),
            row("SimplexNoise-High", To::Prop("high"), Shade, Absent),
            row(
                "SimplexNoise-Layers",
                To::Setting("layers", &[(0, "plain"), (1, "folded")]),
                Number,
                Absent,
            ),
            row(
                "SimplexNoise-Polarity",
                To::Setting("polarity", &[(0, "normal"), (1, "inverted")]),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "RowSlip",
        item: "row-slip",
        table: &EFFECTS,
        rows: &[
            row("RowSlip-Across", To::Prop("across"), Number, Absent),
            row("RowSlip-Drop", To::Prop("drop"), Number, Absent),
            row("RowSlip-Skew", To::Prop("skew"), Number, Absent),
            row("RowSlip-Amplitude", To::Prop("amplitude"), Number, Absent),
            row("RowSlip-Waves", To::Prop("waves"), Number, Absent),
            row("RowSlip-Phase", To::Prop("phase"), Number, Absent),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "MosaicBlur",
        item: "mosaic",
        table: &EFFECTS,
        rows: &[row("MosaicBlur-Block", To::Prop("block"), Number, Absent)],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Radial Blur",
        item: "radial-blur",
        table: &EFFECTS,
        rows: &RADIAL_BLUR,
        parts: &[],
        switch: None,
    },
    // CC Radial Blur: its type as settings; Scratch, a spin of its own
    // scale, by rows of its own (D157).
    Kind {
        match_name: "CC Radial Blur",
        item: "radial-blur",
        table: &EFFECTS,
        rows: &CC_RADIAL_BLUR,
        parts: &[],
        switch: Some(Switch {
            match_name: "CC Radial Blur-0001",
            // The effect definition's default type is Scratch.
            missing: SCRATCH,
            on: not_scratch,
            off_rows: &CC_RADIAL_SCRATCH,
        }),
    },
    Kind {
        match_name: "CC Radial Fast Blur",
        item: "radial-fast-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Radial Fast Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Radial Fast Blur-0001",
                To::Prop("center"),
                Point,
                Parameter,
            ),
            row(
                "CC Radial Fast Blur-0002",
                To::Prop("amount"),
                Number,
                Parameter,
            ),
            row(
                "CC Radial Fast Blur-0003",
                To::Setting("mode", RADIAL_FAST_MODES),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "CC Vector Blur",
        item: "vector-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "CC Vector Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "CC Vector Blur-0001",
                To::Setting("type", VECTOR_BLURS),
                Number,
                Absent,
            ),
            row("CC Vector Blur-0002", To::Prop("amount"), Number, Parameter),
            row("CC Vector Blur-0003", To::Prop("angle"), Number, Parameter),
            row(
                "CC Vector Blur-0004",
                To::Prop("ridge-smoothness"),
                Number,
                Parameter,
            ),
            row("CC Vector Blur-0005", To::Input, Number, Absent),
            row(
                "CC Vector Blur-0006",
                To::Setting("map-level", VECTOR_MAP_LEVELS),
                Number,
                Absent,
            ),
            row(
                "CC Vector Blur-0007",
                To::Prop("softness"),
                Number,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Camera Lens Blur",
        item: "lens-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Camera Lens Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0001",
                To::Prop("radius"),
                LENS_RADIUS,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0002",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0003",
                To::Setting("iris", IRISES),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0004",
                To::Prop("roundness"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0005",
                To::Prop("aspect"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0006",
                To::Prop("rotation"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0007",
                To::OnlyDefault("a diffraction fringe other than the plain iris's"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0008",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0009",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row("ADBE Camera Lens Blur-0010", To::Input, Number, Absent),
            row(
                "ADBE Camera Lens Blur-0011",
                To::Setting("map-level", BLUR_MAP_LEVELS),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0012",
                To::Setting("placement", BLUR_MAP_PLACEMENTS),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0013",
                To::Prop("focal-distance"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0014",
                To::Setting("inverted", OFF_ON),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0015",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0016",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0017",
                To::OnlyDefault("highlights brightened before they spread"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Camera Lens Blur-0018",
                To::Ignore(
                    "which pixels count as highlights, which only a gain changes; a gain is reported",
                ),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0019",
                To::Ignore(
                    "the colour highlights keep, which only a gain changes; a gain is reported",
                ),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0020",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0021",
                To::Setting("edges", EDGES),
                Number,
                Absent,
            ),
            row(
                "ADBE Camera Lens Blur-0022",
                To::OnlyDefault("an unnamed switch of the effect's, on by default"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Compound Blur",
        item: "compound-blur",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Compound Blur-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Compound Blur-0001", To::Input, Number, Absent),
            row(
                "ADBE Compound Blur-0002",
                To::Prop("blurriness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Compound Blur-0003",
                To::Setting("placement", MAP_STRETCHES),
                Number,
                Absent,
            ),
            row(
                "ADBE Compound Blur-0004",
                To::Setting("inverted", OFF_ON),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Time Displacement",
        item: "time-displace",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Time Displacement-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Time Displacement-0001", To::Input, Number, Absent),
            row(
                "ADBE Time Displacement-0002",
                To::Prop("max-time"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Time Displacement-0003",
                To::Prop("resolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Time Displacement-0004",
                To::Setting("placement", MAP_STRETCHES),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Bevel Alpha",
        item: "bevel",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Bevel Alpha-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Bevel Alpha-0001",
                To::Prop("thickness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Bevel Alpha-0002",
                To::Prop("angle"),
                Number,
                Parameter,
            ),
            row("ADBE Bevel Alpha-0003", To::Prop("color"), Color, Parameter),
            row(
                "ADBE Bevel Alpha-0004",
                To::Prop("intensity"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Drop Shadow",
        item: "drop-shadow",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Drop Shadow-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Drop Shadow-0001", To::Prop("color"), Color, Parameter),
            row(
                "ADBE Drop Shadow-0002",
                To::Prop("opacity"),
                Level,
                Parameter,
            ),
            row(
                "ADBE Drop Shadow-0003",
                To::Prop("direction"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Drop Shadow-0004",
                To::Prop("distance"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Drop Shadow-0005",
                To::Prop("softness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Drop Shadow-0006",
                To::Setting("layer", SHADOW_ONLY),
                Number,
                Absent,
            ),
            row(
                SHADOW_SNAP,
                To::Setting("snap", SHADOW_SNAPS),
                Number,
                Missing::Number(1.0),
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Glo2",
        item: "glow",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Glo2-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Glo2-0001",
                To::Setting("based-on", GLOW_BASES),
                Number,
                Absent,
            ),
            row("ADBE Glo2-0002", To::Prop("threshold"), Level, Parameter),
            row("ADBE Glo2-0003", To::Prop("radius"), Number, Parameter),
            row("ADBE Glo2-0004", To::Prop("intensity"), Number, Parameter),
            row(
                "ADBE Glo2-0005",
                To::Setting("composite", GLOW_COMPOSITE),
                Number,
                Absent,
            ),
            row(
                "ADBE Glo2-0006",
                To::Setting("operation", GLOW_OPERATIONS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Glo2-0007",
                To::Setting("colors", GLOW_COLORS),
                Number,
                Absent,
            ),
            row(
                "ADBE Glo2-0008",
                To::Setting("looping", GLOW_LOOPING),
                Number,
                Absent,
            ),
            row("ADBE Glo2-0009", To::Prop("loops"), Number, Parameter),
            row("ADBE Glo2-0010", To::Prop("phase"), Number, Parameter),
            row("ADBE Glo2-0011", To::Prop("midpoint"), Number, Parameter),
            row("ADBE Glo2-0012", To::Prop("color-a"), Color, Parameter),
            row("ADBE Glo2-0013", To::Prop("color-b"), Color, Parameter),
            row(
                "ADBE Glo2-0014",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Find Edges",
        item: "find-edges",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Find Edges-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Find Edges-0001",
                To::Setting("lines", EDGE_LINES),
                Number,
                Absent,
            ),
            row("ADBE Find Edges-0002", To::Prop("blend"), Number, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Emboss",
        item: "emboss",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Emboss-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Emboss-0001", To::Prop("direction"), Number, Parameter),
            row("ADBE Emboss-0002", To::Prop("relief"), Number, Parameter),
            row("ADBE Emboss-0003", To::Prop("contrast"), Percent, Parameter),
            row("ADBE Emboss-0004", To::Prop("blend"), Percent, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Stroke",
        item: "path-stroke",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Stroke-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Stroke-0001", To::Outline, Number, Absent),
            row(
                "ADBE Stroke-0010",
                To::Setting("masks", STROKE_MASKS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Stroke-0011",
                To::Setting("sequential", ON_OFF),
                Number,
                Parameter,
            ),
            row("ADBE Stroke-0002", To::Prop("color"), Color, Parameter),
            row("ADBE Stroke-0003", To::Prop("size"), Number, Parameter),
            row("ADBE Stroke-0004", To::Prop("hardness"), Number, Parameter),
            row("ADBE Stroke-0005", To::Prop("opacity"), Number, Parameter),
            row("ADBE Stroke-0008", To::Prop("start"), Percent, Parameter),
            row("ADBE Stroke-0009", To::Prop("end"), Percent, Parameter),
            row("ADBE Stroke-0006", To::Prop("spacing"), Percent, Parameter),
            row(
                "ADBE Stroke-0007",
                To::Setting("paint", STROKE_PAINT_STYLES),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Simple Choker",
        item: "simple-choker",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Simple Choker-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Simple Choker-0001",
                To::OnlyDefault("a view of the matte alone"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Simple Choker-0002",
                To::Prop("choke"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Minimax",
        item: "minimax",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Minimax-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Minimax-0001",
                To::Setting("operation", MINIMAX_OPERATIONS),
                Number,
                Parameter,
            ),
            row("ADBE Minimax-0002", To::Prop("radius"), Number, Parameter),
            row(
                "ADBE Minimax-0003",
                To::Setting("channel", MINIMAX_CHANNELS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Minimax-0004",
                To::Setting("dimensions", DIMENSIONS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Minimax-0005",
                To::Setting("edges", EDGES),
                Number,
                Parameter,
            ),
            // Of a composition of nodes: the shape of what it looks over.
            row(
                "ADBE Minimax-Disc",
                To::Setting("window", &[(0, "box"), (1, "disc")]),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Roughen Edges",
        item: "roughen-edges",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Roughen Edges-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Roughen Edges-0001",
                To::Setting("edge", ROUGHEN_EDGES_MODES),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0010",
                To::Prop("color"),
                Color,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0002",
                To::Prop("border"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0003",
                To::Prop("sharpness"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0004",
                To::Prop("influence"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0005",
                To::Prop("scale"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0006",
                To::Prop("stretch"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0007",
                To::Prop("offset"),
                Point,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0008",
                To::Prop("complexity"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0009",
                To::Prop("evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0011",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Roughen Edges-0012",
                To::OnlyDefault("a cycled evolution"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0013",
                To::Ignore("the cycle of a cycled evolution, which is reported on its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Roughen Edges-0014",
                To::Prop("seed"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Roughen Edges-0015",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Echo",
        item: "echo",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Echo-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Echo-0001", To::Prop("time"), Number, Parameter),
            row("ADBE Echo-0002", To::Prop("count"), Number, Parameter),
            row("ADBE Echo-0003", To::Prop("intensity"), Number, Parameter),
            row("ADBE Echo-0004", To::Prop("decay"), Number, Parameter),
            row(
                "ADBE Echo-0005",
                To::Setting("operator", ECHO_OPERATORS),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "APC Shatter",
        item: "extrude",
        table: &EFFECTS,
        rows: &[
            row(
                "APC Shatter-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            // UI group start/end markers.
            row(
                "APC Shatter-0007",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0023",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0025",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0035",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0037",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0047",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0049",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0057",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0059",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0077",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0079",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0097",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0146",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0117",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0148",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0133",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0150",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0149",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0152",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0159",
                To::Ignore("a group of parameters"),
                Number,
                Absent,
            ),
            // View, Render, Shape/Gradient/Forces/Physics/Texture layers/Light Type
            // are validated or resolved in `items::shatter_post`.
            row(
                "APC Shatter-0002",
                To::Ignore("shatter render view"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0004",
                To::Ignore("shatter render parts"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0006",
                To::Ignore("shatter pattern (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0008",
                To::Ignore("custom shatter map layer"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0144",
                To::Ignore("shatter shape option (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0010",
                To::Ignore("shatter repetitions (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0012",
                To::Ignore("shatter pattern direction (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0014",
                To::Ignore("shatter pattern origin (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0016",
                To::Prop("depth"),
                OfWidth(0.05),
                Parameter,
            ),
            row(
                "APC Shatter-0018",
                To::Ignore("shatter threshold"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0020",
                To::Ignore("shatter gradient layer"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0022",
                To::Ignore("shatter gradient invert"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0024",
                To::Ignore("shatter force position"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0026",
                To::Ignore("shatter force depth"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0028",
                To::Ignore("shatter force radius"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0030",
                To::Ignore("shatter force strength"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0032",
                To::Ignore("shatter force position"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0034",
                To::Ignore("shatter force depth"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0036",
                To::Ignore("shatter force radius"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0038",
                To::Ignore("shatter force strength"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0040",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0042",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0044",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0046",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0048",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0050",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0052",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0054",
                To::Ignore("shatter physics (inactive when unshattered)"),
                Number,
                Absent,
            ),
            row("APC Shatter-0056", To::Prop("side"), Color, Parameter),
            row("APC Shatter-0058", To::Prop("opacity"), Number, Parameter),
            row(
                "APC Shatter-0060",
                To::Setting("front", SHATTER_FACE_MODES),
                Number,
                Parameter,
            ),
            row(
                "APC Shatter-0062",
                To::Ignore("shatter front texture layer"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0064",
                To::Setting("side-mode", SHATTER_FACE_MODES),
                Number,
                Parameter,
            ),
            row(
                "APC Shatter-0066",
                To::Ignore("shatter side texture layer"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0068",
                To::Setting("back", SHATTER_FACE_MODES),
                Number,
                Parameter,
            ),
            row(
                "APC Shatter-0070",
                To::Ignore("shatter back texture layer"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0072",
                To::OnlyDefault("a shatter camera system other than Camera Position"),
                Number,
                Parameter,
            ),
            row("APC Shatter-0074", To::Prop("rotate-x"), Number, Parameter),
            row("APC Shatter-0076", To::Prop("rotate-y"), Number, Parameter),
            row("APC Shatter-0078", To::Prop("rotate-z"), Number, Parameter),
            row(
                "APC Shatter-0080",
                To::Prop("camera-offset"),
                FromRest,
                Parameter,
            ),
            row(
                "APC Shatter-0082",
                To::Prop("distance"),
                OfWidth(1.0),
                Parameter,
            ),
            row(
                "APC Shatter-0084",
                To::Prop("zoom"),
                OfWidth(1.0 / 35.0),
                Parameter,
            ),
            row(
                "APC Shatter-0086",
                To::Setting("order", SHATTER_ORDERS),
                Number,
                Parameter,
            ),
            row(
                "APC Shatter-0088",
                To::Ignore("camera corner pins (unused in Camera Position mode)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0090",
                To::Ignore("camera corner pins (unused in Camera Position mode)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0092",
                To::Ignore("camera corner pins (unused in Camera Position mode)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0094",
                To::Ignore("camera corner pins (unused in Camera Position mode)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0096",
                To::Ignore("camera corner pins (unused in Camera Position mode)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0098",
                To::Ignore("camera corner pins (unused in Camera Position mode)"),
                Number,
                Absent,
            ),
            row(
                "APC Shatter-0100",
                To::Prop("light-intensity"),
                Number,
                Parameter,
            ),
            row(
                "APC Shatter-0102",
                To::Prop("light-color"),
                Color,
                Parameter,
            ),
            row(
                "APC Shatter-0104",
                To::Prop("light-offset"),
                FromRest,
                Parameter,
            ),
            row(
                "APC Shatter-0106",
                To::Prop("light-depth"),
                OfWidth(1.0),
                Parameter,
            ),
            row(
                "APC Shatter-0108",
                To::Ignore("shatter light type"),
                Number,
                Absent,
            ),
            row("APC Shatter-0110", To::Prop("ambient"), Number, Parameter),
            row("APC Shatter-0112", To::Prop("diffuse"), Number, Parameter),
            row("APC Shatter-0114", To::Prop("specular"), Number, Parameter),
            row("APC Shatter-0116", To::Prop("shininess"), Number, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Posterize Time",
        item: "posterize-time",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Posterize Time-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Posterize Time-0001",
                To::Prop("frame-rate"),
                Number,
                Parameter,
            ),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Sharpen",
        item: "sharpen",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Sharpen-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row("ADBE Sharpen-0001", To::Prop("amount"), Number, Parameter),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE Black&White",
        item: "black-white",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE Black&White-0000",
                To::Ignore("the layer the effect reads, its own"),
                Number,
                Absent,
            ),
            row(
                "ADBE Black&White-0001",
                To::Prop("reds"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Black&White-0002",
                To::Prop("yellows"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Black&White-0003",
                To::Prop("greens"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Black&White-0004",
                To::Prop("cyans"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Black&White-0005",
                To::Prop("blues"),
                Percent,
                Parameter,
            ),
            row(
                "ADBE Black&White-0006",
                To::Prop("magentas"),
                Percent,
                Parameter,
            ),
            row("ADBE Black&White-0007", To::Prop("tint"), Number, Absent),
            row(
                "ADBE Black&White-0008",
                To::Prop("tint-color"),
                Color,
                Parameter,
            ),
        ],
        parts: &[],
        switch: None,
    },
    Kind {
        match_name: "ADBE CurvesCustom",
        item: "curves",
        table: &EFFECTS,
        rows: &[
            row(
                "ADBE CurvesCustom-0000",
                To::Ignore("which curve the effect's panel shows"),
                Number,
                Absent,
            ),
            row("ADBE CurvesCustom-0001", To::Curves, Number, Absent),
            row(
                "ADBE Force CPU GPU",
                To::Ignore("where the original renders it"),
                Number,
                Absent,
            ),
        ],
        parts: &[],
        switch: None,
    },
];

/// The policy for groups that are not items, by match name.
pub(super) static POLICIES: [(&str, Policy); 29] = [
    ("ADBE Root Vectors Group", Policy::Through),
    ("ADBE Effect Parade", Policy::Through),
    ("ADBE Text Animators", Policy::Through),
    ("ADBE Mask Parade", Policy::Through),
    ("ADBE Layer Styles", Policy::Styles),
    (
        "ADBE Plane Options Group",
        Policy::Ignore("options of 3D layers"),
    ),
    (
        "ADBE Extrsn Options Group",
        Policy::Ignore(
            "extrusion of 3D layers, which only renderers other than the classic one draw \
             (they are reported)",
        ),
    ),
    (
        "ADBE Material Options Group",
        Policy::Ignore("materials of 3D layers, which only lights change (they are reported)"),
    ),
    ("ADBE Audio Group", Policy::Ignore("audio")),
    ("ADBE Data Group", Policy::Ignore("data for templates")),
    (
        "ADBE Layer Overrides",
        Policy::Ignore("properties exposed to other compositions"),
    ),
    ("ADBE Layer Sets", Policy::Ignore("layer sets of templates")),
    (
        "ADBE Source Options Group",
        Policy::Ignore("options of the source"),
    ),
    (
        "ADBE Vector Materials Group",
        Policy::Ignore("materials of 3D shapes"),
    ),
    (
        "ADBE Effect Built In Params",
        Policy::OnlyEmpty("an effect's compositing options"),
    ),
    ("ADBE Slider Control", Policy::Control),
    ("ADBE Angle Control", Policy::Control),
    ("ADBE Checkbox Control", Policy::Control),
    ("ADBE Color Control", Policy::Control),
    ("ADBE Point Control", Policy::Control),
    ("ADBE Point3D Control", Policy::Control),
    ("ADBE CM TransCard", Policy::Control),
    ("ADBE CM TransFade", Policy::Control),
    ("ADBE CM TransDissolve", Policy::Control),
    ("ADBE Layer Control", Policy::Control),
    // A waveform and particles, each mapped once a project shows its
    // parameters.
    ("ADBE AudWave", Policy::InPlace),
    ("tc Particular", Policy::InPlace),
    ("tc Form", Policy::InPlace),
    (
        "ADBE Light Options Group",
        Policy::Ignore("the options of a light layer, which is reported"),
    ),
];

/// Built-in compositing options on an effect, carrying effect opacity (`mix`).
pub(super) const EFFECT_BUILT_IN: &str = "ADBE Effect Built In Params";

/// The built-in opacity of an effect's result, 0 to 100 %.
pub(super) const EFFECT_MASK_OPACITY: &str = "ADBE Effect Mask Opacity";

/// Rows mapped out of [`EFFECT_BUILT_IN`] onto `EFFECT_COMMON`.
pub(super) static EFFECT_BUILT_IN_ROWS: [Row; 1] = [row(
    EFFECT_MASK_OPACITY,
    To::Prop("mix"),
    Convert::Percent,
    Missing::Absent,
)];

/// A range selector's rows when it counts in percent of the parts.
static RANGE_IN_PERCENT: [Row; 16] = [
    row(
        "ADBE Text Percent Start",
        To::Prop("start"),
        Percent,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Text Percent End",
        To::Prop("end"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Text Percent Offset",
        To::Prop("offset"),
        Percent,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Text Index Start",
        To::Ignore("the range in parts, which percent units leave unused"),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Index End",
        To::Ignore("the range in parts, which percent units leave unused"),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Index Offset",
        To::Ignore("the range in parts, which percent units leave unused"),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Range Units",
        To::Setting("units", RANGE_UNITS),
        Number,
        Missing::Number(1.0),
    ),
    row(
        "ADBE Text Range Type2",
        To::Setting("by", BASED_ON),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Selector Mode",
        To::Setting("mode", MODES),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Selector Max Amount",
        To::Prop("amount"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Text Range Shape",
        To::Setting("shape", SHAPES_OF_RANGE),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Selector Smoothness",
        To::Prop("smooth"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Text Levels Max Ease",
        To::Prop("ease-high"),
        Percent,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Text Levels Min Ease",
        To::Prop("ease-low"),
        Percent,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Text Randomize Order",
        To::Setting("order", RANGE_ORDERS),
        Number,
        Absent,
    ),
    row("ADBE Text Random Seed", To::Prop("seed"), Number, Absent),
];

/// A range selector's rows when it counts in parts (`ADBE Text Range Units`
/// 2): its start, end and offset are the index rows, in parts.
static RANGE_IN_INDEX: [Row; 16] = [
    row(
        "ADBE Text Percent Start",
        To::Ignore("the range in percent, which index units leave unused"),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Percent End",
        To::Ignore("the range in percent, which index units leave unused"),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Percent Offset",
        To::Ignore("the range in percent, which index units leave unused"),
        Number,
        Absent,
    ),
    row("ADBE Text Index Start", To::Prop("start"), Number, Absent),
    row("ADBE Text Index End", To::Prop("end"), Number, Absent),
    row("ADBE Text Index Offset", To::Prop("offset"), Number, Absent),
    row(
        "ADBE Text Range Units",
        To::Setting("units", RANGE_UNITS),
        Number,
        Missing::Number(1.0),
    ),
    row(
        "ADBE Text Range Type2",
        To::Setting("by", BASED_ON),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Selector Mode",
        To::Setting("mode", MODES),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Selector Max Amount",
        To::Prop("amount"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Text Range Shape",
        To::Setting("shape", SHAPES_OF_RANGE),
        Number,
        Absent,
    ),
    row(
        "ADBE Text Selector Smoothness",
        To::Prop("smooth"),
        Percent,
        Missing::Number(100.0),
    ),
    row(
        "ADBE Text Levels Max Ease",
        To::Prop("ease-high"),
        Percent,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Text Levels Min Ease",
        To::Prop("ease-low"),
        Percent,
        Missing::Number(0.0),
    ),
    row(
        "ADBE Text Randomize Order",
        To::Setting("order", RANGE_ORDERS),
        Number,
        Absent,
    ),
    row("ADBE Text Random Seed", To::Prop("seed"), Number, Absent),
];

/// The scene's range units by the project's code.
const RANGE_UNITS: &[(i64, &str)] = &[(1, "fraction"), (2, "index")];

/// A range selector's order by the project's "Randomize Order" switch.
const RANGE_ORDERS: &[(i64, &str)] = &[(0, "first"), (1, "random")];

/// A text animator's `char-align` by the project's code, in the order its
/// menu lists them: left (or top), center, right (or bottom), and adjust
/// kerning.
const TURNS: &[(i64, &str)] = &[
    (0, "first"),
    (1, "last"),
    (2, "center"),
    (3, "edges"),
    (4, "drawn"),
    (5, "scattered"),
];

const ABOUT: &[(i64, &str)] = &[(0, "own"), (1, "word"), (2, "line")];

const CHARACTER_ALIGNMENTS: &[(i64, &str)] =
    &[(1, "left"), (2, "center"), (3, "right"), (4, "kerning")];

/// A text animator's `char-range` by the project's code: preserve case and
/// digits, or full Unicode.
const CHARACTER_RANGES: &[(i64, &str)] = &[(1, "case-and-digits"), (2, "unicode")];

/// A wiggly selector's `lock` by the project's "Lock Dimensions" switch.
const WIGGLY_LOCKS: &[(i64, &str)] = &[(0, "apart"), (1, "together")];

/// Rows for `stereo-3d` when `ADBE 3D Glasses2-0008` ("Units") is pixels.
static STEREO_3D_PIXELS: [Row; 10] = [
    row(
        "ADBE 3D Glasses2-0000",
        To::Ignore("the layer the effect reads, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0001",
        To::Ignore("the left view layer, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0002",
        To::Ignore("the right view layer, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0003",
        To::Prop("convergence"),
        Number,
        Parameter,
    ),
    row(
        "ADBE 3D Glasses2-0004",
        To::Setting("swap", ON_OFF),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0005",
        To::Setting("view", STEREO_VIEWS),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0006",
        To::Prop("balance"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE 3D Glasses2-0007",
        To::Prop("vertical"),
        Number,
        Parameter,
    ),
    row(
        "ADBE 3D Glasses2-0008",
        To::Setting("units", STEREO_UNITS),
        Number,
        Missing::Number(1.0),
    ),
    row(
        "ADBE Force CPU GPU",
        To::Ignore("where the original renders it"),
        Number,
        Absent,
    ),
];

/// Rows for `stereo-3d` when `ADBE 3D Glasses2-0008` ("Units") is `% of Source`.
static STEREO_3D_PERCENT: [Row; 10] = [
    row(
        "ADBE 3D Glasses2-0000",
        To::Ignore("the layer the effect reads, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0001",
        To::Ignore("the left view layer, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0002",
        To::Ignore("the right view layer, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0003",
        To::Prop("convergence"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE 3D Glasses2-0004",
        To::Setting("swap", ON_OFF),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0005",
        To::Setting("view", STEREO_VIEWS),
        Number,
        Absent,
    ),
    row(
        "ADBE 3D Glasses2-0006",
        To::Prop("balance"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE 3D Glasses2-0007",
        To::Prop("vertical"),
        Percent,
        Parameter,
    ),
    row(
        "ADBE 3D Glasses2-0008",
        To::Setting("units", STEREO_UNITS),
        Number,
        Missing::Number(1.0),
    ),
    row(
        "ADBE Force CPU GPU",
        To::Ignore("where the original renders it"),
        Number,
        Absent,
    ),
];

/// Whether range units of `code` count in percent: anything but index units.
fn in_percent(code: f64) -> bool {
    code != 2.0
}

/// Whether `stereo-3d` offset units of `code` count in pixels: anything but `% of Source`.
fn in_pixels(code: f64) -> bool {
    code != 2.0
}

/// The kind for the group `match_name`, if it becomes an item.
pub(super) fn kind(match_name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.match_name == match_name)
}

/// The policy for the group `match_name`, if it has one. Pseudo effects,
/// made of controls only, are expression controls.
pub(super) fn policy(match_name: &str) -> Option<Policy> {
    if match_name.starts_with("Pseudo/") {
        return Some(Policy::Control);
    }
    POLICIES
        .iter()
        .find(|(name, _)| *name == match_name)
        .map(|(_, policy)| *policy)
}

/// The modes of CC Radial Fast Blur.
const RADIAL_FAST_MODES: &[(i64, &str)] = &[(1, "standard"), (2, "brightest"), (3, "darkest")];

/// The spin/zoom radial blur's types: a spin of Amount degrees round the
/// centre, or a zoom over Amount percent of each pixel's distance from
/// it, each half either side of the pixel and flat, beyond the frame its
/// edge pixels repeated (`aep-evidence.md`, radial blurs, R3 and R4).
const RADIAL_BLUR_TYPES: &[Choices] = &[
    (
        1,
        &[
            ("type", "spin"),
            ("stretch", "across"),
            ("fade", "none"),
            ("edges", "repeat"),
        ],
    ),
    (
        2,
        &[
            ("type", "zoom"),
            ("stretch", "across"),
            ("fade", "none"),
            ("edges", "repeat"),
        ],
    ),
];

/// The spin/zoom radial blur.
static RADIAL_BLUR: [Row; 7] = [
    row(
        "ADBE Radial Blur-0000",
        To::Ignore("the layer the effect reads, its own"),
        Number,
        Absent,
    ),
    row(
        "ADBE Radial Blur-0005",
        To::Ignore("the effect's own preview in its panel"),
        Number,
        Absent,
    ),
    row(
        "ADBE Radial Blur-0001",
        To::Prop("amount"),
        Number,
        Parameter,
    ),
    row(
        "ADBE Radial Blur-0002",
        To::Prop("center"),
        Point,
        Parameter,
    ),
    row(
        "ADBE Radial Blur-0003",
        To::Settings(RADIAL_BLUR_TYPES),
        Number,
        Parameter,
    ),
    row(
        "ADBE Radial Blur-0004",
        To::Ignore(SAMPLED_STREAK),
        Number,
        Absent,
    ),
    row(
        "ADBE Force CPU GPU",
        To::Ignore("where the original renders it"),
        Number,
        Absent,
    ),
];

/// The properties of a layer's root group and their fate, by match name.
pub(super) static LAYER_ROOT: [Row; 3] = [
    row("ADBE Marker", To::Ignore("markers"), Number, Absent),
    row("ADBE Time Remapping", To::Prop("remap"), Number, Absent),
    row(
        "ADBE Layer Source Alternate",
        To::Ignore("the source's alternate"),
        Number,
        Absent,
    ),
];

#[cfg(test)]
#[path = "../../tests/unit/map/rows.rs"]
mod tests;
