//! Generators: effects that draw something of their own on the layer, a
//! gradient, a grid, noise, a beam, or cut it into blinds. Each is worked out at
//! every pixel in the layer's own coordinates, so it moves, turns and
//! scales with the layer.
//!
//! A generator draws where the layer is: where what the layer drew has
//! alpha, which for a solid, the usual canvas of a generator, is its box.

use vello_cpu::kurbo::{Affine, Point, Rect};

use crate::ToLayer;

use crate::colour::{choice, number, rgb};
use crate::composite::Operation;
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pen::Pen;
use crate::pixels::Pixels;

/// The point in `values[i]`.
pub(crate) fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// The alpha of colour `values[i]`.
pub(crate) fn alpha(values: &[ParamValue], i: usize) -> f32 {
    match values[i] {
        ParamValue::Color(c) => c.a,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// Runs `paint` on every pixel the layer covers, with the pixel's centre
/// in the layer's coordinates (`back` maps the grid's to them), its
/// straight colour and its place in the grid (column, row); `paint` gives
/// the straight colour and alpha the pixel takes, the alpha as a share of
/// the layer's there.
pub(crate) fn each_in_layer(
    pixels: &mut Pixels,
    back: ToLayer,
    paint: impl Fn([f32; 2], [f32; 4], [u32; 2]) -> [f32; 4] + Sync,
) {
    if !back.is_finite() {
        return;
    }
    let width = usize::from(pixels.width());
    par::each(pixels.data_mut(), |i, pixel| {
        let coverage = pixel[3];
        if coverage.is_nan() || coverage <= 0.0 {
            return;
        }
        let at = back.pixel(i % width, i / width);
        if !at.x.is_finite() || !at.y.is_finite() {
            return;
        }
        let straight = [
            pixel[0] / coverage,
            pixel[1] / coverage,
            pixel[2] / coverage,
            1.0,
        ];
        let place = [(i % width) as u32, (i / width) as u32];
        let [r, g, b, a] =
            paint([at.x as f32, at.y as f32], straight, place).map(|c| c.clamp(0.0, 1.0));
        let a = a * coverage;
        *pixel = [r * a, g * a, b * a, a];
    });
}

/// How `four-color` and `grid` draw over the layer, by name in
/// [`crate::composite::OPERATIONS`]; the first is the default.
pub(crate) const GENERATOR_MODES: &[&str] = &[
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

/// How `fractal-noise` draws over the layer, by name in
/// [`crate::composite::OPERATIONS`]; the first is the default.
pub(crate) const NOISE_MODES: &[&str] = &[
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

/// The operation `values[i]` picks from `modes`.
fn mode(modes: &[&str], values: &[ParamValue], i: usize) -> Operation {
    Operation::named(modes[choice(values, i)]).expect("every generator mode is an operation")
}

/// What a generator does with what the layer drew, at the pixel `at`: its
/// colour `over`, at `amount`, combined with the layer's straight colour
/// `under` by `operation`, as straight colour and a share of the layer's
/// alpha. `replace` draws it alone at `amount`; `over` lays it over the
/// layer by `amount`; the blend modes blend it with the layer, then lay
/// that over by `amount`.
fn composite(
    operation: Operation,
    under: [f32; 4],
    over: [f32; 3],
    amount: f32,
    at: [u32; 2],
) -> [f32; 4] {
    let [r, g, b, a] = operation.pixel(
        [under[0], under[1], under[2], 1.0],
        [over[0] * amount, over[1] * amount, over[2] * amount, amount],
        at,
    );
    match a > 0.0 {
        true => [r / a, g / a, b / a, a],
        false => [0.0; 4],
    }
}

/// The seed of `ramp`'s static spatial scatter hash.
pub const RAMP_SCATTER_SEED: u32 = 0x5241_4D50;

/// Divisor mapping `ramp`'s `scatter` (0 to 512) to the half-width added to `t`.
pub const RAMP_SCATTER_DIVISOR: f32 = 65_536.0;

/// `ramp`'s plan: a gradient from one colour at `start` to another
/// `direction` from it, along that line or around `start`, keeping `blend`
/// of the layer's own colour and dithering each pixel's place along it by
/// `scatter`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ramp {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// Where the ramp starts, in the layer's coordinates.
    pub start: [f32; 2],
    /// From `start` to where the ramp ends.
    pub direction: [f32; 2],
    /// The squared length of `direction`.
    pub length2: f32,
    /// The straight colour and alpha at `start`.
    pub from: [f32; 4],
    /// The straight colour and alpha at the end.
    pub to: [f32; 4],
    /// How much of the layer's own colour stays.
    pub blend: f32,
    /// How far each pixel's place along the ramp is dithered, 0 to 512.
    pub scatter: f32,
    /// Around `start`, rather than along the line.
    pub radial: bool,
}

/// [`Ramp`] from `ramp`'s values in `space`.
pub(crate) fn ramp_plan(values: &[ParamValue], space: &Space) -> Ramp {
    let (start, from, end, to) = (
        point(values, 0),
        rgb(values, 1),
        point(values, 2),
        rgb(values, 3),
    );
    let (from_a, to_a) = (alpha(values, 1), alpha(values, 3));
    let d = [end[0] - start[0], end[1] - start[1]];
    Ramp {
        back: space.to_layer(),
        start,
        direction: d,
        length2: d[0] * d[0] + d[1] * d[1],
        from: [from[0], from[1], from[2], from_a],
        to: [to[0], to[1], to[2], to_a],
        blend: number(values, 4),
        scatter: number(values, 5).max(0.0),
        radial: choice(values, 6) == 1,
    }
}

/// `ramp`: a gradient from `start-color` at `start` to `end-color` at
/// `end`, along the line between them or around `start`, dithered by
/// `scatter`; `blend` keeps that much of the layer's own colour. See
/// [`Ramp`].
pub(crate) fn ramp(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Ramp {
        back,
        start,
        direction: d,
        length2,
        from,
        to,
        blend,
        scatter,
        radial,
    } = ramp_plan(values, space);
    let (from_a, to_a) = (from[3], to[3]);
    let spread = scatter / RAMP_SCATTER_DIVISOR;
    each_in_layer(pixels, back, |[x, y], under, _| {
        let v = [x - start[0], y - start[1]];
        let mut t = match (radial, length2 > 0.0) {
            (_, false) => 1.0,
            (false, true) => (v[0] * d[0] + v[1] * d[1]) / length2,
            (true, true) => ((v[0] * v[0] + v[1] * v[1]) / length2).sqrt(),
        };
        if spread > 0.0 {
            let cell = [x.floor() as i32, y.floor() as i32, 0];
            let draw = 2.0 * lattice(cell, RAMP_SCATTER_SEED) - 1.0;
            t += draw * spread;
        }
        let t = t.clamp(0.0, 1.0);
        let c: [f32; 3] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
        let a = from_a + (to_a - from_a) * t;
        let mix = |i: usize| c[i] + (under[i] - c[i]) * blend;
        [mix(0), mix(1), mix(2), a + (1.0 - a) * blend]
    });
}

/// `four-color`'s plan: four colours at four points, each pixel the mean
/// of them weighted by (d² + `soft`²)^(−`power` / 2) for its distance d to
/// each, combined with the layer by an operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FourColor {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// Where each colour is, in the layer's coordinates.
    pub points: [[f32; 2]; 4],
    /// The straight colours.
    pub colors: [[f32; 3]; 4],
    /// What the softened distances are raised to, negated: 2 × 100 /
    /// `blend`.
    pub power: f32,
    /// How far from each point, in px of the layer, its weight stops
    /// growing: the colours meet in a round spot there instead of a point.
    pub soft: f32,
    /// How much of the colours show.
    pub opacity: f32,
    /// How they combine with the layer.
    pub operation: Operation,
}

/// How far from each of `four-color`'s points, in px of the layer, its
/// weight stops growing (D200): fitted on m559's frames, where a sharp
/// weight left a bright spot at every point the reference does not have.
pub const FOUR_COLOR_SOFT: f32 = 100.0;

/// [`FourColor`] from `four-color`'s values in `space`.
pub(crate) fn four_color_plan(values: &[ParamValue], space: &Space) -> FourColor {
    FourColor {
        back: space.to_layer(),
        points: std::array::from_fn(|i| point(values, 2 * i)),
        colors: std::array::from_fn(|i| rgb(values, 2 * i + 1)),
        power: 2.0 * 100.0 / number(values, 8).max(1.0),
        soft: FOUR_COLOR_SOFT,
        opacity: number(values, 9),
        operation: mode(GENERATOR_MODES, values, 10),
    }
}

/// `four-color`: four colours at four points, each pixel the mean of them
/// weighted by the inverse of its squared distance to each plus
/// [`FOUR_COLOR_SOFT`]², to the power 100 / `blend`, so a larger `blend`
/// mixes them further and no point draws a sharp spot. See [`FourColor`].
pub(crate) fn four_color(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let FourColor {
        back,
        points,
        colors,
        power,
        soft,
        opacity,
        operation,
    } = four_color_plan(values, space);
    let soft2 = soft * soft;
    each_in_layer(pixels, back, |[x, y], under, at| {
        let d2: [f32; 4] = std::array::from_fn(|j| {
            (x - points[j][0]).powi(2) + (y - points[j][1]).powi(2) + soft2
        });
        // Relative to the nearest, so a far pixel's weights stay finite.
        let nearest = d2.iter().copied().fold(f32::INFINITY, f32::min).max(1e-12);
        let weights = d2.map(|d| (d / nearest).powf(-power / 2.0));
        let total: f32 = weights.iter().sum();
        let c: [f32; 3] = std::array::from_fn(|i| {
            weights
                .iter()
                .zip(&colors)
                .map(|(w, c)| w * c[i])
                .sum::<f32>()
                / total
        });
        composite(operation, under, c, opacity, at)
    });
}

/// `grid`'s plan: lines `border` px wide around cells from `anchor`, or
/// the cells instead, combined with the layer by an operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLines {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// Where a corner of the cells is, in the layer's coordinates.
    pub anchor: [f32; 2],
    /// A cell's width and height, at least 0.001 px.
    pub cell: [f32; 2],
    /// How wide the lines are.
    pub border: f32,
    /// The lines' straight colour.
    pub color: [f32; 3],
    /// How much of the grid shows.
    pub opacity: f32,
    /// The cells rather than the lines.
    pub cells: bool,
    /// How the grid combines with the layer.
    pub operation: Operation,
}

impl GridLines {
    /// The geometric width of a grid line in the layer's coordinates:
    /// `border - 1` for `border >= 2` (matching `(border / 2 - d).clamp(0, 1)`
    /// at 1× pixel pitch) and `border / 2` below 2, clamped at 0.
    pub fn line_width(&self) -> f32 {
        (self.border - 1.0).max(0.5 * self.border).max(0.0)
    }

    /// The footprint of one output pixel in the layer's coordinates along
    /// each axis, floored above zero for exact periodic box integration.
    pub fn pixel_step(&self) -> [f32; 2] {
        let [ia, ib, ic, id] = self.back.linear();
        [ia.hypot(ic) as f32, ib.hypot(id) as f32]
            .map(|p| if p.is_finite() { p.max(1e-6) } else { 1.0 })
    }
}

/// [`GridLines`] from `grid`'s values in `space`.
pub(crate) fn grid_plan(values: &[ParamValue], space: &Space) -> GridLines {
    let (anchor, corner) = (point(values, 0), point(values, 1));
    let (width, height, border) = (number(values, 2), number(values, 3), number(values, 4));
    let cell = match choice(values, 7) {
        0 => [(corner[0] - anchor[0]).abs(), (corner[1] - anchor[1]).abs()],
        1 => [width, width],
        _ => [width, height],
    }
    .map(|c| c.max(1e-3));
    GridLines {
        back: space.to_layer(),
        anchor,
        cell,
        border,
        color: rgb(values, 5),
        opacity: number(values, 6),
        cells: choice(values, 8) == 1,
        operation: mode(GENERATOR_MODES, values, 9),
    }
}

/// `grid`: lines `border` px wide around cells from `anchor`, each cell
/// reaching to `corner`, or `width` square, or `width` by `height`; with
/// `invert`, the cells instead of the lines. See [`GridLines`].
pub(crate) fn grid(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = grid_plan(values, space);
    let width = plan.line_width();
    let pixel_step = plan.pixel_step();
    let GridLines {
        back,
        anchor,
        cell,
        color,
        opacity,
        cells,
        operation,
        ..
    } = plan;
    // Share of a pixel interval `px` wide around `at` covered by stripes
    // `width` wide repeating every `step`, centred at multiples of `step`.
    let line = |at: f32, step: f32, px: f32| -> f32 {
        let w = width.min(step);
        if w <= 0.0 {
            return 0.0;
        }
        if w >= step {
            return 1.0;
        }
        let periods = (px / step).floor();
        let rem = (px - periods * step).max(0.0);
        let a = (at + 0.5 * w - 0.5 * rem).rem_euclid(step);
        let b = a + rem;
        let o1 = (b.min(w) - a).max(0.0);
        let o2 = (b.min(step + w) - a.max(step)).max(0.0);
        ((periods * w + o1 + o2) / px).clamp(0.0, 1.0)
    };
    each_in_layer(pixels, back, |[x, y], under, at| {
        let lx = line((x - 0.5) - anchor[0], cell[0], pixel_step[0]);
        let ly = line((y - 0.5) - anchor[1], cell[1], pixel_step[1]);
        let on = lx + ly - lx * ly;
        let on = if cells { 1.0 - on } else { on };
        composite(operation, under, color, on * opacity, at)
    });
}

/// `venetian-blinds`' plan: the layer cut into stripes, each hidden from
/// one side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VenetianBlinds {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// The layer's box; `None` for the frame's, as the layer sees it. The
    /// stripes are counted from its centre.
    pub bounds: Option<Rect>,
    /// How much of each stripe is hidden.
    pub completion: f32,
    /// The unit vector across the stripes: `[cos, sin]` of the
    /// direction, turned clockwise from x (0° stands the stripes upright,
    /// 90° lays them flat).
    pub across: [f32; 2],
    /// How wide each stripe is, at least 0.001 px.
    pub width: f32,
    /// How wide a stripe's soft edge is; 0 for a hard one.
    pub feather: f32,
}

impl VenetianBlinds {
    /// The centre of the layer's box, in its own coordinates, on a grid
    /// `width` by `height` pixels: where the first stripe starts (D197).
    pub fn centre(&self, width: u16, height: u16) -> [f32; 2] {
        let bounds = self.bounds.unwrap_or_else(|| {
            let frame = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
            self.back.bounding_box(frame)
        });
        let centre = bounds.center();
        [centre.x as f32, centre.y as f32]
    }

    /// Projected widths of one output pixel's horizontal and vertical edges
    /// along the stripe normal `across`, sorted `[major, minor]` (D518).
    pub fn pixel_step(&self) -> [f32; 2] {
        let [ia, ib, ic, id] = self.back.linear();
        let cos = f64::from(self.across[0]);
        let sin = f64::from(self.across[1]);
        let a = (ia * cos + ib * sin).abs() as f32;
        let b = (ic * cos + id * sin).abs() as f32;
        let (a, b) = if a.is_finite() && b.is_finite() {
            (a, b)
        } else {
            (1.0, 0.0)
        };
        if a >= b { [a, b] } else { [b, a] }
    }
}

/// Above this many stripe periods across a filter width, `f32` cannot resolve
/// individual stripes and coverage settles at the periodic mean `1 - completion`.
const BLINDS_MAX_PERIODS: f32 = 16_777_216.0;

/// Two-point Gauss-Legendre node offset as a fraction of interval width:
/// `1 / (2 * sqrt(3))`.
const GAUSS_LEGENDRE_2: f32 = 0.288_675_13;

/// Integral of the unit step `1_{t >= 0}` over the centred 2D box
/// `[-ha, ha] × [-hb, hb]` with `ha >= hb >= 0.0`, unnormalised (max `4 * ha * hb`).
fn step2d_unnorm(d: f32, ha: f32, hb: f32) -> f32 {
    let s = ha + hb;
    if d <= -s {
        return 0.0;
    }
    let m = ha - hb;
    if d < -m {
        let t = d + s;
        return 0.5 * t * t;
    }
    if d <= m {
        return 2.0 * hb * (d + ha);
    }
    let full = 4.0 * ha * hb;
    if d < s {
        let t = s - d;
        return full - 0.5 * t * t;
    }
    full
}

/// Exact average coverage of stripes of period `width` hidden on
/// `[0, completion * width)` over the Minkowski sum of two centred intervals
/// of widths `a0` and `b0`.
fn blinds_2box(along: f32, width: f32, completion: f32, a0: f32, b0: f32) -> f32 {
    let (a, b) = if a0 >= b0 { (a0, b0) } else { (b0, a0) };
    let a = a.max(1e-6);
    let edge = completion * width;
    let show = width - edge;
    let mean = 1.0 - completion;
    let limit = width * BLINDS_MAX_PERIODS;
    if !a.is_finite() || !b.is_finite() || a >= limit || b >= limit {
        return mean;
    }
    let u = along.rem_euclid(width);
    if b <= a * 1e-5 {
        let periods = (a / width).floor();
        let rem = (a - periods * width).max(0.0);
        let lo = (u - 0.5 * rem).rem_euclid(width);
        let hi = lo + rem;
        let o1 = (hi.min(width) - lo.max(edge)).max(0.0);
        let o2 = (hi.min(width + width) - lo.max(width + edge)).max(0.0);
        return ((periods * show + o1 + o2) / a).clamp(0.0, 1.0);
    }
    let area = a * b;
    if !area.is_finite() || area <= 0.0 {
        return mean;
    }
    let ma = (a / width).floor();
    let ra = (a - ma * width).max(0.0);
    let mb = (b / width).floor();
    let rb = (b - mb * width).max(0.0);
    let rem_area = ra * rb;
    let (ha, hb) = if ra >= rb {
        (0.5 * ra, 0.5 * rb)
    } else {
        (0.5 * rb, 0.5 * ra)
    };
    let mut i2 = 0.0;
    for k in -1..=1 {
        let kw = (k as f32) * width;
        let d0 = u - (kw + edge);
        let d1 = u - (kw + width);
        i2 += step2d_unnorm(d0, ha, hb) - step2d_unnorm(d1, ha, hb);
    }
    if ma == 0.0 && mb == 0.0 {
        (i2 / area).clamp(0.0, 1.0)
    } else {
        (mean + (i2 - rem_area * mean) / area).clamp(0.0, 1.0)
    }
}

/// Average coverage of `venetian-blinds` over the Minkowski sum of the output
/// pixel's projected edges (`sx`, `sy`) and the `feather` box (D518).
fn blinds_shown(along: f32, width: f32, completion: f32, sx: f32, sy: f32, feather: f32) -> f32 {
    let c = completion.clamp(0.0, 1.0);
    if c <= 0.0 {
        return 1.0;
    }
    if c >= 1.0 {
        return 0.0;
    }
    let mut w0 = sx.max(0.0);
    let mut w1 = sy.max(0.0);
    let mut w2 = feather.max(0.0);
    if w1 > w0 {
        std::mem::swap(&mut w0, &mut w1);
    }
    if w2 > w1 {
        std::mem::swap(&mut w1, &mut w2);
    }
    if w1 > w0 {
        std::mem::swap(&mut w0, &mut w1);
    }
    if w2 <= w0 * 1e-5 {
        return blinds_2box(along, width, c, w0, w1);
    }
    if !w2.is_finite() || w2 >= width * BLINDS_MAX_PERIODS {
        return 1.0 - c;
    }
    let m2 = (w2 / width).floor();
    let r2 = (w2 - m2 * width).max(0.0);
    let off = GAUSS_LEGENDRE_2 * r2;
    let rem = 0.5
        * (blinds_2box(along - off, width, c, w0, w1) + blinds_2box(along + off, width, c, w0, w1));
    if m2 == 0.0 {
        rem
    } else {
        let mean = 1.0 - c;
        (mean + (rem - mean) * (r2 / w2)).clamp(0.0, 1.0)
    }
}

/// [`VenetianBlinds`] from `venetian-blinds`' values in `space`.
pub(crate) fn venetian_blinds_plan(values: &[ParamValue], space: &Space) -> VenetianBlinds {
    let (sin, cos) = number(values, 1).to_radians().sin_cos();
    VenetianBlinds {
        back: space.to_layer(),
        bounds: space.layer_box(),
        completion: number(values, 0),
        across: [cos, sin],
        width: number(values, 2).max(1e-3),
        feather: number(values, 3),
    }
}

/// `venetian-blinds`: the layer cut into stripes `width` px wide, running
/// across `direction` (0° upright stripes, turning clockwise) from the
/// centre of the layer's box aligned to integer pixel centres (D197, D518),
/// each hidden from one side by `completion`, box-filtered over each pixel's
/// layer footprint and a soft edge `feather` px wide. See [`VenetianBlinds`].
pub(crate) fn venetian_blinds(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = venetian_blinds_plan(values, space);
    let [cx, cy] = plan.centre(pixels.width(), pixels.height());
    let [sx, sy] = plan.pixel_step();
    let VenetianBlinds {
        back,
        completion,
        across: [cos, sin],
        width,
        feather,
        ..
    } = plan;
    each_in_layer(pixels, back, |[x, y], under, _| {
        // Counted from the centre of the layer's box, anchored on integer
        // pixel coordinates (D197, D518).
        let along = ((x - 0.5) - cx) * cos + ((y - 0.5) - cy) * sin;
        let shown = blinds_shown(along, width, completion, sx, sy, feather);
        [under[0], under[1], under[2], shown]
    });
}

/// The seed of the order `block-dissolve` hides its blocks in.
pub const BLOCK_SEED: u32 = 0xB10C_D155;

/// `block-dissolve`'s plan: the layer cut into blocks from its origin,
/// each hidden once `completion` passes its own share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockDissolve {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// The share of the blocks hidden, 0 to 1.
    pub completion: f32,
    /// A block's width and height, at least 1 px.
    pub block: [f32; 2],
}

impl BlockDissolve {
    /// The block a point of the layer lies in: its column and row.
    pub fn block_of(&self, [x, y]: [f32; 2]) -> [i32; 2] {
        [
            (x / self.block[0]).floor() as i32,
            (y / self.block[1]).floor() as i32,
        ]
    }

    /// The share of the way through the dissolve at which `block` is
    /// hidden, 0 to 1, hashed from its place: as evenly spread as chance
    /// spreads them, and the same on every frame.
    pub fn hidden_at([column, row]: [i32; 2]) -> f32 {
        lattice([column, row, 0], BLOCK_SEED)
    }

    /// Whether a point of the layer still shows.
    pub fn shows(&self, at: [f32; 2]) -> bool {
        Self::hidden_at(self.block_of(at)) >= self.completion
    }
}

/// [`BlockDissolve`] from `block-dissolve`'s values in `space`.
pub(crate) fn block_dissolve_plan(values: &[ParamValue], space: &Space) -> BlockDissolve {
    BlockDissolve {
        back: space.to_layer(),
        completion: number(values, 0),
        block: [number(values, 1).max(1.0), number(values, 2).max(1.0)],
    }
}

/// `block-dissolve`: the layer cut into blocks `block-width` by
/// `block-height` px from its origin, each hidden once `completion`
/// passes the share hashed from its place. See [`BlockDissolve`].
pub(crate) fn block_dissolve(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = block_dissolve_plan(values, space);
    each_in_layer(pixels, plan.back, |at, under, _| {
        [
            under[0],
            under[1],
            under[2],
            f32::from(u8::from(plan.shows(at))),
        ]
    });
}

/// `linear-wipe`'s plan: the layer hidden behind an edge that crosses its
/// box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearWipe {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// The layer's box; `None` for the frame's, as the layer sees it.
    pub bounds: Option<Rect>,
    /// How far the edge has crossed the box.
    pub completion: f32,
    /// The sine and cosine of the way the edge travels, clockwise from up.
    pub turn: [f32; 2],
    /// How wide the edge's fade is, in px.
    pub feather: f32,
}

impl LinearWipe {
    /// How far along the wipe's direction a point of the layer lies.
    pub fn along(&self, [x, y]: [f32; 2]) -> f32 {
        let [sin, cos] = self.turn;
        x * sin - y * cos
    }

    /// Where the edge is along the wipe's direction, on a grid of
    /// `width` by `height` pixels.
    pub fn edge(&self, width: u16, height: u16) -> f32 {
        let bounds = self.bounds.unwrap_or_else(|| {
            let frame = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
            self.back.bounding_box(frame)
        });
        let corners = [
            [bounds.x0, bounds.y0],
            [bounds.x1, bounds.y0],
            [bounds.x0, bounds.y1],
            [bounds.x1, bounds.y1],
        ]
        .map(|p| self.along(p.map(|c| c as f32)));
        let (from, to) = corners
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &c| {
                (lo.min(c), hi.max(c))
            });
        from - self.feather / 2.0 + self.completion * (to - from + self.feather)
    }
}

/// [`LinearWipe`] from `linear-wipe`'s values in `space`.
pub(crate) fn linear_wipe_plan(values: &[ParamValue], space: &Space) -> LinearWipe {
    let (sin, cos) = number(values, 1).to_radians().sin_cos();
    LinearWipe {
        back: space.to_layer(),
        bounds: space.layer_box(),
        completion: number(values, 0),
        turn: [sin, cos],
        feather: number(values, 2),
    }
}

/// `linear-wipe`: the layer hidden behind an edge that crosses its box
/// along `angle` (0° up, turning clockwise, so 90° runs left to right),
/// `completion` of the way. The edge fades over `feather` px, and its
/// travel takes the feather in, so 0 shows the whole box and 1 hides it.
/// See [`LinearWipe`].
pub(crate) fn linear_wipe(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let wipe = linear_wipe_plan(values, space);
    let edge = wipe.edge(pixels.width(), pixels.height());
    let feather = wipe.feather;
    each_in_layer(pixels, wipe.back, |at, under, _| {
        [
            under[0],
            under[1],
            under[2],
            shown(wipe.along(at) - edge, feather),
        ]
    });
}

/// How much of the layer shows `beyond` px past a wipe's edge, on the side
/// it moves towards, with the edge faded over `feather` px about it; a
/// hard edge still covers a pixel in part.
fn shown(beyond: f32, feather: f32) -> f32 {
    (beyond / feather.max(1.0) + 0.5).clamp(0.0, 1.0)
}

/// `iris-wipe`'s plan: a polygon hole in the layer, its edge faded
/// inwards.
#[derive(Debug, Clone, PartialEq)]
pub struct IrisWipe {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// The hole's corners in order, in the layer's coordinates; `None`
    /// when its radii leave no hole.
    pub outline: Option<Vec<[f32; 2]>>,
    /// How wide the edge's fade is, inwards, in px; 0 for a hard edge.
    pub feather: f32,
}

/// [`IrisWipe`] from `iris-wipe`'s values in `space`.
pub(crate) fn iris_wipe_plan(values: &[ParamValue], space: &Space) -> IrisWipe {
    let center = point(values, 0);
    let corners = number(values, 1).round().max(3.0) as usize;
    let (outer, inner) = (number(values, 2), number(values, 3));
    let rotation = number(values, 4).to_radians();
    let star = choice(values, 6) == 1;
    let outline: Vec<[f32; 2]> = (0..corners)
        .map(|i| {
            let r = if star && i % 2 == 1 { inner } else { outer };
            let turn = rotation + i as f32 / corners as f32 * std::f32::consts::TAU;
            [center[0] + r * turn.sin(), center[1] - r * turn.cos()]
        })
        .collect();
    let hides_nothing = outer <= 0.0 && (!star || inner <= 0.0);
    IrisWipe {
        back: space.to_layer(),
        outline: (!hides_nothing).then_some(outline),
        feather: number(values, 5),
    }
}

/// `iris-wipe`: a hole in the layer around `center`, a polygon of
/// `points` corners (rounded) `outer-radius` px from it, its first corner
/// straight up and turned `rotation` degrees clockwise; with `inner` on,
/// every other corner sits `inner-radius` px from it instead, a star. The
/// hole's edge fades over `feather` px inwards, so a radius of 0 hides
/// nothing. See [`IrisWipe`].
pub(crate) fn iris_wipe(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let IrisWipe {
        back,
        outline,
        feather,
    } = iris_wipe_plan(values, space);
    let Some(outline) = outline else {
        return;
    };
    each_in_layer(pixels, back, |at, under, _| {
        let outside = signed_distance(&outline, at);
        let shown = match feather > 0.0 {
            true => (outside / feather + 1.0).clamp(0.0, 1.0),
            false => (outside + 0.5).clamp(0.0, 1.0),
        };
        [under[0], under[1], under[2], shown]
    });
}

/// How far `at` lies outside the closed polygon `outline`, in px: negative
/// inside.
fn signed_distance(outline: &[[f32; 2]], [x, y]: [f32; 2]) -> f32 {
    let mut nearest = f32::INFINITY;
    let mut inside = false;
    for (i, &[ax, ay]) in outline.iter().enumerate() {
        let [bx, by] = outline[(i + 1) % outline.len()];
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        let (px, py) = (ax + t * dx - x, ay + t * dy - y);
        nearest = nearest.min(px * px + py * py);
        // Even-odd crossings of the ray to the right.
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * dx {
            inside = !inside;
        }
    }
    let distance = nearest.sqrt();
    if inside { -distance } else { distance }
}

/// `radial-wipe`: the layer hidden in a wedge about `center` that opens
/// from `start-angle` (degrees clockwise from up) as `completion` goes
/// from 0 to 1, turning `direction`'s way: clockwise, anticlockwise, or
/// both ways at once, half as far each. The wedge's edges fade over
/// `feather` px about them (a hard edge still covers a pixel in part);
/// 0 shows the whole layer and 1 hides it.
pub(crate) fn radial_wipe(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let completion = number(values, 0);
    if completion <= 0.0 {
        return;
    }
    let start = number(values, 1);
    let center = point(values, 2);
    let feather = number(values, 3);
    let wedge = completion.min(1.0) * 360.0;
    let from = match choice(values, 4) {
        0 => start,
        1 => start - wedge,
        _ => start - wedge / 2.0,
    };
    each_in_layer(pixels, space.to_layer(), |at, under, _| {
        let shown = match completion >= 1.0 {
            true => 0.0,
            false => shown(wedge_distance(at, center, from, wedge), feather),
        };
        [under[0], under[1], under[2], shown]
    });
}

/// How far `at` lies outside the wedge about `center` that turns `wedge`
/// degrees clockwise from `from` (degrees clockwise from up), in px:
/// negative inside. A point's distance to an edge is to the ray from
/// `center`, so past a right angle it is the distance to `center`.
fn wedge_distance([x, y]: [f32; 2], [cx, cy]: [f32; 2], from: f32, wedge: f32) -> f32 {
    let (dx, dy) = (x - cx, y - cy);
    let radius = dx.hypot(dy);
    let turn = dx.atan2(-dy).to_degrees();
    let into = (turn - from).rem_euclid(360.0);
    let to_ray = |degrees: f32| {
        let off = (degrees + 180.0).rem_euclid(360.0) - 180.0;
        radius * off.abs().min(90.0).to_radians().sin()
    };
    let nearest = to_ray(into).min(to_ray(into - wedge));
    match into < wedge {
        true => -nearest,
        false => nearest,
    }
}

/// The layer's px across one noise cell at a `scale` of 1.
pub const NOISE_CELL: f32 = 100.0;

/// How the octaves of fractal noise sum, by `fractal`'s choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fractal {
    /// Every octave's level as it is.
    Basic,
    /// Each octave folded about mid grey, and the sum's creases rounded
    /// off.
    TurbulentSmooth,
    /// Each octave folded about mid grey.
    TurbulentBasic,
    /// Each octave folded about mid grey, and the sum's square root.
    TurbulentSharp,
    /// Each octave dragged across by the level of those before it.
    Smeary,
    /// Each octave curled by the level of those before it.
    Swirly,
    /// Each octave ridged into sharp crags (`(1 - |2n - 1|)^2`).
    Rocky,
    /// Octaves warped diagonally by the preceding octave's level.
    Dynamic,
    /// Octaves progressively warped by the accumulated level.
    DynamicProgressive,
    /// Octaves progressively curled by the accumulated level.
    DynamicTwist,
    /// Takes the maximum weighted octave value at each pixel.
    Max,
    /// Smooth soft-billowed cloud ridges.
    Cloudy,
    /// Hybrid multifractal terrain: higher octaves weighted by lower-octave height.
    Terrain,
    /// High-frequency sub-octave emphasis.
    Subscale,
    /// Fine ridged bumps emphasized on higher octaves.
    SmallBumps,
    /// Thin dark valleys between broad bright bands.
    Strings,
    /// Ultra-thin bright filament ridges.
    Threads,
}

/// How value noise blends between lattice values, by `noise`'s choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseKind {
    /// A quintic ease: smooth, with smooth slopes.
    Spline,
    /// A cubic ease.
    SoftLinear,
    /// Straight lines.
    Linear,
    /// No blend: each cell takes its corner's value.
    Block,
}

/// How noise levels outside 0 to 1 come back, by `overflow`'s choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    /// Held to 0 to 1.
    Clip,
    /// Through a logistic curve about mid grey.
    SoftClamp,
    /// Folded back and forth into 0 to 1.
    WrapBack,
}

/// `fractal-noise`'s plan: grey value noise summed over octaves, shaped,
/// and combined with the layer by an operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FractalNoise {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// How far levels spread from mid grey.
    pub contrast: f32,
    /// What is added to every level.
    pub brightness: f32,
    /// How far the noise turns, in radians.
    pub rotation: f32,
    /// A cell's width and height in the layer's px.
    pub scale: [f32; 2],
    /// Where the noise is centred, in the layer's coordinates.
    pub offset: [f32; 2],
    /// How many octaves it sums, at least 1; the last weighs by its
    /// fraction.
    pub complexity: f32,
    /// Each octave's weight against the one before.
    pub influence: f32,
    /// Each octave's size against the one before, at least 0.01.
    pub scaling: f32,
    /// How far each octave turns, in radians.
    pub sub_rotation: f32,
    /// How far each octave moves, in the layer's px.
    pub sub_offset: [f32; 2],
    /// Where the noise is in its third dimension, in cells.
    pub evolution: f32,
    /// Which noise it is: the first octave's seed, each next one's one
    /// more.
    pub seed: u32,
    /// How the octaves sum.
    pub fractal: Fractal,
    /// How lattice values blend.
    pub kind: NoiseKind,
    /// How levels outside 0 to 1 come back.
    pub overflow: Overflow,
    /// Whether the level is turned over before contrast and brightness.
    pub invert: bool,
    /// How much of the noise shows.
    pub opacity: f32,
    /// How the noise combines with the layer.
    pub operation: Operation,
    /// Whether sub-octaves scale about the layer's centre instead of `offset`.
    pub center_subscale: bool,
    /// Layer box centre in layer coordinates (used when `center_subscale`).
    pub layer_center: [f32; 2],
}

/// [`FractalNoise`] from `fractal-noise`'s values in `space`.
pub(crate) fn fractal_noise_plan(values: &[ParamValue], space: &Space) -> FractalNoise {
    let scale = number(values, 3);
    let layer_center = space.bounds.map_or([0.0, 0.0], |b| {
        [(b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5]
    });
    FractalNoise {
        back: space.to_layer(),
        contrast: number(values, 0),
        brightness: number(values, 1),
        rotation: number(values, 2).to_radians(),
        scale: [
            scale * number(values, 4) * NOISE_CELL,
            scale * number(values, 5) * NOISE_CELL,
        ]
        .map(|s| s.max(1e-3)),
        offset: point(values, 6),
        complexity: number(values, 7).max(1.0),
        influence: number(values, 8),
        scaling: number(values, 9).max(0.01),
        sub_rotation: number(values, 10).to_radians(),
        sub_offset: point(values, 11),
        evolution: number(values, 12) / 360.0,
        seed: number(values, 13).max(0.0) as u32,
        fractal: match choice(values, 15) {
            0 => Fractal::Basic,
            1 => Fractal::TurbulentSmooth,
            2 => Fractal::TurbulentBasic,
            3 => Fractal::TurbulentSharp,
            4 => Fractal::Smeary,
            5 => Fractal::Swirly,
            6 => Fractal::Rocky,
            7 => Fractal::Dynamic,
            8 => Fractal::DynamicProgressive,
            9 => Fractal::DynamicTwist,
            10 => Fractal::Max,
            11 => Fractal::Cloudy,
            12 => Fractal::Terrain,
            13 => Fractal::Subscale,
            14 => Fractal::SmallBumps,
            15 => Fractal::Strings,
            _ => Fractal::Threads,
        },
        kind: match choice(values, 16) {
            0 => NoiseKind::Spline,
            1 => NoiseKind::SoftLinear,
            2 => NoiseKind::Linear,
            _ => NoiseKind::Block,
        },
        overflow: match choice(values, 17) {
            0 => Overflow::Clip,
            1 => Overflow::SoftClamp,
            _ => Overflow::WrapBack,
        },
        invert: choice(values, 18) == 1,
        opacity: number(values, 14),
        operation: mode(NOISE_MODES, values, 19),
        center_subscale: values
            .get(20)
            .is_some_and(|v| matches!(*v, ParamValue::Choice(1))),
        layer_center,
    }
}

/// `fractal-noise`: grey value noise in `complexity` octaves, each
/// `sub-scaling` the size of the one before, turned by `sub-rotation`,
/// moved by `sub-offset` and weighed by `sub-influence`; `evolution` moves
/// through a third dimension, one turn a cell. `invert` turns the level
/// over first; contrast and brightness then apply around mid grey, and
/// `overflow` brings the level into 0 to 1. See [`FractalNoise`].
pub(crate) fn fractal_noise(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let noise = fractal_noise_plan(values, space);
    let (opacity, operation) = (noise.opacity, noise.operation);
    each_in_layer(pixels, noise.back, |point, under, at| {
        let v = noise.at(point);
        composite(operation, under, [v; 3], opacity, at)
    });
}

/// `cell-pattern`: procedural 2D Worley/Voronoi cellular noise with animated
/// feature-point evolution, pattern modes, inversion, contrast, and overflow.
pub(crate) fn cell_pattern(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let evolution = number(values, 0).to_radians();
    let contrast = number(values, 1);
    let disperse = number(values, 2).clamp(0.0, 1.5);
    let size = number(values, 3).max(1.0);
    let offset = point(values, 4);
    let seed = number(values, 5).max(0.0) as u32;
    let pattern = choice(values, 6);
    let invert = choice(values, 7) == 1;
    let overflow = match choice(values, 8) {
        1 => Overflow::SoftClamp,
        2 => Overflow::WrapBack,
        _ => Overflow::Clip,
    };
    let back = space.to_layer();
    let hash_u32 = |cx: i32, cy: i32, s: u32| -> u32 {
        let mut h = (cx as u32).wrapping_mul(0x9E37_79B9)
            ^ (cy as u32).wrapping_mul(0x85EB_CA6B)
            ^ s.wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 15;
        h = h.wrapping_mul(0x297A_2D39);
        h ^ (h >> 15)
    };
    let hash_f32 = |cx: i32, cy: i32, s: u32| -> f32 {
        (hash_u32(cx, cy, s) >> 8) as f32 * (1.0 / 16_777_216.0)
    };
    each_in_layer(pixels, back, |p, under, at| {
        let u = (p[0] - offset[0]) / size;
        let v = (p[1] - offset[1]) / size;
        let x0 = u.floor() as i32;
        let y0 = v.floor() as i32;
        let mut f1 = f32::MAX;
        let mut f2 = f32::MAX;
        let mut shade = 0.5f32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = x0 + dx;
                let cy = y0 + dy;
                let phase = hash_f32(cx, cy, seed ^ 0x11) * std::f32::consts::TAU;
                let amp_x = hash_f32(cx, cy, seed ^ 0x22) * 0.5 * disperse;
                let amp_y = hash_f32(cx, cy, seed ^ 0x33) * 0.5 * disperse;
                let (sin_e, cos_e) = (phase + evolution).sin_cos();
                let fx = cx as f32 + 0.5 + amp_x * cos_e;
                let fy = cy as f32 + 0.5 + amp_y * sin_e;
                let dist = (u - fx).hypot(v - fy);
                if dist < f1 {
                    f2 = f1;
                    f1 = dist;
                    shade = if pattern == 3 {
                        // static-plates: cell grey independent of evolution
                        hash_f32(cx, cy, seed ^ 0x44)
                    } else {
                        0.5 + 0.5
                            * (hash_f32(cx, cy, seed ^ 0x44) * std::f32::consts::TAU + evolution)
                                .sin()
                    };
                } else if dist < f2 {
                    f2 = dist;
                }
            }
        }
        let raw = match pattern {
            // bubbles
            0 => (1.0 - f1).clamp(0.0, 1.0),
            // crystals
            1 => f1.clamp(0.0, 1.0),
            // plates / static-plates
            2 | 3 => shade.clamp(0.0, 1.0),
            // crystallize
            4 => (f2 - f1).clamp(0.0, 1.0),
            // separator
            5 => (1.0 - (f2 - f1)).clamp(0.0, 1.0),
            // pillow
            6 => (1.0 - f1 * f1).clamp(0.0, 1.0),
            // tubular
            _ => (f2 - f1).clamp(0.0, 1.0).sqrt(),
        };
        let level = if invert { 1.0 - raw } else { raw };
        let level = (level - 0.5) * contrast + 0.5;
        let out = match overflow {
            Overflow::SoftClamp => 1.0 / (1.0 + (-4.0 * (level - 0.5)).exp()),
            Overflow::WrapBack => {
                let t = level.rem_euclid(2.0);
                if t > 1.0 { 2.0 - t } else { t }
            }
            Overflow::Clip => level.clamp(0.0, 1.0),
        };
        composite(Operation::Replace, under, [out; 3], 1.0, at)
    });
}

struct LensGhost {
    t: f32,
    rad_frac: f32,
    tint: [f32; 3],
    strength: f32,
    rim_strength: f32,
}

struct LensOptic {
    core_amp: f32,
    core_decay: f32,
    core_tint: [f32; 3],
    corona_amp: f32,
    corona_decay: f32,
    corona_tint: [f32; 3],
    halo_tint: [f32; 3],
    spikes: f32,
    spike_strength: f32,
    ring_radius: f32,
    ring_strength: f32,
    ghosts: [LensGhost; 4],
}

/// `lens-flare`: renders an optical flare core, corona, optional diffraction
/// spikes and halo ring, and coaxial bokeh ghosts along the line from `center`
/// through the layer centre. The flare is scaled by `sqrt(brightness)`, clamped
/// to `[0, 1]`, screened onto the layer's straight RGB, and then mixed back
/// with the original pixel by `blend`.
pub(crate) fn lens_flare(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let brightness = number(values, 0).max(0.0);
    let blend = number(values, 2).clamp(0.0, 1.0);
    if brightness <= 1e-5 || blend >= 1.0 - 1e-5 {
        return;
    }
    let center = point(values, 1);
    let optic = choice(values, 3);
    let Some(bounds) = space.bounds else {
        return;
    };
    let w = (bounds.x1 - bounds.x0) as f32;
    let h = (bounds.y1 - bounds.y0) as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mid = [
        ((bounds.x0 + bounds.x1) * 0.5) as f32,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
    ];
    let axis = [mid[0] - center[0], mid[1] - center[1]];
    let has_axis = axis[0] * axis[0] + axis[1] * axis[1] > 1e-6;
    let diag = w.hypot(h).max(1.0);
    let radius_scale = brightness.clamp(0.35, 2.5);
    let scale = (diag * 0.28 * radius_scale).max(8.0);
    let amp = brightness.sqrt();
    let keep = 1.0 - blend;
    let profile = match optic {
        // prime-35
        1 => LensOptic {
            core_amp: 1.15,
            core_decay: 7.5,
            core_tint: [1.0, 0.94, 0.86],
            corona_amp: 0.40,
            corona_decay: 2.4,
            corona_tint: [1.0, 0.94, 0.86],
            halo_tint: [1.0, 0.65, 0.35],
            spikes: 8.0,
            spike_strength: 0.32,
            ring_radius: 0.55,
            ring_strength: 0.14,
            ghosts: [
                LensGhost {
                    t: 0.55,
                    rad_frac: 0.045,
                    tint: [0.45, 0.85, 0.55],
                    strength: 0.16,
                    rim_strength: 0.45,
                },
                LensGhost {
                    t: 1.15,
                    rad_frac: 0.075,
                    tint: [0.95, 0.65, 0.30],
                    strength: 0.14,
                    rim_strength: 0.45,
                },
                LensGhost {
                    t: 1.55,
                    rad_frac: 0.035,
                    tint: [0.35, 0.65, 1.0],
                    strength: 0.12,
                    rim_strength: 0.45,
                },
                LensGhost {
                    t: -0.30,
                    rad_frac: 0.055,
                    tint: [1.0, 0.45, 0.35],
                    strength: 0.10,
                    rim_strength: 0.45,
                },
            ],
        },
        // prime-105
        2 => LensOptic {
            core_amp: 1.45,
            core_decay: 8.0,
            core_tint: [0.88, 0.95, 1.0],
            corona_amp: 0.70,
            corona_decay: 2.6,
            corona_tint: [0.95, 0.90, 1.0],
            halo_tint: [0.95, 0.90, 1.0],
            spikes: 0.0,
            spike_strength: 0.0,
            ring_radius: 0.55,
            ring_strength: 0.0,
            ghosts: [
                LensGhost {
                    t: 0.60,
                    rad_frac: 0.045,
                    tint: [0.85, 0.70, 1.0],
                    strength: 0.04,
                    rim_strength: 0.0,
                },
                LensGhost {
                    t: 1.25,
                    rad_frac: 0.065,
                    tint: [0.60, 0.75, 1.0],
                    strength: 0.032,
                    rim_strength: 0.0,
                },
                LensGhost {
                    t: 1.70,
                    rad_frac: 0.045,
                    tint: [0.95, 0.65, 0.85],
                    strength: 0.028,
                    rim_strength: 0.0,
                },
                LensGhost {
                    t: -0.35,
                    rad_frac: 0.035,
                    tint: [0.75, 0.85, 1.0],
                    strength: 0.024,
                    rim_strength: 0.0,
                },
            ],
        },
        // zoom-50-300 (default)
        _ => LensOptic {
            core_amp: 1.15,
            core_decay: 7.5,
            core_tint: [1.0, 0.97, 0.90],
            corona_amp: 0.40,
            corona_decay: 2.4,
            corona_tint: [1.0, 0.97, 0.90],
            halo_tint: [1.0, 0.55, 0.30],
            spikes: 12.0,
            spike_strength: 0.32,
            ring_radius: 0.55,
            ring_strength: 0.14,
            ghosts: [
                LensGhost {
                    t: 0.50,
                    rad_frac: 0.04,
                    tint: [0.35, 0.85, 0.85],
                    strength: 0.15,
                    rim_strength: 0.45,
                },
                LensGhost {
                    t: 1.10,
                    rad_frac: 0.08,
                    tint: [0.95, 0.50, 0.30],
                    strength: 0.13,
                    rim_strength: 0.45,
                },
                LensGhost {
                    t: 1.60,
                    rad_frac: 0.05,
                    tint: [0.55, 0.45, 0.95],
                    strength: 0.11,
                    rim_strength: 0.45,
                },
                LensGhost {
                    t: -0.25,
                    rad_frac: 0.035,
                    tint: [0.95, 0.75, 0.35],
                    strength: 0.10,
                    rim_strength: 0.45,
                },
            ],
        },
    };
    let back = space.to_layer();
    each_in_layer(pixels, back, |p, under, _at| {
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        let r = dx.hypot(dy);
        let rn = r / scale;
        let core = (-rn * profile.core_decay).exp() * profile.core_amp;
        let corona = (-rn * profile.corona_decay).exp() * profile.corona_amp;
        let rays = if profile.spike_strength > 0.0 {
            let theta = dy.atan2(dx);
            let ray_mod = (theta * profile.spikes).cos().abs().powi(6);
            (-rn * 3.2).exp() * ray_mod * profile.spike_strength
        } else {
            0.0
        };
        let ring = if profile.ring_strength > 0.0 {
            let ring_d = (rn - profile.ring_radius).abs() * 9.0;
            (-ring_d * ring_d).exp() * profile.ring_strength
        } else {
            0.0
        };
        let halo = rays + ring;
        let mut f = [
            core * profile.core_tint[0]
                + corona * profile.corona_tint[0]
                + halo * profile.halo_tint[0],
            core * profile.core_tint[1]
                + corona * profile.corona_tint[1]
                + halo * profile.halo_tint[1],
            core * profile.core_tint[2]
                + corona * profile.corona_tint[2]
                + halo * profile.halo_tint[2],
        ];

        if has_axis {
            for g in &profile.ghosts {
                let gx = center[0] + axis[0] * g.t;
                let gy = center[1] + axis[1] * g.t;
                let gr = (diag * g.rad_frac * radius_scale).max(4.0);
                let gd = (p[0] - gx).hypot(p[1] - gy) / gr;
                if gd < 1.3 {
                    let disc = (1.0 - gd * gd).clamp(0.0, 1.0);
                    let rim = if g.rim_strength > 0.0 {
                        (-((gd - 0.85) * 6.0).powi(2)).exp() * g.rim_strength
                    } else {
                        0.0
                    };
                    let g_val = if g.rim_strength > 0.0 {
                        (disc * 0.55 + rim) * g.strength
                    } else {
                        disc * g.strength
                    };
                    f[0] += g_val * g.tint[0];
                    f[1] += g_val * g.tint[1];
                    f[2] += g_val * g.tint[2];
                }
            }
        }

        let a = under[3];
        if a <= 1e-6 {
            return under;
        }
        let inv_a = 1.0 / a;
        let mut out = [0.0f32; 4];
        for c in 0..3 {
            let u = (under[c] * inv_a).clamp(0.0, 1.0);
            let fc = (f[c] * amp).clamp(0.0, 1.0);
            let flared = u + fc - u * fc;
            let blended = u + (flared - u) * keep;
            out[c] = blended * a;
        }
        out[3] = a;
        out
    });
}

impl FractalNoise {
    /// How many octaves it sums.
    pub fn octaves(&self) -> u32 {
        self.complexity.ceil() as u32
    }

    /// The level at `[x, y]`, in the layer's coordinates.
    pub fn at(&self, [x, y]: [f32; 2]) -> f32 {
        let (sin, cos) = self.rotation.sin_cos();
        let (dx, dy) = (x - self.offset[0], y - self.offset[1]);
        let mut p = [
            (dx * cos + dy * sin) / self.scale[0],
            (-dx * sin + dy * cos) / self.scale[1],
        ];
        // Pivot in noise-cell space when scaling sub-octaves about the layer's centre.
        let pivot = if self.center_subscale {
            let (cdx, cdy) = (
                self.layer_center[0] - self.offset[0],
                self.layer_center[1] - self.offset[1],
            );
            [
                (cdx * cos + cdy * sin) / self.scale[0],
                (-cdx * sin + cdy * cos) / self.scale[1],
            ]
        } else {
            [0.0, 0.0]
        };
        let (sub_sin, sub_cos) = self.sub_rotation.sin_cos();
        let turbulent = matches!(
            self.fractal,
            Fractal::TurbulentSmooth | Fractal::TurbulentBasic | Fractal::TurbulentSharp
        );
        let warp = Warp::of(self.fractal);
        let (mut sum, mut total, mut weight) = (0.0f32, 0.0f32, 1.0f32);
        let mut max_val = 0.0f32;
        let mut prev_n = 1.0f32;
        let octaves = self.octaves();
        for octave in 0..octaves {
            // The last octave weighs by the fraction of complexity left.
            let share = (self.complexity - octave as f32).min(1.0);
            let raw_n = value_noise(
                [p[0], p[1], self.evolution],
                self.seed.wrapping_add(octave),
                self.kind as usize,
            );
            let n = match self.fractal {
                Fractal::Rocky => {
                    let r = 1.0 - (2.0 * raw_n - 1.0).abs();
                    r * r
                }
                Fractal::Cloudy => {
                    let r = 1.0 - (2.0 * raw_n - 1.0).abs();
                    r * r * (3.0 - 2.0 * r)
                }
                Fractal::SmallBumps => {
                    let r = 1.0 - (2.0 * raw_n - 1.0).abs();
                    r * r * r
                }
                Fractal::Strings => 1.0 - (2.0 * raw_n - 1.0).abs().powf(0.45),
                Fractal::Threads => (1.0 - (2.0 * raw_n - 1.0).abs()).powi(4),
                _ if turbulent => (2.0 * raw_n - 1.0).abs(),
                _ => raw_n,
            };
            let w = match self.fractal {
                Fractal::Terrain if octave > 0 => weight * prev_n.clamp(0.05, 1.0),
                Fractal::Subscale if octave > 0 => weight * 1.25,
                _ => weight,
            };
            if self.fractal == Fractal::Max {
                max_val = max_val.max(n * (1.0 - 0.15 * octave as f32).max(0.2) * share);
            }
            sum += n * w * share;
            total += w * share;
            prev_n = n;
            weight *= self.influence;
            let mut scaled = [
                pivot[0] + (p[0] - pivot[0]) / self.scaling,
                pivot[1] + (p[1] - pivot[1]) / self.scaling,
            ];
            // A warping type moves the next octave by the level so far.
            if let Some(warp) = warp {
                let basis = match self.fractal {
                    Fractal::Dynamic => raw_n,
                    _ => sum / total.max(f32::EPSILON),
                };
                let [wx, wy] = warp.by(basis);
                scaled = [scaled[0] + wx, scaled[1] + wy];
            }
            p = [
                scaled[0] * sub_cos + scaled[1] * sub_sin + self.sub_offset[0] / NOISE_CELL,
                -scaled[0] * sub_sin + scaled[1] * sub_cos + self.sub_offset[1] / NOISE_CELL,
            ];
        }
        let mut v = if self.fractal == Fractal::Max {
            max_val
        } else if total > 0.0 {
            sum / total
        } else {
            0.5
        };
        if self.fractal == Fractal::TurbulentSmooth {
            // Turbulent smooth: the creases rounded off.
            v = v * v * (3.0 - 2.0 * v);
        } else if self.fractal == Fractal::TurbulentSharp {
            v = v.sqrt();
        }
        // Inverted before the contrast and brightness, which then shape the
        // inverted level: a dark, contrasted field keeps its bright lines.
        let v = if self.invert { 1.0 - v } else { v };
        let v = (v - 0.5) * self.contrast + 0.5 + self.brightness;
        match self.overflow {
            Overflow::SoftClamp => 1.0 / (1.0 + (-4.0 * (v - 0.5)).exp()),
            Overflow::WrapBack => {
                let t = v.rem_euclid(2.0);
                if t > 1.0 { 2.0 - t } else { t }
            }
            Overflow::Clip => v.clamp(0.0, 1.0),
        }
    }
}

/// How a warping fractal type moves each octave after the first: by the
/// level of the octaves before it, in cells of the next octave, so its
/// detail follows the shapes of the larger ones.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Warp {
    /// `smeary`: along the noise's own x axis, by up to one cell either
    /// way, which drags the detail into streaks across.
    Smear,
    /// `swirly`: half a cell in a direction that turns once around as the
    /// level runs from 0 to 1, which curls the detail around the larger
    /// shapes.
    Swirl,
}

impl Warp {
    /// The warp of the fractal type `fractal`, if it warps.
    fn of(fractal: Fractal) -> Option<Warp> {
        match fractal {
            Fractal::Smeary | Fractal::Dynamic | Fractal::DynamicProgressive => Some(Warp::Smear),
            Fractal::Swirly | Fractal::DynamicTwist => Some(Warp::Swirl),
            _ => None,
        }
    }

    /// How far it moves the next octave, at `level` so far, 0 to 1.
    fn by(self, level: f32) -> [f32; 2] {
        match self {
            Warp::Smear => [2.0 * level - 1.0, 0.0],
            Warp::Swirl => {
                let (sin, cos) = (std::f32::consts::TAU * level).sin_cos();
                [0.5 * cos, 0.5 * sin]
            }
        }
    }
}

/// Value noise at `p`, 0 to 1, between lattice values blended as `kind`
/// says: 0 `spline`, 1 `soft-linear`, 2 `linear` or 3 `block`.
pub(crate) fn value_noise(p: [f32; 3], seed: u32, kind: usize) -> f32 {
    let cell = p.map(f32::floor);
    let f: [f32; 3] = std::array::from_fn(|i| p[i] - cell[i]);
    let at = cell.map(|c| c as i32);
    if kind == 3 {
        return lattice(at, seed);
    }
    let ease = |t: f32| match kind {
        0 => t * t * t * (t * (t * 6.0 - 15.0) + 10.0),
        1 => t * t * (3.0 - 2.0 * t),
        _ => t,
    };
    let w = f.map(ease);
    // Wrapping, as a release build adds: a cell far out saturates at the
    // largest i32, and its neighbour wraps round.
    let corner = |dx: i32, dy: i32, dz: i32| {
        lattice(
            [
                at[0].wrapping_add(dx),
                at[1].wrapping_add(dy),
                at[2].wrapping_add(dz),
            ],
            seed,
        )
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let plane = |dz: i32| {
        lerp(
            lerp(corner(0, 0, dz), corner(1, 0, dz), w[0]),
            lerp(corner(0, 1, dz), corner(1, 1, dz), w[0]),
            w[1],
        )
    };
    lerp(plane(0), plane(1), w[2])
}

/// A lattice point's value, 0 to 1, hashed from its coordinates and seed.
pub(crate) fn lattice([x, y, z]: [i32; 3], seed: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9)
        ^ (x as u32).wrapping_mul(0x85EB_CA6B)
        ^ (y as u32).wrapping_mul(0xC2B2_AE35)
        ^ (z as u32).wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// `beam`'s plan: a straight beam along a line, in place of the layer or
/// over it, kept to the layer's box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beam {
    /// From the layer's own coordinates to pixels of the grid.
    pub transform: Affine,
    /// The layer's box, in its own coordinates, where the beam draws;
    /// `None` for everywhere.
    pub bounds: Option<Rect>,
    /// Whether the beam draws in place of the layer, rather than over it.
    pub alone: bool,
    /// The beam's stroke; `None` when it has not left `start` or has
    /// passed `end`.
    pub stroke: Option<BeamStroke>,
}

/// The stroke a [`Beam`] draws: thickness running along it, ends round,
/// edges faded, coloured from its middle to its edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeamStroke {
    /// Where its back is, in the layer's coordinates.
    pub from: Point,
    /// Where its front is, in the layer's coordinates.
    pub to: Point,
    /// How thick it is at `from` and at `to`, in px of the layer.
    pub thickness: [f64; 2],
    /// How much of its half thickness fades at its edges, 0 to 1.
    pub softness: f64,
    /// Its colour along its middle and at its edges, straight RGBA.
    pub colors: [[f32; 4]; 2],
}

/// [`Beam`] from `beam`'s values in `space`.
pub(crate) fn beam_plan(values: &[ParamValue], space: &Space) -> Beam {
    let (start, end) = (point(values, 0), point(values, 1));
    let (length, time) = (number(values, 2), number(values, 3));
    let front = (time * (1.0 + length)).clamp(0.0, 1.0);
    let back = (time * (1.0 + length) - length).clamp(0.0, 1.0);
    let (from, to) = (number(values, 4), number(values, 5));
    let perspective = choice(values, 10) == 1 && from > 0.0 && to > 0.0 && (from - to).abs() > 1e-4;
    let along = |k: f32| {
        let u = if perspective {
            let denom = (1.0 - k) * to + k * from;
            if denom.abs() > 1e-6 {
                (k * from / denom).clamp(0.0, 1.0)
            } else {
                k
            }
        } else {
            k
        };
        let u = f64::from(u);
        let at = |i: usize| f64::from(start[i]) + (f64::from(end[i]) - f64::from(start[i])) * u;
        Point::new(at(0), at(1))
    };
    let thickness = |k: f32| {
        let w = if perspective {
            let denom = (1.0 - k) * to + k * from;
            if denom.abs() > 1e-6 {
                (from * to) / denom
            } else {
                from + (to - from) * k
            }
        } else {
            from + (to - from) * k
        };
        f64::from(w)
    };
    let color = |i: usize| {
        let [r, g, b] = rgb(values, i);
        [r, g, b, alpha(values, i)]
    };
    Beam {
        transform: space.transform,
        bounds: space.bounds,
        alone: choice(values, 9) == 0,
        stroke: (front > back).then(|| BeamStroke {
            from: along(back),
            to: along(front),
            thickness: [thickness(back), thickness(front)],
            softness: f64::from(number(values, 6)),
            colors: [color(7), color(8)],
        }),
    }
}

/// `beam`: a straight beam along the line from `start` to `end`, `length`
/// of the line long, its front `time × (1 + length)` of the way along: at
/// `time` 0 it has not left `start`, at 1 its back has reached `end`, and
/// with `length` 1 it spans the whole line at `time` 0.5. Its thickness runs
/// from `start-thickness` at `start` to `end-thickness` at `end`, its ends
/// are round, and its edges fade over `softness` of its half thickness, from
/// `inside-color` along its middle to `outside-color` at its edges. It
/// draws in place of the layer, or over it with `composite` on, kept to
/// the layer's box. See [`Beam`].
pub(crate) fn beam(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Beam { alone, stroke, .. } = beam_plan(values, space);
    if alone {
        pixels.data_mut().fill([0.0; 4]);
    }
    let Some(stroke) = stroke else {
        return;
    };
    let [back, front] = stroke.thickness;
    let mut pen = Pen::new(
        pixels,
        space,
        back.max(front),
        stroke.softness,
        stroke.colors,
    );
    pen.beam(stroke.from, stroke.to, stroke.thickness);
}

#[cfg(test)]
#[path = "../tests/unit/generate.rs"]
mod tests;
