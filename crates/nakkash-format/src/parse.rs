//! Reading a scene: JSON text, then the document types of `crate::doc`, then
//! the validated [`Scene`]; and the spelling of every key.

use crate::{Diagnostic, Result};
use serde_json::Value;
use tracing::{Span, debug, field, instrument};

use crate::doc::{Form, Object, SceneDoc};
use crate::{Document, Scene, de, deprecated, slots, styles, validate};

/// The spelling of every scene and layer key, so no code can name a key the
/// format does not have.
pub mod key {
    /// The format version.
    pub const NAKKASH: &str = "nakkash";
    /// The format version under the project's old name: still read, as
    /// [`NAKKASH`], with a deprecation note; never written ([D73]).
    ///
    /// [D73]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D073-the-project-is-named-nakkash.md
    pub const MOTION: &str = "motion";
    /// The canvas size.
    pub const SIZE: &str = "size";
    /// Frames per second.
    pub const FPS: &str = "fps";
    /// The scene's length.
    pub const DUR: &str = "dur";
    /// The background colour.
    pub const BG: &str = "bg";
    /// The scene's own presets.
    pub const PRESETS: &str = "presets";
    /// Named sets of layer keys, which layers inherit (D91).
    pub const STYLES: &str = "styles";
    /// Named easing curves, which keys name (D91).
    pub const EASES: &str = "eases";
    /// The styles a layer takes its keys from (D91).
    pub const INHERITS: &str = "inherits";
    /// The file a composition is written in (D91).
    pub const INCLUDE: &str = "include";
    /// The scene's compositions.
    pub const COMPS: &str = "comps";
    /// A composition's named moments.
    pub const LABELS: &str = "labels";
    /// The font files and folders a scene uses.
    pub const FONTS: &str = "fonts";
    /// The named values a scene or a composition declares (D44).
    pub const SLOTS: &str = "slots";
    /// What a scene's layers and slots do (D50).
    pub const ROLES: &str = "roles";
    /// What a variant may not change (D51).
    pub const LOCKS: &str = "locks";
    /// Named sets of slot values, one chosen by an instance (D91).
    pub const LOOKS: &str = "looks";
    /// The layers.
    pub const LAYERS: &str = "layers";
    /// A layer's id.
    pub const ID: &str = "id";
    /// The words of a text layer.
    pub const TEXT: &str = "text";
    /// The shape of a rect layer.
    pub const RECT: &str = "rect";
    /// The items of a shape layer.
    pub const SHAPES: &str = "shapes";
    /// The composition a layer draws.
    pub const COMP: &str = "comp";
    /// A `comp` layer's keys for the layers of its composition, by address.
    pub const OVERRIDES: &str = "overrides";
    /// The picture file an image layer draws, relative to the scene file.
    pub const IMAGE: &str = "image";
    /// The video file a video layer plays, relative to the scene file.
    pub const VIDEO: &str = "video";
    /// The sound file an audio layer plays, relative to the scene file.
    pub const AUDIO: &str = "audio";
    /// A layer that draws nothing, for others to move with.
    pub const PIVOT: &str = "pivot";
    /// A layer that draws nothing and is the viewpoint of its composition's 3D layers.
    pub const CAMERA: &str = "camera";
    /// A light (D159): the kind of light the layer is, which draws nothing.
    pub const LIGHT: &str = "light";
    /// Layer key: how a point or spot light fades with distance (D159).
    pub const FALLOFF: &str = "falloff";
    /// A sphere (D160): its radius in px, the resting value of its
    /// `radius` row.
    pub const SPHERE: &str = "sphere";
    /// Layer key: the profile of a solid's bevel (D161).
    pub const BEVEL_SHAPE: &str = "bevel-shape";
    /// A layer that draws nothing, for others to move with, and that runs
    /// for a length from its anchor (D127).
    pub const BONE: &str = "bone";
    /// The font of a text layer.
    pub const FONT: &str = "font";
    /// A layer's fill colour.
    pub const FILL: &str = "fill";
    /// A text layer's style.
    pub const STYLE: &str = "style";
    /// A text layer's styled character ranges.
    pub const RUNS: &str = "runs";
    /// A text layer's paragraph styles.
    pub const PARAGRAPHS: &str = "paragraphs";
    /// A text layer's box, for box text.
    pub const BOX: &str = "box";
    /// The part of an image layer's picture its box shows.
    pub const CROP: &str = "crop";
    /// An image layer whose vector footage is drawn at the output's
    /// resolution every frame.
    pub const CONTINUOUS: &str = "continuous";
    /// How a layer's content fits: for an image or video layer, how its
    /// picture fills its box (`fill`, `contain` or `cover`); for a text
    /// layer, how its words are made to fit the size laid out for them
    /// (D77).
    pub const FIT: &str = "fit";
    /// How an image or video layer interprets its alpha channel (D513).
    pub const ALPHA: &str = "alpha";
    /// The frames a second a video layer's picture sequence plays at
    /// (D426).
    pub const FRAME_RATE: &str = "frame-rate";
    /// A video layer's own object, cut out of its clip by a bake (D85).
    pub const CUTOUT: &str = "cutout";
    /// A video layer's tracks of objects in its clip, made by a bake (D85).
    pub const TRACKS: &str = "tracks";
    /// A text layer's animators.
    pub const ANIMATE: &str = "animate";
    /// A layer's position.
    pub const AT: &str = "at";
    /// A layer's entrance.
    pub const IN: &str = "in";
    /// A layer's exit.
    pub const OUT: &str = "out";
    /// A layer's tracks.
    pub const ANIM: &str = "anim";
    /// The layer a layer moves with.
    pub const PARENT: &str = "parent";
    /// A bone's reach: it and its parent bone turn to a target (D127).
    pub const IK: &str = "ik";
    /// When a layer shows.
    pub const SPAN: &str = "span";
    /// Where a layer's own time starts.
    pub const OFFSET: &str = "offset";
    /// How slowly a layer's own time runs.
    pub const STRETCH: &str = "stretch";
    /// A layer's masks.
    pub const MASK: &str = "mask";
    /// A layer's effects.
    pub const FX: &str = "fx";
    /// What is laid where a layer lands: shadows under it, overlays over it (D99).
    pub const FINISH: &str = "finish";
    /// A layer whose effects apply to what is below it, where it draws.
    pub const ADJUST: &str = "adjust";
    /// A `comp` layer whose composition draws straight into its canvas.
    pub const COLLAPSE: &str = "collapse";
    /// Left out of the frame, yet kept in the scene.
    pub const HIDDEN: &str = "hidden";
    /// Layer key: the layer whose drawing decides where this one shows.
    pub const MATTE: &str = "matte";
    /// Layer key: the sounds a layer's own comes down under.
    pub const DUCK: &str = "duck";
    /// Layer key: how a layer blends with what is below it.
    pub const BLEND: &str = "blend";
    /// Layer key: the layer is blurred along its motion.
    pub const MBLUR: &str = "mblur";
    /// Layer key: the layer is a plane in its composition's 3D space.
    pub const THREE_D: &str = "3d";
    /// Layer key: how the layer turns by itself.
    pub const AUTO_ORIENT: &str = "auto-orient";
    /// Layer key: the outline the layer rides (D158).
    pub const ALONG: &str = "along";
    /// Layer key: the check rules the layer breaks on purpose.
    pub const CHECK: &str = "check";
    /// Layer key: the only cameras the layer is seen through.
    pub const SEEN_BY: &str = "seen-by";
    /// Layer key: cameras the layer is not seen through.
    pub const HIDDEN_FROM: &str = "hidden-from";
    /// Scene and composition key: the shutter its layers blur over.
    pub const SHUTTER: &str = "shutter";

    /// The place of composition `id`'s definition, `comps.card`.
    pub fn comp_path(id: &str) -> crate::Place {
        keys([crate::Step::Key(COMPS.into()), crate::Step::Key(id.into())])
    }

    /// The place of the layer at `index`, `layers[2]`, for a layer whose id
    /// cannot name it: missing, invalid, or shared with another.
    pub fn layer_path(index: usize) -> crate::Place {
        keys([crate::Step::Key(LAYERS.into()), crate::Step::Index(index)])
    }

    /// A place of `steps` from the scene.
    fn keys(steps: impl IntoIterator<Item = crate::Step>) -> crate::Place {
        crate::Place::Scene(crate::Address {
            layers: Vec::new(),
            keys: steps.into_iter().collect(),
        })
    }
}

/// The keys allowed at the top level, in the order of `SceneDoc`'s fields.
pub const SCENE_KEYS: [&str; 17] = [
    key::NAKKASH,
    key::SIZE,
    key::FPS,
    key::DUR,
    key::BG,
    key::SHUTTER,
    key::LABELS,
    key::PRESETS,
    key::STYLES,
    key::EASES,
    key::FONTS,
    key::SLOTS,
    key::ROLES,
    key::LOCKS,
    key::LOOKS,
    key::COMPS,
    key::LAYERS,
];
/// The keys allowed on a composition, in the order of `CompDoc`'s fields.
///
/// An entry of `comps` may instead be `{"include":"<file>"}`, the
/// composition in a file of its own, which `crate::include` reads before
/// the scene is read.
pub const COMP_KEYS: [&str; 8] = [
    key::SIZE,
    key::FPS,
    key::DUR,
    key::BG,
    key::SHUTTER,
    key::LABELS,
    key::SLOTS,
    key::LAYERS,
];
/// The scene keys a scene may not leave out: its version, duration and
/// layers. Validation refuses a scene without one; a test keeps the two in
/// step.
pub const SCENE_REQUIRED: [&str; 3] = [key::NAKKASH, key::DUR, key::LAYERS];

/// The keys a composition may not leave out: its size, duration and layers.
pub const COMP_REQUIRED: [&str; 3] = [key::SIZE, key::DUR, key::LAYERS];

/// The keys allowed on a layer besides property names, in the order of
/// `LayerDoc`'s fields. A property in the registry is also a layer key,
/// holding its resting value; [`layer_keys`] lists both.
pub const LAYER_KEYS: [&str; 56] = [
    key::ID,
    key::INHERITS,
    key::TEXT,
    key::RECT,
    key::SHAPES,
    key::COMP,
    key::OVERRIDES,
    key::IMAGE,
    key::VIDEO,
    key::AUDIO,
    key::PIVOT,
    key::CAMERA,
    key::LIGHT,
    key::FALLOFF,
    key::SPHERE,
    key::BEVEL_SHAPE,
    key::BONE,
    key::FONT,
    key::FILL,
    key::STYLE,
    key::RUNS,
    key::PARAGRAPHS,
    key::BOX,
    key::CROP,
    key::CONTINUOUS,
    key::FIT,
    key::ALPHA,
    key::FRAME_RATE,
    key::CUTOUT,
    key::TRACKS,
    key::ANIMATE,
    key::AT,
    key::IN,
    key::OUT,
    key::ANIM,
    key::PARENT,
    key::IK,
    key::SPAN,
    key::OFFSET,
    key::STRETCH,
    key::MASK,
    key::FX,
    key::FINISH,
    key::ADJUST,
    key::COLLAPSE,
    key::HIDDEN,
    key::MATTE,
    key::DUCK,
    key::BLEND,
    key::MBLUR,
    key::THREE_D,
    key::AUTO_ORIENT,
    key::ALONG,
    key::CHECK,
    key::SEEN_BY,
    key::HIDDEN_FROM,
];

/// Every key a layer may hold: [`LAYER_KEYS`], then the names of the
/// properties a layer sets by name.
pub fn layer_keys() -> impl Iterator<Item = &'static str> + Clone {
    use crate::property::PROPERTIES;
    LAYER_KEYS
        .into_iter()
        .chain(PROPERTIES.iter().map(|spec| spec.name))
}

/// Parses scene JSON text into a [`Document`].
///
/// # Errors
/// A [`Diagnostic`] for text that is not JSON or not a valid scene.
#[instrument(level = "debug", skip_all, fields(bytes = json.len(), layers = field::Empty))]
pub fn parse_document(json: &str) -> Result<Document> {
    let raw: Value = serde_json::from_str(json)
        .map_err(|e| Diagnostic::syntax(format!("invalid JSON: {e}")).expected(SceneDoc::FORM))?;
    let doc = Document::from_value(raw)?;
    Span::current().record("layers", doc.scene().root.layers.len());
    Ok(doc)
}

/// Validates a JSON value into a typed [`Scene`], with the defaults of the keys left out.
///
/// Slot references are resolved first, on a copy, so the values read are
/// the slots' (D44).
pub(crate) fn scene_from_value(written: &Value) -> Result<Scene> {
    if crate::include::has_includes(written) {
        return Err(crate::include::unread());
    }
    let checked = styles::expand(written).and_then(|expanded| scene_from_expanded(&expanded));
    // Validation stops at the first rule that fails, so this is that rule.
    checked.inspect_err(|d| {
        debug!(kind = ?d.kind, path = d.path_text().as_deref(), "rejected: {}", d.message);
    })
}

/// [`scene_from_value`] of a scene whose styles and eases are expanded.
fn scene_from_expanded(written: &Value) -> Result<Scene> {
    deprecated::no_name_twice(written)
        .and_then(|()| slots::declared(written))
        .and_then(|declared| {
            let (value, resolved) = slots::resolve(written, &declared)?;
            let read = de::from_value(&value).map_err(|mut d| {
                d.path = d.path.map(|place| place.by_layer_ids(&value));
                d
            });
            read.and_then(|Object::<SceneDoc>(doc)| validate::scene(&doc, written, &declared))
                .map_err(|d| resolved.explain(d))
        })
}

#[cfg(test)]
#[path = "../tests/unit/parse.rs"]
mod tests;
