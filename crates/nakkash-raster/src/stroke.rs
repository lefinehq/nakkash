//! Path stroke: paints circular brush dabs along a layer's mask outlines,
//! supporting sequential or per-subpath `start`/`end` trimming, spacing,
//! radial hardness falloff, layer-box masking, and `on-original`,
//! `on-transparent`, or `reveal` paint styles ([D186]).
//!
//! [D186]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D186-path-stroke-paints-brush-dabs-along-layer-masks.md

use vello_cpu::kurbo::{Affine, BezPath, PathEl, Point, Rect};

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// Flattened subpath in grid coordinates.
struct Subpath {
    points: Vec<Point>,
    closed: bool,
    cumulative: Vec<f64>,
    length: f64,
}

impl Subpath {
    fn from_points(mut points: Vec<Point>, closed: bool) -> Self {
        if closed
            && points.len() > 1
            && let Some(&first) = points.first()
            && points.last().is_some_and(|&last| last != first)
        {
            points.push(first);
        }
        let mut cumulative = vec![0.0; points.len()];
        for i in 1..points.len() {
            cumulative[i] = cumulative[i - 1] + (points[i] - points[i - 1]).hypot();
        }
        let length = *cumulative.last().unwrap_or(&0.0);
        Self {
            points,
            closed,
            cumulative,
            length,
        }
    }

    /// Returns the point at arc-length `dist` clamped to `[0, self.length]`.
    fn point_at(&self, dist: f64) -> Point {
        if self.points.is_empty() {
            return Point::ZERO;
        }
        if self.points.len() == 1 || self.length <= 0.0 || dist <= 0.0 {
            return self.points[0];
        }
        if dist >= self.length {
            return *self.points.last().unwrap();
        }
        let idx = self
            .cumulative
            .partition_point(|&c| c <= dist)
            .saturating_sub(1)
            .min(self.points.len() - 2);
        let seg_start = self.cumulative[idx];
        let seg_len = self.cumulative[idx + 1] - seg_start;
        let t = if seg_len > 0.0 {
            ((dist - seg_start) / seg_len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.points[idx].lerp(self.points[idx + 1], t)
    }

    /// Extracts the trimmed polyline over arc-length `[from, to]`.
    fn slice(&self, from: f64, to: f64) -> Vec<Point> {
        let from = from.clamp(0.0, self.length);
        let to = to.clamp(0.0, self.length);
        if self.points.is_empty() || to < from {
            return Vec::new();
        }
        if self.points.len() == 1 || self.length <= 0.0 {
            return vec![self.points[0]];
        }
        let mut out = vec![self.point_at(from)];
        for (i, &c) in self.cumulative.iter().enumerate() {
            if c > from + 1e-9 && c < to - 1e-9 {
                out.push(self.points[i]);
            }
        }
        let end_pt = self.point_at(to);
        if out.last().is_none_or(|&p| (p - end_pt).hypot() > 1e-9) || out.len() == 1 {
            out.push(end_pt);
        }
        out
    }
}

/// Flattens `outline` in grid coordinates (`space.transform * outline`).
fn flatten_subpaths(outline: &BezPath, transform: Affine) -> Vec<Subpath> {
    let mut raw: Vec<(Vec<Point>, bool)> = Vec::new();
    let path = transform * outline.clone();
    vello_cpu::kurbo::flatten(&path, 0.1, |el| match el {
        PathEl::MoveTo(p) => raw.push((vec![p], false)),
        PathEl::LineTo(p) => {
            if let Some((pts, _)) = raw.last_mut() {
                pts.push(p);
            }
        }
        PathEl::ClosePath => {
            if let Some((_, closed)) = raw.last_mut() {
                *closed = true;
            }
        }
        _ => {}
    });
    raw.into_iter()
        .filter(|(pts, _)| !pts.is_empty())
        .map(|(pts, closed)| Subpath::from_points(pts, closed))
        .collect()
}

/// Radial brush dab alpha for grid distance `dist`, effective radius `r_eff`,
/// hairline opacity scale `hairline`, and brush `hardness` (`0..=1`).
#[inline]
fn dab_alpha(dist: f64, r_eff: f64, hairline: f32, hardness: f64) -> f32 {
    if dist >= r_eff {
        return 0.0;
    }
    let alpha = if hardness >= 0.999 {
        ((r_eff - dist) + 0.5).clamp(0.0, 1.0)
    } else {
        let u = dist / r_eff;
        let p = 8.0 * (1.0 - hardness.clamp(0.0, 1.0));
        ((1.0 - u * u).max(0.0)).powf(p)
    };
    (alpha as f32) * hairline
}

/// Stamps one circular brush dab at grid point `center` using alpha-over into `cover`.
fn stamp_dab(
    cover: &mut [f32],
    width: i64,
    height: i64,
    center: Point,
    r_eff: f64,
    hairline: f32,
    hardness: f64,
) {
    let x0 = ((center.x - r_eff).floor() as i64).max(0);
    let y0 = ((center.y - r_eff).floor() as i64).max(0);
    let x1 = ((center.x + r_eff).ceil() as i64).min(width);
    let y1 = ((center.y + r_eff).ceil() as i64).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let w = width as usize;
    for y in y0..y1 {
        let dy = (y as f64 + 0.5) - center.y;
        let row = &mut cover[y as usize * w..];
        for x in x0..x1 {
            let dx = (x as f64 + 0.5) - center.x;
            let dist = dx.hypot(dy);
            let da = dab_alpha(dist, r_eff, hairline, hardness);
            if da > 0.0 {
                let c = &mut row[x as usize];
                *c = (*c + da * (1.0 - *c)).min(1.0);
            }
        }
    }
}

/// Renders a continuous (`spacing == 0`) stroke along polyline `points` by taking
/// the maximum dab coverage across every segment/point.
fn stamp_continuous(
    cover: &mut [f32],
    width: i64,
    height: i64,
    points: &[Point],
    r_eff: f64,
    hairline: f32,
    hardness: f64,
) {
    if points.is_empty() {
        return;
    }
    if points.len() == 1 {
        stamp_dab(cover, width, height, points[0], r_eff, hairline, hardness);
        return;
    }
    let w = width as usize;
    let reach = r_eff + 0.5;
    for seg in points.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        let ab = b - a;
        let len2 = ab.hypot2();
        let x0 = ((a.x.min(b.x) - reach).floor() as i64).max(0);
        let y0 = ((a.y.min(b.y) - reach).floor() as i64).max(0);
        let x1 = ((a.x.max(b.x) + reach).ceil() as i64).min(width);
        let y1 = ((a.y.max(b.y) + reach).ceil() as i64).min(height);
        for y in y0..y1 {
            let py = y as f64 + 0.5;
            let row = &mut cover[y as usize * w..];
            for x in x0..x1 {
                let p = Point::new(x as f64 + 0.5, py);
                let t = if len2 > 0.0 {
                    ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dist = (p - (a + ab * t)).hypot();
                let da = dab_alpha(dist, r_eff, hairline, hardness);
                if da > 0.0 {
                    let c = &mut row[x as usize];
                    *c = c.max(da);
                }
            }
        }
    }
}

/// `path-stroke`: paints brush dabs along `space.outline` onto `pixels`.
pub(crate) fn path_stroke(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if width == 0 || height == 0 {
        return;
    }
    let size = f64::from(number(values, 0)).max(0.0);
    let [cr, cg, cb] = rgb(values, 1);
    let hardness = f64::from(number(values, 2)).clamp(0.0, 1.0);
    let opacity = number(values, 3).clamp(0.0, 1.0);
    let start = f64::from(number(values, 4)).clamp(0.0, 1.0);
    let end = f64::from(number(values, 5)).clamp(0.0, 1.0);
    let spacing = f64::from(number(values, 6)).clamp(0.0, 1.0);
    let sequential = choice(values, 8) == 0;
    let paint = choice(values, 9);

    let (lo, hi) = (start.min(end), start.max(end));
    let scale = space.transform.determinant().abs().sqrt();
    let r_grid = size * scale;

    let mut cover = vec![0.0f32; width * height];
    if let Some(outline) = &space.outline
        && r_grid > 0.0
        && opacity > 0.0
        && hi - lo > 1e-7
    {
        let subpaths = flatten_subpaths(outline, space.transform);
        let r_eff = r_grid.max(0.5);
        let hairline = (r_grid / r_eff).min(1.0) as f32;
        let iw = width as i64;
        let ih = height as i64;

        let total: f64 = subpaths.iter().map(|s| s.length).sum();
        let mut cursor = 0.0;

        for sub in &subpaths {
            let _ = sub.closed;
            let (sub_lo, sub_hi) = if sequential {
                let s0 = cursor;
                let s1 = cursor + sub.length;
                cursor = s1;
                if total <= 0.0 {
                    if lo <= 0.0 && hi >= 1.0 {
                        (0.0, 0.0)
                    } else {
                        continue;
                    }
                } else {
                    let clip_lo = (lo * total).max(s0);
                    let clip_hi = (hi * total).min(s1);
                    if clip_hi < clip_lo || (clip_hi == clip_lo && sub.length > 0.0) {
                        continue;
                    }
                    (clip_lo - s0, clip_hi - s0)
                }
            } else {
                (lo * sub.length, hi * sub.length)
            };

            if sub_hi < sub_lo {
                continue;
            }
            if spacing <= 1e-4 {
                let pts = sub.slice(sub_lo, sub_hi);
                stamp_continuous(&mut cover, iw, ih, &pts, r_eff, hairline, hardness);
            } else {
                let step = (spacing * 2.0 * r_grid).max(0.5);
                let mut d = sub_lo;
                stamp_dab(
                    &mut cover,
                    iw,
                    ih,
                    sub.point_at(d),
                    r_eff,
                    hairline,
                    hardness,
                );
                if sub_hi > sub_lo + 1e-6 {
                    while d + step < sub_hi - 1e-4 {
                        d += step;
                        stamp_dab(
                            &mut cover,
                            iw,
                            ih,
                            sub.point_at(d),
                            r_eff,
                            hairline,
                            hardness,
                        );
                    }
                    stamp_dab(
                        &mut cover,
                        iw,
                        ih,
                        sub.point_at(sub_hi),
                        r_eff,
                        hairline,
                        hardness,
                    );
                }
            }
        }
    }

    if let Some(bounds) = space.bounds {
        let back = space.transform.inverse();
        clip_to_bounds(&mut cover, width, bounds, back);
    }

    par::each_with(pixels.data_mut(), &cover, |_, pixel, &cov| {
        let a = (cov * opacity).clamp(0.0, 1.0);
        let o = *pixel;
        *pixel = match paint {
            1 => [cr * a, cg * a, cb * a, a],
            2 => o.map(|c| c * a),
            _ => [
                cr * a + o[0] * (1.0 - a),
                cg * a + o[1] * (1.0 - a),
                cb * a + o[2] * (1.0 - a),
                a + o[3] * (1.0 - a),
            ],
        };
    });
}

/// Clips stroke coverage to `bounds` in layer coordinates (`back * grid_center`).
fn clip_to_bounds(cover: &mut [f32], width: usize, bounds: Rect, back: Affine) {
    if !back.as_coeffs().iter().all(|c| c.is_finite()) {
        cover.fill(0.0);
        return;
    }
    par::rows(
        cover,
        width,
        || (),
        |y, row, ()| {
            let fy = y as f64 + 0.5;
            for (x, c) in row.iter_mut().enumerate() {
                if *c > 0.0 && !bounds.contains(back * Point::new(x as f64 + 0.5, fy)) {
                    *c = 0.0;
                }
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/stroke.rs"]
mod tests;
