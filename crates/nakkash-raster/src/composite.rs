//! Compositing inside an effect: how an effect's result, such as a glow's
//! light, a generator's colours or a solid, combines with the layer's own
//! pixels, one pixel at a time. The ways it may combine are one table,
//! [`OPERATIONS`], that effects pick from by name. The solid composite,
//! which does nothing but composite, is here too.
//!
//! Both sides are premultiplied [`Pixel`]s. A blend mode lays the result
//! over exactly as the float canvas lays a layer by that mode
//! ([`crate::BLEND_MODES`]): the straight colours blended, then laid over
//! the way the compositing specification of the web does it, so where only
//! one side covers a pixel that side shows, and where both do the blend of
//! the two; `add` is the plain sum of both premultiplied pixels, and the
//! stencils and silhouettes keep or cut what is under the result by its
//! alpha or luma, as the layer modes of those names do. The other
//! operations do not blend colours: they keep one side or add alphas.
//!
//! Effects run on pixels they already hold, on a canvas of their own
//! ([D49]); this is how what they make meets those pixels.
//!
//! [D49]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D049-effects-that-read-pixels-run-on-a-canvas-of-their-own.md

use nakkash_format::{Diagnostic, Result};

use vello_cpu::kurbo::{Affine, Point, Rect};

use crate::blend::BlendMode;
use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::{Pixel, Pixels};

/// How an effect's result (`over`) combines with the pixels under it
/// (`under`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// The result alone: what was under it is gone.
    Replace,
    /// The colours blended by a blend mode, then laid over.
    Blend(BlendMode),
    /// The result shows, opaque, at a share of the pixels as large as its
    /// alpha, scattered by a fixed pattern; what is under it shows at the
    /// others.
    Dissolve,
    /// The result's premultiplied colours laid over as they are, without
    /// holding them to its alpha first, so light past its alpha adds.
    PremultipliedOver,
    /// The alphas add, so two edges that cover a pixel between them close
    /// it; the result covers what it can and what is under it fills the
    /// rest.
    AlphaAdd,
}

/// One operation and the name scenes give it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationSpec {
    /// The name.
    pub name: &'static str,
    /// The operation.
    pub operation: Operation,
}

const fn op(name: &'static str, operation: Operation) -> OperationSpec {
    OperationSpec { name, operation }
}

const fn blend(name: &'static str, mode: BlendMode) -> OperationSpec {
    op(name, Operation::Blend(mode))
}

/// Every operation by name. A blend mode keeps the name of its layer blend
/// mode. The first row of an operation gives its name.
pub const OPERATIONS: &[OperationSpec] = &[
    op("replace", Operation::Replace),
    blend("normal", BlendMode::Normal),
    // The name generators gave the normal mode before they had others.
    blend("over", BlendMode::Normal),
    blend("add", BlendMode::Add),
    blend("multiply", BlendMode::Multiply),
    blend("screen", BlendMode::Screen),
    blend("overlay", BlendMode::Overlay),
    blend("soft-light", BlendMode::SoftLight),
    blend("hard-light", BlendMode::HardLight),
    blend("color-dodge", BlendMode::ColorDodge),
    blend("color-burn", BlendMode::ColorBurn),
    blend("darken", BlendMode::Darken),
    blend("lighten", BlendMode::Lighten),
    blend("difference", BlendMode::Difference),
    blend("exclusion", BlendMode::Exclusion),
    blend("hue", BlendMode::Hue),
    blend("saturation", BlendMode::Saturation),
    blend("color", BlendMode::Color),
    blend("luminosity", BlendMode::Luminosity),
    op("dissolve", Operation::Dissolve),
    blend("linear-light", BlendMode::LinearLight),
    blend("subtract", BlendMode::Subtract),
    // The stencils and silhouettes keep what is under the result by its
    // alpha or its luma, or cut it out by them, as the layer modes do.
    blend("stencil-alpha", BlendMode::StencilAlpha),
    blend("stencil-luma", BlendMode::StencilLuma),
    blend("silhouette-alpha", BlendMode::SilhouetteAlpha),
    blend("silhouette-luma", BlendMode::SilhouetteLuma),
    op("premultiplied-over", Operation::PremultipliedOver),
    op("alpha-add", Operation::AlphaAdd),
];

impl Operation {
    /// The operation called `name` in [`OPERATIONS`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing every name.
    pub fn named(name: &str) -> Result<Operation> {
        OPERATIONS
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.operation)
            .ok_or_else(|| {
                Diagnostic::unknown("operation", name, OPERATIONS.iter().map(|s| s.name))
            })
    }

    /// The operation's name: that of its first row in [`OPERATIONS`].
    pub fn name(self) -> &'static str {
        OPERATIONS
            .iter()
            .find(|s| s.operation == self)
            .map(|s| s.name)
            .expect("every operation has a row")
    }

    /// `over` combined with `under`, both premultiplied, at the pixel `at`
    /// (column, row) of the grid, where the pattern of [`Operation::Dissolve`]
    /// is read. Both are first held to 0 to 1 and their colours to their
    /// alpha (but for the colours `over` carries with
    /// [`Operation::PremultipliedOver`]), and so is the result.
    pub fn pixel(self, under: Pixel, over: Pixel, at: [u32; 2]) -> Pixel {
        let under = held(under);
        let lit = over.map(|c| c.clamp(0.0, 1.0));
        let over = held(over);
        let (ab, a_s) = (under[3], over[3]);
        let out = match self {
            Operation::Replace => over,
            // The float canvas's own laying of one pixel by the mode.
            Operation::Blend(mode) => mode.lay(under, over),
            Operation::Dissolve => match dither(at) < a_s {
                true => {
                    let [r, g, b] = straight(over);
                    [r, g, b, 1.0]
                }
                false => under,
            },
            Operation::PremultipliedOver => {
                let a = lit[3];
                std::array::from_fn(|c| lit[c] + under[c] * (1.0 - a))
            }
            Operation::AlphaAdd => {
                // What is under it fills only the alpha the result leaves,
                // up to all of its own.
                let share = match ab > 0.0 {
                    true => ((1.0 - a_s) / ab).min(1.0),
                    false => 0.0,
                };
                std::array::from_fn(|c| over[c] + under[c] * share)
            }
        };
        held(out)
    }

    /// Each pixel of `over` combined with the one under it in `under`, in
    /// place, as [`Operation::pixel`] does.
    ///
    /// The pixels are combined on every thread; where both are `+0.0` in
    /// every channel the pixel is left as it is, since every operation
    /// gives `+0.0` there ([D93]).
    ///
    /// [D93]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D093-glow-and-blurs-do-less-of-the-same-work.md
    pub fn pixels(self, under: &mut Pixels, over: &Pixels) {
        let width = u32::from(under.width()).max(1);
        let nothing = |p: &Pixel| p.iter().all(|c| c.to_bits() == 0);
        par::each_with(under.data_mut(), over.data(), |i, u, o| {
            if nothing(u) && nothing(o) {
                return;
            }
            let i = i as u32;
            *u = self.pixel(*u, *o, [i % width, i / width]);
        });
    }
}

impl Operation {
    /// [`Operation::pixels`] as it was before it ran on every thread and
    /// left pixels of nothing alone: its reference ([D90], rule 7).
    ///
    /// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
    #[cfg(test)]
    pub(crate) fn pixels_reference(self, under: &mut Pixels, over: &Pixels) {
        let width = u32::from(under.width()).max(1);
        for (i, (u, o)) in under.data_mut().iter_mut().zip(over.data()).enumerate() {
            let i = i as u32;
            *u = self.pixel(*u, *o, [i % width, i / width]);
        }
    }
}

/// How `solid-composite` lays the layer over its solid, by name in
/// [`OPERATIONS`]; the first is the default.
pub(crate) const SOLID_COMPOSITE_MODES: &[&str] = &[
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

/// `solid-composite`'s plan: the layer, at `source` opacity, laid by an
/// operation over a solid of `color` at `opacity` that fills the layer's
/// box, or the whole frame for a layer without one. The colour's own alpha
/// changes nothing: `opacity` says how opaque the solid is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolidComposite {
    /// What the layer's pixels are multiplied by first.
    pub source: f32,
    /// The solid's straight colour.
    pub color: [f32; 3],
    /// The solid's opacity.
    pub opacity: f32,
    /// How the layer is laid over the solid.
    pub operation: Operation,
    /// The layer's box, where the solid is; `None` for everywhere.
    pub cover: Option<BoxCover>,
}

/// How much of each pixel a layer's box covers: the overlap of the
/// pixel's square with the box along each of the box's two sides, measured
/// in px from the pixel's centre, which is exact for a box the transform
/// keeps upright.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxCover {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: Affine,
    /// The box, in the layer's own coordinates.
    pub bounds: Rect,
    /// How far the layer's x and y move for one px of the grid.
    pub step: [f64; 2],
}

impl BoxCover {
    /// The cover of the box of `space`, if it has one.
    pub(crate) fn of(space: &Space) -> Option<BoxCover> {
        let back = space.transform.inverse();
        let [a, b, c, d, ..] = back.as_coeffs();
        space.bounds.map(|bounds| BoxCover {
            back,
            bounds,
            step: [a.hypot(c).max(1e-12), b.hypot(d).max(1e-12)],
        })
    }

    /// How much of the pixel `at` (column, row) the box covers, 0 to 1.
    pub fn at(&self, [x, y]: [u32; 2]) -> f32 {
        let (r, [gx, gy]) = (self.bounds, self.step);
        let q = self.back * Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let side = |from: f64, to: f64, at: f64, g: f64| {
            let (near, far) = ((at - from) / g, (to - at) / g);
            (near.min(0.5) + far.min(0.5)).clamp(0.0, 1.0)
        };
        (side(r.x0, r.x1, q.x, gx) * side(r.y0, r.y1, q.y, gy)) as f32
    }
}

/// [`SolidComposite`] from `solid-composite`'s values in `space`.
pub(crate) fn solid_composite_plan(values: &[ParamValue], space: &Space) -> SolidComposite {
    SolidComposite {
        source: number(values, 0),
        color: rgb(values, 1),
        opacity: number(values, 2),
        operation: Operation::named(SOLID_COMPOSITE_MODES[choice(values, 3)])
            .expect("every solid composite mode is a row of the operations"),
        cover: BoxCover::of(space),
    }
}

/// `solid-composite`, see [`SolidComposite`].
pub(crate) fn solid_composite(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let SolidComposite {
        source,
        color,
        opacity,
        operation,
        cover,
    } = solid_composite_plan(values, space);
    let width = u32::from(pixels.width()).max(1);
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        let at = [i as u32 % width, i as u32 / width];
        let a = opacity * cover.map_or(1.0, |cover| cover.at(at));
        let solid = [color[0] * a, color[1] * a, color[2] * a, a];
        *pixel = operation.pixel(solid, pixel.map(|c| c * source), at);
    }
}

/// A premultiplied pixel held to 0 to 1, its colours to its alpha.
fn held(p: Pixel) -> Pixel {
    let a = p[3].clamp(0.0, 1.0);
    [
        p[0].clamp(0.0, a),
        p[1].clamp(0.0, a),
        p[2].clamp(0.0, a),
        a,
    ]
}

/// The straight colour of a premultiplied pixel; black where it is clear.
fn straight(p: Pixel) -> [f32; 3] {
    match p[3] > 0.0 {
        true => [p[0] / p[3], p[1] / p[3], p[2] / p[3]],
        false => [0.0; 3],
    }
}

/// A share from 0 to 1 that looks random from pixel to pixel but is the
/// same for a pixel every time: an integer hash of its position.
fn dither([x, y]: [u32; 2]) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77).rotate_left(16);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
#[path = "../tests/unit/composite.rs"]
mod tests;
