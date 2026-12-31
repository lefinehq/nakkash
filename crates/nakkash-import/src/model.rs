//! The typed project that `decode` builds from a file: items, compositions,
//! layers and their property trees. It derives `Serialize`, so
//! `nakkash inspect --json` prints it as it is.
//!
//! Times are seconds and frame rates frames per second. Other values keep the
//! file's units (pixels, degrees, opacity and scale as fractions of 1), except
//! colours, whose channels are fractions from 0 to 1.

use std::collections::BTreeMap;

use serde::Serialize;
use strum::{Display, EnumIter};

/// A whole `.aep` project.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Project {
    /// The file version stored in `head`, which decides some record layouts.
    pub version: Version,
    /// The platform the project was last saved on.
    pub platform: Platform,
    /// The project's colour depth: 8, 16 or 32 bits per channel, when known.
    pub bits_per_channel: Option<u8>,
    /// Every item. A folder's contents follow the folder and name it as theirs.
    pub items: Vec<Item>,
    /// The definition of each effect type the project uses, by match name.
    pub effects: BTreeMap<String, EffectDefinition>,
    /// The engine its expressions are evaluated with.
    pub expression_engine: ExpressionEngine,
    /// The chunks the reader passed over, by name, with how often each appears.
    pub skipped: BTreeMap<String, usize>,
}

/// The engine a project evaluates its expressions with, from its `ExEn`
/// chunk. It prints as the file stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, derive_more::Display)]
#[serde(rename_all = "snake_case")]
pub enum ExpressionEngine {
    /// `javascript-1.0`: the modern engine, ECMAScript 2018.
    #[display("javascript-1.0")]
    JavaScript,
    /// `extendscript`: the legacy engine, ECMAScript 3, which is also what
    /// files from before the choice existed use.
    #[display("extendscript")]
    ExtendScript,
    /// A name this reader does not know, as stored.
    #[display("{_0}")]
    Other(String),
}

impl ExpressionEngine {
    /// The engine stored as `name`.
    pub fn named(name: &str) -> ExpressionEngine {
        match name {
            "javascript-1.0" => ExpressionEngine::JavaScript,
            "extendscript" => ExpressionEngine::ExtendScript,
            other => ExpressionEngine::Other(other.to_owned()),
        }
    }
}

/// A file version, printed `major.minor`: the major number grows with each
/// release of the desktop tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, derive_more::Display)]
#[display("{major}.{minor}")]
pub struct Version {
    /// The major number, such as 93.
    pub major: u16,
    /// The minor number, which differs between builds of one release.
    pub minor: u16,
}

/// One project item: a folder, a composition or a footage item.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// The file's id, shared by items and layers, so links survive.
    pub id: u32,
    /// The name shown for the item; for footage without a name of its own,
    /// the solid's, the placeholder's or the file's name.
    pub name: String,
    /// The id of the folder that holds the item, or `None` at the root.
    pub folder: Option<u32>,
    /// What the item is.
    #[serde(flatten)]
    pub kind: ItemKind,
}

/// What an item is, with the settings of its kind. It prints as its name,
/// as `--json` writes it.
#[derive(Debug, Clone, PartialEq, Serialize, Display)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ItemKind {
    /// A folder; its contents name it as their folder.
    Folder,
    /// A composition.
    Composition(Composition),
    /// Footage: a solid, a file or a placeholder.
    Footage(Footage),
}

/// A composition's settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Composition {
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Pixel aspect ratio: 1 for square pixels.
    pub pixel_aspect: f64,
    /// Frames per second.
    pub frame_rate: f64,
    /// Duration in seconds.
    pub duration: f64,
    /// Background colour.
    pub background: Color,
    /// The part of the composition that renders by default.
    pub work_area: Span,
    /// Its motion blur: whether it is on, and its shutter.
    pub motion_blur: MotionBlur,
    /// The renderer that draws its 3D layers, where the file names one.
    pub renderer: Option<Renderer>,
    /// The layers, top first.
    pub layers: Vec<Layer>,
    /// Its own markers, on its timeline, in time order: the moments a
    /// designer marked, such as where a section starts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<CompMarker>,
    /// The controls of the template panel made from it, in a `.mogrt`'s
    /// project ([D53]); empty otherwise.
    ///
    /// [D53]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub panel: Vec<PanelControl>,
    /// The item this one shows or plays a part of, where a reader made it
    /// for that: what draws this one draws that one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_of: Option<u32>,
}

impl Composition {
    /// The time a layer stretched by `stretch` shows of this composition
    /// when its markers mark protected regions ([D223]): each region plays
    /// at its own speed and the time between regions takes up the rest of
    /// the stretched length, evenly. The knots are pairs of the seconds
    /// since the layer's start and the composition's seconds it shows
    /// there, from the start to the end, straight between them.
    ///
    /// `None` where the stretch is uniform: no protected region, a stretch
    /// of 1, one that runs backwards, or one too short to play the regions
    /// at their speed.
    ///
    /// [D223]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D223-a-stretched-composition-plays-its-protected-regions-at.md
    pub fn protected_time(&self, stretch: f64) -> Option<Vec<[f64; 2]>> {
        /// Lengths below this, in seconds, count as none.
        const EPSILON: f64 = 1e-9;
        let length = self.duration;
        if !stretch.is_finite() || stretch <= 0.0 || stretch == 1.0 || length <= 0.0 {
            return None;
        }
        let mut regions: Vec<(f64, f64)> = self
            .markers
            .iter()
            .filter(|m| m.marker.protected_region && m.marker.duration > 0.0)
            .map(|m| {
                let from = m.time.clamp(0.0, length);
                (from, (m.time + m.marker.duration).clamp(from, length))
            })
            .filter(|(from, to)| to - from > EPSILON)
            .collect();
        regions.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::with_capacity(regions.len());
        for (from, to) in regions {
            match merged.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => merged.push((from, to)),
            }
        }
        let protected: f64 = merged.iter().map(|(from, to)| to - from).sum();
        let free = length - protected;
        let stretched = stretch * length - protected;
        if merged.is_empty() || free <= EPSILON || stretched <= EPSILON {
            return None;
        }
        let rate = stretched / free;
        let mut knots = vec![[0.0, 0.0]];
        let mut push = |elapsed: f64, shown: f64| {
            if knots.last().is_none_or(|last| shown - last[1] > EPSILON) {
                knots.push([elapsed, shown]);
            }
        };
        let (mut elapsed, mut shown) = (0.0, 0.0);
        for (from, to) in merged {
            elapsed += (from - shown) * rate;
            push(elapsed, from);
            elapsed += to - from;
            push(elapsed, to);
            shown = to;
        }
        push(elapsed + (length - shown) * rate, length);
        Some(knots)
    }
}

/// The composition's seconds that `knots` from [`Composition::protected_time`]
/// show `elapsed` seconds after the layer's start: straight between knots,
/// held before the first and after the last.
#[cfg(any(feature = "bake", test))]
pub fn along(knots: &[[f64; 2]], elapsed: f64) -> f64 {
    let next = knots.partition_point(|k| k[0] <= elapsed);
    match (
        next.checked_sub(1).and_then(|i| knots.get(i)),
        knots.get(next),
    ) {
        (Some(a), Some(b)) => a[1] + (elapsed - a[0]) / (b[0] - a[0]) * (b[1] - a[1]),
        (Some(a), None) => a[1],
        (None, Some(b)) => b[1],
        (None, None) => elapsed,
    }
}

/// One marker of a composition, at its time in the composition's seconds
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#listsecl)).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompMarker {
    /// When it is, in composition seconds.
    pub time: f64,
    /// What it holds.
    pub marker: Marker,
}

/// The renderer that draws a composition's 3D layers
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#prin)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Renderer {
    /// Its match name.
    pub match_name: String,
    /// The name its menu shows.
    pub name: String,
}

impl Renderer {
    /// The match name of the classic renderer: layers are planes sorted by
    /// depth, which is what the scene draws.
    pub const CLASSIC: &str = "ADBE Escher";

    /// Whether it is the classic renderer.
    pub fn is_classic(&self) -> bool {
        self.match_name == Renderer::CLASSIC
    }
}

/// A composition's motion blur
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#cdta)).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MotionBlur {
    /// Its layers with the motion blur switch are blurred.
    pub on: bool,
    /// How long the shutter stays open, in degrees of a frame.
    pub angle: f64,
    /// Where it opens, in degrees from the frame's time.
    pub phase: f64,
    /// How many samples a frame takes.
    pub samples: u32,
}

impl Default for MotionBlur {
    /// Off, with the shutter a new composition has.
    fn default() -> MotionBlur {
        MotionBlur {
            on: false,
            angle: 180.0,
            phase: -90.0,
            samples: 16,
        }
    }
}

/// One control of a template's panel, as the project keeps it: the id the
/// template's `definition.json` names it by, its kind, and the properties
/// it drives.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PanelControl {
    /// Its id, a UUID.
    pub id: String,
    /// What kind of value it offers.
    pub kind: ControlKind,
    /// The properties it drives; none for a group.
    pub targets: Vec<ControlTarget>,
}

/// What kind of value a panel control offers, by the code the file stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ControlKind {
    /// On or off (1).
    Checkbox,
    /// A number (2).
    Slider,
    /// An angle in degrees (3).
    Angle,
    /// A colour (4).
    Color,
    /// A point (5).
    Point,
    /// A text document (6).
    Text,
    /// A scale, with its values linked or not (9).
    Scale,
    /// A group of other controls (10).
    Group,
    /// A code the reader does not know.
    Other(u32),
}

impl ControlKind {
    /// The kind stored as `code`.
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Checkbox,
            2 => Self::Slider,
            3 => Self::Angle,
            4 => Self::Color,
            5 => Self::Point,
            6 => Self::Text,
            9 => Self::Scale,
            10 => Self::Group,
            other => Self::Other(other),
        }
    }
}

/// A property a panel control drives: the layer, by composition and layer
/// id, and the path down to the property.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ControlTarget {
    /// The id of the composition the layer is in.
    pub composition: u32,
    /// The layer's id.
    pub layer: u32,
    /// Each group, then the property, below the layer's root.
    pub path: Vec<PathStep>,
}

/// One step of a [`ControlTarget`]'s path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathStep {
    /// The match name, such as `ADBE Transform Group`.
    pub match_name: String,
    /// Its index among its siblings, where the file gives one: which effect
    /// of the layer's effects, for one.
    pub index: Option<u32>,
}

/// One layer of a composition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layer {
    /// The file's id, which parent and matte links refer to.
    pub id: u32,
    /// The name shown for the layer; its source item's when it has none.
    pub name: String,
    /// What sort of layer it is.
    pub kind: LayerKind,
    /// What kind of light this layer is (`ldta` 0x88), present only when `kind == LayerKind::Light`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light_type: Option<LightType>,
    /// The id of the item it shows, if any.
    pub source: Option<u32>,
    /// The id of its parent layer, if any.
    pub parent: Option<u32>,
    /// When it starts showing, in composition seconds.
    pub in_point: f64,
    /// When it stops showing, in composition seconds.
    pub out_point: f64,
    /// Where its own time 0 falls, in composition seconds.
    pub start_time: f64,
    /// How fast its own time runs against the composition's: 2 plays at half
    /// speed, a negative value plays backwards.
    pub stretch: f64,
    /// Its on-off switches.
    pub switches: Switches,
    /// How it blends with the layers below.
    pub blend_mode: BlendMode,
    /// How it uses its track matte.
    pub track_matte: TrackMatte,
    /// The id of its track matte layer, in files that store one; older files
    /// use the layer above.
    pub matte_layer: Option<u32>,
    /// The root of its property tree: transform, masks, effects, contents.
    pub properties: Group,
}

impl Layer {
    /// When it starts and stops showing, in composition seconds. A layer
    /// that runs backwards keeps its in point after its out point and shows
    /// between the two all the same (`docs/design/aep-evidence.md`, W1).
    pub fn shown(&self) -> (f64, f64) {
        (
            self.in_point.min(self.out_point),
            self.in_point.max(self.out_point),
        )
    }
}

/// A property group, such as `ADBE Transform Group`, a mask or an effect.
/// Match names are data: the tree has no type per property.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// The name the file matches the group by, such as `ADBE Effect Parade`;
    /// empty on a layer's root group.
    pub match_name: String,
    /// The name the user gave it, if any (`Mask 1`, `Group 1`).
    pub name: Option<String>,
    /// Whether it applies; a switched-off effect or layer style does not.
    pub enabled: bool,
    /// Whether it is hidden in the timeline because it does not apply to the
    /// layer as it is, such as a 3D-only group on a 2D layer.
    pub hidden: bool,
    /// Its groups and properties, in file order.
    pub children: Vec<Child>,
    /// A mask's settings, on an `ADBE Mask Atom` group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<MaskSettings>,
    /// The number expressions name it by, where that is not its place among
    /// the children of its group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<usize>,
}

/// The settings of a mask, from its `mkif`
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#mkif)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MaskSettings {
    /// It covers what is outside its path.
    pub inverted: bool,
    /// Its motion blur: 0 as the layer's, 1 off, 2 on.
    pub motion_blur: u8,
    /// Its feather falls off linearly instead of smoothly.
    pub linear_falloff: bool,
    /// How it combines with the masks above it: 0 none, 1 add, 2 subtract,
    /// 3 intersect, 4 lighten, 5 darken, 6 difference.
    pub mode: u32,
    /// The id an effect's path parameter names it by ([`Value::Mask`]).
    pub id: u32,
}

impl Group {
    /// Every property below the group, depth first.
    pub fn properties(&self) -> Box<dyn Iterator<Item = &Property> + '_> {
        Box::new(self.children.iter().flat_map(|child| match child {
            Child::Group(group) => group.properties(),
            Child::Property(property) => Box::new(std::iter::once(property)),
        }))
    }
}

/// One child of a [`Group`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Child {
    /// A nested group.
    Group(Group),
    /// A property.
    Property(Property),
}

/// An animatable property, such as `ADBE Position`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Property {
    /// The name the file matches the property by.
    pub match_name: String,
    /// The name the user gave it, if any.
    pub name: Option<String>,
    /// Whether it applies.
    pub enabled: bool,
    /// Whether it is hidden in the timeline because it does not apply to the
    /// layer as it is: a 3D-only property on a 2D layer, or the unused half of
    /// a separable position. It then never changes a frame.
    pub hidden: bool,
    /// Whether a separable property (`ADBE Position`) has its dimensions
    /// separated: its `_0`, `_1` and `_2` streams then hold the value.
    pub separated: bool,
    /// Its value, or its keyframes.
    pub value: Stream,
    /// The expression that computes it, if any.
    pub expression: Option<Expression>,
    /// The smallest value it takes, where the file stores one.
    pub min: Option<f64>,
    /// The largest value it takes, where the file stores one.
    pub max: Option<f64>,
    /// Where its value is in the file it was decoded from, when it is a
    /// static value the export can write back ([D45]).
    ///
    /// [D45]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D045-export-patches-the-project-it-came-from.md
    #[serde(skip)]
    pub origin: Option<Origin>,
}

/// Where a static value is in a file: its `cdat` numbers, as offsets into
/// the file it was decoded from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The bytes of the numbers the value is read from: `dims` big-endian
    /// doubles.
    pub numbers: std::ops::Range<usize>,
    /// How many numbers the value has.
    pub dims: usize,
    /// Whether they are a colour, stored as alpha, red, green and blue from
    /// 0 to 255.
    pub color: bool,
}

/// A property's value over time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    /// One value at all times.
    Static(Value),
    /// Keyframes, sorted by time.
    Animated(Vec<Keyframe>),
}

/// One keyframe of a property
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#interpreting-keyframes)).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Keyframe {
    /// When it is, in composition seconds.
    pub time: f64,
    /// Its value.
    pub value: Value,
    /// How the segment that ends here moves.
    pub in_interpolation: Interpolation,
    /// How the segment that starts here moves.
    pub out_interpolation: Interpolation,
    /// The temporal ease into the keyframe: one per dimension for numbers,
    /// one for the whole value for spatial values and colours.
    pub in_ease: Vec<Ease>,
    /// The temporal ease out of the keyframe, laid out as `in_ease`.
    pub out_ease: Vec<Ease>,
    /// The motion path's tangents, on spatial properties.
    pub spatial: Option<Spatial>,
    /// The out ease follows the in ease.
    pub continuous: bool,
    /// The ease is computed from the neighbouring keyframes.
    pub auto_bezier: bool,
    /// The time is derived from the path, between the keyframes around it.
    pub roving: bool,
    /// For a format that keeps an ease as a share of the way over a share of
    /// the time: the cubic from this keyframe to the next, `[x1, y1, x2, y2]`,
    /// one per dimension or one for all of them. It takes the place of the
    /// eases on both sides; a hold still holds. Empty in a format whose eases
    /// are speeds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<[f64; 4]>,
}

/// A temporal ease on one side of a keyframe.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ease {
    /// Speed, in the value's units per second.
    pub speed: f64,
    /// How far the ease reaches into the segment, from 0 to 1.
    pub influence: f64,
}

/// A spatial keyframe's motion-path tangents, as offsets from its value.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spatial {
    /// The tangent into the keyframe.
    pub in_tangent: Vec<f64>,
    /// The tangent out of the keyframe.
    pub out_tangent: Vec<f64>,
    /// The path runs smoothly through the keyframe.
    pub continuous: bool,
    /// The tangents are computed from the neighbouring keyframes.
    pub auto_bezier: bool,
}

/// An expression attached to a property.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Expression {
    /// Its source text, line breaks as typed.
    pub text: String,
    /// Whether it is switched on.
    pub enabled: bool,
}

/// One value of a property.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    /// A number: an opacity, a rotation, a slider.
    Number(f64),
    /// A 2D vector: a size, a shape position.
    Vector2([f64; 2]),
    /// A 3D vector: a position, an anchor point, a scale.
    Vector3([f64; 3]),
    /// A colour.
    Color(Color),
    /// A bezier path: a mask's or a shape's.
    Path(Path),
    /// A text layer's text and its style.
    Text(Box<TextDocument>),
    /// Data an effect keeps for a parameter (`aRbp`), laid out as that
    /// effect's own, such as a Curves effect's points.
    Data(Vec<u8>),
    /// A layer of the same composition, by its id, as a layer parameter of
    /// an effect names it (its `tdpi`).
    Layer(u32),
    /// A layer's or a composition's marker; its time is its keyframe's.
    Marker(Box<Marker>),
    /// A mask of the same layer, by the id its `mkif` gives it, as a
    /// path parameter of an effect names it (its `tdli`).
    Mask(u32),
    /// The colour and alpha stops of a gradient (`LIST:GCst`).
    Gradient(Box<GradientStops>),
    /// A value the reader does not decode yet.
    Opaque {
        /// What sort of value it is.
        reason: Reason,
    },
}

/// The stops of a gradient, as the project keeps them in its `LIST:GCky`:
/// colours and alphas apart, each in the order of its stops.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GradientStops {
    /// Where its colours lie.
    pub colors: Vec<ColorStop>,
    /// Where its alphas lie.
    pub alphas: Vec<AlphaStop>,
}

/// One colour of a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ColorStop {
    /// Where it lies, 0 at the gradient's start to 1 at its end.
    pub offset: f64,
    /// Where between it and the next colour stop the two mix half and
    /// half, as a share of the way, 0.5 for straight between.
    pub midpoint: f64,
    /// Its colour, `[r, g, b, a]`, each 0 to 1; its alpha is not used.
    pub color: [f64; 4],
}

/// One alpha of a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AlphaStop {
    /// Where it lies, 0 at the gradient's start to 1 at its end.
    pub offset: f64,
    /// Where between it and the next alpha stop the two mix half and
    /// half, as a share of the way, 0.5 for straight between.
    pub midpoint: f64,
    /// Its alpha, 0 to 1.
    pub alpha: f64,
}

/// One marker
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#listnmrd)):
/// what expressions read of it beside its time.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Marker {
    /// Its comment, the text shown on it.
    pub comment: String,
    /// How long it lasts, in seconds; 0 for a marker at one moment.
    pub duration: f64,
    /// Its chapter.
    pub chapter: String,
    /// Its web link.
    pub url: String,
    /// The frame target of its web link.
    pub frame_target: String,
    /// Its cue point's name.
    pub cue_point_name: String,
    /// Its cue point's parameters, key and value, in order.
    pub parameters: Vec<(String, String)>,
    /// Whether it is an event cue point; a navigation marker is not.
    pub event_cue_point: bool,
    /// Whether it marks a protected region.
    pub protected_region: bool,
    /// Its label colour, 1 to 16; 0 for none.
    pub label: u32,
}

/// A bezier path
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#listshap)).
/// A shape's path is in the pixels of its group; a mask's is in the pixels
/// of a layer without a source, and in fractions of the source's size on a
/// layer with one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Path {
    /// The last vertex joins the first.
    pub closed: bool,
    /// The vertices, in order.
    pub vertices: Vec<Vertex>,
}

/// One vertex of a [`Path`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Vertex {
    /// Where it is.
    pub point: [f64; 2],
    /// The incoming control point, as an offset from `point`.
    pub in_tangent: [f64; 2],
    /// The outgoing control point, as an offset from `point`.
    pub out_tangent: [f64; 2],
}

/// What sort of value an [`Value::Opaque`] holds, so the report can count
/// how often each appears. It prints as its name, as `--json` writes it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Display, EnumIter,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Reason {
    /// The colour stops of a gradient laid out other than the reader
    /// knows.
    Gradient,
    /// A stream whose value lives in a record of its own, such as an
    /// effect's arbitrary data.
    Valueless,
    /// A value with a number of dimensions no stream kind has.
    Dimensions,
    /// A property whose body is neither a stream nor a group, such as a
    /// layer's alternate source.
    OtherBody,
}

/// A layer's switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Switches {
    /// It renders.
    pub enabled: bool,
    /// Its sound plays: the switch beside the video switch, on a layer
    /// whose source has sound.
    pub audio: bool,
    /// It is a 3D layer.
    pub three_d: bool,
    /// It is soloed.
    pub solo: bool,
    /// It is hidden from the timeline when shy layers are hidden.
    pub shy: bool,
    /// It is a guide, which does not render.
    pub guide: bool,
    /// It has motion blur.
    pub motion_blur: bool,
    /// It is a null: a layer that only carries a transform.
    pub null: bool,
    /// It is an adjustment layer, applying its effects to the layers below.
    pub adjustment: bool,
    /// On a composition layer, its layers are composited straight into the
    /// one it sits in, unclipped; on a text or shape layer it is drawn at
    /// every scale, which a vector renderer always does.
    pub collapse: bool,
    /// On a composition layer, its layers are drawn at the size it lands at,
    /// still cut to its canvas; `.aep` knows no such layer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub continuous: bool,
    /// How it turns by itself.
    pub orient: AutoOrient,
}

/// How a layer turns by itself, as it moves or towards what it looks at
/// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#ldta),
/// flags A bit 4, flags B bits 0, 5 and 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, strum::Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum AutoOrient {
    /// It does not.
    #[default]
    Off,
    /// It turns along its motion path.
    AlongPath,
    /// A 3D layer turns to face the composition's camera.
    TowardsCamera,
    /// A camera or a light turns towards its point of interest, its anchor
    /// point: a two-node rig.
    TowardsPoint,
    /// Each character of a per-character 3D text layer faces the camera.
    CharactersTowardCamera,
}

/// Declares a unit enum read from one of the file's numeric codes: the
/// variants are the table, and `Other` keeps a code the reader does not know.
/// It prints as its name, as `--json` writes it.
macro_rules! coded {
    (
        $(#[$meta:meta])*
        pub enum $name:ident: $code:ty {
            $($(#[$doc:meta])* $variant:ident = $pattern:pat,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, ::serde::Serialize,
            ::strum::Display, ::strum::EnumIter,
        )]
        #[serde(rename_all = "snake_case")]
        #[strum(serialize_all = "snake_case")]
        pub enum $name {
            $($(#[$doc])* $variant,)*
            /// A code this reader does not know yet.
            #[strum(to_string = "{{\"other\":{0}}}")]
            Other($code),
        }

        impl From<$code> for $name {
            fn from(code: $code) -> Self {
                match code {
                    $($pattern => Self::$variant,)*
                    other => Self::Other(other),
                }
            }
        }
    };
}

coded! {
    /// The platform that wrote a project
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#head)).
    pub enum Platform: u32 {
        /// Windows.
        Windows = 12,
        /// macOS, on either processor.
        Mac = 13 | 14,
    }
}

mod effect;
mod text;

pub use effect::{Control, EffectDefinition, Parameter};
pub use text::{
    BaselineOption, Caps, CharacterStyle, ComposedLine, ComposedSegment, Composer, Justification,
    Kerning, LeadingType, LineJoin, Outlines, ParagraphStyle, Run, TextDocument, TextFrame,
};

coded! {
    /// What sort of layer it is
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#ldta), 0x83).
    pub enum LayerKind: u8 {
        /// Footage, a solid, a composition, a null or an adjustment layer.
        Av = 0,
        /// A light.
        Light = 1,
        /// A camera.
        Camera = 2,
        /// Text.
        Text = 3,
        /// Vector shapes.
        Shape = 4,
        /// A 3D model.
        Model = 5,
        /// A parametric mesh.
        Mesh = 7,
    }
}

coded! {
    /// What sort of light a light layer is (`ldta` 0x88).
    pub enum LightType: u32 {
        /// Parallel (directional) light.
        Parallel = 0,
        /// Spot light.
        Spot = 1,
        /// Point light.
        Point = 2,
        /// Ambient light.
        Ambient = 3,
    }
}

coded! {
    /// How a layer blends with the layers below
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#ldta), 0x63).
    pub enum BlendMode: u8 {
        /// Normal; cameras and lights store 0.
        Normal = 0 | 2,
        /// Dissolve.
        Dissolve = 3,
        /// Add.
        Add = 4,
        /// Multiply.
        Multiply = 5,
        /// Screen.
        Screen = 6,
        /// Overlay.
        Overlay = 7,
        /// Soft light.
        SoftLight = 8,
        /// Hard light.
        HardLight = 9,
        /// Darken.
        Darken = 10,
        /// Lighten.
        Lighten = 11,
        /// Classic difference.
        ClassicDifference = 12,
        /// Hue.
        Hue = 13,
        /// Saturation.
        Saturation = 14,
        /// Colour.
        Color = 15,
        /// Luminosity.
        Luminosity = 16,
        /// Stencil alpha.
        StencilAlpha = 17,
        /// Stencil luma.
        StencilLuma = 18,
        /// Silhouette alpha.
        SilhouetteAlpha = 19,
        /// Silhouette luma.
        SilhouetteLuma = 20,
        /// Luminescent premultiply.
        LuminescentPremultiply = 21,
        /// Alpha add.
        AlphaAdd = 22,
        /// Classic colour dodge.
        ClassicColorDodge = 23,
        /// Classic colour burn.
        ClassicColorBurn = 24,
        /// Exclusion.
        Exclusion = 25,
        /// Difference.
        Difference = 26,
        /// Colour dodge.
        ColorDodge = 27,
        /// Colour burn.
        ColorBurn = 28,
        /// Linear dodge.
        LinearDodge = 29,
        /// Linear burn.
        LinearBurn = 30,
        /// Linear light.
        LinearLight = 31,
        /// Vivid light.
        VividLight = 32,
        /// Pin light.
        PinLight = 33,
        /// Hard mix.
        HardMix = 34,
        /// Lighter colour.
        LighterColor = 35,
        /// Darker colour.
        DarkerColor = 36,
        /// Subtract.
        Subtract = 37,
        /// Divide.
        Divide = 38,
        /// The colour whose luma is the higher. This and the next four are of
        /// timelines: no layered project stores their numbers.
        LighterLuma = 250,
        /// Hue, whose channels stop at their ends.
        HueClamped = 251,
        /// Saturation, the same way.
        SaturationClamped = 252,
        /// Colour, the same way.
        ColorClamped = 253,
        /// Luminosity, the same way.
        LuminosityClamped = 254,
    }
}

coded! {
    /// How a layer uses its track matte
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#ldta), 0x6B).
    pub enum TrackMatte: u8 {
        /// No matte.
        None = 0,
        /// The matte's alpha.
        Alpha = 1,
        /// The matte's alpha, inverted.
        AlphaInverted = 2,
        /// The matte's luminance.
        Luma = 3,
        /// The matte's luminance, inverted.
        LumaInverted = 4,
    }
}

/// A time range in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Span {
    /// Where the range starts.
    pub start: f64,
    /// Where the range ends.
    pub end: f64,
}

/// How a footage item's alpha channel is interpreted (`sspc` 0x45..0x49).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AlphaMode {
    /// Straight (unpremultiplied) alpha, or no alpha channel.
    #[default]
    Straight,
    /// RGB channels premultiplied over a matte colour `[r, g, b]` (`0..=255`).
    Premultiplied {
        /// Matte colour `[r, g, b]`.
        color: [u8; 3],
    },
    /// Ignore the alpha channel and treat every pixel as opaque.
    Ignore,
}

impl AlphaMode {
    /// Whether this is the default ([`AlphaMode::Straight`]).
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Straight)
    }
}

/// A footage item's media: its size and timing, and where it comes from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Footage {
    /// Width in pixels; 0 for audio.
    pub width: u32,
    /// Height in pixels; 0 for audio.
    pub height: u32,
    /// Pixel aspect ratio: 1 for square pixels.
    pub pixel_aspect: f64,
    /// Frames per second it plays at; 0 for stills.
    pub frame_rate: f64,
    /// Duration in seconds; 0 for stills and solids.
    pub duration: f64,
    /// How the footage's alpha channel is interpreted.
    #[serde(default, skip_serializing_if = "AlphaMode::is_default")]
    pub alpha: AlphaMode,
    /// Where the pixels come from.
    #[serde(flatten)]
    pub source: Source,
}

impl Footage {
    /// Whether it has a picture; without one it is a sound.
    pub fn has_picture(&self) -> bool {
        self.width > 0 && self.height > 0
    }
}

/// Where a footage item's pixels come from.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Source {
    /// A solid colour.
    Solid {
        /// The colour.
        color: Color,
    },
    /// A file on disk.
    File {
        /// The absolute path as stored, or `None` when its record cannot be read.
        path: Option<String>,
    },
    /// Numbered picture files played one a frame.
    Sequence {
        /// Their absolute path as stored, with the range of their numbers
        /// in brackets, as [`nakkash_format::Sequence`] reads it. The
        /// numbers have no zeros in front: how many digits the files are
        /// named with is not stored.
        path: String,
    },
    /// A stand-in for missing media.
    Placeholder,
    /// A stand-in for the track of this number of a clip that has several,
    /// counted from 0 at the bottom, which whoever plays the clip gives.
    Track(u32),
}

/// A colour, each channel a fraction from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Color {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
    /// Alpha.
    pub a: f64,
}

coded! {
    /// How a keyframe's side of a segment moves
    /// ([spec](https://github.com/forticheprod/aep_parser/blob/main/docs/file_format.md#keyframe-items)).
    pub enum Interpolation: u8 {
        /// A straight line.
        Linear = 1,
        /// A curve shaped by the eases.
        Bezier = 2,
        /// The value holds until the next keyframe.
        Hold = 3,
    }
}

#[cfg(test)]
#[path = "../tests/unit/model.rs"]
mod tests;
