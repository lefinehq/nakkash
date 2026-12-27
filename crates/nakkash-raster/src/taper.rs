//! Strokes whose width changes along their length: taper and wave ([D124]).
//!
//! A tapered stroke is drawn as a fill of its outline, which [`outline`]
//! builds. Each line the stroke draws (an outline, or each dash of a dashed
//! one) is flattened to the tolerance the rasteriser strokes to, sampled
//! finely enough that its width between samples is straight to that
//! tolerance, and drawn as the union of convex pieces: a trapezoid per
//! stretch between samples, a wedge per corner on its outer side (the
//! stroke's join), and a cap per open end. Every piece winds the same way, so
//! filled by the `nonzero` rule they cover their union exactly, however
//! tightly the line turns: the inner side of a tight curve, where the edges
//! of a parallel outline would cross themselves and leave holes, is only
//! covered twice.
//!
//! [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md

use std::cell::Cell;
use std::f64::consts::{PI, TAU};

use vello_cpu::kurbo::{
    self, Affine, BezPath, CubicBez, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, QuadBez,
    Rect, Vec2,
};

use nakkash_format::Result;

use crate::style::{Cap, Join, StrokeStyle, named, row};

/// How a taper's lengths count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TaperUnits {
    /// Shares of the length of the line the stroke draws, 0 to 1.
    #[default]
    Share,
    /// Pixels, in the units the outline is given in.
    Px,
}

/// How a wave's length counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WaveUnits {
    /// Pixels from one crest to the next, in the units the outline is given in.
    #[default]
    Px,
    /// Crests along the whole line: its length is that many wavelengths.
    Cycles,
}

/// The taper units by the scene's names.
pub const TAPER_UNITS: &[(&str, TaperUnits, ())] =
    &[("share", TaperUnits::Share, ()), ("px", TaperUnits::Px, ())];

/// The wave units by the scene's names.
pub const WAVE_UNITS: &[(&str, WaveUnits, ())] =
    &[("px", WaveUnits::Px, ()), ("cycles", WaveUnits::Cycles, ())];

impl TaperUnits {
    /// The units called `name` in [`TAPER_UNITS`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the units.
    pub fn named(name: &str) -> Result<TaperUnits> {
        named(TAPER_UNITS, "taper units", name)
    }

    /// The units' name.
    pub fn name(self) -> &'static str {
        row(TAPER_UNITS, &self).0
    }
}

impl WaveUnits {
    /// The units called `name` in [`WAVE_UNITS`].
    ///
    /// # Errors
    /// An unknown-name diagnostic listing the units.
    pub fn named(name: &str) -> Result<WaveUnits> {
        named(WAVE_UNITS, "wave units", name)
    }

    /// The units' name.
    pub fn name(self) -> &'static str {
        row(WAVE_UNITS, &self).0
    }
}

/// One end of a taper: how the width ramps from that end of a line to the
/// stroke's full width.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TaperEnd {
    /// How far from the end the ramp reaches, in the taper's [`TaperUnits`];
    /// 0 is no ramp.
    pub length: f64,
    /// The width at the very end, a share of the stroke's width, 0 to 1.
    pub width: f64,
    /// The ramp's ease, −1 to 1: 0 is straight, towards 1 rounder (the width
    /// grows fast near the end and levels off), towards −1 more pointed.
    pub ease: f64,
}

/// A wave along a line: its width swells and narrows by a cosine.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wave {
    /// How deep the troughs are, a share of the width, 0 to 1; 0 is no wave.
    pub amount: f64,
    /// The length of one wave, in its [`WaveUnits`].
    pub wavelength: f64,
    /// What the wavelength counts.
    pub units: WaveUnits,
    /// How far along the wave the line starts, in degrees: a growing phase
    /// moves the crests back towards the line's start.
    pub phase: f64,
}

/// How a stroke's width changes along each line it draws.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Taper {
    /// The ramp at the line's start.
    pub start: TaperEnd,
    /// The ramp at the line's end.
    pub end: TaperEnd,
    /// What the two ramps' lengths count.
    pub units: TaperUnits,
    /// The wave over the whole line.
    pub wave: Wave,
}

/// The tolerance, in device px, that the rasteriser flattens strokes to
/// (`vello_common`'s `TOL`); a tapered outline is sampled to the same.
pub const DEVICE_TOLERANCE: f64 = 0.25;

/// The most samples one stretch between two flattened points is split into
/// by halving, as a depth: 2^16 samples, far past any width a frame shows.
const MOST_HALVINGS: u32 = 16;

/// The most points a polygon of an arc or a circle is given.
const MOST_ARC_POINTS: usize = 1024;

/// The tolerance in an outline's own units that comes to
/// [`DEVICE_TOLERANCE`] on the device under `transform`, as the rasteriser
/// works its stroke tolerance out: never coarser than the device tolerance
/// in the outline's units.
pub fn tolerance(transform: Affine) -> f64 {
    DEVICE_TOLERANCE / stretch(transform).max(1.0)
}

/// How far `transform` stretches a length the most: its largest singular
/// value.
pub(crate) fn stretch(transform: Affine) -> f64 {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    if !(a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite()) {
        return f64::INFINITY;
    }
    let scale = a.abs().max(b.abs()).max(c.abs()).max(d.abs());
    if scale == 0.0 {
        return 0.0;
    }
    let (a, b, c, d, factor) = if (1e-70..=1e70).contains(&scale) {
        (a, b, c, d, 1.0)
    } else {
        (a / scale, b / scale, c / scale, d / scale, scale)
    };
    let sum = a * a + b * b + c * c + d * d;
    let det = a * d - b * c;
    factor * ((sum + (sum * sum - 4.0 * det * det).max(0.0).sqrt()) / 2.0).sqrt()
}

/// The ramp from an end, `u` 0 at the end to 1 where the full width starts,
/// shaped by `ease`, −1 to 1. It runs from 0 to 1 and never falls.
///
/// A straight ramp blends towards a quarter circle as `ease` grows to 1 (a
/// rounded end, as wide as it can be early), and towards the quarter circle
/// turned the other way as `ease` falls to −1 (a pointed end, staying narrow
/// long).
///
/// ```
/// use nakkash_raster::taper::ramp;
/// assert_eq!(ramp(0.5, 0.0), 0.5);
/// assert!(ramp(0.5, 1.0) > 0.85);
/// assert!(ramp(0.5, -1.0) < 0.14);
/// ```
pub fn ramp(u: f64, ease: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    let ease = ease.clamp(-1.0, 1.0);
    if ease >= 0.0 {
        let round = (1.0 - (1.0 - u) * (1.0 - u)).max(0.0).sqrt();
        (1.0 - ease) * u + ease * round
    } else {
        let point = 1.0 - (1.0 - u * u).max(0.0).sqrt();
        (1.0 + ease) * u - ease * point
    }
}

impl TaperEnd {
    /// How far from its end the ramp reaches on a line `length` long.
    fn reach(&self, units: TaperUnits, length: f64) -> f64 {
        match units {
            TaperUnits::Share => self.length.clamp(0.0, 1.0) * length,
            TaperUnits::Px => self.length.max(0.0),
        }
    }

    /// The share of the full width `from_end` from this end, on a line
    /// whose ramp from this end reaches `reach`.
    fn share(&self, from_end: f64, reach: f64) -> f64 {
        if reach > 0.0 && from_end < reach {
            let width = self.width.clamp(0.0, 1.0);
            width + (1.0 - width) * ramp(from_end / reach, self.ease)
        } else {
            1.0
        }
    }

    /// Whether the ramp narrows a line at all.
    fn narrows(&self) -> bool {
        self.length > 0.0 && self.width < 1.0
    }
}

impl Wave {
    /// The length of one wave on a line `length` long, or `None` when the
    /// wave leaves the width as it is.
    fn wavelength(&self, length: f64) -> Option<f64> {
        let wavelength = match self.units {
            WaveUnits::Px => self.wavelength,
            WaveUnits::Cycles => length / self.wavelength,
        };
        (self.amount > 0.0 && wavelength.is_finite() && wavelength > 0.0).then_some(wavelength)
    }

    /// The share of the width the wave leaves `along` a line `length` long:
    /// 1 at a crest, `1 − amount` in a trough, a crest at the start with a
    /// phase of 0.
    ///
    /// ```
    /// use nakkash_raster::taper::{Wave, WaveUnits};
    /// let wave = Wave { amount: 0.5, wavelength: 20.0, units: WaveUnits::Px, phase: 0.0 };
    /// assert_eq!(wave.share(0.0, 100.0), 1.0);
    /// assert_eq!(wave.share(10.0, 100.0), 0.5);
    /// ```
    pub fn share(&self, along: f64, length: f64) -> f64 {
        match self.wavelength(length) {
            Some(wavelength) => {
                let angle = TAU * along / wavelength + self.phase.to_radians();
                1.0 - self.amount.min(1.0) * (1.0 - angle.cos()) / 2.0
            }
            None => 1.0,
        }
    }
}

impl Taper {
    /// Whether the taper changes a line at all: a ramp that narrows it, or
    /// a wave. A stroke whose taper does not is drawn as an untapered one.
    pub fn changes(&self) -> bool {
        self.start.narrows() || self.end.narrows() || self.wave.wavelength(1.0).is_some()
    }

    /// The share of the stroke's width `along` a line `length` long, 0 to 1:
    /// the narrower of the two ramps, where they overlap, times the wave.
    ///
    /// ```
    /// use nakkash_raster::taper::{Taper, TaperEnd};
    /// let taper = Taper {
    ///     start: TaperEnd { length: 0.5, ..TaperEnd::default() },
    ///     ..Taper::default()
    /// };
    /// assert_eq!(taper.share(0.0, 100.0), 0.0);
    /// assert_eq!(taper.share(25.0, 100.0), 0.5);
    /// assert_eq!(taper.share(75.0, 100.0), 1.0);
    /// ```
    pub fn share(&self, along: f64, length: f64) -> f64 {
        let start = self
            .start
            .share(along, self.start.reach(self.units, length));
        let end = self
            .end
            .share(length - along, self.end.reach(self.units, length));
        start.min(end) * self.wave.share(along, length)
    }

    /// Where the width's slope may jump on a line `length` long, strictly
    /// inside it: where each ramp meets the full width.
    fn knots(&self, length: f64) -> [f64; 2] {
        [
            self.start.reach(self.units, length),
            length - self.end.reach(self.units, length),
        ]
    }
}

/// The outline a stroke of `style` draws along `path` with `taper`, to be
/// filled by the `nonzero` rule, in `path`'s units, sampled to `tolerance`
/// in those units ([`tolerance`]).
///
/// The stroke's dashes cut `path` first, and each line that leaves (each
/// outline, or each dash) tapers along its own length. A closed outline
/// tapers from its first point around back to it, joined there by the
/// narrower of its two ends, with no caps.
pub fn outline(path: &BezPath, style: &StrokeStyle, taper: &Taper, tolerance: f64) -> BezPath {
    outline_in(path, style, taper, tolerance, View::EVERYTHING)
}

/// What a drawing shows of an outline: the map from the outline's units to
/// the px it is drawn on, and the rectangle of those px that is drawn
/// (D194).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// From the outline's units to px.
    pub transform: Affine,
    /// The px drawn, in those px.
    pub window: Rect,
}

impl View {
    /// A view that shows all of an outline wherever it lies.
    pub const EVERYTHING: View = View {
        transform: Affine::IDENTITY,
        window: Rect::new(
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::INFINITY,
        ),
    };
}

/// The most times the curves of one outline are halved, all together, to
/// find what of them a view shows (D194). A view that magnifies a path past
/// what the window can follow (a stroke wider than the window by many
/// times, a curve longer by many) runs out of halvings, and the pieces left
/// are sampled to [`FINEST_SHARE`].
const MOST_SPLITS: usize = 4096;

/// The finest a piece of a curve is sampled, as a share of its own size: a
/// piece is never cut into more than about a thousand lines, however fine
/// the tolerance (D194).
const FINEST_SHARE: f64 = 1.0 / (1u64 << 20) as f64;

/// The most wave knots one outline generates across all its visible stretches
/// (D434). Binds only when visible length spans far more waves than a frame
/// resolves or under an unbounded view / after [`MOST_SPLITS`] runs out.
const MOST_WAVE_KNOTS: usize = 32_768;

/// The most refinement halvings one outline adds in [`Pen::refine`] (D434).
const MOST_REFINES: usize = 65_536;

/// [`outline`] as `view` shows it (D194): what of `path` lies outside the
/// view's window by more than the stroke reaches is not sampled, so the
/// work is bounded by what the window shows, however far the view
/// magnifies the path. Each curve or line is halved until its pieces either
/// lie wholly in the window, are no larger than the window there, or lie
/// outside it; a piece outside counts towards the length the taper runs
/// along by its arc length, and draws nothing.
pub fn outline_in(
    path: &BezPath,
    style: &StrokeStyle,
    taper: &Taper,
    tolerance: f64,
    view: View,
) -> BezPath {
    let mut out = BezPath::new();
    let half = style.width / 2.0;
    if !(half > 0.0
        && half.is_finite()
        && tolerance > 0.0
        && tolerance.is_finite()
        && view.transform.as_coeffs().iter().all(|c| c.is_finite())
        && !view.window.x0.is_nan()
        && !view.window.y0.is_nan()
        && !view.window.x1.is_nan()
        && !view.window.y1.is_nan())
    {
        return out;
    }
    let dashed: BezPath;
    let source = match &style.dashes {
        Some(dashes) => {
            dashed = dash_in(path, style, dashes, view);
            &dashed
        }
        None => path,
    };
    // How far from its line the outline reaches at most: a mitre's point,
    // a square cap's corner.
    let reach = half * style.miter_limit.max(std::f64::consts::SQRT_2);
    let built = lines(source, tolerance, &Cull::new(view, reach));
    let total_visible: f64 = built
        .iter()
        .flat_map(|line| line.stretches.iter())
        .filter(|s| !s.hidden && s.length.is_finite())
        .map(|s| s.length)
        .sum();
    let pen = Pen {
        half,
        style,
        taper,
        tolerance,
        wave_knots: Cell::new(MOST_WAVE_KNOTS),
        refines: Cell::new(MOST_REFINES),
    };
    for line in &built {
        pen.line(line, total_visible, &mut out);
    }
    out
}

/// The most times the curves of one untapered or dashed stroke are halved, all
/// together, to find what of them a view shows ([D437]).
///
/// [D437]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D437-strokes-and-dashes-cull-to-their-view.md
const MOST_STROKE_SPLITS: usize = 65_536;

/// What of a stroked path a [`View`] needs the rasteriser to draw ([D437]).
///
/// [D437]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D437-strokes-and-dashes-cull-to-their-view.md
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SeenStroke {
    /// Nothing of the stroke reaches the view's window.
    Empty,
    /// The input path and style can be stroked unchanged.
    Original,
    /// A view-culled path to stroke; when `dashed` is true, visible runs have
    /// already been cut into dashes at their exact phases, so the caller must
    /// stroke with [`StrokeStyle::to_vello_undashed`].
    Culled { path: BezPath, dashed: bool },
}

/// Even dash pattern and period prepared for view-culled dashing.
struct DashSpec {
    offset: f64,
    lengths: Vec<f64>,
    period: f64,
}

/// One contiguous visible slice of a subpath.
struct StrokeRun {
    start_phase: f64,
    segs: Vec<PathSeg>,
    closed: bool,
}

/// Whether `view` has a finite transform and a non-empty, non-`NaN` window.
fn valid_view(view: View) -> bool {
    view.transform.as_coeffs().iter().all(|c| c.is_finite())
        && !view.window.x0.is_nan()
        && !view.window.y0.is_nan()
        && !view.window.x1.is_nan()
        && !view.window.y1.is_nan()
        && view.window.width() > 0.0
        && view.window.height() > 0.0
}

/// How far a stroke outline reaches from its centreline, in the path's units.
fn reach_in_units(style: &StrokeStyle) -> f64 {
    let miter = if style.miter_limit.is_finite() {
        style.miter_limit.max(1.0)
    } else {
        1.0
    };
    (style.width / 2.0) * miter.max(std::f64::consts::SQRT_2)
}

/// Inflates finite edges of `r` by `by` while keeping infinite edges intact.
fn inflate_rect(r: Rect, by: f64) -> Rect {
    let sub = |v: f64| if v.is_finite() { v - by } else { v };
    let add = |v: f64| if v.is_finite() { v + by } else { v };
    Rect::new(sub(r.x0), sub(r.y0), add(r.x1), add(r.y1))
}

/// Whether two rectangles do not intersect (touching edges count as meeting).
fn disjoint(a: Rect, b: Rect) -> bool {
    a.x1 < b.x0 || a.y1 < b.y0 || a.x0 > b.x1 || a.y0 > b.y1
}

/// Whether `outer` contains every edge of `inner`.
fn contains_rect(outer: Rect, inner: Rect) -> bool {
    inner.x0 >= outer.x0 && inner.y0 >= outer.y0 && inner.x1 <= outer.x1 && inner.y1 <= outer.y1
}

/// Overflow-safe Euclidean distance between `a` and `b`.
fn dist_safe(a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if dx.is_finite() && dy.is_finite() {
        dx.hypot(dy)
    } else {
        (0.5 * b.x - 0.5 * a.x).hypot(0.5 * b.y - 0.5 * a.y) * 2.0
    }
}

/// Overflow-safe linear interpolation between `a` and `b`.
fn lerp_safe(a: Point, b: Point, t: f64) -> Point {
    Point::new((1.0 - t) * a.x + t * b.x, (1.0 - t) * a.y + t * b.y)
}

/// Exact Liang-Barsky clip of finite segment `(a, b)` against finite `bounds`.
fn clip_line_to_rect(a: Point, b: Point, bounds: Rect) -> Option<(f64, f64)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let checks = [
        (-dx, a.x - bounds.x0),
        (dx, bounds.x1 - a.x),
        (-dy, a.y - bounds.y0),
        (dy, bounds.y1 - a.y),
    ];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((t0, t1))
}

/// Control points of `seg` mapped by `transform`, returning their bounding box
/// and whether every transformed coordinate is finite.
fn seg_dev_bounds(seg: PathSeg, transform: Affine) -> Option<(Rect, bool)> {
    let pts: &[Point] = match &seg {
        PathSeg::Line(l) => &[l.p0, l.p1],
        PathSeg::Quad(q) => &[q.p0, q.p1, q.p2],
        PathSeg::Cubic(c) => &[c.p0, c.p1, c.p2, c.p3],
    };
    let mut all_finite = true;
    let first = transform * pts[0];
    if !(pts[0].x.is_finite() && pts[0].y.is_finite() && first.x.is_finite() && first.y.is_finite())
    {
        all_finite = false;
    }
    if first.x.is_nan() || first.y.is_nan() {
        return None;
    }
    let mut rect = Rect::from_points(first, first);
    for &p in &pts[1..] {
        let tp = transform * p;
        if !(p.x.is_finite() && p.y.is_finite() && tp.x.is_finite() && tp.y.is_finite()) {
            all_finite = false;
        }
        if tp.x.is_nan() || tp.y.is_nan() {
            return None;
        }
        rect = rect.union_pt(tp);
    }
    Some((rect, all_finite))
}

/// Overflow-safe control polygon length of `seg`.
fn seg_poly_len(seg: PathSeg) -> f64 {
    let pts: &[Point] = match &seg {
        PathSeg::Line(l) => &[l.p0, l.p1],
        PathSeg::Quad(q) => &[q.p0, q.p1, q.p2],
        PathSeg::Cubic(c) => &[c.p0, c.p1, c.p2, c.p3],
    };
    pts.windows(2).map(|p| dist_safe(p[0], p[1])).sum()
}

/// Overflow-safe arc length of `seg` accurate to `arclen_tol`.
fn seg_arclen(seg: PathSeg, arclen_tol: f64) -> f64 {
    match seg {
        PathSeg::Line(l) => dist_safe(l.p0, l.p1),
        other => {
            let size = seg_poly_len(other);
            if size == 0.0 {
                0.0
            } else if !size.is_finite() {
                f64::INFINITY
            } else {
                other.arclen(arclen_tol.max(size * 1e-12))
            }
        }
    }
}

/// Single-pass transformed control-point bounding box of `path` and whether
/// every raw and transformed coordinate is finite.
fn path_dev_bounds(path: &BezPath, transform: Affine) -> Option<(Rect, bool)> {
    let mut rect: Option<Rect> = None;
    let mut all_finite = true;
    let mut visit = |p: Point| {
        let tp = transform * p;
        if !(p.x.is_finite() && p.y.is_finite() && tp.x.is_finite() && tp.y.is_finite()) {
            all_finite = false;
            return;
        }
        rect = Some(match rect {
            Some(r) => r.union_pt(tp),
            None => Rect::from_points(tp, tp),
        });
    };
    for el in path.iter() {
        match el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => visit(p),
            PathEl::QuadTo(p1, p2) => {
                visit(p1);
                visit(p2);
            }
            PathEl::CurveTo(p1, p2, p3) => {
                visit(p1);
                visit(p2);
                visit(p3);
            }
            PathEl::ClosePath => {}
        }
    }
    rect.map(|r| (r, all_finite))
}

/// Bounding box of a subpath's starting point and segments in device space.
fn subpath_dev_bounds(start: Point, segs: &[PathSeg], transform: Affine) -> (Rect, bool) {
    let ts = transform * start;
    let mut all_finite =
        start.x.is_finite() && start.y.is_finite() && ts.x.is_finite() && ts.y.is_finite();
    let mut rect = if ts.x.is_nan() || ts.y.is_nan() {
        Rect::ZERO
    } else {
        Rect::from_points(ts, ts)
    };
    let mut has_point = !(ts.x.is_nan() || ts.y.is_nan());
    for &seg in segs {
        match seg_dev_bounds(seg, transform) {
            Some((r, finite)) => {
                all_finite &= finite;
                rect = if has_point { rect.union(r) } else { r };
                has_point = true;
            }
            None => all_finite = false,
        }
    }
    (rect, all_finite)
}

/// Splits `path` into subpaths with explicit closing lines for SVG semantics.
fn split_subpaths(path: &BezPath) -> Vec<(Point, Vec<PathSeg>, bool)> {
    let mut out = Vec::new();
    let mut current: Option<(Point, Vec<PathSeg>)> = None;
    let mut start = Point::ZERO;
    let mut last = Point::ZERO;
    for el in path.iter() {
        match el {
            PathEl::MoveTo(p) => {
                if let Some((s, segs)) = current.take() {
                    out.push((s, segs, false));
                }
                start = p;
                last = p;
                current = Some((p, Vec::new()));
            }
            PathEl::LineTo(p) => {
                let (_, segs) = current.get_or_insert_with(|| (start, Vec::new()));
                segs.push(PathSeg::Line(kurbo::Line::new(last, p)));
                last = p;
            }
            PathEl::QuadTo(p1, p2) => {
                let (_, segs) = current.get_or_insert_with(|| (start, Vec::new()));
                segs.push(PathSeg::Quad(QuadBez::new(last, p1, p2)));
                last = p2;
            }
            PathEl::CurveTo(p1, p2, p3) => {
                let (_, segs) = current.get_or_insert_with(|| (start, Vec::new()));
                segs.push(PathSeg::Cubic(CubicBez::new(last, p1, p2, p3)));
                last = p3;
            }
            PathEl::ClosePath => {
                if let Some((s, mut segs)) = current.take() {
                    if last != s {
                        segs.push(PathSeg::Line(kurbo::Line::new(last, s)));
                    }
                    out.push((s, segs, true));
                }
                last = start;
            }
        }
    }
    if let Some((s, segs)) = current.take() {
        out.push((s, segs, false));
    }
    out
}

/// Appends `segs` to `out`, omitting a redundant closing `LineTo(start)` when
/// `closed` is true.
fn push_run_path(out: &mut BezPath, segs: &[PathSeg], closed: bool) {
    let Some(first) = segs.first() else {
        return;
    };
    let start = first.start();
    out.move_to(start);
    let end = if closed
        && let Some(PathSeg::Line(l)) = segs.last()
        && l.p1 == start
    {
        segs.len() - 1
    } else {
        segs.len()
    };
    let mut cursor = start;
    for &seg in &segs[..end] {
        if seg.start() != cursor {
            out.move_to(seg.start());
        }
        match seg {
            PathSeg::Line(l) => out.line_to(l.p1),
            PathSeg::Quad(q) => out.quad_to(q.p1, q.p2),
            PathSeg::Cubic(c) => out.curve_to(c.p1, c.p2, c.p3),
        }
        cursor = seg.end();
    }
    if closed {
        out.close_path();
    }
}

/// Whether `seg` has all finite control points.
fn seg_is_finite(seg: PathSeg) -> bool {
    let ok = |p: Point| p.x.is_finite() && p.y.is_finite();
    match seg {
        PathSeg::Line(l) => ok(l.p0) && ok(l.p1),
        PathSeg::Quad(q) => ok(q.p0) && ok(q.p1) && ok(q.p2),
        PathSeg::Cubic(c) => ok(c.p0) && ok(c.p1) && ok(c.p2) && ok(c.p3),
    }
}

/// Culls `path` under `style` to what `view` can show ([D437]), preserving
/// exact dash phases and closed-subpath seams.
///
/// [D437]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D437-strokes-and-dashes-cull-to-their-view.md
pub(crate) fn cull_stroke(path: &BezPath, style: &StrokeStyle, view: View) -> SeenStroke {
    cull_stroke_with(path, style, view, 0.0)
}

/// Culls a dashed stroke for [`outline_in`] while keeping visible dashes up to
/// the viewport's longer side whole so their taper ramps and cycle waves stay
/// intact ([D437]).
///
/// [D437]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D437-strokes-and-dashes-cull-to-their-view.md
fn dash_in(
    path: &BezPath,
    style: &StrokeStyle,
    dashes: &crate::style::Dashes,
    view: View,
) -> BezPath {
    let max_dash = dashes
        .lengths()
        .into_iter()
        .step_by(2)
        .fold(0.0_f64, f64::max);
    let side = view.window.width().max(view.window.height()).max(1.0);
    let scaled = max_dash * stretch(view.transform);
    let extra = if scaled.is_finite() {
        scaled.min(side)
    } else {
        0.0
    };
    match cull_stroke_with(path, style, view, extra) {
        SeenStroke::Empty => BezPath::new(),
        SeenStroke::Original => kurbo::dash(path.iter(), dashes.offset, &dashes.pattern).collect(),
        SeenStroke::Culled { path, .. } => path,
    }
}

/// Shared view culling core for untapered strokes, dashed strokes, and
/// pre-dashing inside [`outline_in`] ([D437]).
///
/// [D437]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D437-strokes-and-dashes-cull-to-their-view.md
fn cull_stroke_with(
    path: &BezPath,
    style: &StrokeStyle,
    view: View,
    extra_reach_px: f64,
) -> SeenStroke {
    let half = style.width / 2.0;
    if !(half > 0.0 && half.is_finite() && valid_view(view)) {
        return SeenStroke::Empty;
    }
    let dash_spec = match &style.dashes {
        Some(dashes) if !dashes.pattern.is_empty() => {
            let lengths = dashes.lengths();
            let period: f64 = lengths.iter().sum();
            if !(period > 0.0 && period.is_finite()) {
                return SeenStroke::Empty;
            }
            let offset = if dashes.offset.is_finite() {
                dashes.offset
            } else {
                0.0
            };
            Some(DashSpec {
                offset,
                lengths,
                period,
            })
        }
        _ => None,
    };
    let scale = stretch(view.transform);
    let reach_px = reach_in_units(style) * scale + 1.0 + extra_reach_px.max(0.0);
    let side = view.window.width().max(view.window.height()).max(1.0);
    let inflated_window = inflate_rect(view.window, reach_px);
    let raw_tol = tolerance(view.transform);
    let tol = if raw_tol.is_finite() && raw_tol > 0.0 {
        raw_tol
    } else {
        DEVICE_TOLERANCE
    };
    let dash_tol = dash_spec
        .as_ref()
        .map_or(tol, |d| tol.min(1e-6).min(d.period * 1e-4).max(1e-9));

    let Some((raw_dev, all_finite)) = path_dev_bounds(path, view.transform) else {
        return SeenStroke::Empty;
    };
    if all_finite {
        if disjoint(raw_dev, inflated_window) {
            return SeenStroke::Empty;
        }
        if contains_rect(view.window, raw_dev) {
            return SeenStroke::Original;
        }
        if dash_spec.is_none() && raw_dev.width().max(raw_dev.height()) <= side {
            return SeenStroke::Original;
        }
    }

    let subpaths = split_subpaths(path);
    let splits = Cell::new(MOST_STROKE_SPLITS);
    let mut changed = false;
    let mut kept_runs: Vec<StrokeRun> = Vec::new();
    let mut kept_dots: Vec<(Point, f64)> = Vec::new();
    let window_finite = view.window.x0.is_finite()
        && view.window.y0.is_finite()
        && view.window.x1.is_finite()
        && view.window.y1.is_finite()
        && inflated_window.x0.is_finite()
        && inflated_window.y0.is_finite()
        && inflated_window.x1.is_finite()
        && inflated_window.y1.is_finite();

    for (start, segs, closed) in subpaths {
        let start_phase = dash_spec
            .as_ref()
            .map_or(0.0, |d| d.offset.rem_euclid(d.period));
        if segs.is_empty() {
            if closed && start.x.is_finite() && start.y.is_finite() {
                let ts = view.transform * start;
                if ts.x.is_finite()
                    && ts.y.is_finite()
                    && !disjoint(Rect::from_points(ts, ts), inflated_window)
                {
                    kept_dots.push((start, start_phase));
                } else {
                    changed = true;
                }
            }
            continue;
        }
        let (sub_raw, sub_finite) = subpath_dev_bounds(start, &segs, view.transform);
        if sub_finite && disjoint(sub_raw, inflated_window) {
            changed = true;
            continue;
        }
        if sub_finite
            && (contains_rect(view.window, sub_raw)
                || (dash_spec.is_none() && sub_raw.width().max(sub_raw.height()) <= side))
        {
            kept_runs.push(StrokeRun {
                start_phase,
                segs,
                closed,
            });
            continue;
        }

        let mut runs: Vec<StrokeRun> = Vec::new();
        let mut in_run = false;
        let mut any_hidden = false;
        let mut first_seen = false;
        let mut first_kept = false;
        let mut last_kept = false;
        let mut phase = start_phase;
        let mut waiting: Vec<PathSeg> = segs.into_iter().rev().collect();

        let advance_phase = |phase: &mut f64, len: f64| {
            if let Some(d) = &dash_spec
                && len.is_finite()
                && len > 0.0
            {
                *phase = (*phase + len.rem_euclid(d.period)).rem_euclid(d.period);
            }
        };

        while let Some(seg) = waiting.pop() {
            if !seg_is_finite(seg) {
                changed = true;
                any_hidden = true;
                in_run = false;
                if !first_seen {
                    first_seen = true;
                    first_kept = false;
                }
                last_kept = false;
                continue;
            }
            if let PathSeg::Line(l) = seg {
                let ta = view.transform * l.p0;
                let tb = view.transform * l.p1;
                if window_finite
                    && ta.x.is_finite()
                    && ta.y.is_finite()
                    && tb.x.is_finite()
                    && tb.y.is_finite()
                    && (tb.x - ta.x).is_finite()
                    && (tb.y - ta.y).is_finite()
                {
                    match clip_line_to_rect(ta, tb, inflated_window) {
                        None => {
                            changed = true;
                            any_hidden = true;
                            in_run = false;
                            if !first_seen {
                                first_seen = true;
                                first_kept = false;
                            }
                            last_kept = false;
                            advance_phase(&mut phase, dist_safe(l.p0, l.p1));
                        }
                        Some((0.0, 1.0)) => {
                            if !in_run {
                                runs.push(StrokeRun {
                                    start_phase: phase,
                                    segs: Vec::new(),
                                    closed: false,
                                });
                                in_run = true;
                            }
                            runs.last_mut().unwrap().segs.push(seg);
                            if !first_seen {
                                first_seen = true;
                                first_kept = true;
                            }
                            last_kept = true;
                            advance_phase(&mut phase, dist_safe(l.p0, l.p1));
                        }
                        Some((t0, t1)) => {
                            changed = true;
                            let full = dist_safe(l.p0, l.p1);
                            if t0 > 0.0 {
                                any_hidden = true;
                                in_run = false;
                                if !first_seen {
                                    first_seen = true;
                                    first_kept = false;
                                }
                                advance_phase(&mut phase, full * t0);
                            }
                            let q0 = if t0 <= 0.0 {
                                l.p0
                            } else {
                                lerp_safe(l.p0, l.p1, t0)
                            };
                            let q1 = if t1 >= 1.0 {
                                l.p1
                            } else {
                                lerp_safe(l.p0, l.p1, t1)
                            };
                            if !in_run {
                                runs.push(StrokeRun {
                                    start_phase: phase,
                                    segs: Vec::new(),
                                    closed: false,
                                });
                                in_run = true;
                            }
                            runs.last_mut()
                                .unwrap()
                                .segs
                                .push(PathSeg::Line(kurbo::Line::new(q0, q1)));
                            if !first_seen {
                                first_seen = true;
                                first_kept = true;
                            }
                            last_kept = true;
                            advance_phase(&mut phase, full * (t1 - t0));
                            if t1 < 1.0 {
                                any_hidden = true;
                                in_run = false;
                                last_kept = false;
                                advance_phase(&mut phase, full * (1.0 - t1));
                            }
                        }
                    }
                    continue;
                }
            }

            let Some((raw, _)) = seg_dev_bounds(seg, view.transform) else {
                changed = true;
                any_hidden = true;
                in_run = false;
                if !first_seen {
                    first_seen = true;
                    first_kept = false;
                }
                last_kept = false;
                continue;
            };
            let bounds = inflate_rect(raw, reach_px);
            if disjoint(bounds, view.window) {
                changed = true;
                any_hidden = true;
                in_run = false;
                if !first_seen {
                    first_seen = true;
                    first_kept = false;
                }
                last_kept = false;
                advance_phase(&mut phase, seg_arclen(seg, dash_tol));
            } else if contains_rect(inflated_window, raw) || raw.width().max(raw.height()) <= side {
                if !in_run {
                    runs.push(StrokeRun {
                        start_phase: phase,
                        segs: Vec::new(),
                        closed: false,
                    });
                    in_run = true;
                }
                runs.last_mut().unwrap().segs.push(seg);
                if !first_seen {
                    first_seen = true;
                    first_kept = true;
                }
                last_kept = true;
                advance_phase(&mut phase, seg_arclen(seg, dash_tol));
            } else {
                changed = true;
                let (first, second) = split_segment(seg);
                if splits.get() > 0 && (first != seg || second != seg) {
                    splits.set(splits.get() - 1);
                    waiting.push(second);
                    waiting.push(first);
                } else {
                    match seg {
                        PathSeg::Line(_) => {
                            any_hidden = true;
                            in_run = false;
                            if !first_seen {
                                first_seen = true;
                                first_kept = false;
                            }
                            last_kept = false;
                        }
                        curve => {
                            let size = seg_poly_len(curve);
                            let flat_tol = tol.max(size * FINEST_SHARE);
                            let el = match curve {
                                PathSeg::Quad(q) => PathEl::QuadTo(q.p1, q.p2),
                                PathSeg::Cubic(c) => PathEl::CurveTo(c.p1, c.p2, c.p3),
                                PathSeg::Line(_) => unreachable!(),
                            };
                            let mut prev = curve.start();
                            let mut lines = Vec::new();
                            kurbo::flatten([PathEl::MoveTo(prev), el], flat_tol, |el| {
                                if let PathEl::LineTo(p) = el {
                                    lines.push(PathSeg::Line(kurbo::Line::new(prev, p)));
                                    prev = p;
                                }
                            });
                            for l in lines.into_iter().rev() {
                                waiting.push(l);
                            }
                        }
                    }
                }
            }
        }

        if !any_hidden {
            if let Some(run) = runs.first_mut() {
                run.closed = closed;
            }
        } else if dash_spec.is_none() && closed && runs.len() > 1 && first_kept && last_kept {
            let head = runs.remove(0);
            runs.last_mut().unwrap().segs.extend(head.segs);
        }
        kept_runs.extend(runs);
    }

    if !changed {
        return SeenStroke::Original;
    }
    if kept_runs.is_empty() && kept_dots.is_empty() {
        return SeenStroke::Empty;
    }
    let mut out = BezPath::new();
    match dash_spec {
        None => {
            for run in &kept_runs {
                push_run_path(&mut out, &run.segs, run.closed);
            }
            for (dot, _) in kept_dots {
                out.move_to(dot);
                out.close_path();
            }
            SeenStroke::Culled {
                path: out,
                dashed: false,
            }
        }
        Some(dash) => {
            let mut run_path = BezPath::new();
            for run in &kept_runs {
                run_path.truncate(0);
                push_run_path(&mut run_path, &run.segs, run.closed);
                out.extend(kurbo::dash(run_path.iter(), run.start_phase, &dash.lengths));
            }
            for (dot, phase) in kept_dots {
                run_path.truncate(0);
                run_path.move_to(dot);
                run_path.close_path();
                out.extend(kurbo::dash(run_path.iter(), phase, &dash.lengths));
            }
            SeenStroke::Culled {
                path: out,
                dashed: true,
            }
        }
    }
}

/// One line a stroke draws, flattened: its points, without repeats, each
/// stretch between them, and whether it closes back to its first. A closed
/// line has a stretch more than it has points, the one back to the first.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    points: Vec<Point>,
    stretches: Vec<Stretch>,
    closed: bool,
}

/// One stretch of a [`Line`]: how long it is along the path, and whether
/// the view shows nothing of it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    length: f64,
    hidden: bool,
}

impl Line {
    fn at(p: Point) -> Line {
        Line {
            points: vec![p],
            stretches: Vec::new(),
            closed: false,
        }
    }

    /// Goes on to `p`: straight and seen, or past what the view hides,
    /// `length` long.
    fn to(&mut self, p: Point, length: Option<f64>) {
        let last = self.points[self.points.len() - 1];
        let stretch = match length {
            None if last == p => return,
            None => Stretch {
                length: (p - last).hypot(),
                hidden: false,
            },
            Some(length) => Stretch {
                length,
                hidden: true,
            },
        };
        self.points.push(p);
        self.stretches.push(stretch);
    }

    /// Closes it back to its first point.
    fn close(&mut self) {
        let first = self.points[0];
        if self.points.len() > 1 && self.points.last() == Some(&first) {
            // The stretch into the repeated first point becomes the one
            // back to it.
            self.points.pop();
        } else if self.points.len() > 1 {
            let last = self.points[self.points.len() - 1];
            self.stretches.push(Stretch {
                length: (first - last).hypot(),
                hidden: false,
            });
        }
        self.closed = self.points.len() > 1;
        if !self.closed {
            self.stretches.clear();
        }
    }
}

/// What of an outline's path a [`View`] cannot show.
struct Cull {
    view: View,
    /// How far the outline reaches from its line, in px.
    reach: f64,
    /// The larger side of the window, in px: a piece no larger is sampled
    /// whole.
    side: f64,
    /// How many more halvings this outline may make ([`MOST_SPLITS`]).
    splits: Cell<usize>,
}

/// What [`Cull`] makes of one piece of a curve.
enum Seen {
    /// Sampled whole.
    Whole,
    /// Outside the window, nothing of its outline drawn.
    Hidden,
    /// Halved again.
    Split,
}

/// The overflow-safe midpoint of `a` and `b`.
fn midpoint(a: Point, b: Point) -> Point {
    Point::new(0.5 * a.x + 0.5 * b.x, 0.5 * a.y + 0.5 * b.y)
}

/// Exact de Casteljau split of `segment` at `t = 0.5` without overflowing
/// `p1 - p0`.
fn split_segment(segment: PathSeg) -> (PathSeg, PathSeg) {
    match segment {
        PathSeg::Line(l) => {
            let m = midpoint(l.p0, l.p1);
            (
                PathSeg::Line(kurbo::Line::new(l.p0, m)),
                PathSeg::Line(kurbo::Line::new(m, l.p1)),
            )
        }
        PathSeg::Quad(q) => {
            let m01 = midpoint(q.p0, q.p1);
            let m12 = midpoint(q.p1, q.p2);
            let m = midpoint(m01, m12);
            (
                PathSeg::Quad(QuadBez::new(q.p0, m01, m)),
                PathSeg::Quad(QuadBez::new(m, m12, q.p2)),
            )
        }
        PathSeg::Cubic(c) => {
            let m01 = midpoint(c.p0, c.p1);
            let m12 = midpoint(c.p1, c.p2);
            let m23 = midpoint(c.p2, c.p3);
            let m012 = midpoint(m01, m12);
            let m123 = midpoint(m12, m23);
            let m = midpoint(m012, m123);
            (
                PathSeg::Cubic(CubicBez::new(c.p0, m01, m012, m)),
                PathSeg::Cubic(CubicBez::new(m, m123, m23, c.p3)),
            )
        }
    }
}

impl Cull {
    fn new(view: View, reach: f64) -> Cull {
        Cull {
            view,
            reach: reach * stretch(view.transform),
            side: view.window.width().max(view.window.height()),
            splits: Cell::new(MOST_SPLITS),
        }
    }

    /// What to make of a piece whose control points are `points`. Its
    /// outline lies in their hull, widened by the reach.
    fn piece(&self, points: &[Point]) -> Seen {
        let first = self.view.transform * points[0];
        let mut raw = Rect::from_points(first, first);
        for &p in &points[1..] {
            raw = raw.union_pt(self.view.transform * p);
        }
        if raw.x0.is_nan() || raw.y0.is_nan() || raw.x1.is_nan() || raw.y1.is_nan() {
            return Seen::Hidden;
        }
        let sub = |v: f64| if v.is_finite() { v - self.reach } else { v };
        let add = |v: f64| if v.is_finite() { v + self.reach } else { v };
        let bounds = Rect::new(sub(raw.x0), sub(raw.y0), add(raw.x1), add(raw.y1));
        let window = self.view.window;
        if bounds.x0 >= window.x0
            && bounds.y0 >= window.y0
            && bounds.x1 <= window.x1
            && bounds.y1 <= window.y1
        {
            Seen::Whole
        } else if bounds.x1 < window.x0
            || bounds.y1 < window.y0
            || bounds.x0 > window.x1
            || bounds.y0 > window.y1
        {
            Seen::Hidden
        } else if raw.width().max(raw.height()) <= self.side || self.splits.get() == 0 {
            Seen::Whole
        } else {
            self.splits.set(self.splits.get() - 1);
            Seen::Split
        }
    }

    /// Adds `segment` to `line`, its pieces the view shows flattened to
    /// `tolerance`.
    ///
    /// The halved pieces wait on the heap, the next one on top, so a piece
    /// halved [`MOST_SPLITS`] times deep takes no stack for each halving.
    fn segment(&self, segment: PathSeg, tolerance: f64, line: &mut Line) {
        let mut waiting = vec![segment];
        while let Some(segment) = waiting.pop() {
            self.piece_of(segment, tolerance, line, &mut waiting);
        }
    }

    /// Adds `segment` to `line` as [`Cull::segment`] does, or, when it is
    /// halved, puts its halves on `waiting`, the first on top.
    fn piece_of(
        &self,
        segment: PathSeg,
        tolerance: f64,
        line: &mut Line,
        waiting: &mut Vec<PathSeg>,
    ) {
        let points: &[Point] = match &segment {
            PathSeg::Line(l) => &[l.p0, l.p1],
            PathSeg::Quad(q) => &[q.p0, q.p1, q.p2],
            PathSeg::Cubic(c) => &[c.p0, c.p1, c.p2, c.p3],
        };
        if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
            return;
        }
        let end = points[points.len() - 1];
        // How long its control polygon is: no shorter than the piece.
        let size = points
            .windows(2)
            .map(|p| (p[1] - p[0]).hypot())
            .sum::<f64>();
        match (self.piece(points), segment) {
            (Seen::Hidden, segment) => {
                let len = match segment {
                    PathSeg::Line(_) => size,
                    other => {
                        // Below this an arc length is no finer than an `f64` holds.
                        let accuracy = tolerance.max(size * 1e-12);
                        other.arclen(accuracy)
                    }
                };
                line.to(end, Some(len));
            }
            (Seen::Whole, PathSeg::Line(_)) => line.to(end, None),
            (Seen::Whole, segment) => {
                let el = match segment {
                    PathSeg::Quad(QuadBez { p1, p2, .. }) => PathEl::QuadTo(p1, p2),
                    PathSeg::Cubic(CubicBez { p1, p2, p3, .. }) => PathEl::CurveTo(p1, p2, p3),
                    PathSeg::Line(_) => unreachable!(),
                };
                let tolerance = tolerance.max(size * FINEST_SHARE);
                kurbo::flatten([PathEl::MoveTo(points[0]), el], tolerance, |el| {
                    if let PathEl::LineTo(p) = el {
                        line.to(p, None);
                    }
                });
            }
            (Seen::Split, segment) => {
                let (first, second) = split_segment(segment);
                waiting.push(second);
                waiting.push(first);
            }
        }
    }
}

/// The lines of `path`, flattened to `tolerance` where `cull` lets them be
/// seen.
fn lines(path: &BezPath, tolerance: f64, cull: &Cull) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut current: Option<Line> = None;
    // Where a line drawn on after a close starts, as in SVG: the closed one's start.
    let mut start = Point::ZERO;
    let mut last = Point::ZERO;
    for el in path.iter() {
        let segment = match el {
            PathEl::MoveTo(p) => {
                lines.extend(current.take());
                start = p;
                last = p;
                if p.x.is_finite() && p.y.is_finite() {
                    current = Some(Line::at(p));
                }
                continue;
            }
            PathEl::ClosePath => {
                if let Some(mut line) = current.take() {
                    if last != start {
                        cull.segment(
                            PathSeg::Line(kurbo::Line::new(last, start)),
                            tolerance,
                            &mut line,
                        );
                    }
                    line.close();
                    lines.push(line);
                }
                last = start;
                continue;
            }
            PathEl::LineTo(p) => PathSeg::Line(kurbo::Line::new(last, p)),
            PathEl::QuadTo(p1, p2) => PathSeg::Quad(QuadBez::new(last, p1, p2)),
            PathEl::CurveTo(p1, p2, p3) => PathSeg::Cubic(CubicBez::new(last, p1, p2, p3)),
        };
        let line = current.get_or_insert_with(|| Line::at(start));
        cull.segment(segment, tolerance, line);
        last = segment.end();
    }
    lines.extend(current);
    lines
}

/// What draws one line's pieces.
struct Pen<'a> {
    half: f64,
    style: &'a StrokeStyle,
    taper: &'a Taper,
    tolerance: f64,
    wave_knots: Cell<usize>,
    refines: Cell<usize>,
}

impl Pen<'_> {
    /// Adds the pieces of `line` to `out`.
    fn line(&self, line: &Line, total_visible: f64, out: &mut BezPath) {
        let mut points = line.points.clone();
        if line.closed {
            points.push(points[0]);
        }
        let mut along = Vec::with_capacity(points.len());
        let mut length = 0.0;
        along.push(0.0);
        for stretch in &line.stretches {
            length += stretch.length;
            along.push(length);
        }
        if !length.is_finite() {
            return;
        }
        let radius = |s: f64| self.half * self.taper.share(s, length);
        if points.len() < 2 || length <= 0.0 {
            self.dot(points[0], radius(0.0), out);
            return;
        }
        if line.stretches.iter().all(|s| s.hidden) {
            return;
        }
        let directions: Vec<Option<Vec2>> = points
            .windows(2)
            .zip(&line.stretches)
            .map(|(pair, stretch)| {
                if stretch.hidden || !(stretch.length > 0.0 && stretch.length.is_finite()) {
                    return None;
                }
                let dir = (pair[1] - pair[0]).normalize();
                (dir.x.is_finite() && dir.y.is_finite()).then_some(dir)
            })
            .collect();
        let raw_ramps = self.taper.knots(length);
        let mut ramp_knots = [0.0; 2];
        let mut ramp_count = 0;
        for s in raw_ramps {
            if s > 0.0 && s < length && (ramp_count == 0 || ramp_knots[0] != s) {
                ramp_knots[ramp_count] = s;
                ramp_count += 1;
            }
        }
        if ramp_count == 2 && ramp_knots[1] < ramp_knots[0] {
            ramp_knots.swap(0, 1);
        }
        let ramp_knots = &ramp_knots[..ramp_count];
        let wave_step = self.taper.wave.wavelength(length).and_then(|wavelength| {
            let base = (wavelength / 8.0).max(self.tolerance);
            let floor = if total_visible.is_finite() {
                total_visible / MOST_WAVE_KNOTS as f64
            } else {
                f64::INFINITY
            };
            let step = base.max(floor);
            (step > 0.0 && step.is_finite()).then_some(step)
        });
        let width_tolerance = self.tolerance.max(self.half * FINEST_SHARE);
        for (k, pair) in points.windows(2).enumerate() {
            let Some(dir) = directions[k] else {
                continue;
            };
            let normal = dir.turn_90();
            let (from, to) = (along[k], along[k + 1]);
            if to <= from {
                let r = radius(from);
                if r > 0.0 && r.is_finite() {
                    polygon(
                        out,
                        &[
                            pair[0] + normal * r,
                            pair[1] + normal * r,
                            pair[1] - normal * r,
                            pair[0] - normal * r,
                        ],
                    );
                }
                continue;
            }
            let mut stops = vec![(from, radius(from))];
            let mut ramps = [0.0; 2];
            let mut r_len = 0;
            for &s in ramp_knots {
                if s > from && s < to {
                    ramps[r_len] = s;
                    r_len += 1;
                }
            }
            let ramps = &ramps[..r_len];
            let mut ri = 0;
            if let Some(step) = wave_step
                && self.wave_knots.get() > 0
            {
                let mut idx = (from / step).floor() + 1.0;
                if idx.is_finite() && idx >= 1.0 {
                    if idx > 1.0 && (idx - 1.0) * step > from {
                        idx -= 1.0;
                    }
                    let mut prev_s = from;
                    while self.wave_knots.get() > 0 {
                        let s = idx * step;
                        if !s.is_finite() || s >= to {
                            break;
                        }
                        if s > prev_s {
                            while ri < ramps.len() && ramps[ri] < s {
                                let rs = ramps[ri];
                                let pt = (rs, radius(rs));
                                self.refine(
                                    length,
                                    stops[stops.len() - 1],
                                    pt,
                                    0,
                                    width_tolerance,
                                    &mut stops,
                                );
                                stops.push(pt);
                                ri += 1;
                            }
                            let pt = (s, radius(s));
                            self.refine(
                                length,
                                stops[stops.len() - 1],
                                pt,
                                0,
                                width_tolerance,
                                &mut stops,
                            );
                            stops.push(pt);
                            while ri < ramps.len() && ramps[ri] <= s {
                                ri += 1;
                            }
                            prev_s = s;
                            self.wave_knots.set(self.wave_knots.get() - 1);
                        }
                        let next_idx = idx + 1.0;
                        if !next_idx.is_finite() || next_idx <= idx {
                            break;
                        }
                        idx = next_idx;
                    }
                }
            }
            while ri < ramps.len() {
                let rs = ramps[ri];
                let pt = (rs, radius(rs));
                self.refine(
                    length,
                    stops[stops.len() - 1],
                    pt,
                    0,
                    width_tolerance,
                    &mut stops,
                );
                stops.push(pt);
                ri += 1;
            }
            let end_pt = (to, radius(to));
            self.refine(
                length,
                stops[stops.len() - 1],
                end_pt,
                0,
                width_tolerance,
                &mut stops,
            );
            stops.push(end_pt);
            let at = |s: f64| pair[0] + dir * (s - from);
            for step in stops.windows(2) {
                let ((s0, r0), (s1, r1)) = (step[0], step[1]);
                let (p0, p1) = (at(s0), at(s1));
                polygon(
                    out,
                    &[
                        p0 + normal * r0,
                        p1 + normal * r1,
                        p1 - normal * r1,
                        p0 - normal * r0,
                    ],
                );
            }
        }
        let last = directions.len() - 1;
        // A join or cap beside a hidden stretch lies outside the window with it.
        for k in 1..=last {
            if let (Some(before), Some(after)) = (directions[k - 1], directions[k]) {
                self.join(points[k], before, after, radius(along[k]), out);
            }
        }
        if line.closed {
            if let (Some(before), Some(after)) = (directions[last], directions[0]) {
                let seam = radius(0.0).min(radius(length));
                self.join(points[0], before, after, seam, out);
            }
        } else {
            if let Some(first_dir) = directions[0] {
                self.cap(points[0], -first_dir, radius(0.0), out);
            }
            if let Some(last_dir) = directions[last] {
                self.cap(points[last + 1], last_dir, radius(length), out);
            }
        }
    }

    /// Adds the stops strictly between `a` and `b` on a line `length` long,
    /// each an along and a radius, so the radius between neighbours is
    /// straight to `width_tolerance`: a stretch whose middle is off the
    /// straight line between its ends is halved.
    fn refine(
        &self,
        length: f64,
        a: (f64, f64),
        b: (f64, f64),
        depth: u32,
        width_tolerance: f64,
        stops: &mut Vec<(f64, f64)>,
    ) {
        if depth >= MOST_HALVINGS || b.0 - a.0 <= self.tolerance * 1e-3 || self.refines.get() == 0 {
            return;
        }
        let s = 0.5 * a.0 + 0.5 * b.0;
        if !(s > a.0 && s < b.0) {
            return;
        }
        let r = self.half * self.taper.share(s, length);
        if !r.is_finite() || (r - 0.5 * (a.1 + b.1)).abs() <= width_tolerance {
            return;
        }
        self.refines.set(self.refines.get() - 1);
        self.refine(length, a, (s, r), depth + 1, width_tolerance, stops);
        stops.push((s, r));
        self.refine(length, (s, r), b, depth + 1, width_tolerance, stops);
    }

    /// Adds the stroke's join at `at`, where the line turns from `before`
    /// to `after`, `radius` wide on each side: a wedge on the outer side of
    /// the turn. A line that turns straight back is capped round there for
    /// a round join, and left as it is otherwise.
    fn join(&self, at: Point, before: Vec2, after: Vec2, radius: f64, out: &mut BezPath) {
        let (cross, dot) = (before.cross(after), before.dot(after));
        if !(radius > 0.0 && radius.is_finite()) || (cross == 0.0 && dot >= 0.0) {
            return;
        }
        if cross == 0.0 {
            if self.style.join == Join::Round {
                arc(
                    out,
                    at,
                    radius,
                    before.turn_90().atan2(),
                    -PI,
                    self.tolerance,
                );
            }
            return;
        }
        // The outer side is the one the line turns away from.
        let side = -cross.signum();
        let (from, to) = (before.turn_90() * side, after.turn_90() * side);
        match self.style.join {
            Join::Round => {
                let sweep = from.cross(to).atan2(from.dot(to));
                arc(out, at, radius, from.atan2(), sweep, self.tolerance);
            }
            Join::Miter | Join::Bevel => {
                // The miter reaches 1 / cos(half the turn) widths out.
                let half_turn_cos = ((1.0 + dot) / 2.0).max(0.0).sqrt();
                let mitered = self.style.join == Join::Miter
                    && half_turn_cos > 0.0
                    && 1.0 / half_turn_cos <= self.style.miter_limit;
                let mut corner = vec![at, at + from * radius];
                if mitered {
                    corner.push(at + (from + to).normalize() * (radius / half_turn_cos));
                }
                corner.push(at + to * radius);
                polygon(out, &corner);
            }
        }
    }

    /// Adds the stroke's cap at the open end `at`, facing `outward`,
    /// `radius` wide on each side.
    fn cap(&self, at: Point, outward: Vec2, radius: f64, out: &mut BezPath) {
        if !(radius > 0.0 && radius.is_finite()) {
            return;
        }
        let across = outward.turn_90();
        match self.style.cap {
            Cap::Butt => {}
            Cap::Round => arc(out, at, radius, across.atan2(), -PI, self.tolerance),
            Cap::Square => polygon(
                out,
                &[
                    at + across * radius,
                    at + (across + outward) * radius,
                    at + (outward - across) * radius,
                    at - across * radius,
                ],
            ),
        }
    }

    /// Adds what a line of no length draws at `at`, `radius` wide on each
    /// side: a dot for a round cap, a square along the axes for a square
    /// one, nothing for a butt cap.
    fn dot(&self, at: Point, radius: f64, out: &mut BezPath) {
        if radius > 0.0 && radius.is_finite() {
            match self.style.cap {
                Cap::Butt => {}
                Cap::Round => arc(out, at, radius, 0.0, TAU, self.tolerance),
                Cap::Square => self.cap(at, Vec2::new(1.0, 0.0), radius, out),
            }
        }
    }
}

/// Adds the pie slice about `centre` of `radius`, from the angle `start`
/// through `sweep` radians, as a polygon within `tolerance` of the circle.
fn arc(out: &mut BezPath, centre: Point, radius: f64, start: f64, sweep: f64, tolerance: f64) {
    if !(radius > 0.0 && radius.is_finite() && start.is_finite() && sweep.is_finite()) {
        return;
    }
    let step = if radius > tolerance {
        2.0 * (1.0 - tolerance / radius).clamp(-1.0, 1.0).acos()
    } else {
        PI / 2.0
    };
    let count = if step > 0.0 && step.is_finite() {
        ((sweep.abs() / step).ceil() as usize).clamp(1, MOST_ARC_POINTS)
    } else {
        MOST_ARC_POINTS
    };
    let mut points = Vec::with_capacity(count + 2);
    if sweep.abs() < TAU {
        points.push(centre);
    }
    points.extend((0..=count).map(|i| {
        let angle = start + sweep * i as f64 / count as f64;
        centre + Vec2::from_angle(angle) * radius
    }));
    polygon(out, &points);
}

/// Adds `points` to `out` as one closed polygon wound positively, or nothing
/// when they enclose no area.
fn polygon(out: &mut BezPath, points: &[Point]) {
    let area: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.to_vec2().cross(b.to_vec2()))
        .sum();
    if area.abs().partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return;
    }
    let mut ordered = points.iter().copied();
    let mut add = |points: &mut dyn Iterator<Item = Point>| {
        if let Some(first) = points.next() {
            out.move_to(first);
            for p in points {
                out.line_to(p);
            }
            out.close_path();
        }
    };
    if area > 0.0 {
        add(&mut ordered);
    } else {
        add(&mut ordered.rev());
    }
}

#[cfg(test)]
#[path = "../tests/unit/taper.rs"]
mod tests;
