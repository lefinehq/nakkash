//! A text layer as glyph runs: each run in its font, with its fill and
//! stroke in its paint order, and under animators each glyph with its own
//! transform, opacity, colours and stroke width.
//!
//! # Paint order and opacity
//!
//! `fill-over` strokes first and fills on top, so the stroke shows only
//! outside the glyph; `stroke-over` fills first. A glyph that fades fades as
//! one shape: when it draws both a fill and a stroke, they are drawn into a
//! buffer of their own that takes the opacity, so the stroke does not show
//! through the fill. A glyph with one paint folds its opacity into that
//! paint's colour, which draws the same pixels without the buffer.
//!
//! Across characters, `paint-across` either keeps each character's own
//! order, so a later character covers an earlier one's stroke and fill, or
//! draws one paint of every glyph before the other paint of any: every
//! stroke, then every fill (`fills-over`), or the reverse. Then each glyph
//! folds its opacity into each paint, as a glyph with one paint does.
//!
//! Glyphs next to each other in a run whose states are equal, such as the
//! glyphs of a line that an animator moves by line, are drawn as one run.
//!
//! # Stroke
//!
//! A stroke follows the glyph's outline as it is drawn, after the vertical
//! stretch and the faux italic slant, so it is as wide across a stem as
//! along a bar. Its corners are mitred up to [`STROKE_MITER_LIMIT`] and
//! bevelled past it (D326), unless `stroke-join` says otherwise.
//!
//! # Depth
//!
//! On a 3D layer, a glyph an animator moves in depth (per-character 3D) is
//! a plane of its own, parallel to the layer's. It is drawn into the
//! layer's own coordinates where the camera sees it through the layer's
//! plane ([`View::in_depth`]): scaled about the point of the plane in line
//! with the camera, larger as it comes nearer. The layer's masks and
//! effects then apply to it as to any glyph, and the layer is laid through
//! the camera as before. A glyph the layer's plane cannot show, at or
//! beyond the camera, is not drawn.
//!
//! # Faux bold and faux italic
//!
//! The scene format describes both as drawing effects on a face that lacks
//! the weight or the slant. Layout gives faux bold room
//! ([`FAUX_BOLD_TRACKING`](nakkash_text::FAUX_BOLD_TRACKING) after each
//! character, measured against stored layouts); the renderer draws both:
//!
//! - **Faux bold** strokes every glyph in its own fill colour, centred on the
//!   outline and with mitred corners, so the glyph grows by half the stroke
//!   width on every side. The width is a fraction of the size that shrinks as
//!   type grows, as Skia's synthetic bold does: 1/24 of the size up to 9 px,
//!   1/32 from 36 px, linear between ([`bold_width`]). A stroke on the text
//!   widens by the same amount, so it stays the same width outside the
//!   thickened glyph. When the fill is translucent, the fill and the
//!   thickening stroke are drawn into one buffer at full strength that
//!   takes the colour's alpha, so their overlap is not painted twice.
//! - **Faux italic** slants every glyph about its own origin on the baseline
//!   by the style's angle, 10.5° unless the scene gives one (D196, D327):
//!   tops lean right, the baseline stays put. The slant comes before the
//!   horizontal and vertical scales, which change the angle seen.

use nakkash_format::text::{
    CharacterStyle, Dashes, GradientOf, PaintAcross, PaintOrder, StrokeCap, StrokeJoin,
    StrokeSpace, TextGradient,
};
use nakkash_raster::kurbo::{Affine, Point, Rect, Shape, Vec2};
use nakkash_raster::{
    Cap, Color, DrawStyle, Effect, FillRule, Glyph, GlyphDraw, Gradient, GradientShape, Join,
    Layer, Node, Paint, ParamValue, PathDraw, Stop, StrokeStyle, WidthSpace,
};
use nakkash_scene::space::View;
use nakkash_scene::{GlyphState, TextNode};
use nakkash_text::GlyphRun;

use super::{color, moved, opaque_enough};

/// How far a corner of a text stroke reaches, in stroke widths, before it is
/// cut off: corners sharper than about 49° are bevelled. Measured on the
/// corpus references (D326), which keep corners up to 2.29 and cut those
/// from 2.53.
pub(crate) const STROKE_MITER_LIMIT: f64 = 2.4;

/// How far the outline of a box may be from its rounded corners, in px.
const ROUNDED: f64 = 1e-3;

/// The width of the stroke that thickens glyphs of `size` px for faux bold:
/// 1/24 of the size at 9 px and below, 1/32 at 36 px and above, and linear
/// in between, so small type thickens relatively more.
pub(crate) fn bold_width(size: f64) -> f64 {
    const SMALL: (f64, f64) = (9.0, 1.0 / 24.0);
    const LARGE: (f64, f64) = (36.0, 1.0 / 32.0);
    let t = ((size - SMALL.0) / (LARGE.0 - SMALL.0)).clamp(0.0, 1.0);
    size * (SMALL.1 + t * (LARGE.1 - SMALL.1))
}

/// How each glyph of `run` in `style` is drawn about its origin: slanted for
/// faux italic, then grown by its font's outline scale
/// ([`GlyphRun::outline_scale`], D325) and stretched up by the run's stretch,
/// its vertical scale over its horizontal one (the layout has already set it
/// at its horizontally scaled size); `None` when nothing changes it.
fn glyph_shape(run: &GlyphRun, style: &CharacterStyle) -> Option<Affine> {
    shape_of(run.outline_scale(), run.stretch, style.faux_italic)
}

/// [`glyph_shape`] for a font slanted by `slant` degrees, drawn `grown` times
/// its design and stretched up by `stretch`.
fn shape_of(grown: f64, stretch: f64, slant: f64) -> Option<Affine> {
    let up = grown * stretch;
    let stretch = (grown != 1.0 || up != 1.0).then(|| Affine::scale_non_uniform(grown, up));
    // Kurbo's skew moves x by `skew_x * y`; y grows downwards, so a negative
    // factor leans the glyphs' tops to the right.
    let slant = (slant != 0.0).then(|| Affine::skew(-slant.to_radians().tan(), 0.0));
    match (slant, stretch) {
        (Some(slant), Some(stretch)) => Some(stretch * slant),
        (one, other) => one.or(other),
    }
}

/// Every glyph run of `text`, back to front. `glyphs` holds one state per
/// glyph in the layout's run order, or none when no animator moves them.
/// `space` is the view and the matrix of a 3D layer, which place the glyphs
/// moved in depth; `None` on a flat layer, which has no depth. The letters
/// of a `solid` are its outline even where they show no paint.
pub(super) fn draws(
    text: &TextNode,
    glyphs: &[GlyphState],
    space: Option<(&View, glam::DMat4)>,
    solid: bool,
) -> Vec<Node> {
    let placed;
    let glyphs = match space {
        Some(space)
            if glyphs
                .iter()
                .any(|g| g.depth != 0.0 || g.rotate_x != 0.0 || g.rotate_y != 0.0) =>
        {
            placed = in_depth(glyphs, space);
            &placed
        }
        None if glyphs
            .iter()
            .any(|g| g.rotate_x != 0.0 || g.rotate_y != 0.0) =>
        {
            placed = glyphs
                .iter()
                .map(|glyph| {
                    if glyph.rotate_x == 0.0 && glyph.rotate_y == 0.0 {
                        glyph.clone()
                    } else {
                        let map = View::flat_glyph_3d(glyph.pivot, glyph.rotate_x, glyph.rotate_y);
                        GlyphState {
                            transform: map * glyph.transform,
                            rotate_x: 0.0,
                            rotate_y: 0.0,
                            pivot: nakkash_raster::kurbo::Point::ZERO,
                            ..glyph.clone()
                        }
                    }
                })
                .collect();
            &placed
        }
        _ => glyphs,
    };
    let mut out = boxes(text);
    let pass = |only: Option<Paints>| pass(text, glyphs, only, solid);
    out.extend(match text.content.whole.paint_across {
        PaintAcross::Each => pass(None),
        PaintAcross::FillsOver => [pass(Some(Paints::Stroke)), pass(Some(Paints::Fill))].concat(),
        PaintAcross::StrokesOver => [pass(Some(Paints::Fill)), pass(Some(Paints::Stroke))].concat(),
    });
    out
}

/// The boxes behind the words of `text`, each filled and then edged. An
/// animator moves the letters and leaves them.
fn boxes(text: &TextNode) -> Vec<Node> {
    let Some(boxed) = &text.content.whole.boxed else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let graded = text.content.whole.gradient.as_ref();
    let graded = graded.filter(|gradient| gradient.of == GradientOf::Box);
    let graded = graded.map(|gradient| (gradient, text.around(gradient.around, gradient.pad)));
    for part in text.boxes() {
        let round = boxed.round.min(part.width() / 2.0).min(part.height() / 2.0);
        let path = match round > 0.0 {
            true => part.to_rounded_rect(round).to_path(ROUNDED),
            false => part.to_path(ROUNDED),
        };
        let path = nakkash_scene::turned_box(boxed, part) * path;
        let mut draw = |paint: Paint, style: DrawStyle| {
            out.push(Node::Path(PathDraw {
                path: path.clone(),
                paint,
                style,
            }));
        };
        let fill = match &graded {
            Some((gradient, parts)) => {
                over(gradient, parts, part.center(), 0.0).map(|g| Paint::Gradient(Box::new(g)))
            }
            None => opaque_enough(boxed.fill).then(|| Paint::Solid(color(boxed.fill))),
        };
        if let Some(fill) = fill {
            draw(fill, DrawStyle::Fill(FillRule::NonZero));
        }
        if boxed.stroke_width > 0.0 && opaque_enough(boxed.stroke) {
            let edge = StrokeStyle {
                cap: cap(&boxed.dashes),
                dashes: dashed(&boxed.dashes),
                ..StrokeStyle::new(boxed.stroke_width)
            };
            draw(Paint::Solid(color(boxed.stroke)), DrawStyle::Stroke(edge));
        }
    }
    out
}

/// `glyphs` with each one moved in depth placed in its 3D layer's own
/// coordinates where the camera of `view` sees it ([`View::in_depth`]),
/// and hidden where the layer's plane cannot show it. Glyphs at one depth
/// share one map, so a line or a word moved alike still draws as one run.
fn in_depth(glyphs: &[GlyphState], (view, world): (&View, glam::DMat4)) -> Vec<GlyphState> {
    let mut last: Option<(f64, Option<Affine>)> = None;
    glyphs
        .iter()
        .map(|glyph| {
            if glyph.depth == 0.0 && glyph.rotate_x == 0.0 && glyph.rotate_y == 0.0 {
                return glyph.clone();
            }
            let map = if glyph.rotate_x == 0.0 && glyph.rotate_y == 0.0 {
                let map = match last {
                    Some((depth, map)) if depth == glyph.depth => map,
                    _ => view.in_depth(world, glyph.depth),
                };
                last = Some((glyph.depth, map));
                map
            } else {
                view.in_glyph_3d(
                    world,
                    glyph.depth,
                    glyph.pivot,
                    glyph.rotate_x,
                    glyph.rotate_y,
                )
            };
            match map {
                Some(map) => GlyphState {
                    transform: map * glyph.transform,
                    rotate_x: 0.0,
                    rotate_y: 0.0,
                    pivot: nakkash_raster::kurbo::Point::ZERO,
                    ..glyph.clone()
                },
                None => GlyphState {
                    opacity: 0.0,
                    ..glyph.clone()
                },
            }
        })
        .collect()
}

/// One of a glyph's two paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Paints {
    /// The fill, with faux bold's thickening.
    Fill,
    /// The stroke.
    Stroke,
}

/// Every glyph run of `text` with only the paint `only`, or both in each
/// glyph's own order.
fn pass(text: &TextNode, glyphs: &[GlyphState], only: Option<Paints>, solid: bool) -> Vec<Node> {
    debug_assert!(
        glyphs.is_empty()
            || glyphs.len()
                == text
                    .layout
                    .runs
                    .iter()
                    .map(|r| r.glyphs.len())
                    .sum::<usize>()
    );
    // What a gradient paints of the letters, and the parts it is laid over.
    let graded = text.content.whole.gradient.as_ref().and_then(|gradient| {
        let paint = match gradient.of {
            GradientOf::Fill => Paints::Fill,
            GradientOf::Stroke => Paints::Stroke,
            GradientOf::Box => return None,
        };
        Some((gradient, paint, text.around(gradient.around, gradient.pad)))
    });
    let mut out = Vec::new();
    let mut first = 0;
    for (r, run) in text.layout.runs.iter().enumerate() {
        let style = text.style_of(r);
        let mut face = Face::new(run, style, only);
        face.solid = solid;
        if let Some((gradient, paint, parts)) = &graded {
            // Each glyph has the gradient of its own part.
            let resting = rest(style);
            let states = glyphs.get(first..first + run.glyphs.len());
            first += run.glyphs.len();
            let baseline = text.layout.lines[run.line].baseline;
            for (i, laid) in run.glyphs.iter().enumerate() {
                let state = states.map_or(&resting, |states| &states[i]);
                let middle = Point::new(laid.x + laid.advance / 2.0, baseline);
                let over = over(gradient, parts, middle, style.baseline);
                face.over = over.map(|gradient| (*paint, gradient));
                let id = state.glyph.unwrap_or(laid.id);
                let glyph = nakkash_text::Glyph { id, ..laid.clone() };
                face.draw(&[glyph], state, &mut out);
            }
            continue;
        }
        if glyphs.is_empty() {
            face.draw(&run.glyphs, &rest(style), &mut out);
            continue;
        }
        let states = &glyphs[first..first + run.glyphs.len()];
        first += run.glyphs.len();
        let mut at = 0;
        for same in states.chunk_by(|a, b| a == b) {
            let laid = &run.glyphs[at..at + same.len()];
            at += same.len();
            match same[0].glyph {
                // A changed character draws its own glyph where the laid
                // out one was; its state places it in the room.
                Some(id) => {
                    let swapped: Vec<nakkash_text::Glyph> = laid
                        .iter()
                        .map(|g| nakkash_text::Glyph { id, ..g.clone() })
                        .collect();
                    face.draw(&swapped, &same[0], &mut out);
                }
                None => face.draw(laid, &same[0], &mut out),
            }
        }
    }
    out
}

/// The Gaussian blurs of a glyph blurred `[x, y]` across and down, in the
/// text layer's coordinates, each the `blurriness` of the `gaussian-blur`
/// effect: none, one both ways when the two agree, else one each way. A
/// negative amount blurs nothing.
fn blurs([x, y]: [f64; 2]) -> Vec<Effect> {
    let (x, y) = (x.max(0.0), y.max(0.0));
    let blur = |amount: f64, way: u8| {
        Effect::new(
            "gaussian-blur",
            &[
                ("blurriness", ParamValue::Number(amount as f32)),
                ("dimensions", ParamValue::Choice(way)),
            ],
        )
        .expect("the gaussian blur takes a blurriness and a way")
    };
    match (x > 0.0, y > 0.0) {
        (true, true) if x == y => vec![blur(x, 0)],
        (across, down) => [(across, x, 1), (down, y, 2)]
            .into_iter()
            .filter(|(on, ..)| *on)
            .map(|(_, amount, way)| blur(amount, way))
            .collect(),
    }
}

/// How `dashes` break a line, where they do.
fn dashed(dashes: &Dashes) -> Option<nakkash_raster::Dashes> {
    (!dashes.lengths.is_empty()).then(|| nakkash_raster::Dashes {
        offset: 0.0,
        pattern: dashes.lengths.clone(),
    })
}

/// The shape of the ends of `dashes`.
fn cap(dashes: &Dashes) -> Cap {
    match dashes.cap {
        StrokeCap::Butt => Cap::Butt,
        StrokeCap::Round => Cap::Round,
        StrokeCap::Square => Cap::Square,
    }
}

/// `gradient` over the part of `parts` that holds the point `at`, for
/// letters that stand `raised` px above their line.
fn over(gradient: &TextGradient, parts: &[Rect], at: Point, raised: f64) -> Option<Gradient> {
    let part = parts.iter().find(|part| part.contains(at))?;
    let (sin, cos) = gradient.angle.to_radians().sin_cos();
    // How much of it one px across and one px down is, in the part's box
    // drawn as a square.
    let long = gradient.scale.max(1e-6);
    let (across, down) = (cos / part.width() / long, sin / part.height() / long);
    let half = 0.5 / (across * across + down * down);
    let half = Vec2::new(across * half, down * half);
    let middle = part.center() - Vec2::new(0.0, raised);
    let stops = gradient.stops.iter().map(|(offset, rgba)| Stop {
        offset: *offset as f32,
        color: color(*rgba),
    });
    Some(Gradient {
        shape: GradientShape::Linear {
            start: middle - half,
            end: middle + half,
        },
        stops: stops.collect(),
        transform: Affine::IDENTITY,
        straight: false,
        past: nakkash_raster::PastEnds::Hold,
    })
}

/// A glyph's state where no animator moves it: as its run's style sets it.
fn rest(style: &CharacterStyle) -> GlyphState {
    GlyphState {
        transform: Affine::IDENTITY,
        tracked: 0.0,
        opacity: 1.0,
        fill: style.fill,
        stroke: style.stroke,
        stroke_width: style.stroke_width,
        blur: [0.0, 0.0],
        depth: 0.0,
        rotate_x: 0.0,
        rotate_y: 0.0,
        pivot: nakkash_raster::kurbo::Point::ZERO,
        glyph: None,
    }
}

/// What every glyph of one run shares: its font and how its style draws.
struct Face<'a> {
    run: &'a GlyphRun,
    order: PaintOrder,
    /// The corners of its stroke.
    join: Join,
    /// What its width is measured in.
    space: WidthSpace,
    /// How its stroke is broken, and the ends of what is left.
    dashes: Option<nakkash_raster::Dashes>,
    cap: Cap,
    /// The faux bold stroke's width, zero without faux bold.
    bold: f64,
    /// How each glyph is drawn about its origin: stretched up by its run's
    /// vertical scale, then slanted for faux italic; `None` when neither.
    shape: Option<Affine>,
    /// The one paint it draws, or both.
    only: Option<Paints>,
    /// The gradient that takes the place of one of its paints.
    over: Option<(Paints, Gradient)>,
    /// They are the outline of a solid.
    solid: bool,
}

/// One paint of a glyph, and the drawing operations it is made of.
struct Ink {
    paint: Paints,
    color: [f64; 4],
    styles: Vec<DrawStyle>,
}

impl<'a> Face<'a> {
    fn new(run: &'a GlyphRun, style: &CharacterStyle, only: Option<Paints>) -> Face<'a> {
        Face {
            run,
            only,
            over: None,
            solid: false,
            order: style.paint,
            join: match style.stroke_join {
                StrokeJoin::Miter => Join::Miter,
                StrokeJoin::Round => Join::Round,
                StrokeJoin::Bevel => Join::Bevel,
            },
            space: match style.stroke_space {
                StrokeSpace::Layer => WidthSpace::Layer,
                StrokeSpace::Screen => WidthSpace::Screen,
                StrokeSpace::Canvas => WidthSpace::Canvas,
            },
            dashes: dashed(&style.dashes),
            cap: cap(&style.dashes),
            bold: match style.faux_bold {
                true => bold_width(run.size),
                false => 0.0,
            },
            shape: glyph_shape(run, style),
        }
    }

    /// Draws `glyphs`, which share `state`, into `out`: blurred in a
    /// buffer of their own when the state blurs them.
    fn draw(&self, glyphs: &[nakkash_text::Glyph], state: &GlyphState, out: &mut Vec<Node>) {
        if state.opacity <= 0.0 || glyphs.is_empty() {
            return;
        }
        let effects = blurs(state.blur);
        if !effects.is_empty() {
            let mut drawn = Vec::new();
            self.draw_sharp(glyphs, state, &mut drawn);
            out.push(Node::Layer(Layer {
                effects,
                ..Layer::new(drawn)
            }));
            return;
        }
        self.draw_sharp(glyphs, state, out);
    }

    /// Draws `glyphs`, which share `state`, into `out`, unblurred.
    fn draw_sharp(&self, glyphs: &[nakkash_text::Glyph], state: &GlyphState, out: &mut Vec<Node>) {
        let [a, b, c, d, _, _] = state.transform.as_coeffs();
        if self.space == WidthSpace::Canvas && [a, b, c, d] != [1.0, 0.0, 0.0, 1.0] {
            // The line goes round each letter as it stands.
            let (face, glyphs) = self.standing(glyphs, state.transform);
            let stands = GlyphState {
                transform: Affine::IDENTITY,
                ..state.clone()
            };
            return face.draw_sharp(&glyphs, &stands, out);
        }
        let inks = self.inks(state);
        match inks.len() {
            0 => {}
            1 => out.extend(moved(
                state.transform,
                self.ink(&inks[0], glyphs, state.opacity),
            )),
            _ if state.opacity >= 1.0 => {
                let nodes = inks.iter().flat_map(|ink| self.ink(ink, glyphs, 1.0));
                out.extend(moved(state.transform, nodes.collect()));
            }
            // Fill and stroke overlap: each glyph fades as one shape, in a
            // buffer of its own, so neither shows through the other.
            _ => out.extend(glyphs.iter().map(|glyph| {
                let one = std::slice::from_ref(glyph);
                Node::Layer(Layer {
                    transform: state.transform,
                    opacity: state.opacity as f32,
                    ..Layer::new(
                        inks.iter()
                            .flat_map(|ink| self.ink(ink, one, 1.0))
                            .collect(),
                    )
                })
            })),
        }
    }

    /// The face whose glyphs are shaped as `by` leaves `glyphs`, and where
    /// each then is.
    fn standing(
        &self,
        glyphs: &[nakkash_text::Glyph],
        by: Affine,
    ) -> (Face<'a>, Vec<nakkash_text::Glyph>) {
        let [a, b, c, d, _, _] = by.as_coeffs();
        let shaped = Affine::new([a, b, c, d, 0.0, 0.0]);
        let over = self.over.clone().map(|(paint, mut gradient)| {
            gradient.transform = by * gradient.transform;
            (paint, gradient)
        });
        let face = Face {
            shape: Some(shaped * self.shape.unwrap_or(Affine::IDENTITY)),
            over,
            dashes: self.dashes.clone(),
            ..*self
        };
        let glyphs = glyphs.iter().map(|glyph| {
            let at = by * Point::new(glyph.x, glyph.y);
            nakkash_text::Glyph {
                x: at.x,
                y: at.y,
                ..glyph.clone()
            }
        });
        (face, glyphs.collect())
    }

    /// The paints `state` draws, bottom first; a clear paint is left out,
    /// but for the fill of a solid that has no other.
    fn inks(&self, state: &GlyphState) -> Vec<Ink> {
        let mut fill = vec![DrawStyle::Fill(FillRule::NonZero)];
        if self.bold > 0.0 {
            fill.push(DrawStyle::Stroke(StrokeStyle::new(self.bold)));
        }
        let bare = self.solid && !(opaque_enough(state.stroke) && state.stroke_width > 0.0);
        let fill = (opaque_enough(state.fill) || bare).then_some(Ink {
            paint: Paints::Fill,
            color: state.fill,
            styles: fill,
        });
        let stroke = (opaque_enough(state.stroke) && state.stroke_width > 0.0).then(|| Ink {
            paint: Paints::Stroke,
            color: state.stroke,
            styles: vec![DrawStyle::Stroke(StrokeStyle {
                join: self.join,
                cap: self.cap,
                dashes: self.dashes.clone(),
                miter_limit: STROKE_MITER_LIMIT,
                space: self.space,
                ..StrokeStyle::new(state.stroke_width + self.bold)
            })],
        });
        let (bottom, top) = match self.order {
            PaintOrder::FillOver => (stroke, fill),
            PaintOrder::StrokeOver => (fill, stroke),
        };
        bottom
            .into_iter()
            .chain(top)
            .filter(|ink| self.only.is_none_or(|only| ink.paint == only))
            .collect()
    }

    /// The leaves of one paint over `glyphs`, at `opacity`.
    fn ink(&self, ink: &Ink, glyphs: &[nakkash_text::Glyph], opacity: f64) -> Vec<Node> {
        let rgba = color(ink.color).with_opacity(opacity as f32);
        let paint = match &self.over {
            Some((of, gradient)) if *of == ink.paint => Paint::Gradient(Box::new(gradient.clone())),
            _ => Paint::Solid(Color { a: 1.0, ..rgba }),
        };
        if ink.styles.len() == 1 || rgba.a >= 1.0 {
            return ink
                .styles
                .iter()
                .map(|style| self.leaf(glyphs, paint.with_opacity(rgba.a), style.clone()))
                .collect();
        }
        // The fill and its faux bold stroke overlap along the outline; drawn
        // at full strength into one buffer, the union takes the alpha once.
        vec![Node::Layer(Layer {
            opacity: rgba.a,
            ..Layer::new(
                ink.styles
                    .iter()
                    .map(|style| self.leaf(glyphs, paint.clone(), style.clone()))
                    .collect(),
            )
        })]
    }

    fn leaf(&self, glyphs: &[nakkash_text::Glyph], paint: Paint, style: DrawStyle) -> Node {
        Node::Glyphs(GlyphDraw {
            font: self.run.font.clone(),
            size: self.run.size as f32,
            glyphs: glyphs
                .iter()
                .map(|g| Glyph {
                    id: g.id,
                    x: g.x as f32,
                    y: g.y as f32,
                })
                .collect(),
            glyph_transform: self.shape,
            coords: self.run.coords.clone(),
            paint,
            style,
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/render/text.rs"]
mod tests;
