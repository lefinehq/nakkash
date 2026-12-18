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

use vello_cpu::kurbo::{Affine, Point, Rect, Vec2};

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

    /// `a`, turned whole turns to lie at or past `from`.
    fn unwind(&self, a: f64) -> f64 {
        self.from + (a - self.from).rem_euclid(TAU)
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
    /// The rays from `view`: one px apart where the grid is farthest from
    /// the centre, a ray every 1/far radians. Each reads from the nearest
    /// pixel's distance to the farthest's, and with `edges` repeated as
    /// far either way as `stretch` reaches from them.
    fn of(view: &View, stretch: Stretch, edges: Edges) -> Rays {
        let rays = ((view.width * view.far).ceil() as usize).max(1);
        let (inward, outward) = match edges {
            Edges::Transparent => (0.0, 0.0),
            Edges::Repeat => reach(stretch),
        };
        let first = (view.near * (1.0 - inward).max(0.0)).floor();
        let last = view.far * (1.0 + outward);
        Rays {
            from: view.from,
            step: view.width / rays as f64,
            count: rays,
            first,
            samples: (last.ceil() - first) as usize + 2,
            whole: view.whole(),
        }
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
    let Rays {
        count: rays,
        step,
        first,
        samples: count,
        ..
    } = Rays::of(&view, stretch, edges);
    let along = |i: usize| (view.unwind(angle(centre_of(i, width) - centre)) - view.from) / step;
    let keys: Vec<u32> = (0..width * height)
        .map(|i| (along(i).floor().max(0.0) as usize).min(rays - 1) as u32)
        .collect();
    let (order, starts) = sorted(&keys, rays);
    let source = pixels.clone();
    let read = |line: &mut Line, j: usize| {
        let a = view.from + j as f64 * step;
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

/// `radial-fast-blur`'s plan: carries pixels outward along rays from
/// `center` with exponential decay `amount / 100` per
/// [`FAST_RADIAL_STEP`] layer px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialFastBlur {
    /// Blur strength; non-finite or `<= 1e-6` is a no-op.
    pub amount: f64,
    /// Blur centre in the layer's own coordinates.
    pub center: [f32; 2],
    /// How samples combine along each ray.
    pub mode: FastRadialMode,
}

/// Ray geometry for [`RadialFastBlur`] on a `width` by `height` grid under
/// `transform`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FastRadialLayout {
    /// Centre in grid pixels.
    pub centre: Point,
    /// Linear part of `transform.inverse()` (`[ia, ib, ic, id]`).
    pub inv_linear: [f64; 4],
    /// First ray angle in radians.
    pub view_from: f64,
    /// Angular span in radians.
    pub view_width: f64,
    /// First sample radius along each ray.
    pub first: f64,
    /// Number of angular intervals (`rays + 1` rays evaluated).
    pub rays: usize,
    /// Angular step between adjacent rays in radians.
    pub step: f64,
    /// Number of samples along each ray.
    pub samples: usize,
    /// Clamped `amount / 100.0` decay share per [`FAST_RADIAL_STEP`].
    pub share: f64,
}

impl RadialFastBlur {
    /// Computes the ray layout on a `width` by `height` grid under `transform`,
    /// returning `None` when the effect is a no-op or transforms are invalid.
    pub fn layout(
        &self,
        width: usize,
        height: usize,
        transform: Affine,
    ) -> Option<FastRadialLayout> {
        if width == 0 || height == 0 || !self.amount.is_finite() || self.amount <= 1e-6 {
            return None;
        }
        let centre = transform * Point::new(f64::from(self.center[0]), f64::from(self.center[1]));
        let back = transform.inverse();
        let [ia, ib, ic, id, _, _] = back.as_coeffs();
        if !centre.x.is_finite()
            || !centre.y.is_finite()
            || !ia.is_finite()
            || !ib.is_finite()
            || !ic.is_finite()
            || !id.is_finite()
        {
            return None;
        }
        let view = View::of(width as f64, height as f64, centre);
        if !view.far.is_finite() || !view.near.is_finite() {
            return None;
        }
        let rays = ((view.width * view.far).ceil() as usize).max(1);
        let step = view.width / rays as f64;
        let first = view.near.floor();
        let samples = ((view.far.ceil() - first) as usize + 2).max(2);
        let share = (self.amount / 100.0).clamp(0.0, 1.0);
        Some(FastRadialLayout {
            centre,
            inv_linear: [ia, ib, ic, id],
            view_from: view.from,
            view_width: view.width,
            first,
            rays,
            step,
            samples,
            share,
        })
    }
}

/// [`RadialFastBlur`] from `radial-fast-blur`'s values.
pub(crate) fn radial_fast_blur_plan(values: &[ParamValue]) -> RadialFastBlur {
    let mode = match choice(values, 2) {
        1 => FastRadialMode::Brightest,
        2 => FastRadialMode::Darkest,
        _ => FastRadialMode::Standard,
    };
    RadialFastBlur {
        amount: f64::from(number(values, 0)),
        center: point(values, 1),
        mode,
    }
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
    let plan = radial_fast_blur_plan(values);
    let mode = plan.mode;
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let Some(FastRadialLayout {
        centre,
        inv_linear: [ia, ib, ic, id],
        view_from,
        view_width,
        first,
        rays,
        step,
        samples,
        share,
    }) = plan.layout(width, height, space.transform)
    else {
        return;
    };
    let view = View {
        from: view_from,
        width: view_width,
        near: 0.0,
        far: 0.0,
    };
    let along = |i: usize| (view.unwind(angle(centre_of(i, width) - centre)) - view.from) / step;
    let keys: Vec<u32> = (0..width * height)
        .map(|i| (along(i).floor().max(0.0) as usize).min(rays - 1) as u32)
        .collect();
    let (order, starts) = sorted(&keys, rays);
    let source = pixels.clone();
    let read = |buf: &mut Vec<Pixel>, j: usize| {
        let a = view.from + j as f64 * step;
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

#[cfg(test)]
#[path = "../tests/unit/radial.rs"]
mod tests;
