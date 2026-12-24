//! Grid-to-layer coordinate inversion measured from the layer's origin ([D395]).
//!
//! `kurbo::Affine::inverse()` pre-multiplies the inverted linear matrix by the
//! forward translation (`-L^-1 * t`). On an axis-aligned layer whose X axis has
//! a non-binary scale and whose Y axis is unscaled, that mixes X rounding into
//! the Y translation, shifting half-pixel-aligned edges by a full pixel when
//! the layer is translated by whole pixels. Subtracting `origin` first and
//! dividing each axis by its own forward scale keeps every pixel's layer
//! coordinate exact and invariant under integer translations.
//!
//! [D395]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D395-invert-layer-transforms-from-the-layer-origin.md

use vello_cpu::kurbo::{Affine, Point, Rect};

/// The linear part of a [`ToLayer`] inverse transform.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Linear {
    /// Upright or flipped (`b == 0 && c == 0`): stores forward `[a, d]` so each
    /// axis divides independently without cross-axis rounding.
    Axis([f64; 2]),
    /// Quarter-turned (`a == 0 && d == 0`): stores forward `[b, c]` so
    /// `p.x = c * y + tx` and `p.y = b * x + ty` divide independently.
    Swap([f64; 2]),
    /// General affine matrix: stores inverse coefficients `[ia, ib, ic, id]`.
    General([f64; 4]),
}

/// Maps grid coordinates back to a layer's own coordinates by subtracting the
/// layer origin before applying the inverse linear part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToLayer {
    linear: Linear,
    origin: [f64; 2],
}

impl ToLayer {
    /// The identity grid-to-layer transform.
    pub const IDENTITY: ToLayer = ToLayer {
        linear: Linear::Axis([1.0, 1.0]),
        origin: [0.0, 0.0],
    };

    /// The inverse of `transform`, subtracting its translation before inverting
    /// the linear part.
    pub fn of(transform: Affine) -> ToLayer {
        let [a, b, c, d, tx, ty] = transform.as_coeffs();
        let linear = if b == 0.0 && c == 0.0 {
            Linear::Axis([a, d])
        } else if a == 0.0 && d == 0.0 {
            Linear::Swap([b, c])
        } else {
            let det = a * d - b * c;
            Linear::General([d / det, -b / det, -c / det, a / det])
        };
        ToLayer {
            linear,
            origin: [tx, ty],
        }
    }

    /// The inverse linear coefficients `[ia, ib, ic, id]` in `kurbo::Affine`
    /// order (`x = ia * dx + ic * dy`, `y = ib * dx + id * dy`).
    pub fn linear(self) -> [f64; 4] {
        match self.linear {
            Linear::Axis([a, d]) => [1.0 / a, 0.0, 0.0, 1.0 / d],
            Linear::Swap([b, c]) => [0.0, 1.0 / c, 1.0 / b, 0.0],
            Linear::General(m) => m,
        }
    }

    /// Whether this inverse is finite and invertible.
    pub fn is_finite(self) -> bool {
        let forward_ok = match self.linear {
            Linear::Axis([a, d]) => a.is_finite() && d.is_finite(),
            Linear::Swap([b, c]) => b.is_finite() && c.is_finite(),
            Linear::General(_) => true,
        };
        forward_ok
            && self.origin.iter().all(|v| v.is_finite())
            && self.linear().iter().all(|v| v.is_finite())
    }

    /// Whether grid rows and columns stay aligned with layer rows and columns
    /// (`b == 0 && c == 0`).
    pub fn upright(self) -> bool {
        matches!(self.linear, Linear::Axis(_))
    }

    /// The column contribution of grid x coordinate `x` in layer coordinates.
    pub fn column(self, x: f64) -> [f64; 2] {
        let dx = x - self.origin[0];
        match self.linear {
            Linear::Axis([a, _]) => [dx / a, 0.0],
            Linear::Swap([_, c]) => [0.0, dx / c],
            Linear::General([ia, ib, _, _]) => [ia * dx, ib * dx],
        }
    }

    /// The row contribution of grid y coordinate `y` in layer coordinates.
    pub fn row(self, y: f64) -> [f64; 2] {
        let dy = y - self.origin[1];
        match self.linear {
            Linear::Axis([_, d]) => [0.0, dy / d],
            Linear::Swap([b, _]) => [dy / b, 0.0],
            Linear::General([_, _, ic, id]) => [ic * dy, id * dy],
        }
    }

    /// Maps grid point `p` into the layer's coordinates.
    pub fn point(self, p: Point) -> Point {
        let col = self.column(p.x);
        let row = self.row(p.y);
        Point::new(col[0] + row[0], col[1] + row[1])
    }

    /// Maps the centre `(x + 0.5, y + 0.5)` of grid pixel `(x, y)` into the
    /// layer's coordinates.
    pub fn pixel(self, x: usize, y: usize) -> Point {
        self.point(Point::new(x as f64 + 0.5, y as f64 + 0.5))
    }

    /// The axis-aligned bounding box of `rect`'s four corners mapped into the
    /// layer's coordinates.
    pub fn bounding_box(self, rect: Rect) -> Rect {
        let [first, rest @ ..] = [
            (rect.x0, rect.y0),
            (rect.x1, rect.y0),
            (rect.x0, rect.y1),
            (rect.x1, rect.y1),
        ]
        .map(|(x, y)| self.point(Point::new(x, y)));
        rest.into_iter()
            .fold(Rect::from_points(first, first), |acc, pt| acc.union_pt(pt))
    }

    /// This mapping materialized as a `kurbo::Affine` for composition with
    /// other affine maps.
    pub fn affine(self) -> Affine {
        let [a, b, c, d] = self.linear();
        let o = self.point(Point::ZERO);
        Affine::new([a, b, c, d, o.x, o.y])
    }
}

#[cfg(test)]
#[path = "../tests/unit/to_layer.rs"]
mod tests;
