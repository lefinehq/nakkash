//! The display list: one frame as plain data, a tree of [`Layer`]s whose
//! leaves are paths, glyph runs and pictures. It knows nothing of scenes or animation;
//! whatever evaluates a scene at a time writes one of these, and
//! [`render`](crate::render) draws it.

use std::sync::Arc;

use vello_cpu::kurbo::{Affine, BezPath, Rect, Shape};
use vello_cpu::peniko::FontData;

use crate::blend::BlendMode;
use crate::effect::Effect;
use crate::homography::Homography;
use crate::picture::Picture;
use crate::style::{Color, DrawStyle, FillRule, Paint};

/// One frame to draw.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    /// The colour behind everything; transparent when `None`.
    pub background: Option<Color>,
    /// The colour space layers blend in.
    pub blending: Blending,
    /// The top-level nodes, back to front.
    pub nodes: Vec<Node>,
}

/// The colour space in which layers blend and colours mix ([D21], [D34]).
///
/// [D21]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D021-linear-light-float-compositing.md
/// [D34]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D034-a-layer-tree-renderer-on-vello-cpu.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Blending {
    /// On gamma-encoded sRGB values, as projects that do not linearise blend.
    #[default]
    Gamma,
    /// On linear-light values. Not drawable yet: the rasteriser blends only
    /// encoded values, so [`render`](crate::render) reports it.
    Linear,
}

/// One node of the tree: a layer with children, or a leaf.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// A group with its own transform, opacity, blend mode, clip and effects.
    Layer(Layer),
    /// An outline, filled or stroked.
    Path(PathDraw),
    /// A run of glyphs from one font, filled or stroked.
    Glyphs(GlyphDraw),
    /// A picture stretched over a rectangle.
    Image(ImageDraw),
    /// A sphere seen through a camera ([D160]), drawn per px of the canvas;
    /// its coordinates are the canvas's its camera sees.
    ///
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    Sphere(crate::SphereDraw),
}

/// A group of nodes drawn together.
///
/// A layer whose opacity is 1, whose blend mode is normal, which has no clip,
/// no effects, no matte and no projection, and which is not marked `isolate` only moves its
/// children: it costs no extra buffer. Otherwise it is isolated: its
/// children are drawn into a buffer of their own, so their blend modes see
/// only each other, its effects run on that buffer in order, and the result
/// is clipped and blended onto what is below with its opacity.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// From the layer's coordinates to its parent's.
    pub transform: Affine,
    /// How opaque the layer is, 0 to 1.
    pub opacity: f32,
    /// How it combines with what is below.
    pub blend: BlendMode,
    /// The region outside which nothing of it shows, in its own coordinates.
    pub clip: Option<Clip>,
    /// Masks that cut its drawn content before its effects run, combined in order.
    pub masks: Vec<LayerMask>,
    /// Effects run on its drawn content, in order.
    pub effects: Vec<Effect>,
    /// Finishes laid where the layer lands, after its masks, effects and
    /// transform ([D99]).
    ///
    /// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
    pub finishes: Vec<Finish>,
    /// Its nodes, back to front.
    pub children: Vec<Node>,
    /// Draw it in a buffer of its own even when nothing else asks for one,
    /// as a nested composition is: its children blend with each other, not
    /// with what is below it.
    pub isolate: bool,
    /// What another layer draws, read as a stencil for this one.
    pub matte: Option<Matte>,
    /// An adjusting layer: its children are not drawn but say where it
    /// applies, by their alpha (everywhere when it has none), and its
    /// effects apply to everything drawn before it among its siblings, mixed
    /// in by its opacity and matte. Its parent is isolated, so that is all
    /// its composition drew below it.
    pub adjust: bool,
    /// Its box in its own coordinates, when its content has one: a rect's,
    /// an image's or video's frame, a composition's canvas. Effects that
    /// wrap, tile or pin at a layer's edges read it.
    pub bounds: Option<Rect>,
    /// The canvas it sits on, in its own coordinates: the box of the
    /// composition whose px it is drawn into. Effects that meet a layer's
    /// box read it where [`Layer::bounds`] is `None`, such as a shape,
    /// text or sphere layer's, and the map an adjusting layer's effect
    /// reads is laid on it, so that box lands with the composition
    /// rather than with the grid the effect runs on. `None`: that grid.
    pub frame: Option<Rect>,
    /// Its own time, in seconds, which effects that run over time read.
    pub time: f64,
    /// Motion blur of a drawing made once: moves in its parent's
    /// coordinates. The layer is drawn once, with its masks and effects,
    /// laid at each move and averaged, before it blends. Empty for a
    /// projected layer, whose moves are [`Projection::samples`].
    pub motion: Vec<Affine>,
    /// Motion blur drawn afresh at each moment ([D57]): its children are
    /// the moments of one shutter, each at its share of the opacity and
    /// added ([`BlendMode::Add`]). Their sum is worked out in floats at
    /// either quality, and the layer then blends as one. Added in 8 bits,
    /// each moment of `n` would be rounded to a whole level on its own, so
    /// the sum could be off by up to `n / 2` levels: a still layer under a
    /// shutter of 16 came out with each channel rounded up to a multiple of
    /// 16.
    ///
    /// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
    pub shutter: bool,
    /// A plane seen through a camera ([D58]): when set, the layer is drawn
    /// in its own coordinates and laid onto its parent's through this map,
    /// and `transform` is not used.
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    pub projection: Option<Projection>,
    /// The mark of children other layers of the frame share, such as one
    /// composition at one time shown by several layers. The rasteriser no
    /// longer needs it: it finds children that draw the same by their
    /// identity, marked or not, and draws them once at each transform
    /// ([D90]). `None` for children of its own.
    ///
    /// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
    pub shared: Option<Shared>,
    /// Whether the layer is drawn as pixels: its children on a grid of
    /// one px per unit of its own coordinates, which is then resampled to
    /// where it lands, as an uncollapsed composition is (collapse
    /// transformations off). Where it lands magnified, it is drawn so, and
    /// shows the softness of the resampling ([D122]); elsewhere, or with
    /// motion blur of a drawing made once, it is drawn where it lands.
    ///
    /// [D122]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md
    pub rasterized: bool,
    /// Planes that cross ([D131]): its children, each a projected layer
    /// laid plainly, are drawn each alone onto the canvas's grid and
    /// composited px by px, the farthest at each px first, rather than one
    /// whole layer over another. Only the layer itself, plain otherwise,
    /// holds them.
    ///
    /// [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
    pub crossing: bool,
}

/// A mark a producer gives layers whose children draw the same
/// ([`Layer::shared`]): a copy of a mark is the same mark. Marks say
/// nothing of what is drawn, so any two compare equal, and two frames that
/// draw the same compare equal whatever marks they carry. Drawing does not
/// read them; children are known by what they draw.
#[derive(Debug, Clone)]
pub struct Shared(());

impl Shared {
    /// A new mark.
    #[expect(
        clippy::new_without_default,
        reason = "a default would read as a mark every layer shares"
    )]
    pub fn new() -> Shared {
        Shared(())
    }
}

impl PartialEq for Shared {
    fn eq(&self, _: &Shared) -> bool {
        true
    }
}

/// How a projected layer lies on its parent ([D58]).
///
/// The layer's children, masks, clip and effects are drawn flat in its own
/// coordinates, into a buffer of its own at the most the map magnifies the
/// part the canvas sees. The buffer is laid onto the canvas through the
/// map, sampled from a chain of halved copies by the footprint of each
/// pixel. Pixels whose ray meets the plane behind the camera stay clear.
/// Its opacity, blend mode and matte then apply as for a flat layer.
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
#[derive(Debug, Clone, PartialEq)]
pub struct Projection {
    /// From the layer's own coordinates to its parent's, with `w`, the
    /// third coordinate of the image, positive in front of the camera and
    /// negative behind it.
    pub matrix: Homography,
    /// Motion blur of a drawing made once ([D57]): the map at each moment
    /// of the shutter, from the layer's own coordinates to its parent's as
    /// `matrix` is. The drawing is laid through each and averaged at `1/n`
    /// each, before it blends; empty for none, when it is laid through
    /// `matrix` alone. They take the place [`Layer::motion`] has for a
    /// flat layer, as whole maps rather than moves, since the map at the
    /// frame may be singular (a plane seen edge-on) and have no inverse.
    ///
    /// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
    pub samples: Vec<Homography>,
    /// The lights that shade the plane ([D159]): once its content, masks
    /// and effects are drawn on its buffer, each px is shaded where it lies
    /// in space ([`shade`](crate::shade::shade)), before the buffer is laid.
    /// `None` for a plane drawn unlit, as one is in a composition without
    /// lights.
    ///
    /// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
    pub lighting: Option<std::sync::Arc<crate::shade::Lighting>>,
    /// The solid its plane is the front of ([D161]): its outline, what its
    /// content fills and strokes, pushed back into a slab with walls and a
    /// bevel, cast px by px; its content is the caps' drawing. `None` for
    /// a plane.
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    pub solid: Option<std::sync::Arc<crate::SolidDraw>>,
    /// The cylinder its plane is rolled round ([D462]), cast px by px; its
    /// content is what is wound round it. `None` for a flat plane.
    ///
    /// [D462]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md
    pub roll: Option<std::sync::Arc<crate::RollDraw>>,
}

impl Projection {
    /// The layer laid through `matrix`, without motion blur.
    pub fn new(matrix: Homography) -> Projection {
        Projection {
            matrix,
            samples: Vec::new(),
            lighting: None,
            solid: None,
            roll: None,
        }
    }
}

/// A mask: an outline that cuts what a layer draws, before its effects.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerMask {
    /// The outline, in the layer's coordinates; filled by the non-zero rule.
    pub path: BezPath,
    /// How it combines with the masks before it.
    pub mode: MaskMode,
    /// It covers what is outside its outline instead of what is inside.
    pub inverted: bool,
    /// How much it covers, 0 to 1.
    pub opacity: f32,
    /// How far its edge fades on each axis, in the layer's units.
    pub feather: [f32; 2],
    /// How far its edge moves out, in the layer's units; negative moves it in.
    pub expand: f32,
    /// The id of the layer it cuts, which an error about it names. It
    /// changes no pixel.
    pub layer: Option<Arc<str>>,
}

/// How a mask combines with the coverage of the masks before it, `a`,
/// covering `m` itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaskMode {
    /// Left out: it cuts nothing.
    None,
    /// Joins: `a + m − a·m`.
    Add,
    /// Removes: `a·(1 − m)`.
    Subtract,
    /// Keeps the overlap: `a·m`.
    Intersect,
    /// The larger of the two.
    Lighten,
    /// The smaller of the two.
    Darken,
    /// Where one covers and the other does not: `|a − m|`.
    Difference,
}

/// A layer's matte: a node drawn in the layer's parent's coordinates, whose
/// pixels decide how much of the layer shows at each point.
#[derive(Debug, Clone, PartialEq)]
pub struct Matte {
    /// What the matte layer draws, in the same coordinates as the layer it
    /// mattes: the transform the layer's parent gives applies to both.
    pub source: Box<Node>,
    /// How the drawing is read.
    pub mode: MatteMode,
}

/// A finish laid where a layer lands, after its masks, effects and transform
/// ([D99]).
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
#[derive(Debug, Clone, PartialEq)]
pub enum Finish {
    /// A drop shadow cast from the layer's landed alpha. An outer glow is one
    /// that falls nowhere and does not knock out ([D226]).
    ///
    /// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
    Shadow(ShadowFinish),
    /// A shade laid on the layer's own pixels from its edge: an inset shadow
    /// or an inner glow ([D226]).
    ///
    /// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
    Inset(InsetFinish),
    /// A band of colour along the layer's edge ([D226]).
    ///
    /// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
    Outline(OutlineFinish),
    /// A raised or recessed bevel shaded along the layer's landed silhouette.
    BevelEmboss(BevelFinish),
    /// A colour gradient laid across the layer's landed bounds.
    GradientOverlay(GradientOverlayFinish),
}

/// Where an inset finish's shade comes from ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InsetSource {
    /// The layer's outside, moved `distance` px towards `direction`
    /// (degrees clockwise from up): an inset shadow.
    Moved {
        /// Where the shade falls, in degrees clockwise from up.
        direction: f32,
        /// How far the outside moves in, in composition px where the layer lands.
        distance: f32,
    },
    /// The layer's edge, shading inwards: an inner glow from the edge.
    Edge,
    /// The layer's middle, shading out to the edge: an inner glow from the centre.
    Center,
}

/// A shade laid on a layer's own pixels where it lands, keeping its alpha
/// ([D226]): the coverage `source` gives, choked by `size * choke`, blurred
/// by the rest of `size`, jittered by `noise`, and laid in `color` by `mode`.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InsetFinish {
    /// Where the shade comes from.
    pub source: InsetSource,
    /// The shade's colour.
    pub color: Color,
    /// The shade's opacity, 0 to 1.
    pub opacity: f32,
    /// How far the shade reaches, in composition px where the layer lands.
    pub size: f32,
    /// Share of `size` held at full strength before the shade fades, 0 to 1.
    pub choke: f32,
    /// Fixed-pattern opacity jitter, 0 to 1.
    pub noise: f32,
    /// How the shade lays on the layer's colours.
    pub mode: BlendMode,
}

/// Where an outline lies against its layer's edge ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutlinePosition {
    /// The band lies outside the edge.
    Outside,
    /// The band lies inside the edge.
    Inside,
    /// The band is centred on the edge.
    Center,
}

/// A band of `size` composition px along a layer's landed edge, laid on
/// the layer by `mode` ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineFinish {
    /// The band's colour.
    pub color: Color,
    /// The band's opacity, 0 to 1.
    pub opacity: f32,
    /// How wide the band is, in composition px where the layer lands.
    pub size: f32,
    /// Where the band lies against the edge.
    pub position: OutlinePosition,
    /// How the band lays on the layer.
    pub mode: BlendMode,
}

/// Which side of the layer's silhouette a bevel slopes across.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BevelStyle {
    /// Slopes inward inside the layer's silhouette.
    InnerBevel,
    /// Slopes outward outside the layer's silhouette.
    OuterBevel,
    /// Slopes across both sides of the layer's edge.
    Emboss,
    /// Slopes inward then outward for a recessed edge.
    PillowEmboss,
}

/// A bevel-and-emboss finish laid where a layer lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BevelFinish {
    /// Width of the bevel slope, in composition px where the layer lands.
    pub size: f32,
    /// Steepness of the bevel slope, 1 at 100 %.
    pub depth: f32,
    /// Gaussian soften radius applied to the height field, in px.
    pub soften: f32,
    /// Light azimuth in degrees counter-clockwise from right.
    pub angle: f32,
    /// Light elevation above the layer plane, in degrees.
    pub altitude: f32,
    /// Colour laid on slopes facing the light.
    pub highlight_color: Color,
    /// Highlight opacity, 0 to 1.
    pub highlight_opacity: f32,
    /// Blend mode for highlight shading.
    pub highlight_mode: BlendMode,
    /// Colour laid on slopes facing away from the light.
    pub shadow_color: Color,
    /// Shadow opacity, 0 to 1.
    pub shadow_opacity: f32,
    /// Blend mode for shadow shading.
    pub shadow_mode: BlendMode,
    /// Whether the bevel slopes inside, outside, or across the edge.
    pub style: BevelStyle,
    /// `true` for a raised bevel (`up`), `false` for recessed (`down`).
    pub up: bool,
}

/// Shape of a gradient overlay finish ramp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GradientStyle {
    /// Linear ramp along `angle`.
    Linear,
    /// Radial ramp from the centre outward.
    Radial,
    /// Angular sweep around the centre starting at `angle`.
    Angle,
    /// Symmetric linear ramp reflected about the centre.
    Reflected,
    /// Diamond-shaped ramp from the centre outward.
    Diamond,
}

/// A gradient overlay finish laid across the layer's landed bounding box.
#[derive(Debug, Clone, PartialEq)]
pub struct GradientOverlayFinish {
    /// Sorted colour stops along `0..=1`.
    pub stops: Vec<crate::style::Stop>,
    /// Overall opacity, 0 to 1.
    pub opacity: f32,
    /// Ramp direction in degrees counter-clockwise from right.
    pub angle: f32,
    /// Scale relative to the layer's landed bounding box.
    pub scale: f32,
    /// Centre shift as a fraction of the layer's landed bounding box.
    pub offset: [f32; 2],
    /// How the gradient lays on the layer's pixels.
    pub mode: BlendMode,
    /// Shape of the gradient ramp.
    pub style: GradientStyle,
    /// Whether the stops run in reverse order.
    pub reverse: bool,
}

/// A drop shadow finish ([D99], [D171]): the layer's landed alpha moved
/// `distance` px towards `direction`, dilated by `size * spread`, blurred by
/// `size * (1 - spread)`, jittered by `noise`, and laid under the layer by
/// `mode` (knocked out by the layer's pre-opacity alpha when `knockout` is
/// set).
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
/// [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowFinish {
    /// The shadow's colour.
    pub color: Color,
    /// The shadow's opacity, 0 to 1.
    pub opacity: f32,
    /// Where the shadow falls, in degrees clockwise from up.
    pub direction: f32,
    /// How far the shadow falls, in composition px where the layer lands.
    pub distance: f32,
    /// How far the shadow's edge reaches, in composition px where the layer lands.
    pub size: f32,
    /// Share of `size` that expands the shadow's outline before blurring, 0 to 1.
    pub spread: f32,
    /// Fixed-pattern opacity jitter, 0 to 1.
    pub noise: f32,
    /// How the shadow lays on what is below the layer.
    pub mode: BlendMode,
    /// Whether the layer's pre-opacity alpha cuts the shadow under the layer.
    pub knockout: bool,
    /// Share of the blurred coverage that already lays the shadow at full
    /// strength, 0 to 1: coverage is divided by it and capped at 1. `1`
    /// leaves the blur as it is; a glow's range ([D316]).
    ///
    /// [D316]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D316-a-glow-s-range-lays-its-blur-stronger.md
    pub range: f32,
}

/// How a matte's drawing is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatteMode {
    /// The layer shows as much as the matte is opaque.
    Alpha,
    /// The layer shows as much as the matte is transparent.
    AlphaInverted,
    /// The layer shows as much as the matte is bright, transparency
    /// counting as black.
    Luma,
    /// The layer shows as much as the matte is dark, transparency counting
    /// as black.
    LumaInverted,
}

impl Layer {
    /// A plain layer: no transform, fully opaque, normal blending, holding `children`.
    pub fn new(children: Vec<Node>) -> Layer {
        Layer {
            transform: Affine::IDENTITY,
            opacity: 1.0,
            blend: BlendMode::Normal,
            clip: None,
            masks: Vec::new(),
            effects: Vec::new(),
            finishes: Vec::new(),
            children,
            isolate: false,
            matte: None,
            adjust: false,
            bounds: None,
            frame: None,
            time: 0.0,
            motion: Vec::new(),
            shutter: false,
            projection: None,
            shared: None,
            rasterized: false,
            crossing: false,
        }
    }

    /// Whether drawing the layer's body (at full opacity, normal blend, and
    /// without its finishes) needs a buffer of its own.
    pub(crate) fn is_body_isolated(&self) -> bool {
        self.isolate
            || self.clip.is_some()
            || !self.effects.is_empty()
            || !self.masks.is_empty()
            || !self.motion.is_empty()
            || self.shutter
            || self.projection.is_some()
            || self.crossing
            || self.matte.is_some()
            || self
                .children
                .iter()
                .any(|child| matches!(child, Node::Layer(layer) if layer.adjust))
    }

    /// Whether drawing it needs a buffer of its own.
    pub fn is_isolated(&self) -> bool {
        self.opacity < 1.0
            || self.blend != BlendMode::Normal
            || !self.finishes.is_empty()
            || self.is_body_isolated()
    }
}

/// The region a layer is clipped to.
#[derive(Debug, Clone, PartialEq)]
pub enum Clip {
    /// A rectangle, such as a nested composition's bounds.
    Rect(Rect),
    /// Any outline, with its fill rule.
    Path(BezPath, FillRule),
}

impl Layer {
    /// The clip its drawing shows within: its clip, grown with its box by
    /// the effects that draw beyond it ([`Reach::Grows`]). Its content is
    /// cut to its own clip before those effects run. A grown outline
    /// becomes the grown box around it.
    ///
    /// A layer with motion-blur moves of a drawing made once
    /// ([`Layer::motion`]) shows within none: its content is cut to its own
    /// clip before it is moved, and each move takes that cut drawing, edge
    /// and all, to where the move puts it. A clip at the frame's place
    /// would cut away the blur its edges trail past it.
    ///
    /// [`Reach::Grows`]: crate::Reach::Grows
    pub fn shown_clip(&self) -> Option<Clip> {
        if !self.motion.is_empty() {
            return None;
        }
        self.clip_after(&self.effects)
    }

    /// Whether its content is cut to its own clip before its effects run
    /// and its drawing is moved: when an effect draws beyond its box, or it
    /// has motion-blur moves ([`Layer::shown_clip`]).
    pub(crate) fn cut_to_clip_first(&self) -> bool {
        self.effects_grow() || !self.motion.is_empty()
    }

    /// The region it shows within once `effects`, the first of its own,
    /// have run: as [`Layer::shown_clip`] for those effects alone.
    pub(crate) fn clip_after(&self, effects: &[Effect]) -> Option<Clip> {
        let clip = self.clip.as_ref()?;
        if !grow(effects) {
            return Some(clip.clone());
        }
        Some(
            effects
                .iter()
                .fold(clip.clone(), |clip, effect| clip.after(effect)),
        )
    }

    /// Whether an effect of it draws beyond its box.
    pub(crate) fn effects_grow(&self) -> bool {
        grow(&self.effects)
    }
}

/// Whether one of `effects` draws beyond the box: it grows it, or it
/// spreads what the layer drew past it ([`Effect::spills`]).
pub(crate) fn grow(effects: &[Effect]) -> bool {
    effects
        .iter()
        .any(|effect| matches!(effect.reach(), crate::Reach::Grows(_)) || effect.spills().is_some())
}

impl Layer {
    /// Whether one of its effects pins it onto four corners ([D89]).
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    pub(crate) fn pinned(&self) -> bool {
        self.effects.iter().any(Effect::pins)
    }
}

impl Clip {
    /// The clip once `effect` has run: where a move takes it, outline and
    /// all, or the box it grows its box to; itself when it grows nothing.
    fn after(self, effect: &Effect) -> Clip {
        if !grow(std::slice::from_ref(effect)) {
            return self;
        }
        if let Some(movement) = effect.movement() {
            return self.moved(movement.transform);
        }
        let outline = match &self {
            Clip::Rect(rect) => *rect,
            Clip::Path(path, _) => path.bounding_box(),
        };
        Clip::Rect(effect.grown(outline))
    }

    /// The clip moved by `transform`: a rectangle stays one under a move
    /// that neither turns nor shears it.
    fn moved(self, transform: Affine) -> Clip {
        let [_, b, c, ..] = transform.as_coeffs();
        match self {
            Clip::Rect(rect) if b == 0.0 && c == 0.0 => {
                Clip::Rect(transform.transform_rect_bbox(rect))
            }
            Clip::Rect(rect) => Clip::Path(transform * rect.to_path(0.1), FillRule::NonZero),
            Clip::Path(path, rule) => Clip::Path(transform * path, rule),
        }
    }

    /// The clip as an outline and the rule that says what is inside.
    pub(crate) fn outline(&self) -> (BezPath, FillRule) {
        match self {
            Clip::Rect(rect) => (rect.to_path(0.1), FillRule::NonZero),
            Clip::Path(path, rule) => (path.clone(), *rule),
        }
    }
}

/// An outline painted in its layer's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PathDraw {
    /// The outline.
    pub path: BezPath,
    /// What it is painted with.
    pub paint: Paint,
    /// Filled or stroked.
    pub style: DrawStyle,
}

/// One glyph of a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// The glyph's id in its font (not a character code).
    pub id: u32,
    /// Its origin on the baseline, in the run's coordinates.
    pub x: f32,
    /// Its baseline, in the run's coordinates.
    pub y: f32,
}

/// Glyphs of one font at one size, painted in their layer's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphDraw {
    /// The font file's data and the index of the face in it.
    pub font: FontData,
    /// The size in pixels per em.
    pub size: f32,
    /// The glyphs, positioned on their baselines.
    pub glyphs: Vec<Glyph>,
    /// Applied to each glyph's outline about its own origin, such as a slant
    /// for faux italic. A stroke is laid along the outline it gives, so its
    /// width is not changed by it.
    pub glyph_transform: Option<Affine>,
    /// A variable font's position on its axes, normalised as the font's
    /// `fvar`/`avar` tables give it; empty for static fonts.
    pub coords: Vec<i16>,
    /// What the glyphs are painted with.
    pub paint: Paint,
    /// Filled or stroked.
    pub style: DrawStyle,
}

/// A picture painted in its layer's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageDraw {
    /// The pixels.
    pub picture: Picture,
    /// Where they go: the picture is stretched to fill this rectangle, its
    /// top-left pixel at the rectangle's top-left corner.
    pub rect: Rect,
}

#[cfg(test)]
#[path = "../tests/unit/list.rs"]
mod tests;
