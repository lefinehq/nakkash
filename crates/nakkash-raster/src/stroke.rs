//! `stroke`: draws a soft round brush along one mask outline (`along`) or
//! every mask on the layer (`all-masks`), sliced by `start` to `end` and
//! composited onto the original, onto transparent, or revealing the layer
//! ([D183]).
//!
//! [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-stroke-effect-draws-along-layer-mask-outlines.md

use std::sync::Arc;

use vello_cpu::kurbo::{Affine, BezPath, PathEl, Point, flatten};

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// How `stroke` combines its brush stroke with the layer's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintStyle {
    /// Composites the stroke over the layer's pixels.
    OnOriginal,
    /// Replaces the layer with the stroke alone on transparent pixels.
    OnTransparent,
    /// Keeps the layer's pixels only where the brush stroke passes.
    RevealOriginal,
}

impl PaintStyle {
    fn from_choice(choice: usize) -> PaintStyle {
        match choice {
            1 => PaintStyle::OnTransparent,
            2 => PaintStyle::RevealOriginal,
            _ => PaintStyle::OnOriginal,
        }
    }
}

/// `stroke`'s plan: brush colour, width, edge hardness, opacity, normalized
/// start/end trim range, dab spacing, multi-mask switches, and composite style
/// ([D183]).
///
/// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-stroke-effect-draws-along-layer-mask-outlines.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    /// Straight stroke colour (`[r, g, b]`), 0 to 1.
    pub color: [f32; 3],
    /// Brush diameter in layer px.
    pub width: f32,
    /// Brush edge hardness, 0 soft to 1 hard.
    pub hardness: f32,
    /// Brush opacity, 0 to 1.
    pub opacity: f32,
    /// Trim start fraction, 0 to 1.
    pub start: f32,
    /// Trim end fraction, 0 to 1.
    pub end: f32,
    /// Spacing between dabs as a fraction of brush diameter, 0 to 1.
    pub spacing: f32,
    /// Whether to stroke all masks on the layer rather than only `outline`.
    pub all_masks: bool,
    /// Whether `start..end` slices across paths sequentially (`true`) or each path alike (`false`).
    pub sequential: bool,
    /// How the stroke combines with the layer.
    pub style: PaintStyle,
}

/// [`Stroke`] from `stroke`'s parameter values.
pub(crate) fn stroke_plan(values: &[ParamValue]) -> Stroke {
    Stroke {
        color: rgb(values, 0),
        width: number(values, 1).max(0.0),
        hardness: number(values, 2).clamp(0.0, 1.0),
        opacity: number(values, 3).clamp(0.0, 1.0),
        start: number(values, 4).clamp(0.0, 1.0),
        end: number(values, 5).clamp(0.0, 1.0),
        spacing: number(values, 6).clamp(0.0, 1.0),
        all_masks: choice(values, 7) != 0,
        sequential: choice(values, 8) == 0,
        style: PaintStyle::from_choice(choice(values, 9)),
    }
}

/// A straight flattened segment in pixel-grid coordinates with cached bounding box.
#[derive(Clone, Copy)]
struct Seg {
    a: Point,
    b: Point,
    len: f64,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

impl Seg {
    fn new(a: Point, b: Point, len: f64) -> Seg {
        Seg {
            a,
            b,
            len,
            min_x: a.x.min(b.x),
            max_x: a.x.max(b.x),
            min_y: a.y.min(b.y),
            max_y: a.y.max(b.y),
        }
    }
}

/// Flattens `path` into grid-space polyline chains (one per move/subpath).
fn flatten_chains(path: &BezPath, transform: Affine) -> Vec<Vec<Seg>> {
    let mut chains = Vec::new();
    let mut current: Vec<Seg> = Vec::new();
    let mut start: Option<Point> = None;
    let mut prev: Option<Point> = None;

    flatten(&(transform * path), 0.1, |el| match el {
        PathEl::MoveTo(p) => {
            if !current.is_empty() {
                chains.push(std::mem::take(&mut current));
            }
            start = Some(p);
            prev = Some(p);
        }
        PathEl::LineTo(p) => {
            if let Some(a) = prev {
                let len = (p - a).hypot();
                if len > 1e-9 {
                    current.push(Seg::new(a, p, len));
                }
            }
            prev = Some(p);
        }
        PathEl::ClosePath => {
            if let (Some(a), Some(first)) = (prev, start) {
                let len = (first - a).hypot();
                if len > 1e-9 {
                    current.push(Seg::new(a, first, len));
                }
                prev = Some(first);
            }
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => unreachable!("flattened path has lines only"),
    });

    if !current.is_empty() {
        chains.push(current);
    }
    chains
}

/// Linearly interpolates between `a` and `b`.
fn lerp_point(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// Slices a contiguous chain sequence to `[lo_len, hi_len]` in grid px.
fn slice_chain(chain: &[Seg], lo_len: f64, hi_len: f64) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for seg in chain {
        let next = at + seg.len;
        let overlap_lo = lo_len.max(at);
        let overlap_hi = hi_len.min(next);
        if overlap_hi > overlap_lo + 1e-9 {
            let t0 = (overlap_lo - at) / seg.len;
            let t1 = (overlap_hi - at) / seg.len;
            let p0 = lerp_point(seg.a, seg.b, t0);
            let p1 = lerp_point(seg.a, seg.b, t1);
            let len = overlap_hi - overlap_lo;
            out.push(Seg::new(p0, p1, len));
        }
        at = next;
    }
    out
}

/// Collects sliced contiguous segment chains according to `sequential`.
fn sliced_chains(
    paths: &[&BezPath],
    transform: Affine,
    lo: f64,
    hi: f64,
    sequential: bool,
) -> Vec<Vec<Seg>> {
    let mut mask_chains: Vec<Vec<Vec<Seg>>> = Vec::with_capacity(paths.len());
    for path in paths {
        let chains = flatten_chains(path, transform);
        if !chains.is_empty() {
            mask_chains.push(chains);
        }
    }
    if mask_chains.is_empty() {
        return Vec::new();
    }

    let mut result = Vec::new();
    if sequential {
        let total: f64 = mask_chains
            .iter()
            .flat_map(|chains| chains.iter())
            .flat_map(|segs| segs.iter())
            .map(|s| s.len)
            .sum();
        if total <= 1e-9 {
            return result;
        }
        let target_lo = lo * total;
        let target_hi = hi * total;
        let mut cursor = 0.0;
        for chains in mask_chains {
            for segs in chains {
                let chain_len: f64 = segs.iter().map(|s| s.len).sum();
                let next = cursor + chain_len;
                let local_lo = (target_lo - cursor).max(0.0);
                let local_hi = (target_hi - cursor).min(chain_len);
                if local_hi > local_lo + 1e-9 {
                    let sliced = slice_chain(&segs, local_lo, local_hi);
                    if !sliced.is_empty() {
                        result.push(sliced);
                    }
                }
                cursor = next;
            }
        }
    } else {
        for chains in mask_chains {
            let mask_total: f64 = chains
                .iter()
                .flat_map(|segs| segs.iter())
                .map(|s| s.len)
                .sum();
            if mask_total <= 1e-9 {
                continue;
            }
            let target_lo = lo * mask_total;
            let target_hi = hi * mask_total;
            let mut cursor = 0.0;
            for segs in chains {
                let chain_len: f64 = segs.iter().map(|s| s.len).sum();
                let next = cursor + chain_len;
                let local_lo = (target_lo - cursor).max(0.0);
                let local_hi = (target_hi - cursor).min(chain_len);
                if local_hi > local_lo + 1e-9 {
                    let sliced = slice_chain(&segs, local_lo, local_hi);
                    if !sliced.is_empty() {
                        result.push(sliced);
                    }
                }
                cursor = next;
            }
        }
    }
    result
}

/// Shortest Euclidean distance squared from `p` to segment `(a, b)`.
fn seg_dist_sq(p: Point, a: Point, b: Point) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let apx = p.x - a.x;
    let apy = p.y - a.y;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-18 {
        return apx * apx + apy * apy;
    }
    let t = ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0);
    let dx = p.x - (a.x + abx * t);
    let dy = p.y - (a.y + aby * t);
    dx * dx + dy * dy
}

/// Places discrete circular dab centres every `step` px along `chain`.
fn dabs_along(chain: &[Seg], step: f64, out: &mut Vec<Point>) {
    let Some(first) = chain.first() else {
        return;
    };
    out.push(first.a);
    let mut next_at = step;
    let mut cursor = 0.0;
    for seg in chain {
        let next = cursor + seg.len;
        while next_at <= next + 1e-9 {
            let t = ((next_at - cursor) / seg.len).clamp(0.0, 1.0);
            out.push(lerp_point(seg.a, seg.b, t));
            next_at += step;
        }
        cursor = next;
    }
}

/// `stroke`: renders the mask outline stroke across `pixels` in `space`
/// ([D183]).
///
/// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-stroke-effect-draws-along-layer-mask-outlines.md
pub(crate) fn stroke(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = stroke_plan(values);
    let width = usize::from(pixels.width());
    let height = usize::from(pixels.height());
    if width == 0 || height == 0 {
        return;
    }

    let clear_or_noop = |pixels: &mut Pixels, style: PaintStyle| {
        if !matches!(style, PaintStyle::OnOriginal) {
            pixels.data_mut().fill([0.0; 4]);
        }
    };

    let lo = f64::from(plan.start.min(plan.end));
    let hi = f64::from(plan.start.max(plan.end));
    if plan.width <= 0.0 || plan.opacity <= 0.0 || (hi - lo) <= 1e-6 {
        clear_or_noop(pixels, plan.style);
        return;
    }

    let scale = space.transform.determinant().abs().sqrt();
    if !scale.is_finite() || scale <= 0.0 {
        clear_or_noop(pixels, plan.style);
        return;
    }

    let paths: Vec<&BezPath> = if plan.all_masks && !space.outlines.is_empty() {
        space.outlines.iter().map(Arc::as_ref).collect()
    } else {
        space.outline.iter().map(Arc::as_ref).collect()
    };
    if paths.is_empty() {
        clear_or_noop(pixels, plan.style);
        return;
    }

    let chains = sliced_chains(&paths, space.transform, lo, hi, plan.sequential);
    if chains.is_empty() {
        clear_or_noop(pixels, plan.style);
        return;
    }

    let d = f64::from(plan.width) * scale;
    let half = d / 2.0;
    let softness = f64::from(1.0 - plan.hardness);
    let fade = (half * softness * 2.0).max(1.0);
    let reach = half + fade * 0.5;
    let reach_sq = reach * reach;
    let step = f64::from(plan.spacing) * d;

    let mut dabs: Vec<Point> = Vec::new();
    let mut segs: Vec<Seg> = Vec::new();
    if step > (0.25 * d).max(0.5) {
        for chain in &chains {
            dabs_along(chain, step, &mut dabs);
        }
    } else {
        for chain in chains {
            segs.extend(chain);
        }
    }

    let back = space.transform.inverse();
    let bounds = space
        .bounds
        .filter(|_| back.as_coeffs().iter().all(|c| c.is_finite()));
    let [sr, sg, sb] = plan.color;

    par::rows(
        pixels.data_mut(),
        width,
        || (),
        |y, row, ()| {
            let cy = y as f64 + 0.5;
            let row_segs: Vec<&Seg> = segs
                .iter()
                .filter(|s| cy >= s.min_y - reach && cy <= s.max_y + reach)
                .collect();
            let row_dabs: Vec<Point> = dabs
                .iter()
                .copied()
                .filter(|c| (cy - c.y).abs() <= reach)
                .collect();

            for (x, p) in row.iter_mut().enumerate() {
                let cx = x as f64 + 0.5;
                let inside = bounds.is_none_or(|b| b.contains(back * Point::new(cx, cy)));
                let cover = if !inside {
                    0.0
                } else {
                    let center = Point::new(cx, cy);
                    let mut min_sq = f64::INFINITY;
                    for s in &row_segs {
                        if cx >= s.min_x - reach && cx <= s.max_x + reach {
                            let sq = seg_dist_sq(center, s.a, s.b);
                            if sq < min_sq {
                                min_sq = sq;
                            }
                        }
                    }
                    for &c in &row_dabs {
                        let dx = cx - c.x;
                        if dx.abs() <= reach {
                            let dy = cy - c.y;
                            let sq = dx * dx + dy * dy;
                            if sq < min_sq {
                                min_sq = sq;
                            }
                        }
                    }
                    if min_sq < reach_sq {
                        ((half - min_sq.sqrt()) / fade + 0.5).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                };

                let a = (cover as f32 * plan.opacity).clamp(0.0, 1.0);
                match plan.style {
                    PaintStyle::OnOriginal => {
                        if a > 0.0 {
                            let keep = 1.0 - a;
                            *p = [
                                sr * a + p[0] * keep,
                                sg * a + p[1] * keep,
                                sb * a + p[2] * keep,
                                a + p[3] * keep,
                            ];
                        }
                    }
                    PaintStyle::OnTransparent => {
                        *p = [sr * a, sg * a, sb * a, a];
                    }
                    PaintStyle::RevealOriginal => {
                        *p = [p[0] * a, p[1] * a, p[2] * a, p[3] * a];
                    }
                }
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/stroke.rs"]
mod tests;
