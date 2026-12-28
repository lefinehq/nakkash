//! Radial blurs: each pixel becomes the mean of the layer along a stretch
//! of the line through it that runs out from a centre (a zoom) or round it
//! (a spin), so what the layer drew streaks away from the centre or turns
//! about it.
//!
//! The mean is taken whole, not from a handful of samples: the layer is
//! read once along every line, one px apart, and the running sums of what
//! it read, and of what it read times where, give the mean over any
//! stretch of the line, flat or fading, in the same time whatever the
//! stretch's length ([`crate::line`], which the directional blur shares). A stretch of a ray reaching from a pixel at the edge
//! of a 4K frame to the centre costs what one of a few px does.
//!
//! The lines are rays one px apart where they are farthest from the
//! centre, for a zoom, or rings one px apart, for a spin. Each pixel takes
//! the mean along the two lines either side of it, mixed by how near it
//! lies to each, so what is read between them is read as a bilinear sample
//! is.
//!
//! What lies beyond the grid is nothing, or its edge pixels repeated
//! ([`Edges`]). Repeated, a line is read as far as any stretch on it
//! reaches, inside the grid or not: a ray from as near the centre as a
//! stretch ends to as far out as one ends, and a ring all the way round.

use std::f64::consts::TAU;

use vello_cpu::kurbo::{Point, Rect, Vec2};

use crate::blur::Edges;
use crate::colour::{choice, number};
use crate::effect::{ParamValue, Space};
pub use crate::line::{Fade, Stretch};
use crate::line::{Line, Pair, centre_of, ends, sample, sorted};
use crate::pixels::{Pixel, Pixels};

/// The point in `values[i]`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// Where the layer's pixels lie seen from the centre: the angles they
/// span, counterclockwise from the grid's x axis, and how near and far
/// they are.
#[derive(Debug, Clone, Copy)]
struct View {
    /// The first angle, in radians.
    from: f64,
    /// How wide the angles are: a whole turn when the centre is among the
    /// pixels.
    width: f64,
    /// The nearest a pixel is, in px.
    near: f64,
    /// The farthest a pixel is, in px.
    far: f64,
}

impl View {
    /// The view of the `width` by `height` grid from `centre`.
    fn of(width: f64, height: f64, centre: Point) -> View {
        let grid = Rect::new(0.0, 0.0, width, height);
        let corners = [
            Point::new(0.0, 0.0),
            Point::new(width, 0.0),
            Point::new(0.0, height),
            Point::new(width, height),
        ];
        let far = corners
            .iter()
            .map(|c| c.distance(centre))
            .fold(0.0, f64::max);
        if grid.contains(centre) {
            return View {
                from: 0.0,
                width: TAU,
                near: 0.0,
                far,
            };
        }
        let nearest = Point::new(centre.x.clamp(0.0, width), centre.y.clamp(0.0, height));
        // Outside the grid, the corners span less than half a turn about
        // the direction to the grid's middle.
        let middle = angle(grid.center() - centre);
        let turn = |v: Vec2| {
            let d = angle(v) - middle;
            d - TAU * ((d + std::f64::consts::PI) / TAU).floor()
        };
        let (low, high) = corners
            .iter()
            .map(|c| turn(*c - centre))
            .fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(d), h.max(d)));
        View {
            from: middle + low,
            width: high - low,
            near: nearest.distance(centre),
            far,
        }
    }

    /// Whether the angles go all the way round.
    fn whole(&self) -> bool {
        self.width >= TAU
    }
}

/// The rays a zoom reads on a grid: ray `j` runs out from the centre at
/// `from + j step` radians, counterclockwise from the grid's x axis as
/// drawn (y down), and is read at `samples` points one px apart from
/// `first` px out. Every pixel lies between rays `j` and `j + 1` for some
/// `j` below `count`, so rays `0` to `count` are read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rays {
    /// The first ray's angle, in radians.
    pub from: f64,
    /// The angle from one ray to the next, in radians.
    pub step: f64,
    /// How many spaces between rays the pixels fall in.
    pub count: usize,
    /// How far from the centre each ray's first sample is, in px: a whole
    /// number.
    pub first: f64,
    /// How many samples each ray takes.
    pub samples: usize,
    /// Whether the rays go all the way round, ray `count` lying on ray 0.
    pub whole: bool,
}

impl Rays {
    /// The rays from `view`: at most one px apart where the grid is
    /// farthest from the centre. They part a whole turn from the x axis
    /// into a power of two, so the same rays are read wherever the centre
    /// lies on the grid: only a grid that reaches past the next power of
    /// two reads others, twice as many ([D337]). Each reads from the
    /// nearest pixel's distance to the farthest's, and with `edges`
    /// repeated as far either way as `stretch` reaches from them.
    ///
    /// [D337]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D337-a-radial-blurs-rays-do-not-follow-the-grid.md
    fn of(view: &View, stretch: Stretch, edges: Edges) -> Rays {
        // In floats: seen from far enough off, a turn holds more rays than
        // a whole number counts, though the grid spans few of them.
        let turn = (TAU * view.far).max(1.0).log2().ceil().exp2();
        let step = TAU / turn;
        let (from, count) = if view.whole() {
            (0.0, turn as usize)
        } else {
            let before = (view.from / step).floor();
            let past = ((view.from + view.width) / step).ceil();
            (before * step, ((past - before) as usize).max(1))
        };
        let (inward, outward) = match edges {
            Edges::Transparent => (0.0, 0.0),
            Edges::Repeat | Edges::Mirror => reach(stretch),
        };
        let first = (view.near * (1.0 - inward).max(0.0)).floor();
        let last = view.far * (1.0 + outward);
        Rays {
            from,
            step,
            count,
            first,
            samples: (last.ceil() - first) as usize + 2,
            whole: view.whole(),
        }
    }

    /// Where the angle `a` falls among the rays: ray `j` at `j`.
    fn along(&self, a: f64) -> f64 {
        (a - self.from).rem_euclid(TAU) / self.step
    }
}

/// How far a zoom's `stretch` reaches from a pixel towards the centre and
/// away from it, as shares of the pixel's distance from the centre.
fn reach(stretch: Stretch) -> (f64, f64) {
    match stretch {
        Stretch::Behind(s) => (s.max(0.0), (-s).max(0.0)),
        Stretch::Across(s) => (s.abs() / 2.0, s.abs() / 2.0),
    }
}

/// The rings a spin reads on a grid: ring `k` has a radius of
/// `inner + k` px and a whole number of samples round it, about one px
/// apart. Every pixel lies between rings `k` and `k + 1` for some `k`
/// below `count`, so rings `0` to `count` are read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rings {
    /// The radius of ring 0, in px.
    pub inner: usize,
    /// How many spaces between rings the pixels fall in.
    pub count: usize,
    /// The first angle the grid spans from the centre, in radians.
    pub from: f64,
    /// How wide the angles it spans are: a whole turn when the centre is
    /// among the pixels.
    pub width: f64,
    /// Whether the grid spans a whole turn about the centre.
    pub whole: bool,
    /// Whether what lies beyond the grid is its edge pixels repeated, so
    /// that every ring is read all the way round.
    pub repeat: bool,
}

/// One ring of [`Rings`]: its coordinate is the angle in samples, sample
/// `k` read at `first + k` of it, and it repeats every `round` samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// Its radius, in px.
    pub radius: f64,
    /// How many samples a whole turn of it holds.
    pub round: usize,
    /// The angle from one sample to the next, in radians.
    pub step: f64,
    /// The coordinate of its first sample: a whole number.
    pub first: f64,
    /// How many samples it takes: the whole turn, or the part of it the
    /// grid spans and one more either side.
    pub samples: usize,
}

impl Rings {
    /// The rings from `view`, one px apart from the nearest pixel's
    /// distance to the farthest's, beyond the grid nothing or its `edges`
    /// repeated.
    fn of(view: &View, edges: Edges) -> Rings {
        let inner = view.near.floor() as usize;
        Rings {
            inner,
            count: view.far.ceil() as usize - inner + 1,
            from: view.from,
            width: view.width,
            whole: view.whole(),
            repeat: edges == Edges::Repeat,
        }
    }

    /// How many samples a whole turn of ring `k` holds.
    pub fn round(&self, k: usize) -> usize {
        ((TAU * (self.inner + k) as f64).ceil() as usize).max(1)
    }

    /// Ring `k`.
    pub fn ring(&self, k: usize) -> Ring {
        let n = self.round(k);
        let step = TAU / n as f64;
        let (first, samples) = match self.whole || self.repeat {
            true => (0.0, n),
            false => (
                (self.from / step).floor(),
                ((self.width / step).ceil() as usize + 2).min(n),
            ),
        };
        Ring {
            radius: (self.inner + k) as f64,
            round: n,
            step,
            first,
            samples,
        }
    }
}

/// The angle of `v`, counterclockwise from the grid's x axis as drawn
/// (y down), in radians.
fn angle(v: Vec2) -> f64 {
    (-v.y).atan2(v.x)
}

/// A zoom: every pixel the mean of its ray from `centre` over `stretch`,
/// a share of its distance from the centre, ending at the centre, with
/// nothing or the edge pixels beyond the grid (`edges`). Rays are one px
/// apart where the grid is farthest from the centre and are read one px
/// at a time.
pub(crate) fn zoom(pixels: &mut Pixels, centre: Point, stretch: Stretch, fade: Fade, edges: Edges) {
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let share = match stretch {
        Stretch::Behind(s) | Stretch::Across(s) => s,
    };
    if width == 0 || height == 0 || share.abs() < 1e-9 {
        return;
    }
    let view = View::of(width as f64, height as f64, centre);
    let geometry = Rays::of(&view, stretch, edges);
    let Rays {
        from,
        count: rays,
        step,
        first,
        samples: count,
        ..
    } = geometry;
    let along = |i: usize| geometry.along(angle(centre_of(i, width) - centre));
    let keys: Vec<u32> = (0..width * height)
        .map(|i| (along(i).floor().max(0.0) as usize).min(rays - 1) as u32)
        .collect();
    let (order, starts) = sorted(&keys, rays);
    let source = pixels.clone();
    let read = |line: &mut Line, j: usize| {
        let a = from + j as f64 * step;
        let (dx, dy) = (a.cos(), -a.sin());
        line.read(first, count, None, |r| {
            sample(&source, edges, centre.x + dx * r, centre.y + dy * r)
        });
    };
    let mut pair = Pair::new();
    let mut fars = Vec::with_capacity(2);
    let out = pixels.data_mut();
    for j in 0..rays {
        let range = starts[j]..starts[j + 1];
        if range.is_empty() {
            continue;
        }
        let (this, next) = pair.at(j, read);
        for &i in &order[range] {
            let i = i as usize;
            let r = centre_of(i, width).distance(centre);
            let t = (along(i) - j as f64).clamp(0.0, 1.0);
            ends(r, stretch, r * share, &mut fars);
            // A stretch ends at the centre: it does not cross it.
            for far in &mut fars {
                *far = far.max(0.0);
            }
            let (a, b) = (this.mean(r, &fars, fade), next.mean(r, &fars, fade));
            out[i] = std::array::from_fn(|c| (a[c] + (b[c] - a[c]) * t) as f32);
        }
    }
}

/// A spin: every pixel the mean of its ring about `centre` over
/// `stretch`, an angle in radians, with nothing or the edge pixels beyond
/// the grid (`edges`). Rings are one px apart and read one px at a time
/// along them.
pub(crate) fn spin(pixels: &mut Pixels, centre: Point, stretch: Stretch, fade: Fade, edges: Edges) {
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let turn = match stretch {
        Stretch::Behind(s) | Stretch::Across(s) => s,
    };
    if width == 0 || height == 0 || turn.abs() < 1e-9 {
        return;
    }
    let view = View::of(width as f64, height as f64, centre);
    let geometry = Rings::of(&view, edges);
    let Rings {
        inner,
        count: rings,
        ..
    } = geometry;
    let out_from = |i: usize| centre_of(i, width).distance(centre) - inner as f64;
    let keys: Vec<u32> = (0..width * height)
        .map(|i| (out_from(i).floor().max(0.0) as usize).min(rings - 1) as u32)
        .collect();
    let (order, starts) = sorted(&keys, rings);
    let source = pixels.clone();
    let round = |k: usize| geometry.round(k);
    let read = |line: &mut Line, k: usize| {
        let Ring {
            radius,
            round: n,
            step,
            first,
            samples: count,
        } = geometry.ring(k);
        line.read(first, count, Some(n as f64), |u| {
            let a = u * step;
            sample(
                &source,
                edges,
                centre.x + radius * a.cos(),
                centre.y - radius * a.sin(),
            )
        });
    };
    let mut pair = Pair::new();
    let mut fars = Vec::with_capacity(2);
    let out = pixels.data_mut();
    for k in 0..rings {
        let range = starts[k]..starts[k + 1];
        if range.is_empty() {
            continue;
        }
        let (this, next) = pair.at(k, read);
        let per_radian = [round(k) as f64 / TAU, round(k + 1) as f64 / TAU];
        for &i in &order[range] {
            let i = i as usize;
            let a = angle(centre_of(i, width) - centre);
            let t = (out_from(i) - k as f64).clamp(0.0, 1.0);
            let mut mean = |line: &Line, per_radian: f64| {
                let u = a * per_radian;
                ends(u, stretch, turn * per_radian, &mut fars);
                line.mean(u, &fars, fade)
            };
            let (a, b) = (mean(this, per_radian[0]), mean(next, per_radian[1]));
            out[i] = std::array::from_fn(|c| (a[c] + (b[c] - a[c]) * t) as f32);
        }
    }
}

/// Whether a radial blur streaks along rays or round rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadialKind {
    /// Along rays out from the centre.
    Zoom,
    /// Round rings about the centre.
    Spin,
}

/// `radial-blur`'s plan: every pixel the mean of the layer along a
/// stretch of its ray out from `centre` (a zoom) or its ring round it (a
/// spin), as `stretch` and `fade` say, with nothing or the edge pixels
/// beyond the grid (`edges`). A zoom's stretch is a share of each pixel's
/// distance from the centre, a spin's an angle in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialBlur {
    /// The centre, in px of the grid.
    pub centre: Point,
    /// Rays or rings.
    pub kind: RadialKind,
    /// Which way, and how far, each pixel's stretch reaches.
    pub stretch: Stretch,
    /// How the pixels of a stretch weigh in its mean.
    pub fade: Fade,
    /// What lies beyond the grid: nothing, or its edge pixels repeated.
    pub edges: Edges,
}

impl RadialBlur {
    /// The rays a zoom reads on a `width` by `height` grid.
    pub fn rays(&self, width: usize, height: usize) -> Rays {
        let view = View::of(width as f64, height as f64, self.centre);
        Rays::of(&view, self.stretch, self.edges)
    }

    /// The rings a spin reads on a `width` by `height` grid.
    pub fn rings(&self, width: usize, height: usize) -> Rings {
        Rings::of(
            &View::of(width as f64, height as f64, self.centre),
            self.edges,
        )
    }

    /// Whether it changes nothing: a stretch of no length.
    pub fn none(&self) -> bool {
        let reach = match self.stretch {
            Stretch::Behind(s) | Stretch::Across(s) => s,
        };
        reach.abs() < 1e-9
    }
}

/// [`RadialBlur`] from `radial-blur`'s values in `space`: `amount` a
/// percentage of each pixel's distance from `center` for a zoom, degrees
/// for a spin. `stretch` `behind` takes each pixel's mean back towards
/// the centre or clockwise, so the layer streaks outwards or
/// counterclockwise (the other way for a negative amount); `across` takes
/// it half each way. `fade` `linear` weighs the pixels of a stretch from
/// all at the pixel to none at its end. `edges` `repeat` reads the edge
/// pixels beyond the grid, where `transparent` reads nothing.
pub(crate) fn radial_blur_plan(values: &[ParamValue], space: &Space) -> RadialBlur {
    let amount = f64::from(number(values, 0));
    let [x, y] = point(values, 1);
    let centre = space.transform * Point::new(f64::from(x), f64::from(y));
    let fade = match choice(values, 4) {
        0 => Fade::Flat,
        _ => Fade::Linear,
    };
    let reach = match choice(values, 2) {
        0 => amount / 100.0,
        _ => amount.to_radians(),
    };
    let stretch = match choice(values, 3) {
        0 => Stretch::Behind(reach),
        _ => Stretch::Across(reach.abs()),
    };
    let kind = match choice(values, 2) {
        0 => RadialKind::Zoom,
        _ => RadialKind::Spin,
    };
    let edges = match choice(values, 5) {
        0 => Edges::Transparent,
        _ => Edges::Repeat,
    };
    RadialBlur {
        centre,
        kind,
        stretch,
        fade,
        edges,
    }
}

/// `radial-blur`: what the layer drew streaked along lines out from
/// `center` (`zoom`) or round it (`spin`), see [`radial_blur_plan`].
pub(crate) fn radial_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let RadialBlur {
        centre,
        kind,
        stretch,
        fade,
        edges,
    } = radial_blur_plan(values, space);
    match kind {
        RadialKind::Zoom => zoom(pixels, centre, stretch, fade, edges),
        RadialKind::Spin => spin(pixels, centre, stretch, fade, edges),
    }
}

/// Layer pixels along a ray over which a fast radial blur's carry falls by
/// `amount / 100`.
pub const FAST_RADIAL_STEP: f64 = 10.0;

/// How `radial-fast-blur` combines pixels outward along each ray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastRadialMode {
    /// Exponential moving average along each ray.
    Standard,
    /// Decayed channelwise maximum along each ray, keeping sharp highlights.
    Brightest,
    /// Decayed darkness absorption (`alpha - rgb`) along each ray.
    Darkest,
}

/// Two neighbouring rays kept ready while scanning pixels by angular bucket.
struct RayPair {
    this: (Vec<Pixel>, Option<usize>),
    next: (Vec<Pixel>, Option<usize>),
}

impl RayPair {
    fn new() -> Self {
        Self {
            this: (Vec::new(), None),
            next: (Vec::new(), None),
        }
    }

    fn at(&mut self, j: usize, read: impl Fn(&mut Vec<Pixel>, usize)) -> (&[Pixel], &[Pixel]) {
        if self.next.1 == Some(j) {
            std::mem::swap(&mut self.this, &mut self.next);
        }
        if self.this.1 != Some(j) {
            read(&mut self.this.0, j);
            self.this.1 = Some(j);
        }
        if self.next.1 != Some(j + 1) {
            read(&mut self.next.0, j + 1);
            self.next.1 = Some(j + 1);
        }
        (&self.this.0, &self.next.0)
    }
}

/// `radial-fast-blur`: carries pixels outward along rays from `center` with
/// exponential decay `amount / 100` per [`FAST_RADIAL_STEP`] layer px,
/// combined by `mode`.
pub(crate) fn radial_fast_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let amount = f64::from(number(values, 0));
    let [cx, cy] = point(values, 1);
    let mode = match choice(values, 2) {
        1 => FastRadialMode::Brightest,
        2 => FastRadialMode::Darkest,
        _ => FastRadialMode::Standard,
    };
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if width == 0 || height == 0 || !amount.is_finite() || amount <= 1e-6 {
        return;
    }
    let centre = space.transform * Point::new(f64::from(cx), f64::from(cy));
    let back = space.transform.inverse();
    let [ia, ib, ic, id, _, _] = back.as_coeffs();
    if !centre.x.is_finite()
        || !centre.y.is_finite()
        || !ia.is_finite()
        || !ib.is_finite()
        || !ic.is_finite()
        || !id.is_finite()
    {
        return;
    }
    let view = View::of(width as f64, height as f64, centre);
    if !view.far.is_finite() || !view.near.is_finite() {
        return;
    }
    let geometry = Rays::of(&view, Stretch::Behind(0.0), Edges::Transparent);
    let Rays {
        from,
        count: rays,
        step,
        first,
        samples,
        ..
    } = geometry;
    let share = (amount / 100.0).clamp(0.0, 1.0);
    let along = |i: usize| geometry.along(angle(centre_of(i, width) - centre));
    let keys: Vec<u32> = (0..width * height)
        .map(|i| (along(i).floor().max(0.0) as usize).min(rays - 1) as u32)
        .collect();
    let (order, starts) = sorted(&keys, rays);
    let source = pixels.clone();
    let read = |buf: &mut Vec<Pixel>, j: usize| {
        let a = from + j as f64 * step;
        let (dx, dy) = (a.cos(), -a.sin());
        let step_layer = (ia * dx + ic * dy).hypot(ib * dx + id * dy);
        let alpha = if share >= 1.0 {
            1.0
        } else if !step_layer.is_finite() || step_layer <= 0.0 {
            0.0
        } else {
            share.powf(step_layer / FAST_RADIAL_STEP)
        };
        buf.clear();
        buf.reserve(samples);
        let mut prev = [0.0f64; 4];
        let mut dark_prev = [0.0f64; 3];
        for k in 0..samples {
            let r = first + k as f64;
            let x = source
                .sample_repeating(centre.x + dx * r, centre.y + dy * r)
                .map(f64::from);
            let y = if k == 0 {
                // Keep uniform layers flat across the ray start.
                if mode == FastRadialMode::Darkest {
                    dark_prev = std::array::from_fn(|c| (x[3] - x[c]).max(0.0));
                }
                x
            } else {
                match mode {
                    FastRadialMode::Standard => {
                        std::array::from_fn(|c| (1.0 - alpha) * x[c] + alpha * prev[c])
                    }
                    FastRadialMode::Brightest => std::array::from_fn(|c| x[c].max(alpha * prev[c])),
                    FastRadialMode::Darkest => {
                        let y_a = x[3].max(alpha * prev[3]);
                        let mut out = [0.0f64; 4];
                        out[3] = y_a;
                        for c in 0..3 {
                            let d_in = (x[3] - x[c]).max(0.0);
                            let d_out = d_in.max(alpha * dark_prev[c]);
                            dark_prev[c] = d_out;
                            out[c] = (y_a - d_out).clamp(0.0, y_a);
                        }
                        out
                    }
                }
            };
            prev = y;
            buf.push(y.map(|v| v as f32));
        }
    };
    let mut pair = RayPair::new();
    let out = pixels.data_mut();
    for j in 0..rays {
        let range = starts[j]..starts[j + 1];
        if range.is_empty() {
            continue;
        }
        let (this, next) = pair.at(j, read);
        for &i in &order[range] {
            let i = i as usize;
            let r = centre_of(i, width).distance(centre);
            let t = (along(i) - j as f64).clamp(0.0, 1.0) as f32;
            let pos = (r - first).max(0.0);
            let k0 = (pos.floor() as usize).min(samples - 2);
            let rf = (pos - k0 as f64).clamp(0.0, 1.0) as f32;
            let a: [f32; 4] =
                std::array::from_fn(|c| this[k0][c] + (this[k0 + 1][c] - this[k0][c]) * rf);
            let b: [f32; 4] =
                std::array::from_fn(|c| next[k0][c] + (next[k0 + 1][c] - next[k0][c]) * rf);
            out[i] = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t);
        }
    }
}

/// `light-burst`: the layer turned into light rays streaming outward from
/// `center` (`CC Light Burst 2.5`, [D252], [D328]).
///
/// Only the rays are left, not the layer they come from. Every step along a
/// ray adds the same light whichever way `burst` weighs it, so `straight`,
/// which does not fade, is twice as bright as `fade`. `intensity` scales
/// the colour of the rays and not their alpha.
///
/// [D252]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D252-light-burst-casts-volumetric-radial-light-rays.md
/// [D328]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D328-light-burst-keeps-only-its-rays.md
pub(crate) fn light_burst(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let intensity = crate::colour::number(values, 0) / 100.0;
    let ray_len = crate::colour::number(values, 2) / 100.0;
    if intensity <= 0.0 || ray_len == 0.0 || pixels.width() == 0 || pixels.height() == 0 {
        return;
    }
    let [cx, cy] = match values[1] {
        ParamValue::Point(p) => {
            let q =
                space.transform * vello_cpu::kurbo::Point::new(f64::from(p[0]), f64::from(p[1]));
            [q.x as f32, q.y as f32]
        }
        _ => [pixels.width() as f32 * 0.5, pixels.height() as f32 * 0.5],
    };
    if !cx.is_finite() || !cy.is_finite() {
        return;
    }
    let tint = crate::colour::rgb(values, 3);
    let burst = crate::colour::choice(values, 4);
    let halo = crate::colour::choice(values, 5) == 1;
    let colorize = crate::colour::choice(values, 6) == 1;

    let src = pixels.clone();
    let (w, h) = (src.width() as usize, src.height() as usize);
    let data = src.data();
    let sample = |x: f32, y: f32| -> [f32; 4] {
        if !(x >= -1.0 && x < w as f32 && y >= -1.0 && y < h as f32) {
            return [0.0; 4];
        }
        let x0 = x.floor() as isize;
        let y0 = y.floor() as isize;
        if x0 < -1 || y0 < -1 || x0 >= w as isize || y0 >= h as isize {
            return [0.0; 4];
        }
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let get = |px: isize, py: isize| -> [f32; 4] {
            if px >= 0 && py >= 0 && px < w as isize && py < h as isize {
                data[py as usize * w + px as usize]
            } else {
                [0.0; 4]
            }
        };
        let p00 = get(x0, y0);
        let p10 = get(x0 + 1, y0);
        let p01 = get(x0, y0 + 1);
        let p11 = get(x0 + 1, y0 + 1);
        std::array::from_fn(|c| {
            let a = p00[c] + (p10[c] - p00[c]) * fx;
            let b = p01[c] + (p11[c] - p01[c]) * fx;
            a + (b - a) * fy
        })
    };

    const STEPS: usize = 32;
    // One over the weights of a ray that fades: `fade` and `center` add up
    // to half the steps, `straight` to all of them.
    const STEP_LIGHT: f32 = 2.0 / STEPS as f32;
    let span = ray_len.clamp(-2.0, 2.0);
    let max_dim = (w.max(h) as f32).max(1.0);
    crate::par::each(pixels.data_mut(), |i, dst| {
        let (x, y) = (i % w, i / w);
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let dx = px - cx;
        let dy = py - cy;
        let mut acc = [0.0f32; 4];
        for s in 0..STEPS {
            let t = (s as f32 + 0.5) / STEPS as f32;
            let (u, wt) = match burst {
                // straight: uniform along ray toward center
                1 => (1.0 - t * span, 1.0),
                // center: symmetric both ways
                2 => (1.0 + (t - 0.5) * span, 1.0 - (t - 0.5).abs() * 2.0),
                // fade (default): decays toward center
                _ => (1.0 - t * span, 1.0 - t),
            };
            let sp = sample(cx + dx * u - 0.5, cy + dy * u - 0.5);
            for c in 0..4 {
                acc[c] += sp[c] * wt;
            }
        }
        let halo_boost = if halo {
            1.0 + 0.35 * (-(dx.hypot(dy) / (max_dim * 0.25)).powi(2)).exp()
        } else {
            1.0
        };
        let light = STEP_LIGHT * halo_boost;
        let raw_alpha = acc[3] * light;
        let alpha = if raw_alpha.is_nan() {
            0.0
        } else {
            raw_alpha.clamp(0.0, 1.0)
        };
        for c in 0..3 {
            let ray = if colorize { acc[3] * tint[c] } else { acc[c] };
            let value = ray * light * intensity;
            dst[c] = if value.is_nan() {
                0.0
            } else {
                value.clamp(0.0, alpha)
            };
        }
        dst[3] = alpha;
    });
}

#[cfg(test)]
#[path = "../tests/unit/radial.rs"]
mod tests;
