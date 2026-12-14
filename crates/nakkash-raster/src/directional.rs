//! The directional blur: every pixel the mean of the layer along a stretch
//! of the straight line through it in one direction, half of the stretch
//! either side of it, so what the layer drew streaks both ways along that
//! direction, as After Effects' Directional Blur does ([D155]).
//!
//! The lines are parallel, one px apart across the direction, and each is
//! read once, one px at a time along it ([`crate::line`]): a stretch of
//! hundreds of px costs what one of a few px does. Beyond the grid lies
//! nothing, so colour fades out at the layer's edges and spills past them,
//! which the effect's reach leaves room for.
//!
//! [D155]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D155-a-directional-blur-takes-the-mean-along-parallel-lines.md

use vello_cpu::kurbo::{Point, Vec2};

use crate::blur::Edges;
use crate::colour::number;
use crate::effect::{ParamValue, Space};
use crate::line::{Fade, Line, Pair, Stretch, centre_of, ends, sample, sorted};
use crate::pixels::Pixels;

/// `directional-blur`'s plan: every pixel the flat mean of the layer over
/// `length` px of the line through it along `along`, half each way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalBlur {
    /// Which way the blur streaks on the grid: a vector one px long, or
    /// none when the blur has no length.
    pub along: Vec2,
    /// How long the stretch each pixel's mean is taken over is in all, in
    /// px of the grid.
    pub length: f64,
}

impl DirectionalBlur {
    /// Whether it changes nothing: a stretch shorter than a hundredth of a
    /// px, which a line's mean takes as the point itself.
    pub fn none(&self) -> bool {
        self.length < 1e-2
    }

    /// The parallel lines the blur reads on a `width` by `height` grid.
    pub fn lines(&self, width: usize, height: usize) -> Parallels {
        Parallels::of(self.along, width as f64, height as f64)
    }
}

/// The lines a directional blur reads on a grid: line `j` runs along
/// `along` through the point `(across + j) · normal`, and is read at
/// `samples` points one px apart from `first` along it. Every pixel lies
/// between lines `j` and `j + 1` for some `j` below `count`, so lines `0`
/// to `count` are read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parallels {
    /// Which way the lines run: one px long.
    pub along: Vec2,
    /// Square to `along`, turned a quarter clockwise on the grid (y down):
    /// one px long.
    pub normal: Vec2,
    /// Where line 0 lies along `normal`, in px: a whole number and a half.
    pub across: f64,
    /// How many spaces between lines the pixels fall in.
    pub count: usize,
    /// Where along each line its first sample is, in px: a whole number
    /// and a half.
    pub first: f64,
    /// How many samples each line takes.
    pub samples: usize,
}

impl Parallels {
    /// The lines along `along` that cover a `width` by `height` grid: from
    /// the nearest corner to the farthest across them, and along them one
    /// px past the grid either way, beyond which they read nothing.
    fn of(along: Vec2, width: f64, height: f64) -> Parallels {
        let normal = Vec2::new(-along.y, along.x);
        let corners = [
            Vec2::new(0.0, 0.0),
            Vec2::new(width, 0.0),
            Vec2::new(0.0, height),
            Vec2::new(width, height),
        ];
        let span = |axis: Vec2| {
            corners
                .iter()
                .map(|c| c.dot(axis))
                .fold((f64::MAX, f64::MIN), |(low, high), d| {
                    (low.min(d), high.max(d))
                })
        };
        let ((near, far), (start, end)) = (span(normal), span(along));
        // On half steps, as pixel centres are: a blur along rows or
        // columns reads each pixel where it is, with no mixing across.
        let half = |at: f64| (at - 0.5).floor() + 0.5;
        let across = half(near);
        let first = half(start) - 1.0;
        Parallels {
            along,
            normal,
            across,
            count: ((far - across).ceil() as usize).max(1),
            first,
            samples: (end.ceil() - first) as usize + 2,
        }
    }

    /// How far `p` lies across the lines from line 0, in spaces between
    /// lines.
    pub fn space_of(&self, p: Point) -> f64 {
        p.to_vec2().dot(self.normal) - self.across
    }

    /// The point `u` along line `j`.
    pub fn point(&self, j: usize, u: f64) -> Point {
        (self.along * u + self.normal * (self.across + j as f64)).to_point()
    }
}

/// [`DirectionalBlur`] from `directional-blur`'s values in `space`:
/// `direction` in degrees clockwise from up in the layer's own
/// coordinates, so 0 streaks up and down, and `length` in px of the layer,
/// both taken to the grid by the layer's transform.
pub(crate) fn directional_blur_plan(values: &[ParamValue], space: &Space) -> DirectionalBlur {
    let length = f64::from(number(values, 0));
    let direction = f64::from(number(values, 1)).to_radians();
    let stretch = Vec2::new(direction.sin(), -direction.cos()) * length;
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    let on_grid = Vec2::new(a * stretch.x + c * stretch.y, b * stretch.x + d * stretch.y);
    let length = on_grid.hypot();
    let along = match length.is_finite() && length > 0.0 {
        true => on_grid / length,
        false => Vec2::ZERO,
    };
    DirectionalBlur {
        along,
        length: if along == Vec2::ZERO { 0.0 } else { length },
    }
}

/// Runs `plan` on `pixels`: each pixel the flat mean of its two nearest
/// lines over the stretch about it, mixed by how near it lies to each.
pub(crate) fn blur_along(pixels: &mut Pixels, plan: &DirectionalBlur) {
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if width == 0 || height == 0 || plan.none() {
        return;
    }
    let lines = plan.lines(width, height);
    let keys: Vec<u32> = (0..width * height)
        .map(|i| {
            let space = lines.space_of(centre_of(i, width)).floor().max(0.0) as usize;
            space.min(lines.count - 1) as u32
        })
        .collect();
    let (order, starts) = sorted(&keys, lines.count);
    let source = pixels.clone();
    let read = |line: &mut Line, j: usize| {
        line.read(lines.first, lines.samples, None, |u| {
            let p = lines.point(j, u);
            sample(&source, Edges::Transparent, p.x, p.y)
        });
    };
    let stretch = Stretch::Across(plan.length);
    let mut pair = Pair::new();
    let mut fars = Vec::with_capacity(2);
    let out = pixels.data_mut();
    for j in 0..lines.count {
        let range = starts[j]..starts[j + 1];
        if range.is_empty() {
            continue;
        }
        let (this, next) = pair.at(j, read);
        for &i in &order[range] {
            let i = i as usize;
            let p = centre_of(i, width);
            let u = p.to_vec2().dot(lines.along);
            let t = (lines.space_of(p) - j as f64).clamp(0.0, 1.0);
            ends(u, stretch, plan.length, &mut fars);
            let (a, b) = (
                this.mean(u, &fars, Fade::Flat),
                next.mean(u, &fars, Fade::Flat),
            );
            out[i] = std::array::from_fn(|c| (a[c] + (b[c] - a[c]) * t) as f32);
        }
    }
}

/// `directional-blur`: what the layer drew streaked both ways along
/// `direction`, over `length` px in all, see [`directional_blur_plan`].
pub(crate) fn directional_blur(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    blur_along(pixels, &directional_blur_plan(values, space));
}

#[cfg(test)]
#[path = "../tests/unit/directional.rs"]
mod tests;
