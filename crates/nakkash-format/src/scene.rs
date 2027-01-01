//! The typed scene model the compiler consumes, and [`Document`], which keeps
//! it with the JSON it was read from.

use crate::address::Id;
use crate::{Address, Cutout, Result, TrackRequest};
use serde_json::Value as Json;

use crate::anim::AnimTrack;
use crate::item::Item;
use crate::parse::scene_from_value;
use crate::preset::{PresetSpec, lookup, names};
use crate::property::Prop;
use crate::shorthand::{
    Along, Behaviour, Bone, Duck, Ik, Matte, MediaAlpha, Position, RectShape, Shutter,
};
use crate::slots::Slot;
use crate::text::TextContent;
use crate::units::{Color, Size, Time, TimeSpan};
use crate::value::Value;

/// A whole scene: its root composition, which is the canvas the scene
/// draws, and what every composition shares.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Format version; always 1 for now.
    pub version: u32,
    /// The scene's own canvas, clock and layers, a composition like any
    /// other, whose id is [`SCENE`](crate::address::SCENE). Its background
    /// is opaque black unless set.
    pub root: Comp,
    /// The scene's own presets, which hide built-ins of the same name.
    pub presets: Vec<(String, PresetSpec)>,
    /// Font files and folders, relative to the scene file, besides the built-in Inter.
    pub fonts: Vec<String>,
    /// Compositions that `comp` layers draw, in the order written.
    pub comps: Vec<Comp>,
    /// What its layers and slots do ([D50]).
    ///
    /// [D50]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D050-roles-name-what-a-master-layers-do.md
    pub roles: Vec<crate::roles::Role>,
    /// What a variant may not change ([D51]).
    ///
    /// [D51]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D051-locks-are-refused-in-the-edit.md
    pub locks: Vec<crate::Lock>,
}

/// A composition: a canvas of its own, with its own clock and layers, that
/// any number of `comp` layers draw as their content.
#[derive(Debug, Clone, PartialEq)]
pub struct Comp {
    /// Its name in `comps`, which `comp` layers write, or
    /// [`SCENE`](crate::address::SCENE) for the scene's root.
    pub id: String,
    /// Its canvas in pixels, which is also the box of a layer that draws it.
    pub size: Size,
    /// Its frames per second: its layers' times count in its frames.
    pub fps: f64,
    /// Its length; a layer that draws it shows nothing past it.
    pub duration: Time,
    /// The colour behind its layers; clear unless set.
    pub background: Color,
    /// The shutter its layers with `mblur` blur over.
    pub shutter: Shutter,
    /// Its layers in paint order: the first is at the back.
    pub layers: Vec<Layer>,
    /// Its named moments, resolved, in the order written.
    pub labels: Vec<(String, Time)>,
    /// The named values it declares, which its layers' values may follow
    /// (D44). The values are already resolved in `layers`.
    pub slots: Vec<Slot>,
}

impl Scene {
    /// Finds a preset by name: the scene's own first, then the built-ins.
    pub fn preset(&self, name: &str) -> Option<&PresetSpec> {
        lookup(&self.presets, name)
    }

    /// Every usable preset name, the scene's own first, without duplicates.
    pub fn preset_names(&self) -> Vec<&str> {
        names(&self.presets)
    }

    /// The composition called `id`, if the scene has one.
    pub fn comp(&self, id: &str) -> Option<&Comp> {
        self.comps.iter().find(|c| c.id == id)
    }

    /// The layer `ids` lead to from the root, through the `comp` layers on
    /// the way, as it is drawn there: with their overrides set.
    pub fn layer(&self, ids: &[Id]) -> Option<&Layer> {
        let (last, outer) = ids.split_last()?;
        let mut layers = self.root.layers.as_slice();
        for id in outer {
            let layer = layers.iter().find(|l| l.id == id.as_ref())?;
            layers = self.drawn(layer)?;
        }
        layers.iter().find(|l| l.id == last.as_ref())
    }

    /// The layer `address` names, at any depth as drawn ([`Scene::layer`]),
    /// or as written in a composition: `scene.comps.card.layers[title]`
    /// ([`Address::written`]). `None` for any other address.
    pub fn find(&self, address: &Address) -> Option<&Layer> {
        match (address.layers.is_empty(), address.written_in_comp()) {
            (false, _) if address.keys.is_empty() => self.layer(&address.layers),
            (true, Some((comp, id))) => self.comp(comp)?.layers.iter().find(|l| l.id == id),
            _ => None,
        }
    }

    /// The composition a `comp` layer draws: its own instance when it
    /// overrides any, else the one every such layer shares. `None` for any
    /// other layer.
    pub fn drawn_comp<'a>(&'a self, layer: &'a Layer) -> Option<&'a Comp> {
        let Content::Comp(comp) = &layer.content else {
            return None;
        };
        match &comp.instance {
            Some(instance) => Some(instance),
            None => self.comp(&comp.id),
        }
    }

    /// The layers a `comp` layer draws, those of [`Scene::drawn_comp`].
    /// `None` for any other layer.
    pub fn drawn<'a>(&'a self, layer: &'a Layer) -> Option<&'a [Layer]> {
        self.drawn_comp(layer).map(|c| c.layers.as_slice())
    }

    /// The address of every layer at any depth, in paint order: each layer,
    /// then the layers of the composition it draws.
    pub fn addresses(&self) -> Vec<Address> {
        fn collect(scene: &Scene, layers: &[Layer], outer: &[Id], all: &mut Vec<Address>) {
            for layer in layers {
                let Ok(id) = layer.id.parse::<Id>() else {
                    continue;
                };
                let ids: Vec<Id> = outer.iter().cloned().chain([id]).collect();
                all.push(Address::layer(ids.iter().cloned()));
                if let Some(inner) = scene.drawn(layer) {
                    collect(scene, inner, &ids, all);
                }
            }
        }
        let mut all = Vec::new();
        collect(self, &self.root.layers, &[], &mut all);
        all
    }
}

/// One thing on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Unique name, used to address the layer in edits.
    pub id: String,
    /// What the layer draws.
    pub content: Content,
    /// The fill colour of a rect layer, straight RGBA from 0 to 1; a text
    /// layer's colours are in its runs.
    pub fill: [f64; 4],
    /// Where the layer's anchor sits, in its parent's box or on the canvas:
    /// its centre, unless `anchor` moves it.
    pub at: Position,
    /// Resting values set on the layer, by property, in the order written.
    pub values: Vec<(Prop, Value)>,
    /// Entrance behaviour; JSON key `in`.
    pub enter: Option<Behaviour>,
    /// Exit behaviour; JSON key `out`. It ends as the layer's span ends, or
    /// its composition when it has no span.
    pub exit: Option<Behaviour>,
    /// Free-form animation tracks.
    pub anim: Vec<AnimTrack>,
    /// The layer it moves with: its position, rotation and scale apply on top
    /// of the parent's.
    pub parent: Option<String>,
    /// On a bone whose parent is a bone, the target the two reach for: it
    /// sets both bones' `rotate`, and their `scale-x` when it stretches
    /// ([D127]).
    ///
    /// [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
    pub ik: Option<Ik>,
    /// When it shows, on its composition's timeline; always when `None`.
    pub span: Option<TimeSpan>,
    /// Where its own time 0 falls on its composition's timeline. Its keys and
    /// its entrance are in its own time, so moving it is one edit.
    pub offset: Time,
    /// How slowly its own time runs: 2 plays at half speed; a negative value
    /// runs backwards from `offset`, so its keys play before `offset`.
    pub stretch: f64,
    /// Masks that cut what it draws, combined in order, before its effects.
    pub mask: Vec<Item>,
    /// Effects on what it draws, applied in order.
    pub fx: Vec<Item>,
    /// What is laid where it lands, after its masks, effects and transform
    /// ([D99]): each item of a [`Role::Under`](crate::item::Role::Under)
    /// kind under it, of a [`Role::Over`](crate::item::Role::Over) kind on
    /// its pixels, in order. Empty, it changes nothing.
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    pub finish: Vec<Item>,
    /// Its effects apply to what is below it in its composition instead,
    /// where it draws (everywhere for a filter layer, which draws nothing),
    /// and it does not draw itself.
    pub adjust: bool,
    /// A `comp` layer whose composition's layers draw straight into the
    /// canvas it sits in, under its transform: not clipped to the
    /// composition's canvas, without its background, and with its effects
    /// run over the canvas it sits in, in that canvas's coordinates. On a
    /// flat `shapes` or `text` layer, its effects run after its transform,
    /// their points in px of the canvas it sits in and their lengths scaled
    /// by its own magnification, never below 1 (D120).
    pub collapse: bool,
    /// Left out of the frame, yet kept in the scene; its children still move with it.
    pub hidden: bool,
    /// The layer of its own list whose drawing decides where it shows.
    pub matte: Option<Matte>,
    /// The sounds its own comes down under while they are heard ([D536]).
    ///
    /// [D536]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D536-a-sound-ducks-under-others.md
    pub duck: Option<Duck>,
    /// How it blends with what is below it in its composition, one of
    /// [`BLEND_MODES`].
    pub blend: &'static str,
    /// It is blurred along its motion, over its composition's shutter.
    pub mblur: bool,
    /// It is a plane in its composition's 3D space, seen through the
    /// composition's camera ([D58]); a camera always is.
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    pub three_d: bool,
    /// How it turns by itself ([D129]): along its motion, or to face the
    /// camera.
    ///
    /// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
    pub auto_orient: AutoOrient,
    /// The outline it rides ([D158]): an item of another layer of its list,
    /// which places its anchor by arc length at `along-progress`, its own
    /// position and depth then adding to that point.
    ///
    /// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
    pub along: Option<Along>,
    /// The profile of its bevel when it is a solid ([D161]): a row of
    /// [`BEVEL_SHAPES`](crate::solid::BEVEL_SHAPES), the first unless it
    /// says otherwise.
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    pub bevel_shape: &'static crate::solid::BevelShape,
    /// The check rules it breaks on purpose ([D132]), in [`CheckRule`]
    /// order, each once: `check` reports none of their findings on it or
    /// on the layers inside it.
    ///
    /// [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md
    pub intended: Vec<CheckRule>,
    /// The cameras of its list it is seen through ([D133]): all of them
    /// unless it names some.
    ///
    /// [D133]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md
    pub cameras: Cameras,
}

/// The cameras a layer is seen through ([D133]), named by the ids of
/// camera layers of its own list. While its composition is seen through
/// a camera it is not seen through, the layer is not drawn, as outside
/// its span; it still moves its children, and its sound plays on.
///
/// [D133]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Cameras {
    /// Every camera, and the default view of a composition with none
    /// showing.
    #[default]
    All,
    /// These cameras alone (`seen-by`): a shot's own props.
    Only(Vec<String>),
    /// Every camera but these, and the default view (`hidden-from`): a
    /// ceiling the top view looks through.
    Except(Vec<String>),
}

impl Cameras {
    /// The camera ids it names, none for [`Cameras::All`].
    pub fn named(&self) -> &[String] {
        match self {
            Cameras::All => &[],
            Cameras::Only(ids) | Cameras::Except(ids) => ids,
        }
    }
}

/// A check rule a layer may say it breaks on purpose ([D132]), named as
/// the check report prints the rule: a prop meant to bleed past the frame
/// is `offscreen` on purpose. The rules of the whole scene (`crowd`,
/// `flash`) and a corner pin that makes no quad (`pin`), which draws
/// nothing whatever was meant, cannot be.
///
/// [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    strum::EnumString,
    strum::Display,
    strum::VariantNames,
    strum::VariantArray,
)]
#[strum(serialize_all = "snake_case")]
pub enum CheckRule {
    /// The layer leaves the canvas.
    Offscreen,
    /// The layer leaves the title-safe area.
    Unsafe,
    /// The layer moves farther in one frame than the eye follows smoothly.
    Judder,
    /// One step of a move is many times longer than those around it.
    Jump,
    /// The text is read for less time than it takes to read.
    TextHold,
    /// A move runs at one speed from start to end.
    Easing,
    /// The text stands out too little from what is behind it.
    Contrast,
    /// The text's glyphs run into another text's.
    Overlap,
    /// The layer's clip has no frame for some of the time the layer shows.
    NoFrame,
    /// The layer's picture or clip is drawn far above its own size.
    Upscale,
    /// The text is all there is to read and too small for a phone.
    SmallText,
    /// No frame shows the layer.
    Unseen,
    /// The sound is still going where what plays it ends.
    SoundCut,
    /// The sound's file does not read.
    NoSound,
}

/// The one word a rule in a layer's `check` is set to ([D132]).
///
/// [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md
pub const INTENDED: &str = "intended";

/// How a layer turns by itself ([D129]), on top of its own rotation and
/// orientation.
///
/// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Default,
    strum::EnumString,
    strum::Display,
    strum::VariantNames,
)]
#[strum(serialize_all = "lowercase")]
pub enum AutoOrient {
    /// It does not.
    #[default]
    Off,
    /// It turns along its motion path: a flat layer's X axis, and a 3D
    /// layer's or a camera's Z axis, point the way it moves.
    Path,
    /// A 3D layer turns to face the composition's camera.
    Camera,
}

/// The blend modes a layer takes, `normal` first, which is the default.
pub const BLEND_MODES: [&str; 35] = [
    "normal",
    "multiply",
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
    "divide",
    "linear-burn",
    "vivid-light",
    "pin-light",
    "hard-mix",
    "lighter-color",
    "darker-color",
    "lighter-luma",
    "hue-clamped",
    "saturation-clamped",
    "color-clamped",
    "luminosity-clamped",
    "stencil-alpha",
    "stencil-luma",
    "silhouette-alpha",
    "silhouette-luma",
];

impl Layer {
    /// The resting value it sets for `prop`, if any.
    pub fn value(&self, prop: Prop) -> Option<Value> {
        self.values
            .iter()
            .find(|(p, _)| *p == prop)
            .map(|(_, v)| v.clone())
    }

    /// Where `prop` rests on this layer: the value it sets, else the
    /// registry's rest, with `at` resolved in `extent` for a box of `own`.
    ///
    /// A camera that sets no depth rests at minus its zoom, so it sees a
    /// plane at depth 0 at 100 %. A layer that rides an outline (`along`)
    /// rests on it: its position and depth add to the outline's point, so
    /// they rest at 0.
    pub fn rest(&self, prop: Prop, extent: kurbo::Rect, own: kurbo::Rect) -> Value {
        if let Some(value) = self.value(prop) {
            return value;
        }
        if self.along.is_some() {
            if prop == Prop::POSITION {
                return Value::Point([0.0, 0.0]);
            }
            if prop == Prop::Z {
                return Value::Number(0.0);
            }
        }
        match (&prop.spec().rest, &self.content) {
            (crate::property::Rest::Depth, Content::Camera(_)) => {
                let zoom = self.rest(Prop::ZOOM, extent, own);
                Value::Number(-zoom.as_number().expect("zoom is a number"))
            }
            _ => prop.spec().rest(&self.at, extent, own),
        }
    }
}

/// What a layer draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// Text, with its style.
    Text(Box<TextContent>),
    /// A rectangle, possibly with rounded corners.
    Rect(RectShape),
    /// Shape items: groups, outlines and the paints that draw them. The
    /// first item draws on top.
    Shapes(Vec<Item>),
    /// A composition, drawn in the layer's box at the layer's time.
    Comp(CompContent),
    /// A picture file stretched over the layer's box.
    Image(ImageContent),
    /// A video clip played in the layer's own time over the layer's box.
    Video(VideoContent),
    /// A sound file played in the layer's own time; it draws nothing.
    Audio(AudioContent),
    /// Nothing: a point that other layers move with.
    Pivot,
    /// Nothing: a pivot that runs for a length along its own X axis, which
    /// an `ik` turns ([D127]).
    ///
    /// [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
    Bone(Bone),
    /// Nothing: the viewpoint of its composition's 3D layers.
    Camera(CameraContent),
    /// Nothing: a light that shades its composition's 3D layers ([D159]).
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    Light(LightContent),
    /// A sphere round the layer's origin, of the radius its `radius` row
    /// gives, seen through the camera and lit by the lights ([D160]).
    ///
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    Sphere,
    /// Nothing of its own: its effects apply to what is below it in its
    /// composition, mixed in by its opacity and matte.
    Filter,
}

/// A camera: where it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraContent {
    /// It turns to look at its `target`, which the layer sets or animates:
    /// a two-node camera. Otherwise it looks along its own depth axis.
    pub aim: bool,
}

/// A light ([D159]): its kind, how it fades, and where it shines.
///
/// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightContent {
    /// The kind of light, a row of [`LIGHT_KINDS`](crate::light::LIGHT_KINDS).
    pub kind: &'static crate::light::LightKind,
    /// How it fades with distance, a row of
    /// [`FALLOFFS`](crate::light::FALLOFFS); `none` for a kind that does
    /// not fade.
    pub falloff: &'static crate::light::Falloff,
    /// It turns to shine towards its `target`, which the layer sets or
    /// animates, as a two-node camera looks. Otherwise it shines along its
    /// own depth axis.
    pub aim: bool,
}

/// What a `comp` layer draws: a composition, as it is or with the layer's
/// `overrides` set over its layers.
#[derive(Debug, Clone, PartialEq)]
pub struct CompContent {
    /// The composition's id under `comps`.
    pub id: String,
    /// The composition as this layer draws it, when it writes `overrides`:
    /// read again with the slot values they give, so its `bg`, its `dur`
    /// and its layers' values follow them, and with their layer keys set
    /// over its layers, validated as any composition is. `None` when it
    /// writes none, and draws the composition every such layer shares.
    pub instance: Option<Box<Comp>>,
    /// It is drawn where it lands, however large that is, rather than on its
    /// own px and resampled ([D445]). Unlike a collapsed one it stays cut to
    /// its canvas and by itself.
    ///
    /// [D445]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D445-a-composition-may-be-drawn-where-it-lands-and-stay-whole.md
    pub continuous: bool,
}

/// An image layer's picture and where it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageContent {
    /// The picture file, as written: relative to the scene file's folder,
    /// or absolute. A PNG, JPEG, TIFF, WebP or BMP file, or vector footage (a PDF file, an
    /// `.ai` file that is PDF inside, or an EPS file), recognised by how it
    /// starts. `None` for a layer with no file yet (`"image": null`), which
    /// draws nothing.
    pub path: Option<String>,
    /// The layer's box, which the picture is fitted to, in the layer's own
    /// coordinates.
    pub frame: kurbo::Rect,
    /// The part of the picture fitted to the box, in the picture's own
    /// units from its top-left corner: pixels for a raster picture, the
    /// page's units for vector footage. `None` for the whole picture.
    pub crop: Option<kurbo::Rect>,
    /// How the picture, or its `crop`, fills the box.
    pub fit: MediaFit,
    /// How the raster picture's alpha channel is interpreted (D513).
    pub alpha: MediaAlpha,
    /// Vector footage is drawn through the layer's transform at the
    /// output's resolution every frame, rather than once into a picture of
    /// the box's size that is then transformed. A raster picture is drawn
    /// the same either way.
    pub continuous: bool,
}

/// What a `video` layer plays: a clip file, and the layer's box its frames
/// are fitted to.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoContent {
    /// The clip, as written: relative to the scene file's folder, or
    /// absolute, or a [`Sequence`](crate::Sequence) of pictures. `None` for
    /// a layer with no file yet (`"video": null`), which draws nothing.
    pub path: Option<String>,
    /// The layer's box, which the frames are fitted to, in the layer's own
    /// coordinates.
    pub frame: kurbo::Rect,
    /// How each frame fills the box.
    pub fit: MediaFit,
    /// How each frame's alpha channel is interpreted (D513).
    pub alpha: MediaAlpha,
    /// The frames a second a picture sequence plays at; a clip plays at its
    /// own ([D426]).
    ///
    /// [D426]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D426-a-video-layer-plays-a-numbered-picture-sequence.md
    pub frame_rate: f64,
    /// The object cut out of the clip, from its bake, if the layer asks for
    /// one: each frame's alpha is multiplied by the baked alpha of the same
    /// clip frame ([D85]).
    ///
    /// [D85]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D085-baked-results-enter-the-scene-as-requests-on-video-layers.md
    pub cutout: Option<Cutout>,
    /// The tracks of objects in the clip the layer asks for. A render never
    /// reads them; `nakkash ml track` writes them as keys.
    pub tracks: Vec<TrackRequest>,
}

/// How an image or video layer's picture fills its box, the layer's `fit`.
///
/// The box stays the layer's box for layout, its anchor and `check`, so a
/// fit only moves where the picture is drawn inside it. The proportions
/// are those of what is shown: the `crop` when there is one, else the
/// whole picture, raster pixels, a vector page or a clip's frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaFit {
    /// Stretched over the box, whatever its proportions.
    #[default]
    Fill,
    /// Its proportions kept, as large as fits inside the box, centred.
    Contain,
    /// Its proportions kept, as small as covers the box, centred, and cut
    /// by the box.
    Cover,
}

/// Where a fitted picture is drawn: the part of it shown, laid over a
/// rectangle of the layer's box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fitted {
    /// The part of the picture shown, in the picture's own units.
    pub shown: kurbo::Rect,
    /// Where that part lands, in the layer's own coordinates: inside the box.
    pub rect: kurbo::Rect,
}

impl MediaFit {
    /// The values `fit` takes on an image or video layer, the default first.
    pub const NAMES: [&str; 3] = ["fill", "contain", "cover"];

    /// The fit `name` spells, one of [`NAMES`](Self::NAMES).
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "fill" => Some(Self::Fill),
            "contain" => Some(Self::Contain),
            "cover" => Some(Self::Cover),
            _ => None,
        }
    }

    /// The part `region` of a picture fitted to `frame`.
    ///
    /// `contain` shrinks the rectangle it lands on and `cover` the part
    /// shown, so neither draws outside the box. A fitted picture within one
    /// unit of the box across and down (half a unit on each side) is drawn
    /// as `fill` would, exactly: a box written in whole units over a page in
    /// fractional points draws as it did before the fit was written.
    pub fn place(self, region: kurbo::Rect, frame: kurbo::Rect) -> Fitted {
        let filled = Fitted {
            shown: region,
            rect: frame,
        };
        let (across, down) = (
            frame.width() / region.width(),
            frame.height() / region.height(),
        );
        let scale = match self {
            Self::Fill => return filled,
            Self::Contain => across.min(down),
            Self::Cover => across.max(down),
        };
        let size = kurbo::Size::new(region.width() * scale, region.height() * scale);
        let near =
            (size.width - frame.width()).abs() < 1.0 && (size.height - frame.height()).abs() < 1.0;
        if near || !scale.is_finite() {
            return filled;
        }
        match self {
            Self::Contain => Fitted {
                shown: region,
                rect: kurbo::Rect::from_center_size(frame.center(), size),
            },
            _ => Fitted {
                shown: kurbo::Rect::from_center_size(
                    region.center(),
                    (frame.width() / scale, frame.height() / scale),
                ),
                rect: frame,
            },
        }
    }
}

/// What an `audio` layer plays.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioContent {
    /// The sound file, as written: relative to the scene file's folder, or
    /// absolute.
    pub path: String,
}

/// A parsed scene file: the typed scene and the JSON it came from, kept so
/// that writing it back preserves what the author wrote.
///
/// [`Document::from_value`] is the only constructor, so the scene is always
/// the validated reading of the raw value: layer `i` of one is layer `i` of the other.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    raw: Json,
    scene: Scene,
}

impl Document {
    /// Validates `raw` and keeps it with the [`Scene`] it describes.
    ///
    /// # Errors
    /// A [`Diagnostic`](crate::Diagnostic) for the first part of `raw` that is
    /// not a valid scene, at its path.
    pub fn from_value(raw: Json) -> Result<Document> {
        let scene = scene_from_value(&raw)?;
        Ok(Document { raw, scene })
    }

    /// The JSON as read.
    pub fn raw(&self) -> &Json {
        &self.raw
    }

    /// The old names the JSON still uses, each read as its new name
    /// ([D73]), for the caller to report.
    ///
    /// [D73]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D073-the-project-is-named-nakkash.md
    pub fn deprecations(&self) -> Vec<crate::Deprecation> {
        crate::deprecated::in_scene(&self.raw)
    }

    /// The validated scene the JSON describes.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Every slot of the scene, its own first and then each composition's,
    /// with the place of each value that follows it ([D44]).
    ///
    /// [D44]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D044-slots-are-named-values-that-layers-follow.md
    pub fn slots(&self) -> Vec<crate::Listed> {
        crate::slots::listed(&self.raw)
    }

    /// The JSON of the layer `ids` lead to from the root, as it is drawn
    /// there: its composition's own layer with every override on the way
    /// set over it. `None` when there is no such layer.
    pub fn layer_json(&self, ids: &[Id]) -> Option<serde_json::Map<String, Json>> {
        crate::overrides::layer_json(&self.raw, ids)
    }

    /// The JSON as read, dropping the scene.
    pub fn into_raw(self) -> Json {
        self.raw
    }
}
