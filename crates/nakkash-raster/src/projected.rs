//! Projected layers ([D58]): a plane drawn flat in its own coordinates,
//! into a buffer of its own, then laid onto the canvas through a
//! projective map.
//!
//! - **The region** of the plane the buffer holds is the part the canvas
//!   sees, the frame's inverse image in front of the camera, cut to the
//!   box the layer draws in, effects included ([`Reach`]), and widened by
//!   how far its effects read.
//! - **The scale** of the buffer is the most the map magnifies that
//!   region, at most [`MAX_SCALE`], lowered so neither side passes
//!   [`MAX_SIDE`].
//! - **Laying** maps each pixel of the canvas back onto the plane. A pixel
//!   whose ray meets the plane behind the camera is left clear, so a plane
//!   crossing the camera is cut at it with no clipping of outlines. The
//!   others are sampled from a chain of halved copies of the buffer, by
//!   the footprint the pixel has on the plane: trilinearly, with up to
//!   [`MAX_ANISOTROPY`] probes along its long axis, so a plane seen nearly
//!   edge-on neither aliases nor blurs across.
//!
//! [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md

use std::borrow::Cow;
use std::sync::OnceLock;

use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use vello_cpu::kurbo::{Affine, Point, Rect, Shape};

use crate::echo::EchoSample;
use crate::effect::{Effect, Reach, SpillPasses};
use crate::homography::Homography;
use crate::list::{Clip, Finish, GlyphDraw, Layer, LayerMask, Node};
use crate::par;
use crate::pixels::{Pixel, Pixels};
use crate::style::DrawStyle;

/// The most a projected layer's buffer magnifies its own units, however
/// large that makes it. A layer that lands larger is drawn as large as it
/// lands while its buffer has no more px than [`MAX_FRAMES`] frames ([D459]).
///
/// [D459]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D459-a-layer-close-to-the-camera-is-drawn-as-large-as-it-lands.md
pub(crate) const MAX_SCALE: f64 = 4.0;

/// How many frames' px the buffer of a layer magnified past [`MAX_SCALE`]
/// has at the most.
const MAX_FRAMES: f64 = 2.0;

/// The longest side of a projected layer's buffer, in px.
pub(crate) const MAX_SIDE: f64 = 8192.0;

/// Maximum full-box buffer pixel area for choosing a perspective map's scale
/// from its finite layer box instead of the viewport-clipped region ([D398]).
///
/// [D398]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D398-projected-buffers-fix-scale-and-mipmap-alignment-under-translation.md
const MAX_BOX_PIXELS: f64 = 4096.0 * 4096.0;

/// Coarsest mipmap level whose `2^level` block grid `Plan::made` aligns buffer
/// origins to when not snapped to the canvas grid ([D398]).
///
/// [D398]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D398-projected-buffers-fix-scale-and-mipmap-alignment-under-translation.md
const MAX_ALIGN_LEVEL: u32 = 6;

/// Maximum absolute buffer coordinate (in px) for anchoring mipmap block
/// alignment to a finite layer box's origin while keeping exact `f64`
/// integer arithmetic ([D399]).
///
/// [D399]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D399-projected-buffers-anchor-mipmap-alignment-to-finite-layer-boxes.md
const MAX_ANCHOR: f64 = (1u64 << 44) as f64;

/// The clear px kept round a buffer, so its content's edges fade out
/// inside it as they are sampled, and kernels a px or two wide on its grid
/// (`sharpen`) have room.
const BORDER: f64 = 4.0;

/// How far past the frame the seen part of a plane is taken, in px of the
/// canvas: the reach of sampling at the frame's edges.
const MARGIN: f64 = 2.0;

/// The most probes along a footprint's long axis.
pub(crate) const MAX_ANISOTROPY: usize = 16;

/// How many times denser than the most its map magnifies it a corner pin's
/// plane is drawn ([D89]): its [`Filter::Box`] then reads each px's
/// footprint from probes finer than the px, so pinned text keeps its edges.
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
pub(crate) const PIN_OVERSAMPLE: f64 = 2.0;

/// The most probes along each side of a footprint read by [`Filter::Box`].
pub(crate) const MAX_BOX_PROBES: f64 = 16.0;

/// How far past a whole number of copy px, or a power of two, a footprint
/// may reach before [`Filter::Box`] takes another probe or another copy:
/// 1/64. A footprint the size of a whole px, or two, or of half the next
/// copy's, is the common case (a pin that keeps the size it draws at, the
/// small moves of a shutter), and its length worked out in `f32` on the
/// GPU falls either side of the whole number it is in `f64`; one probe
/// more moves every probe and changes an edge by levels. Past the slack,
/// the choice turns where footprints are no likelier than anywhere else.
pub(crate) const BOX_SLACK: f64 = 1.0 / 64.0;

/// How a px of the canvas reads the buffer over its footprint there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    /// Trilinearly from the halved copies, with up to 16 probes along its
    /// long axis, as a projected layer is laid ([D58]).
    ///
    /// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
    #[default]
    Footprint,
    /// The mean over the parallelogram the px's square covers, read by a
    /// grid of bilinear probes on the copy whose px are at most half the
    /// footprint's short side (coarser only to keep within 16
    /// a side): a box filter, as a corner pin is laid
    /// ([D89]).
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    Box,
}

/// Where the seen part of a plane that draws everywhere ends towards the
/// horizon: where a unit of it covers less than this much of the canvas,
/// in px². Beyond, 64 by 64 units fall within one px.
const FAR_AREA: f64 = 1.0 / 4096.0;

/// How far out a polygon is started for a plane that draws everywhere,
/// in its units, before the frame's inverse image cuts it.
const UNBOUNDED: f64 = 1e9;

/// Where a layer draws, in its own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Extent {
    /// Nowhere.
    Nothing,
    /// Within a box.
    Box(Rect),
    /// Anywhere on its plane.
    Everywhere,
}

impl Extent {
    /// Where either draws.
    fn union(self, other: Extent) -> Extent {
        match (self, other) {
            (Extent::Nothing, e) | (e, Extent::Nothing) => e,
            (Extent::Box(a), Extent::Box(b)) => Extent::Box(a.union(b)),
            _ => Extent::Everywhere,
        }
    }

    /// Where it draws within `rect`.
    fn within(self, rect: Rect) -> Extent {
        match self {
            Extent::Nothing => Extent::Nothing,
            Extent::Box(b) => {
                let cut = b.intersect(rect);
                match cut.width() >= 0.0 && cut.height() >= 0.0 {
                    true => Extent::Box(cut),
                    false => Extent::Nothing,
                }
            }
            Extent::Everywhere => Extent::Box(rect),
        }
    }

    /// Where it draws once moved by `affine`.
    fn moved(self, affine: Affine) -> Extent {
        match self {
            Extent::Box(b) => Extent::Box(affine.transform_rect_bbox(b)),
            e => e,
        }
    }

    /// Where it draws once expanded by `by` units on every side.
    pub(crate) fn inflate(self, by: f64) -> Extent {
        match self {
            Extent::Box(b) => Extent::Box(b.inflate(by, by)),
            e => e,
        }
    }

    /// Where it draws in the coordinates `map` takes it to: the box of its
    /// corners when all are in front, everywhere when the plane crosses
    /// the camera.
    fn projected(self, map: &Homography) -> Extent {
        let Extent::Box(b) = self else {
            return self;
        };
        let corners = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)]
            .map(|(x, y)| map.project(Point::new(x, y)));
        match corners {
            [Some(a), Some(b), Some(c), Some(d)] => {
                Extent::Box(Rect::from_points(a, b).union_pt(c).union_pt(d))
            }
            _ => Extent::Everywhere,
        }
    }
}

/// Where `layer` draws in its own coordinates: its box, or its children's,
/// grown and moved by its effects in order and cut to its clip, as its
/// effects grow it.
pub(crate) fn extent(layer: &Layer) -> Extent {
    extent_of(layer, &layer.effects)
}

/// Where `layer` draws in its own coordinates once `effects`, the first of
/// its own, have run: as [`extent`] for those effects alone, as the plane
/// a corner pin lays is drawn ([D89]).
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
fn content_extent(layer: &Layer) -> Extent {
    match layer.bounds {
        Some(bounds) => Extent::Box(bounds),
        None => nodes_extent(&layer.children),
    }
}

fn extent_from(layer: &Layer, content: Extent, effects: &[Effect]) -> Extent {
    let drawn = after_effects(content, effects, layer.bounds, Some(layer));
    match layer.clip_after(effects) {
        Some(clip) => drawn.within(clip_box(&clip)),
        None => drawn,
    }
}

pub(crate) fn extent_of(layer: &Layer, effects: &[Effect]) -> Extent {
    extent_from(layer, content_extent(layer), effects)
}

/// Where `extent` draws once `effects` have run on it, for a layer whose
/// box is `bounds`; an effect that grows the box leaves the grown box to
/// the effects after it, and a corner pin lays what came before through
/// its map, at the frame and at each moment it has. A pin with no box of
/// its own nor the layer's pins the box of what came before, cut by the
/// clip of `layer`, the layer `effects` begin, as the drawing does
/// (`Painter::pinned`); with no such layer it may draw anywhere.
fn after_effects(
    extent: Extent,
    effects: &[Effect],
    bounds: Option<Rect>,
    layer: Option<&Layer>,
) -> Extent {
    let own = bounds;
    let original = extent;
    let (drawn, _) =
        effects
            .iter()
            .enumerate()
            .fold((extent, bounds), |(drawn, bounds), (at, effect)| {
                if let Some(movement) = effect.movement() {
                    return (
                        drawn.moved(movement.transform),
                        bounds.map(|b| effect.grown(b)),
                    );
                }
                if effect.pins() {
                    let before = |layer: &Layer| match layer.clip_after(&effects[..at]) {
                        Some(clip) => drawn.within(clip_box(&clip)),
                        None => drawn,
                    };
                    let drawn_box = layer.map(before).and_then(|e| match e {
                        Extent::Box(b) => Some(b),
                        Extent::Nothing | Extent::Everywhere => None,
                    });
                    let Some(from) = effect.pin_box(own).or(drawn_box) else {
                        return (Extent::Everywhere, bounds);
                    };
                    let maps =
                        std::iter::once(effect.pin_map(from)).chain(effect.pin_moments(from));
                    let laid = maps
                        .flatten()
                        .fold(Extent::Nothing, |all, map| all.union(drawn.projected(&map)));
                    return (laid, bounds.map(|b| effect.grown(b)));
                }
                let grown = bounds.map(|b| effect.grown(b));
                let drawn = match effect.reach() {
                    Reach::Within(by) => match drawn {
                        Extent::Box(b) => Extent::Box(b.inflate(f64::from(by), f64::from(by))),
                        e => e,
                    },
                    Reach::Bounds | Reach::Grows(_) => match grown {
                        Some(grown) => drawn.union(Extent::Box(grown)),
                        None => Extent::Everywhere,
                    },
                    Reach::Anywhere => Extent::Everywhere,
                };
                let drawn = match effect.reads_original() {
                    true => drawn.union(original),
                    false => drawn,
                };
                let drawn = match effect.is_echo() && effect.mix() > 0.0 {
                    true => effect
                        .echoes()
                        .iter()
                        .fold(drawn, |all, sample| match sample {
                            EchoSample::Node(node) => {
                                all.union(nodes_extent(std::slice::from_ref(&**node)))
                            }
                            EchoSample::Empty | EchoSample::Current => all,
                        }),
                    false => drawn,
                };
                (drawn, grown)
            });
    drawn
}

/// The box of a clip's outline.
fn clip_box(clip: &Clip) -> Rect {
    match clip {
        Clip::Rect(rect) => *rect,
        Clip::Path(path, _) => path.bounding_box(),
    }
}

/// Where `nodes` draw in their parent's coordinates. A filter layer among
/// them grows what the nodes before it drew, as its effects do.
pub(crate) fn nodes_extent(nodes: &[Node]) -> Extent {
    nodes
        .iter()
        .fold(Extent::Nothing, |drawn, node| match node {
            Node::Layer(layer) if layer.adjust => {
                if layer.opacity <= 0.0 || layer.effects.is_empty() {
                    return drawn;
                }
                let grown = after_effects(drawn, &layer.effects, layer.bounds, None);
                if layer.children.is_empty() {
                    return drawn.union(grown);
                }
                let region = nodes_extent(&layer.children);
                let placed = match &layer.projection {
                    Some(projection) => std::iter::once(&projection.matrix)
                        .chain(&projection.samples)
                        .fold(Extent::Nothing, |all, map| all.union(region.projected(map))),
                    None => region.moved(layer.transform),
                };
                let bounded = match placed {
                    Extent::Nothing => Extent::Nothing,
                    Extent::Box(rect) => grown.within(rect),
                    Extent::Everywhere => grown,
                };
                drawn.union(bounded)
            }
            Node::Layer(layer) => {
                let own = extent(layer);
                let placed = match &layer.projection {
                    Some(projection) => std::iter::once(&projection.matrix)
                        .chain(&projection.samples)
                        .fold(Extent::Nothing, |all, map| all.union(own.projected(map))),
                    None => {
                        let moves = std::iter::once(&Affine::IDENTITY).chain(&layer.motion);
                        moves.fold(Extent::Nothing, |all, step| {
                            all.union(own.moved(*step * layer.transform))
                        })
                    }
                };
                drawn.union(after_finishes(placed, &layer.finishes))
            }
            Node::Path(draw) => {
                let reach = match &draw.style {
                    DrawStyle::Fill(_) => 0.0,
                    DrawStyle::Stroke(stroke) => stroke_reach(stroke.width, stroke.miter_limit),
                };
                drawn.union(Extent::Box(draw.path.bounding_box().inflate(reach, reach)))
            }
            Node::Glyphs(draw) => drawn.union(glyphs_extent(draw)),
            Node::Image(draw) => drawn.union(Extent::Box(draw.rect)),
            // A sphere is drawn on the canvas, never on a plane's buffer
            // but as a composition's content, which reaches its canvas.
            Node::Sphere(sphere) => {
                drawn.union(sphere.bounds().map_or(Extent::Everywhere, Extent::Box))
            }
        })
}

/// Where `layer` (without its finishes) draws on a canvas mapped from its
/// parent coordinates by `parent`: used to bound widened landing buffers for
/// off-canvas shadow finishes.
pub(crate) fn landed_extent(layer: &Layer, parent: Affine) -> Extent {
    let mut own = extent(layer);
    if layer.clip.is_none() && layer.bounds.is_some() && !layer.children.is_empty() {
        own = own.union(after_effects(
            nodes_extent(&layer.children),
            &layer.effects,
            layer.bounds,
            Some(layer),
        ));
    }
    match &layer.projection {
        Some(projection) => {
            let to_canvas = Homography::from(parent);
            std::iter::once(&projection.matrix)
                .chain(&projection.samples)
                .fold(Extent::Nothing, |all, map| {
                    all.union(own.projected(&(to_canvas * *map)))
                })
        }
        None => {
            let moves = std::iter::once(&Affine::IDENTITY).chain(&layer.motion);
            moves.fold(Extent::Nothing, |all, step| {
                all.union(own.moved(parent * *step * layer.transform))
            })
        }
    }
}

/// Where `placed` (a layer's extent in its parent's coordinates) draws once
/// `finishes` have run on it.
fn after_finishes(placed: Extent, finishes: &[Finish]) -> Extent {
    finishes.iter().fold(placed, |drawn, finish| match finish {
        Finish::Shadow(shadow) => {
            let (offset, spread_r, _, blur_r) = crate::finish::shadow_parent_reach(shadow);
            let reach = f64::from(spread_r.ceil() + blur_r);
            drawn.union(placed.moved(Affine::translate(offset)).inflate(reach))
        }
        Finish::Outline(outline) => drawn.union(placed.inflate(f64::from(
            crate::finish::outline_reach(outline).ceil() + 1.0,
        ))),
        Finish::Inset(_) => drawn,
        Finish::BevelEmboss(bevel) => match bevel.style {
            crate::list::BevelStyle::InnerBevel => drawn,
            _ => {
                let [rx, ry] = crate::finish::bevel_reach(bevel, Affine::IDENTITY);
                drawn.union(placed.inflate(f64::from(rx.max(ry))))
            }
        },
        Finish::GradientOverlay(_) => drawn,
    })
}

/// How far a stroke of `width` reaches past its outline: half its width,
/// as far as a miter join may reach or a square cap's corner does.
fn stroke_reach(width: f64, miter_limit: f64) -> f64 {
    width.abs() / 2.0 * miter_limit.max(std::f64::consts::SQRT_2)
}

/// Where a run of glyphs draws: each glyph's outline box, at the run's
/// size and the font's position on its axes, placed as the rasteriser
/// places it. Everywhere when the font cannot be read.
fn glyphs_extent(draw: &GlyphDraw) -> Extent {
    let Ok(font) = FontRef::from_index(draw.font.data.data(), draw.font.index) else {
        return Extent::Everywhere;
    };
    let coords: Vec<NormalizedCoord> = draw
        .coords
        .iter()
        .map(|&c| NormalizedCoord::from_bits(c))
        .collect();
    let metrics = font.glyph_metrics(Size::new(draw.size), LocationRef::new(&coords));
    // Outlines are y-up; the glyph's own transform turns them about its origin.
    let own = draw.glyph_transform.unwrap_or(Affine::IDENTITY) * Affine::FLIP_Y;
    let reach = match &draw.style {
        DrawStyle::Fill(_) => 0.0,
        DrawStyle::Stroke(stroke) => stroke_reach(stroke.width, stroke.miter_limit),
    };
    draw.glyphs.iter().fold(Extent::Nothing, |drawn, glyph| {
        match metrics.bounds(GlyphId::new(glyph.id)) {
            Some(b) => {
                let outline = Rect::new(
                    f64::from(b.x_min),
                    f64::from(b.y_min),
                    f64::from(b.x_max),
                    f64::from(b.y_max),
                );
                let placed = Affine::translate((f64::from(glyph.x), f64::from(glyph.y))) * own;
                let at = placed.transform_rect_bbox(outline).inflate(reach, reach);
                drawn.union(Extent::Box(at))
            }
            // An empty glyph, such as a space, draws nothing.
            None => drawn,
        }
    })
}

/// How far the effects of `layer` after its last corner pin read from
/// each point they show, in its own units: `None` when one reads anywhere
/// in its box; as [`read_reach`] for a layer without a pin. What the pin
/// lays is drawn on a plane of its own, which holds everything the canvas
/// sees of it ([D89]), so only the effects after it read the layer's grid.
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
pub(crate) fn grid_reach(layer: &Layer) -> Option<f64> {
    let Some(last) = layer.effects.iter().rposition(Effect::pins) else {
        return read_reach(layer);
    };
    layer.effects[last + 1..]
        .iter()
        .try_fold(0.0, |sum, effect| match effect.reach() {
            Reach::Within(by) if effect.movement().is_none() && !effect.pins() => {
                Some(sum + f64::from(by))
            }
            _ => None,
        })
}

/// How far the drawing of `layer` reads from each point it shows, in its
/// own units, as its masks and effects run on its buffer: `None` when
/// some effect reads anywhere in its box.
pub(crate) fn read_reach(layer: &Layer) -> Option<f64> {
    let masks = mask_reach(&layer.masks);
    let reads_orig = layer.effects.iter().any(Effect::reads_original);
    // Moves before the first effect that reads pixels apply as the
    // content is drawn, and read nothing (unless a later effect reads
    // pre-effect pixels).
    let mut on_pixels = layer
        .effects
        .iter()
        .skip_while(|e| !reads_orig && e.movement().is_some());
    on_pixels.try_fold(masks, |sum, effect| match effect.movement() {
        Some(_) => None,
        None => match effect.reach() {
            Reach::Within(by) => Some(sum + f64::from(by)),
            Reach::Bounds | Reach::Grows(_) | Reach::Anywhere => None,
        },
    })
}

/// The least landed reach, in px of the canvas, at which an effect drawn
/// at the size its layer lands at gives what drawing the layer at its own
/// size and shrinking it gives, within the reference tolerance ([D76]).
/// Kernels a few px across take another shape on the coarser grid.
///
/// [D76]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D076-a-composition-is-drawn-at-the-size-it-lands-at.md
pub(crate) const LANDED_REACH: f64 = 8.0;

/// The scale a flat layer is drawn at when drawing it at the size it
/// lands at would not be exact ([D76], [D505]): its own size, in buffer px
/// per unit of its coordinates. That is when what holds it (`parent`, to the
/// canvas) shrinks it and one of its effects reads less than
/// [`LANDED_REACH`] px of the canvas round each pixel, and none reads its
/// whole box or beyond; `None` otherwise, and for an adjusting, crossing,
/// projected, or motion-blurred layer.
///
/// [D505]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D505-shrunk-fine-reach-layers-draw-whole-at-fast.md
pub(crate) fn whole_scale(layer: &Layer, parent: Affine) -> Option<f64> {
    if layer.adjust || layer.crossing || !layer.motion.is_empty() || layer.projection.is_some() {
        return None;
    }
    let least = |a: Affine| {
        let [a, b, c, d, ..] = a.as_coeffs();
        a.hypot(b).min(c.hypot(d))
    };
    let (shrink, own) = (least(parent), least(layer.transform));
    let landed = shrink * own;
    // Effects that read the layer's whole box, or anywhere, see what the
    // canvas shows of it where it lands; drawn whole they would see all of
    // it, which is another question than the size it is drawn at.
    let mut reaches = layer
        .effects
        .iter()
        .filter(|e| e.movement().is_none())
        .map(Effect::reach);
    let local = reaches.clone().all(|r| matches!(r, Reach::Within(_)));
    let fine = reaches.any(|r| match r {
        Reach::Within(by) => by > 0.0 && f64::from(by) * landed < LANDED_REACH,
        Reach::Bounds | Reach::Grows(_) | Reach::Anywhere => false,
    });
    (shrink < 1.0 - 1e-9 && own > 0.0 && local && fine).then_some(own)
}

/// The product of `layer`'s leading movement effects that fold into its
/// children's transform (matching [`crate::render::Steps::of`]).
pub(crate) fn leading_move(layer: &Layer) -> Affine {
    if layer
        .effects
        .iter()
        .any(|e| e.reads_original() || e.is_echo())
    {
        return Affine::IDENTITY;
    }
    layer
        .effects
        .iter()
        .take_while(|e| e.movement().is_some())
        .filter_map(Effect::movement)
        .fold(Affine::IDENTITY, |done, next| next.transform * done)
}

/// The density a layer drawn as pixels ([`Layer::rasterized`])
/// is drawn at: one px per unit of its own coordinates, where what holds it
/// (`parent`, to the canvas) and its own transform magnify it along either
/// axis, so the canvas samples its px up as the reference does ([D122]).
/// `None` where it lands at its size or smaller, which drawing where it
/// lands gives within the tolerance ([D76]), for a layer drawn otherwise,
/// and for motion blur of a drawing made once, which is laid as moves.
///
/// [D76]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D076-a-composition-is-drawn-at-the-size-it-lands-at.md
/// [D122]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md
pub(crate) fn own_px(layer: &Layer, parent: Affine) -> Option<f64> {
    if !layer.rasterized || !layer.motion.is_empty() || layer.projection.is_some() {
        return None;
    }
    let [a, b, c, d, ..] = (parent * layer.transform).as_coeffs();
    (a.hypot(b).max(c.hypot(d)) > 1.0 + MAGNIFIED).then_some(1.0)
}

/// Whether a layer among `children`, drawn in the coordinates `transform`
/// takes to the grid, or a layer under one, is drawn on its own px
/// ([`own_px`]). Such a layer is laid on the float canvas, which a layer
/// the context holds open cannot hold, so whatever holds it is laid in
/// floats too, as a layer that makes pixels is. A projected layer's
/// children are drawn on a buffer of its own, which decides for them.
pub(crate) fn holds_own_px(children: &[Node], transform: Affine) -> bool {
    children.iter().any(|child| match child {
        Node::Layer(layer) => {
            if layer.adjust || layer.crossing || !layer.finishes.is_empty() || layer.opacity <= 0.0
            {
                return false;
            }
            own_px(layer, transform).is_some()
                || (layer.projection.is_none()
                    && holds_own_px(
                        &layer.children,
                        transform * layer.transform * leading_move(layer),
                    ))
        }
        Node::Path(_) | Node::Glyphs(_) | Node::Image(_) | Node::Sphere(_) => false,
    })
}

/// Whether a layer among `children`, drawn in the coordinates `transform`
/// takes to the grid, or a layer under one, is drawn whole at its own
/// size ([`whole_scale`], [D76], [D505]). Like [`holds_own_px`], such a
/// layer is laid on the float canvas (`open == 0`), so any isolated
/// ancestor is laid via `floated` / `alone` rather than held open in the
/// vello context.
///
/// [D76]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D076-a-composition-is-drawn-at-the-size-it-lands-at.md
/// [D505]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D505-shrunk-fine-reach-layers-draw-whole-at-fast.md
pub(crate) fn holds_whole_scale(children: &[Node], transform: Affine) -> bool {
    children.iter().any(|child| match child {
        Node::Layer(layer) => {
            if layer.adjust || layer.crossing || !layer.finishes.is_empty() || layer.opacity <= 0.0
            {
                return false;
            }
            whole_scale(layer, transform).is_some()
                || (layer.projection.is_none()
                    && own_px(layer, transform).is_none()
                    && holds_whole_scale(
                        &layer.children,
                        transform * layer.transform * leading_move(layer),
                    ))
        }
        Node::Path(_) | Node::Glyphs(_) | Node::Image(_) | Node::Sphere(_) => false,
    })
}

/// How far past 1 a layer's landed scale must be for [`own_px`] to count
/// it magnified: less is a rounding of the transforms, not a scale.
const MAGNIFIED: f64 = 1e-6;

/// How far `masks` read from each point they cut, in the layer's units:
/// the most any feathers or moves its edge.
pub(crate) fn mask_reach(masks: &[LayerMask]) -> f64 {
    masks
        .iter()
        .map(|m| f64::from(m.feather[0].max(m.feather[1]) + m.expand.abs()))
        .fold(0.0, f64::max)
}

/// How many buffer px a plan gives each unit of a layer's own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Density {
    /// As many as its maps magnify it by at the most, so no px of the
    /// canvas falls between two of the buffer's, and at least this many.
    AtLeast(f64),
    /// Exactly this many, however its maps magnify it: a layer
    /// drawn as pixels on its own grid and then resampled, such as
    /// an uncollapsed composition ([D122]). The canvas then reads each
    /// buffer px bilinearly where the maps magnify it.
    ///
    /// [D122]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md
    Exactly(f64),
}

/// Where and how big a projected layer's buffer is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    /// The buffer's width in px.
    pub(crate) width: u16,
    /// The buffer's height in px.
    pub(crate) height: u16,
    /// From the layer's own coordinates to px of the buffer.
    pub(crate) local: Affine,
    /// The part of the layer's plane the buffer holds, in its own
    /// coordinates, without the buffer's clear border.
    pub(crate) region: Rect,
    /// For each map, the px of the canvas its seen part lands on, as
    /// `[x0, y0, x1, y1)`; `None` where it lands on none.
    landed: Vec<Option<[usize; 4]>>,
    /// A point of the layer's region the canvas sees under the first map,
    /// the middle of what it sees.
    pub(crate) seen: Point,
    /// How the canvas reads the buffer.
    pub(crate) filter: Filter,
}

#[derive(Clone, Copy)]
enum ReachMode<'a> {
    Flat(Option<f64>),
    Steps(&'a Layer, &'a [Effect]),
}

/// The region of `layer`'s plane a buffer must hold for `effects` (a prefix
/// of `layer.effects`) to produce exact pixels on `seen_box` ([D500]).
///
/// Mirrors `Painter::widened_grid` ([D187]) in layer coordinates: when every
/// effect from `start` on has a bounded local reach (`Reach::Within`), step
/// `k` needs `needs[k]` intersected with the layer's extent at step `k` when
/// `k == start` or `effects[k - 1].spills().is_some()`, and `needs[0]`
/// otherwise so an effect that reads the buffer's edges keeps the full reach.
/// Multi-pass spilling blurs also retain the intermediate-pass rectangles
/// needed so energy written past `needs[k]` on one pass is not dropped before
/// a later pass reads it back ([`SpillPasses`]).
/// Falls back to the full bounded `extent` (or `seen_box` when unbounded)
/// whenever an effect from `start` on moves pixels, reads globally, or
/// overflows `f64`.
///
/// [D187]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D187-a-widened-grid-holds-only-what-later-effects-read.md
/// [D500]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D500-projected-buffers-bound-spilling-effects-step-by-step.md
fn step_region(layer: &Layer, effects: &[Effect], extent: Extent, seen_box: Rect) -> Option<Rect> {
    let flat_none = || match extent {
        Extent::Nothing => None,
        Extent::Box(b) => Some(b),
        Extent::Everywhere => Some(seen_box),
    };
    let start = match effects.iter().any(|e| e.reads_original() || e.is_echo()) {
        true => 0,
        false => effects
            .iter()
            .take_while(|e| e.movement().is_some())
            .count(),
    };
    let mut needs = vec![seen_box; effects.len() + 1];
    for k in (start..effects.len()).rev() {
        let effect = &effects[k];
        if effect.movement().is_some() {
            return flat_none();
        }
        let Reach::Within(by) = effect.reach() else {
            return flat_none();
        };
        let by = f64::from(by).max(0.0);
        needs[k] = needs[k + 1].inflate(by, by);
    }
    let masks = mask_reach(&layer.masks).max(0.0);
    let content_need = needs[start].inflate(masks, masks);
    needs[..=start].fill(content_need);
    let finite = |r: &Rect| [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite());
    if !needs.iter().all(finite) {
        return flat_none();
    }
    let content = (!effects.is_empty()).then(|| content_extent(layer));
    let mut region: Option<Rect> = None;
    let mut prev_held = Extent::Nothing;
    for k in start..=effects.len() {
        let spill =
            (k > start && effects[k - 1].spills().is_some()).then(|| effects[k - 1].spill_passes());
        if let Some(SpillPasses::ShiftedBlur {
            offset,
            step,
            passes,
        }) = spill
        {
            if !offset.is_finite() || !step.is_finite() {
                return flat_none();
            }
            let src = prev_held.moved(Affine::translate(offset));
            let need_k = needs[k];
            let mut add = |held: Extent| {
                let r = match held {
                    Extent::Nothing => return true,
                    Extent::Everywhere => need_k,
                    Extent::Box(b) => b,
                };
                if !finite(&r) {
                    return false;
                }
                if r.width() > 0.0 && r.height() > 0.0 {
                    region = Some(region.map_or(r, |g| g.union(r)));
                }
                true
            };
            if offset != vello_cpu::kurbo::Vec2::ZERO {
                let total = passes as f64 * step;
                let kept = src.within(need_k.inflate(total, total));
                if !add(kept) {
                    return flat_none();
                }
            }
            for p in 0..passes.saturating_sub(1) {
                let fwd = (p + 1) as f64 * step;
                let bwd = (passes - 1 - p) as f64 * step;
                let mid = src.inflate(fwd).within(need_k.inflate(bwd, bwd));
                if !add(mid) {
                    return flat_none();
                }
            }
        }
        let cut = k == start
            || matches!(
                spill,
                Some(SpillPasses::Single | SpillPasses::ShiftedBlur { .. })
            );
        let need = if cut { needs[k] } else { needs[0] };
        let at_step = if k == effects.len() {
            extent
        } else {
            extent_from(layer, content.expect("non-empty effects"), &effects[..k])
        };
        let held_extent = at_step.within(need);
        if let Extent::Box(held) = held_extent {
            if !finite(&held) {
                return flat_none();
            }
            if held.width() > 0.0 && held.height() > 0.0 {
                region = Some(region.map_or(held, |g| g.union(held)));
            }
        }
        prev_held = held_extent;
    }
    region
}

impl Plan {
    /// The buffer of a layer that draws within `extent` and reads `reach`
    /// from each point it shows (`None`: anywhere in `extent`), laid
    /// through each of `maps`, from its own coordinates to the px of a
    /// `width` by `height` canvas; `None` when none of it can show.
    pub(crate) fn new(
        extent: Extent,
        reach: Option<f64>,
        maps: &[Homography],
        width: u16,
        height: u16,
    ) -> Option<Plan> {
        Plan::at_least(extent, reach, maps, width, height, 0.0)
    }

    /// As [`Plan::new`], with the buffer as dense as `density` says, within
    /// [`MAX_SCALE`] and [`MAX_SIDE`].
    pub(crate) fn at(
        extent: Extent,
        reach: Option<f64>,
        maps: &[Homography],
        width: u16,
        height: u16,
        density: Density,
    ) -> Option<Plan> {
        Plan::made(
            extent,
            ReachMode::Flat(reach),
            maps,
            (width, height),
            density,
            Filter::Footprint,
        )
    }

    /// As [`Plan::at`], bounding `layer`'s buffer step by step for spilling
    /// effects ([D500]).
    ///
    /// [D500]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D500-projected-buffers-bound-spilling-effects-step-by-step.md
    pub(crate) fn for_layer(
        layer: &Layer,
        maps: &[Homography],
        width: u16,
        height: u16,
        density: Density,
    ) -> Option<Plan> {
        Plan::for_layer_inflated(layer, 0.0, maps, width, height, density)
    }

    /// As [`Plan::for_layer`], inflating the layer's extent by `inflate` on
    /// every side (e.g. for extruded bevel walls).
    pub(crate) fn for_layer_inflated(
        layer: &Layer,
        inflate: f64,
        maps: &[Homography],
        width: u16,
        height: u16,
        density: Density,
    ) -> Option<Plan> {
        Plan::made(
            extent(layer).inflate(inflate),
            ReachMode::Steps(layer, &layer.effects),
            maps,
            (width, height),
            density,
            Filter::Footprint,
        )
    }

    /// As [`Plan::new`], with the buffer at least `least` px per unit of
    /// the layer's own coordinates however small the maps make it, within
    /// [`MAX_SCALE`] and [`MAX_SIDE`].
    pub(crate) fn at_least(
        extent: Extent,
        reach: Option<f64>,
        maps: &[Homography],
        width: u16,
        height: u16,
        least: f64,
    ) -> Option<Plan> {
        Plan::at(extent, reach, maps, width, height, Density::AtLeast(least))
    }

    /// The buffer of a corner pin's plane ([D89]), as [`Plan::new`] plans
    /// one, drawn [`PIN_OVERSAMPLE`] times denser and read by
    /// [`Filter::Box`].
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    #[cfg(test)]
    pub(crate) fn pinned(
        extent: Extent,
        reach: Option<f64>,
        maps: &[Homography],
        width: u16,
        height: u16,
    ) -> Option<Plan> {
        Plan::made(
            extent,
            ReachMode::Flat(reach),
            maps,
            (width, height),
            Density::AtLeast(0.0),
            Filter::Box,
        )
    }

    /// As [`Plan::pinned`], bounding `layer`'s buffer step by step for
    /// spilling effects before a pin ([D500]).
    ///
    /// [D500]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D500-projected-buffers-bound-spilling-effects-step-by-step.md
    pub(crate) fn pinned_layer(
        layer: &Layer,
        effects: &[Effect],
        maps: &[Homography],
        width: u16,
        height: u16,
    ) -> Option<Plan> {
        Plan::made(
            extent_of(layer, effects),
            ReachMode::Steps(layer, effects),
            maps,
            (width, height),
            Density::AtLeast(0.0),
            Filter::Box,
        )
    }

    /// The plan for `filter`: [`Filter::Box`] draws the buffer
    /// [`PIN_OVERSAMPLE`] times denser than its maps magnify it.
    fn made(
        extent: Extent,
        reach: ReachMode<'_>,
        maps: &[Homography],
        (width, height): (u16, u16),
        density: Density,
        filter: Filter,
    ) -> Option<Plan> {
        let over = match filter {
            Filter::Footprint => 1.0,
            Filter::Box => PIN_OVERSAMPLE,
        };
        let start = match extent {
            Extent::Nothing => return None,
            Extent::Box(b) => b,
            Extent::Everywhere => Rect::new(-UNBOUNDED, -UNBOUNDED, UNBOUNDED, UNBOUNDED),
        };
        let start = vec![
            Point::new(start.x0, start.y0),
            Point::new(start.x1, start.y0),
            Point::new(start.x1, start.y1),
            Point::new(start.x0, start.y1),
        ];
        let (w, h) = (f64::from(width), f64::from(height));
        let seen: Vec<Vec<Point>> = maps
            .iter()
            .map(|map| {
                let mut polygon = seen_part(start.clone(), map, w, h);
                if extent == Extent::Everywhere {
                    polygon = towards_horizon(polygon, map);
                }
                polygon
            })
            .collect();
        let seen_box = seen
            .iter()
            .filter(|p| !p.is_empty())
            .map(|p| polygon_box(p))
            .reduce(|a, b| a.union(b))?;
        let region = match reach {
            ReachMode::Flat(Some(reach)) => match extent {
                Extent::Box(b) => seen_box.inflate(reach, reach).intersect(b),
                _ => seen_box.inflate(reach, reach),
            },
            ReachMode::Flat(None) => match extent {
                Extent::Box(b) => b,
                _ => seen_box,
            },
            ReachMode::Steps(layer, effects) => step_region(layer, effects, extent, seen_box)?,
        };
        if !(region.width() > 0.0 && region.height() > 0.0) {
            return None;
        }
        let most = maps
            .iter()
            .zip(&seen)
            .flat_map(|(map, polygon)| probes(polygon).map(|p| map.magnification(p)))
            .fold(0.0, f64::max);
        let room = MAX_SIDE - 2.0 * BORDER - 1.0;
        let cap = (room / region.width()).min(room / region.height());
        let roomy = match (density, filter) {
            (Density::AtLeast(_), Filter::Footprint) => {
                (MAX_FRAMES * w * h / region.width() / region.height()).sqrt()
            }
            _ => 0.0,
        };
        let ceiling = roomy.max(MAX_SCALE);
        let (least, scale) = match density {
            Density::AtLeast(least) if maps.iter().all(is_affine) => {
                (least, (most * over).max(least).min(ceiling).min(cap))
            }
            Density::AtLeast(least) => {
                // Perspective maps whose finite box stays wholly in front of the
                // camera and fits within MAX_BOX_PIXELS take scale from the full
                // box so whole-pixel viewport shifts never drift buffer density
                // or subpixel phase; unbounded, camera-crossing, or oversized
                // boxes quantize scale to powers of two (D398).
                let full_box = match extent {
                    Extent::Box(b)
                        if maps
                            .iter()
                            .all(|m| start.iter().all(|&p| m.map(p)[2] > 0.0)) =>
                    {
                        let box_most = maps
                            .iter()
                            .flat_map(|map| probes(&start).map(|p| map.magnification(p)))
                            .fold(0.0, f64::max);
                        let s = (box_most * over).max(least).min(ceiling);
                        let (bw, bh) = (b.width() * s, b.height() * s);
                        (s.is_finite()
                            && s > 0.0
                            && bw <= room
                            && bh <= room
                            && bw * bh <= MAX_BOX_PIXELS)
                            .then_some(s)
                    }
                    _ => None,
                };
                let scale = match full_box {
                    Some(s) => s,
                    None => {
                        let raw = (most * over).max(least);
                        if !(raw.is_finite() && raw > 0.0 && cap.is_finite() && cap > 0.0) {
                            return None;
                        }
                        let s = ceil_pow2(raw).min(ceiling);
                        if s > cap { floor_pow2(cap) } else { s }
                    }
                };
                (least, scale)
            }
            Density::Exactly(scale) => (scale, scale.min(MAX_SCALE).min(cap)),
        };
        if !(scale.is_finite() && scale > 0.0) {
            return None;
        }
        // The region starts on a whole buffer px, aligned to the coarsest
        // mipmap block grid read over `seen` (up to `2^MAX_ALIGN_LEVEL`) so
        // halved copies never regroup when the viewport shifts (D398). Finite
        // `Extent::Box` layers anchor that grid to the box's own scaled origin
        // (D399) so unclipped boxes keep their tight origin and mipmap phase
        // while clipped views stay aligned under whole-pixel translation. A
        // buffer drawn larger than it lands starts on a whole px of the
        // canvas instead, so its halved copies' px fall on the canvas's.
        // Where a map all but flattens an axis (a scale keyed to 0), one px
        // of the canvas is thousands of the layer's units, and the origin
        // the canvas's grid gives can lie that far off: the buffer would
        // pass `MAX_SIDE` and the 16-bit sides the rasteriser takes. Such a
        // buffer starts where its region does instead.
        let fits = |r: Rect| r.width() * scale <= room && r.height() * scale <= room;
        let aligned = least > most || (maps.len() == 1 && px_for_px(&maps[0], scale));
        let grid = aligned
            .then(|| on_canvas_grid(region, &maps[0]))
            .flatten()
            .map(|origin| Rect::new(origin.x, origin.y, region.x1, region.y1))
            .filter(|grown| fits(*grown));
        let (region, local) = match grid {
            Some(grown) => {
                let local = Affine::translate((BORDER, BORDER))
                    * Affine::scale(scale)
                    * Affine::translate((-grown.x0, -grown.y0));
                (grown, local)
            }
            None => {
                let mut step = 1u32 << max_mip_level(maps, &seen, scale, filter);
                let rx = (region.x0 * scale).floor();
                let ry = (region.y0 * scale).floor();
                let anchor = |lo: f64, hi: f64| {
                    let a = (lo * scale).floor();
                    let b = (hi * scale).ceil();
                    if a.is_finite()
                        && b.is_finite()
                        && a.abs() <= MAX_ANCHOR
                        && b.abs() <= MAX_ANCHOR
                    {
                        a
                    } else {
                        0.0
                    }
                };
                let (anchor_x, anchor_y) = match extent {
                    Extent::Box(b) => (anchor(b.x0, b.x1), anchor(b.y0, b.y1)),
                    Extent::Everywhere | Extent::Nothing => (0.0, 0.0),
                };
                let snap_rect = |step: u32| {
                    let s = f64::from(step);
                    let ox = anchor_x + ((rx - anchor_x) / s).floor() * s;
                    let oy = anchor_y + ((ry - anchor_y) / s).floor() * s;
                    (
                        Rect::new(ox / scale, oy / scale, region.x1, region.y1),
                        ox,
                        oy,
                    )
                };
                let fits_side = |r: Rect| {
                    (r.width() * scale + 2.0 * BORDER).ceil() <= MAX_SIDE
                        && (r.height() * scale + 2.0 * BORDER).ceil() <= MAX_SIDE
                };
                let (mut snapped, mut ox, mut oy) = snap_rect(step);
                while step > 1 && !fits_side(snapped) {
                    step /= 2;
                    (snapped, ox, oy) = snap_rect(step);
                }
                let local = Affine::new([scale, 0.0, 0.0, scale, BORDER - ox, BORDER - oy]);
                (snapped, local)
            }
        };
        let side = |length: f64| (length * scale + 2.0 * BORDER).ceil() as u16;
        let landed = maps
            .iter()
            .zip(&seen)
            .map(|(map, polygon)| landed(polygon, map, width, height))
            .collect();
        let first = seen.iter().find(|p| !p.is_empty())?;
        let middle = first.iter().fold(Point::ZERO, |sum, p| sum + p.to_vec2());
        Some(Plan {
            width: side(region.width()),
            height: side(region.height()),
            local,
            region,
            landed,
            seen: Point::new(middle.x / first.len() as f64, middle.y / first.len() as f64),
            filter,
        })
    }
}

/// Whether `map` has no perspective terms (`w` is constant across the plane).
fn is_affine(map: &Homography) -> bool {
    let [_, _, w] = map.rows();
    w[0] == 0.0 && w[1] == 0.0
}

/// Smallest power of two `>= x` for positive finite `x`.
fn ceil_pow2(x: f64) -> f64 {
    let floor = floor_pow2(x);
    // A power of two has one bit pattern, so the comparison is exact.
    if floor < x { floor * 2.0 } else { floor }
}

/// Largest power of two `<= x` for positive finite `x`, and 0 for 0. Read
/// from the bits: `powi` below the normal range gives 0 or the power
/// depending on how the compiler evaluates it.
fn floor_pow2(x: f64) -> f64 {
    let bits = x.to_bits();
    let exponent = bits & (0x7ff << 52);
    if exponent == 0 {
        // Below the normal range the highest set bit is the power itself.
        f64::from_bits(bits.checked_ilog2().map_or(0, |bit| 1 << bit))
    } else {
        f64::from_bits(exponent)
    }
}

/// The coarsest mipmap level `maps` read over `seen` at buffer `scale` under
/// `filter`, capped at [`MAX_ALIGN_LEVEL`].
fn max_mip_level(maps: &[Homography], seen: &[Vec<Point>], scale: f64, filter: Filter) -> u32 {
    let mut level = 0u32;
    for (map, polygon) in maps.iter().zip(seen) {
        for p in probes(polygon) {
            let Some(j) = map.jacobian(p) else {
                continue;
            };
            let [s_max, s_min] = crate::homography::singular_values(j);
            if !(s_max > 0.0 && s_min > 0.0) {
                level = MAX_ALIGN_LEVEL;
                continue;
            }
            let (short, long) = (scale / s_max, scale / s_min);
            let needed = match filter {
                Filter::Footprint => {
                    if long <= 1.0 + 1e-9 {
                        0
                    } else {
                        let probes = if long < 1.5 * short {
                            1.0
                        } else {
                            (long / short).round().min(MAX_ANISOTROPY as f64)
                        };
                        let width = (long / probes).max(short);
                        if width <= 1.0 {
                            0
                        } else {
                            (width.log2() + 0.01).ceil().max(1.0) as u32
                        }
                    }
                }
                Filter::Box => box_level(short, long) as u32,
            };
            level = level.max(needed.min(MAX_ALIGN_LEVEL));
        }
    }
    level
}

/// Whether `map` only scales the plane by `scale` and moves it, with no
/// turn, shear or perspective: one whose buffer, drawn at `scale` and
/// started on a whole px of the canvas, lays each of its px exactly on one
/// of the canvas's, so laying it resamples nothing.
fn px_for_px(map: &Homography, scale: f64) -> bool {
    let [x, y, w] = map.rows();
    if w[0] != 0.0 || w[1] != 0.0 || w[2] == 0.0 || w[2].is_nan() {
        return false;
    }
    let k = 1.0 / w[2];
    let tolerance = 1e-9 * scale.abs().max(1.0);
    let near = |a: f64, b: f64| (a - b).abs() <= tolerance;
    near(x[0] * k, scale) && near(y[1] * k, scale) && near(x[1] * k, 0.0) && near(y[0] * k, 0.0)
}

/// The point of the plane `map` takes to the whole px of the canvas at or
/// before the top left of `region`, no further right or down than it.
fn on_canvas_grid(region: Rect, map: &Homography) -> Option<Point> {
    let corner = map.project(Point::new(region.x0, region.y0))?;
    let origin = map
        .inverse()?
        .project(Point::new(corner.x.floor(), corner.y.floor()))?;
    Some(Point::new(origin.x.min(region.x0), origin.y.min(region.y0)))
}

/// The part of the convex `polygon` of a plane that `map` shows in a
/// `width` by `height` frame, widened by [`MARGIN`]: the points in front
/// of the camera whose image lies in the frame. Each bound is linear in
/// the plane's coordinates once multiplied by `w`, so it is a half-plane.
fn seen_part(polygon: Vec<Point>, map: &Homography, width: f64, height: f64) -> Vec<Point> {
    let [x, y, w] = map.rows();
    let combine = |a: [f64; 3], k: f64, b: [f64; 3]| std::array::from_fn(|i| a[i] + k * b[i]);
    let negate = |a: [f64; 3]| a.map(|v| -v);
    let sides = [
        // In front.
        w,
        // x ≥ −margin·w, x ≤ (width + margin)·w, and the same for y.
        combine(x, MARGIN, w),
        combine(negate(x), width + MARGIN, w),
        combine(y, MARGIN, w),
        combine(negate(y), height + MARGIN, w),
    ];
    sides
        .into_iter()
        .fold(polygon, |polygon, side| clipped(&polygon, side))
}

/// The seen part of a plane that draws everywhere, cut where a unit of it
/// covers less than [`FAR_AREA`] of the canvas: where `w` passes the depth
/// at which `|det J| = |det M| / w³` falls to it.
fn towards_horizon(polygon: Vec<Point>, map: &Homography) -> Vec<Point> {
    let far = (map.determinant().abs() / FAR_AREA).cbrt();
    let [_, _, w] = map.rows();
    clipped(&polygon, [-w[0], -w[1], far - w[2]])
}

/// The part of the convex `polygon` where `side · (x, y, 1) ≥ 0`.
fn clipped(polygon: &[Point], side: [f64; 3]) -> Vec<Point> {
    let at = |p: Point| side[0] * p.x + side[1] * p.y + side[2];
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, &p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        let (a, b) = (at(p), at(q));
        if a >= 0.0 {
            out.push(p);
        }
        if (a >= 0.0) != (b >= 0.0) {
            out.push(p.lerp(q, a / (a - b)));
        }
    }
    out
}

/// The box of a polygon's points.
fn polygon_box(polygon: &[Point]) -> Rect {
    polygon
        .iter()
        .fold(Rect::from_points(polygon[0], polygon[0]), |b, &p| {
            b.union_pt(p)
        })
}

/// Where a polygon's magnification is read: its corners, the middles of
/// its sides and its centre.
fn probes(polygon: &[Point]) -> impl Iterator<Item = Point> + '_ {
    let n = polygon.len();
    let centre = match n {
        0 => None,
        _ => {
            let sum = polygon.iter().fold(Point::ZERO, |s, p| s + p.to_vec2());
            Some(Point::new(sum.x / n as f64, sum.y / n as f64))
        }
    };
    polygon
        .iter()
        .enumerate()
        .flat_map(move |(i, &p)| [p, p.midpoint(polygon[(i + 1) % n])])
        .chain(centre)
}

/// The px of a `width` by `height` canvas the seen `polygon` lands on
/// through `map`, a px wider each way for sampling's reach.
fn landed(polygon: &[Point], map: &Homography, width: u16, height: u16) -> Option<[usize; 4]> {
    let corners: Vec<Point> = polygon.iter().filter_map(|&p| map.project(p)).collect();
    if corners.is_empty() {
        return None;
    }
    let b = polygon_box(&corners).inflate(1.0, 1.0);
    let x = |v: f64| v.clamp(0.0, f64::from(width)) as usize;
    let y = |v: f64| v.clamp(0.0, f64::from(height)) as usize;
    let px = [
        x(b.x0.floor()),
        y(b.y0.floor()),
        x(b.x1.ceil()),
        y(b.y1.ceil()),
    ];
    (px[0] < px[2] && px[1] < px[3]).then_some(px)
}

/// One px of a drawn buffer, premultiplied RGBA: 8 bits a channel as the
/// rasteriser draws it, or floats when the buffer was drawn on the float
/// canvas ([`Quality::Precise`]) and holds pixels effects made.
///
/// [`Quality::Precise`]: crate::Quality::Precise
pub(crate) trait Texel: Copy + Sync + Send + 'static {
    /// A clear px.
    const CLEAR: Self;
    /// What one step of a channel is worth, so a channel times it is 0 to 1.
    const UNIT: f32;
    /// Its channels, in steps of [`Texel::UNIT`].
    fn channels(self) -> [f32; 4];
    /// The mean of four px.
    fn mean(four: [Self; 4]) -> Self;
}

/// A px as the rasteriser draws it: premultiplied red, green, blue and
/// alpha, 8 bits each.
impl Texel for [u8; 4] {
    const CLEAR: [u8; 4] = [0; 4];
    const UNIT: f32 = 1.0 / 255.0;

    #[inline(always)]
    fn channels(self) -> [f32; 4] {
        self.map(f32::from)
    }

    #[inline(always)]
    fn mean(four: [[u8; 4]; 4]) -> [u8; 4] {
        // All four in 16-bit lanes: at most 4·255 each.
        let sum: u64 = four.iter().map(|p| spread(u32::from_le_bytes(*p))).sum();
        std::array::from_fn(|c| ((((sum >> (16 * c)) & 0xffff) + 2) / 4) as u8)
    }
}

impl Texel for Pixel {
    const CLEAR: Pixel = [0.0; 4];
    const UNIT: f32 = 1.0;

    #[inline(always)]
    fn channels(self) -> [f32; 4] {
        self
    }

    #[inline(always)]
    fn mean(four: [Pixel; 4]) -> Pixel {
        std::array::from_fn(|c| (four[0][c] + four[1][c] + four[2][c] + four[3][c]) * 0.25)
    }
}

/// A drawn buffer's px, row by row: the buffer as it was drawn, or one of
/// its halved copies. A buffer the rasteriser drew alone keeps its 8 bits,
/// which keep the drawing exact at a quarter the size of floats; laying a
/// plane is bound by reading them.
struct Texture<'a, T: Texel> {
    width: usize,
    height: usize,
    data: Cow<'a, [T]>,
}

impl<T: Texel> Texture<'_, T> {
    /// The px at `x`, `y`, clear beyond the edges.
    #[inline(always)]
    fn get(&self, x: i64, y: i64) -> T {
        match (usize::try_from(x), usize::try_from(y)) {
            (Ok(x), Ok(y)) if x < self.width && y < self.height => self.data[y * self.width + x],
            _ => T::CLEAR,
        }
    }

    /// The colour at `(x, y)`, px centres at half steps, blended from the
    /// four nearest px; clear beyond the edges. As [`Pixels::sample`], in
    /// 0 to 1.
    #[inline(always)]
    fn bilinear(&self, x: f64, y: f64) -> Pixel {
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
        let inside =
            x0 >= 0.0 && y0 >= 0.0 && x0 + 1.0 < self.width as f64 && y0 + 1.0 < self.height as f64;
        let four: [T; 4] = match inside {
            true => {
                let i = y0 as usize * self.width + x0 as usize;
                let j = i + self.width;
                [
                    self.data[i],
                    self.data[i + 1],
                    self.data[j],
                    self.data[j + 1],
                ]
            }
            false => {
                let (x0, y0) = (x0 as i64, y0 as i64);
                [
                    self.get(x0, y0),
                    self.get(x0 + 1, y0),
                    self.get(x0, y0 + 1),
                    self.get(x0 + 1, y0 + 1),
                ]
            }
        };
        let k = T::UNIT;
        let weights = [
            (1.0 - fx) * (1.0 - fy) * k,
            fx * (1.0 - fy) * k,
            (1.0 - fx) * fy * k,
            fx * fy * k,
        ];
        let four = four.map(T::channels);
        std::array::from_fn(|c| {
            four[0][c] * weights[0]
                + four[1][c] * weights[1]
                + four[2][c] * weights[2]
                + four[3][c] * weights[3]
        })
    }

    /// The texture at half the size each way, rounded up, each px the
    /// mean of the four it covers, clear beyond the edges.
    fn halved(&self) -> Texture<'static, T> {
        let (hw, hh) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut data = vec![T::CLEAR; hw * hh];
        for (r, line) in data.chunks_exact_mut(hw).enumerate() {
            let y = r as i64 * 2;
            for (col, px) in line.iter_mut().enumerate() {
                let x = col as i64 * 2;
                *px = T::mean([
                    self.get(x, y),
                    self.get(x + 1, y),
                    self.get(x, y + 1),
                    self.get(x + 1, y + 1),
                ]);
            }
        }
        Texture {
            width: hw,
            height: hh,
            data: Cow::Owned(data),
        }
    }
}

/// The four 8-bit channels of a px, `[r, g, b, a]` from the low byte,
/// spread over the four 16-bit lanes of a `u64`.
fn spread(px: u32) -> u64 {
    let p = u64::from(px);
    (p & 0xff) | ((p & 0xff00) << 8) | ((p & 0x00ff_0000) << 16) | ((p & 0xff00_0000) << 24)
}

/// A buffer and its halved copies, each half the size of the one before,
/// down to a px. A copy is made the first time a footprint needs it, so a
/// plane seen at its own size or larger makes none. The bands a plane is
/// laid in share the chain: the first to need a copy makes it, alone and
/// on its own thread (making it must not wait on other work, which could
/// be a band that needs it too), and the others wait for it.
struct Chain<'a, T: Texel> {
    base: Texture<'a, T>,
    halves: Vec<OnceLock<Texture<'static, T>>>,
}

impl<'a, T: Texel> Chain<'a, T> {
    /// The chain of a drawn buffer, `width` by `height` px.
    fn new(data: &'a [T], width: u16, height: u16) -> Chain<'a, T> {
        let base = Texture {
            width: usize::from(width),
            height: usize::from(height),
            data: Cow::Borrowed(data),
        };
        let longest = width.max(height);
        // Halving `n` times takes the longest side to a px.
        let levels = (u16::BITS - longest.saturating_sub(1).leading_zeros()) as usize;
        Chain {
            base,
            halves: (0..levels).map(|_| OnceLock::new()).collect(),
        }
    }

    /// The copy at `level`, 0 for the buffer itself, at most the last.
    fn level(&self, level: usize) -> &Texture<'_, T> {
        match level.min(self.halves.len()) {
            0 => &self.base,
            n => self.halves[n - 1].get_or_init(|| self.level(n - 1).halved()),
        }
    }

    /// The colour at buffer point `b` seen over a footprint whose width
    /// in buffer px is `2^octave`: between the two copies whose px are
    /// nearest that size.
    #[inline(always)]
    fn trilinear(&self, b: Point, octave: f64) -> Pixel {
        let octave = octave.max(0.0);
        let below = octave.floor();
        let t = (octave - below) as f32;
        let last = self.halves.len();
        let at = |level: usize| {
            let k = 1.0 / (1u64 << level) as f64;
            self.level(level).bilinear(b.x * k, b.y * k)
        };
        let below = below as usize;
        if below >= last {
            return at(last);
        }
        let lo = at(below);
        if t <= 0.0 {
            return lo;
        }
        let hi = at(below + 1);
        std::array::from_fn(|c| lo[c] + (hi[c] - lo[c]) * t)
    }
}

/// The base-2 logarithm of `x`, which is positive and finite: its
/// exponent, and the mantissa's from a cubic fit to `log2` over one octave,
/// within 0.001 of it and meeting it at both ends. That is far finer than
/// blending two copies needs, and the library's `log2` costs a fifth of
/// the time of laying a px.
fn log2(x: f64) -> f64 {
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as f64 - 1023.0;
    // The mantissa less one, 0 to 1.
    let m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000) - 1.0;
    // log2(1 + m) ≈ m·(a + m·(b + m·c)), with a + b + c = 1.
    let (a, b) = (1.422_9, -0.582_1);
    exponent + m * (a + m * (b + m * (1.0 - a - b)))
}

/// A buffer drawn as a [`Plan`] says, to lay: as the rasteriser drew it,
/// or on the float canvas.
pub(crate) enum Buffer<'a> {
    /// 8 bits a channel: premultiplied RGBA, row by row, `width` by
    /// `height` px.
    Bytes(&'a [u8], u16, u16),
    /// Floats.
    Floats(&'a Pixels),
}

/// `buffer`, drawn as a [`Plan`] says, laid onto a `width` by `height`
/// canvas through each of `landings`, each adding `share` of it.
pub(crate) fn lay(
    buffer: Buffer<'_>,
    landings: &[Landing],
    share: f32,
    width: u16,
    height: u16,
) -> Pixels {
    match buffer {
        Buffer::Bytes(rgba, w, h) => lay_chain(
            &Chain::new(rgba.as_chunks::<4>().0, w, h),
            landings,
            share,
            width,
            height,
        ),
        Buffer::Floats(pixels) => lay_chain(
            &Chain::new(pixels.data(), pixels.width(), pixels.height()),
            landings,
            share,
            width,
            height,
        ),
    }
}

/// `pixels` laid on a grid of their own size through each of `maps`, from
/// px of the grid to px of the grid, each adding `share`: a drawing moved
/// projectively where it was drawn, sampled by its footprint from its
/// halved copies, as a plane is laid. A corner pin on pixels already drawn
/// lays them this way ([D89]).
///
/// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
pub(crate) fn warp(pixels: &Pixels, maps: &[Homography], share: f32) -> Pixels {
    let (width, height) = (pixels.width(), pixels.height());
    let drawn = crate::render::drawn_box(pixels);
    let landings = warp_landings(drawn, maps, width, height);
    lay(Buffer::Floats(pixels), &landings, share, width, height)
}

/// Where a `width` by `height` grid lands on itself through each of
/// `maps` ([`warp`]), when what it holds lies within `drawn` (the whole
/// grid when `None`), leaving out maps with no inverse and those it lands
/// nowhere through.
pub(crate) fn warp_landings(
    drawn: Option<Rect>,
    maps: &[Homography],
    width: u16,
    height: u16,
) -> Vec<Landing> {
    let whole = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
    let drawn = drawn.unwrap_or(whole);
    let corners = [
        Point::new(drawn.x0, drawn.y0),
        Point::new(drawn.x1, drawn.y0),
        Point::new(drawn.x1, drawn.y1),
        Point::new(drawn.x0, drawn.y1),
    ];
    maps.iter()
        .filter_map(|map| {
            let to_buffer = map.inverse()?;
            let seen: Option<Vec<Point>> = corners.iter().map(|&c| map.project(c)).collect();
            // A drawing some of whose corners pass the horizon lands
            // anywhere: each px tells for itself.
            let landed = match seen {
                Some(seen) => polygon_box(&seen).inflate(1.0, 1.0).intersect(whole),
                None => whole,
            };
            let px = [
                landed.x0.floor().max(0.0) as usize,
                landed.y0.floor().max(0.0) as usize,
                (landed.x1.ceil().min(f64::from(width))).max(0.0) as usize,
                (landed.y1.ceil().min(f64::from(height))).max(0.0) as usize,
            ];
            (px[0] < px[2] && px[1] < px[3]).then_some(Landing {
                to_buffer,
                landed: px,
                filter: Filter::Box,
            })
        })
        .collect()
}

/// Where a projected layer's buffer lands on a canvas through one of its
/// maps: what [`Accelerator::project`](crate::Accelerator::project) lays it
/// by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landing {
    /// From px of the canvas to px of the buffer.
    pub to_buffer: Homography,
    /// The px of the canvas the buffer lands on, as `[x0, y0, x1, y1)`.
    pub landed: [usize; 4],
    /// How each px reads the buffer over its footprint.
    pub filter: Filter,
}

impl Plan {
    /// Where the buffer lands through each of `maps`, the maps it was
    /// planned for, leaving out those it lands nowhere through.
    pub(crate) fn landing(&self, maps: &[Homography], k: usize) -> Option<Landing> {
        let (Some(landed), Some(back)) = (*self.landed.get(k)?, maps.get(k)?.inverse()) else {
            return None;
        };
        Some(Landing {
            to_buffer: Homography::from(self.local) * back,
            landed,
            filter: self.filter,
        })
    }

    /// Where the buffer lands through each of `maps`, those it lands on
    /// the canvas through.
    pub(crate) fn landings(&self, maps: &[Homography]) -> Vec<Landing> {
        maps.iter()
            .zip(&self.landed)
            .filter_map(|(map, landed)| {
                let (Some(landed), Some(back)) = (landed, map.inverse()) else {
                    return None;
                };
                Some(Landing {
                    to_buffer: Homography::from(self.local) * back,
                    landed: *landed,
                    filter: self.filter,
                })
            })
            .collect()
    }
}

/// [`lay`] from the chain of the buffer.
fn lay_chain<T: Texel>(
    chain: &Chain<'_, T>,
    landings: &[Landing],
    share: f32,
    width: u16,
    height: u16,
) -> Pixels {
    let mut out = Pixels::transparent(width, height);
    for landing in landings {
        lay_one(chain, landing, share, &mut out);
    }
    out
}

/// Adds `share` of the buffer seen through `to_buffer`, from px of the
/// canvas to px of the buffer, to the px of `out` within `landed`.
fn lay_one<T: Texel>(chain: &Chain<'_, T>, landing: &Landing, share: f32, out: &mut Pixels) {
    let [x0, y0, x1, y1] = landing.landed;
    let width = usize::from(out.width());
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    // In tiles, so the px of the buffer a tile reads stay in cache while
    // it is laid: a row of the canvas crosses many rows of a plane seen in
    // perspective. Each band of a tile's height is one task.
    let rows = &mut out.data_mut()[y0 * width..y1 * width];
    par::bands(rows, width, TILE, |band, data| {
        let ty = y0 + band;
        let y1 = (ty + TILE).min(y1);
        for tx in (x0..x1).step_by(TILE) {
            lay_tile(
                chain,
                landing,
                [tx, ty, (tx + TILE).min(x1), y1],
                share,
                width,
                ty,
                data,
            );
        }
    });
}

/// The side of the tiles a plane is laid in, in px of the canvas.
const TILE: usize = 32;

/// [`lay_one`] over the px `[x0, y0, x1, y1)` of a canvas `width` px
/// wide, whose rows from `first` on are `data`.
#[allow(clippy::too_many_arguments)]
fn lay_tile<T: Texel>(
    chain: &Chain<'_, T>,
    landing: &Landing,
    [x0, y0, x1, y1]: [usize; 4],
    share: f32,
    width: usize,
    first: usize,
    data: &mut [Pixel],
) {
    let [g0, g1, g2] = landing.to_buffer.rows();
    let (bw, bh) = (chain.base.width as f64, chain.base.height as f64);
    for y in y0..y1 {
        let fy = y as f64 + 0.5;
        let fx = x0 as f64 + 0.5;
        // Stepped along the row: each px adds the matrix's first column.
        let mut q = [
            g0[0] * fx + g0[1] * fy + g0[2],
            g1[0] * fx + g1[1] * fy + g1[2],
            g2[0] * fx + g2[1] * fy + g2[2],
        ];
        for x in x0..x1 {
            let [qx, qy, w] = q;
            q = [q[0] + g0[0], q[1] + g1[0], q[2] + g2[0]];
            // The ray meets the plane behind the camera, or at infinity.
            if w <= f64::MIN_POSITIVE {
                continue;
            }
            let inverse = 1.0 / w;
            let b = Point::new(qx * inverse, qy * inverse);
            // The footprint of the px on the buffer, from the Jacobian of
            // the map back.
            let foot = Footprint::new([
                (g0[0] - b.x * g2[0]) * inverse,
                (g0[1] - b.x * g2[1]) * inverse,
                (g1[0] - b.y * g2[0]) * inverse,
                (g1[1] - b.y * g2[1]) * inverse,
            ]);
            let inside = b.x >= 0.0 && b.y >= 0.0 && b.x <= bw && b.y <= bh;
            if !inside {
                let reach = foot.long() + 1.0;
                if !(b.x > -reach && b.y > -reach && b.x < bw + reach && b.y < bh + reach) {
                    continue;
                }
            }
            let pixel = match landing.filter {
                Filter::Footprint => foot.sample(chain, b),
                Filter::Box => foot.boxed(chain, b),
            };
            let total = &mut data[(y - first) * width + x];
            for c in 0..4 {
                total[c] += pixel[c] * share;
            }
        }
    }
}

/// The footprint of a px of the canvas on the buffer: the ellipse the
/// Jacobian `[a, b, c, d]` (rows) of the map back makes of the px, whose
/// axes are the square roots of the eigenvalues of `J·Jᵀ`.
struct Footprint {
    jacobian: [f64; 4],
    /// The squared length of its long axis, in buffer px.
    long2: f64,
    /// The squared length of its short axis.
    short2: f64,
}

impl Footprint {
    fn new(jacobian: [f64; 4]) -> Footprint {
        let [a, b, c, d] = jacobian;
        let (p, q, r) = (a * a + b * b, a * c + b * d, c * c + d * d);
        let half = (p + r) / 2.0;
        let root = (((p - r) / 2.0).powi(2) + q * q).sqrt();
        Footprint {
            jacobian,
            long2: half + root,
            short2: (half - root).max(0.0),
        }
    }

    /// The length of its long axis.
    fn long(&self) -> f64 {
        self.long2.sqrt()
    }

    /// The colour over it at buffer point `b`: probes spaced along its
    /// long axis, as many as it is longer than wide (rounded, up to
    /// [`MAX_ANISOTROPY`]), each read trilinearly over the width it
    /// covers. One no wider than a buffer px reads the buffer alone.
    fn sample<T: Texel>(&self, chain: &Chain<'_, T>, b: Point) -> Pixel {
        if self.long2 <= 1.0 {
            return chain.base.bilinear(b.x, b.y);
        }
        // Fewer than 1.5 times as long as wide: one probe, so without
        // a square root.
        let probes = match self.long2 < 2.25 * self.short2 {
            true => 1,
            false => (self.long2 / self.short2.max(f64::MIN_POSITIVE))
                .sqrt()
                .round()
                .min(MAX_ANISOTROPY as f64) as usize,
        };
        let n = probes as f64;
        // log2 of the larger of a probe's share of the long axis and the
        // short axis, from their squares.
        let octave = log2((self.long2 / (n * n)).max(self.short2)) / 2.0;
        if probes == 1 {
            return chain.trilinear(b, octave);
        }
        let long = self.long();
        let axis = long_axis(self.jacobian, self.long2);
        let step = long / n;
        let mut sum = [0.0f32; 4];
        for k in 0..probes {
            let t = (k as f64 + 0.5 - n / 2.0) * step;
            let p = chain.trilinear(b + axis * t, octave);
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        sum.map(|c| c / probes as f32)
    }
}

impl Footprint {
    /// The mean colour over the parallelogram the px's square covers at
    /// buffer point `b` ([`Filter::Box`]): the columns of the Jacobian are
    /// where the px's steps right and down go on the buffer, and a grid of
    /// probes spaced at most a px of the copy they read covers it. The
    /// copy's px are at most half the footprint's short side, so the
    /// bilinear read of each probe blurs less than the footprint is wide.
    fn boxed<T: Texel>(&self, chain: &Chain<'_, T>, b: Point) -> Pixel {
        use vello_cpu::kurbo::Vec2;
        let [a, bb, c, d] = self.jacobian;
        let (right, down) = (Vec2::new(a, c), Vec2::new(bb, d));
        let (lx, ly) = (right.hypot(), down.hypot());
        let level = box_level(self.short2.sqrt(), lx.max(ly)).min(chain.halves.len());
        let px = (1u64 << level) as f64;
        let probes = |length: f64| {
            (length / px - BOX_SLACK)
                .ceil()
                .clamp(1.0, MAX_BOX_PROBES + 1.0) as usize
        };
        let (nx, ny) = (probes(lx), probes(ly));
        let texture = chain.level(level);
        let k = 1.0 / px;
        let mut sum = [0.0f32; 4];
        for i in 0..nx {
            let u = (i as f64 + 0.5) / nx as f64 - 0.5;
            for j in 0..ny {
                let v = (j as f64 + 0.5) / ny as f64 - 0.5;
                let p = b + right * u + down * v;
                let read = texture.bilinear(p.x * k, p.y * k);
                for c in 0..4 {
                    sum[c] += read[c];
                }
            }
        }
        let n = (nx * ny) as f32;
        sum.map(|c| c / n)
    }
}

/// The copy [`Filter::Box`] reads for a footprint whose short side is
/// `short` buffer px and longest column `long`: the coarsest whose px are
/// at most half `short`, and at least `long` over [`MAX_BOX_PROBES`] so the
/// probes stay within it a side, each give or take [`BOX_SLACK`]. Whole
/// powers of two are worked out from the floats' exponents, and the slack
/// keeps the footprints that are whole powers away from where the choice
/// turns, so the GPU makes the same choice.
pub(crate) fn box_level(short: f64, long: f64) -> usize {
    let finest = floor_log2(short / 2.0 * (1.0 + BOX_SLACK));
    let fewest = ceil_log2(long / MAX_BOX_PROBES / (1.0 + BOX_SLACK));
    finest.max(fewest)
}

/// `floor(log2(x))` for `x` of at least 1, else 0, from the exponent.
fn floor_log2(x: f64) -> usize {
    match x >= 1.0 && x.is_finite() {
        true => (((x.to_bits() >> 52) & 0x7ff) - 1023) as usize,
        false => 0,
    }
}

/// `ceil(log2(x))` for `x` above 1, else 0.
fn ceil_log2(x: f64) -> usize {
    let below = floor_log2(x);
    match x > (1u64 << below) as f64 {
        true => below + 1,
        false => below,
    }
}

/// The unit direction, on the buffer, along which a px's footprint is
/// longest: the eigenvector of `J·Jᵀ` for `long2`, its long axis squared.
fn long_axis([a, b, c, d]: [f64; 4], long2: f64) -> vello_cpu::kurbo::Vec2 {
    use vello_cpu::kurbo::Vec2;
    let (p, q, r) = (a * a + b * b, a * c + b * d, c * c + d * d);
    let l = long2;
    let one = Vec2::new(q, l - p);
    let other = Vec2::new(l - r, q);
    let v = match one.hypot2() >= other.hypot2() {
        true => one,
        false => other,
    };
    match v.hypot() > 0.0 {
        true => v / v.hypot(),
        false if p >= r => Vec2::new(1.0, 0.0),
        false => Vec2::new(0.0, 1.0),
    }
}

#[cfg(test)]
#[path = "../tests/unit/projected.rs"]
mod tests;
