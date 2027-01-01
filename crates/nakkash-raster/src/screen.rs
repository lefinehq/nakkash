//! Strokes measured on the screen ([D128]): a stroke whose
//! [`WidthSpace`](crate::WidthSpace) is `Screen` is built in px of the
//! frame and laid back onto the grid it is drawn on.
//!
//! Every painter knows its [`Screen`]: the map from its own px to px of
//! the frame, and the frame's size. The frame's painter has the identity;
//! a buffer drawn alone has its parent's; the buffer of a projected plane
//! has its parent's after the projection.
//!
//! - **Under an affine map** the leaf's outline is moved into px of the
//!   frame, stroked there by the rasteriser's own stroker (or as a tapered
//!   outline, [`crate::taper`]), and drawn under the inverse of the
//!   painter's map. A stroke on a leaf the frame sees one to one draws
//!   exactly as a stroke in the leaf's own units does.
//! - **Under a projection** the outline is flattened on the leaf, each
//!   straight piece mapped to the frame (a projective map keeps lines
//!   straight), cut to the [`window`] in front of the camera, and stroked
//!   there. The stroke's outline is flattened in px of the frame and each
//!   point mapped back onto the painter's grid, where it is filled by the
//!   `nonzero` rule.
//!
//! [D128]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D128-a-stroke-width-may-be-measured-on-the-screen.md

use vello_cpu::kurbo::{self, Affine, BezPath, PathEl, Point, Rect};

use crate::homography::Homography;
use crate::style::StrokeStyle;
use crate::taper::{self, DEVICE_TOLERANCE};

/// Where a painter's px lie on the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Screen {
    /// From the painter's px to px of the frame.
    pub(crate) map: Homography,
    /// The frame's width and height in px.
    pub(crate) size: (u16, u16),
    /// How many px of the frame a px of the canvas is wide that the plane
    /// drawn here lies on; none on a painter of no plane.
    pub(crate) canvas: Option<f64>,
}

/// How far past each edge of the frame a projected line is kept, as a
/// share of the frame's longer side: a whole frame, far past any cap,
/// join or blur that could reach back into it.
const WINDOW_MARGIN: f64 = 1.0;

impl Screen {
    /// The frame's own painter, of a `width` by `height` frame.
    pub(crate) fn frame(width: u16, height: u16) -> Screen {
        Screen {
            map: Homography::IDENTITY,
            size: (width, height),
            canvas: None,
        }
    }

    /// The screen of a grid whose px `to_here` maps onto this one's.
    pub(crate) fn under(self, to_here: Homography) -> Screen {
        Screen {
            map: self.map * to_here,
            ..self
        }
    }

    /// How many px of the frame a px of a canvas is wide that `parent`
    /// lays on this painter; none where the frame sees it in perspective.
    pub(crate) fn px_of(&self, parent: Affine) -> Option<f64> {
        let wide = taper::stretch(self.affine()? * parent);
        (wide.is_finite() && wide > 0.0).then_some(wide)
    }

    /// The screen as if the canvas, whose px are `wide` px of the frame,
    /// were shown as large as it is.
    pub(crate) fn by_canvas(self, wide: f64) -> Screen {
        let size = |side: u16| {
            (f64::from(side) / wide)
                .ceil()
                .clamp(1.0, f64::from(u16::MAX))
        };
        Screen {
            map: Homography::from(Affine::scale(1.0 / wide)) * self.map,
            size: (size(self.size.0) as u16, size(self.size.1) as u16),
            canvas: Some(1.0),
        }
    }

    /// Its rows' bits, as a key of what is drawn on it.
    pub(crate) fn bits(&self) -> [u64; 9] {
        let rows = self.map.rows();
        std::array::from_fn(|i| rows[i / 3][i % 3].to_bits())
    }

    /// The map as an affine one, when its last row leaves `w` at 1.
    pub(crate) fn affine(&self) -> Option<Affine> {
        let [[a, c, e], [b, d, f], last] = self.map.rows();
        (last == [0.0, 0.0, 1.0]).then(|| Affine::new([a, b, c, d, e, f]))
    }
}

/// What a screen-space stroke draws on a painter's grid.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Laid {
    /// `path` stroked by the rasteriser under `transform`.
    Stroke {
        /// The leaf's outline in px of the frame.
        path: BezPath,
        /// From px of the frame to the painter's px.
        transform: Affine,
        /// From the leaf's units to px of the frame, which places the
        /// stroke's paint.
        leaf: Affine,
    },
    /// `outline` filled by the `nonzero` rule under `transform`.
    Fill {
        /// The stroke's outline.
        outline: BezPath,
        /// From the outline's units to the painter's px.
        transform: Affine,
        /// From the leaf's units to the outline's, which places the
        /// stroke's paint.
        leaf: Affine,
    },
}

/// What a stroke of `style` along `path` draws on a painter whose screen
/// is `screen`, the path in units `transform` maps to the painter's px;
/// `None` when it draws nothing, as on a grid the frame sees edge-on.
/// `window` is the painter's px: what of a tapered outline lies outside
/// them is not sampled (D194).
pub(crate) fn lay(
    path: &BezPath,
    style: &StrokeStyle,
    transform: Affine,
    screen: &Screen,
    window: Rect,
) -> Option<Laid> {
    match screen.affine() {
        Some(to_frame) => affine(path, style, transform, to_frame, window),
        None => projected(path, style, transform, screen),
    }
}

/// Whether every coordinate in `path` is finite.
fn path_is_finite(path: &BezPath) -> bool {
    let pt = |p: Point| p.x.is_finite() && p.y.is_finite();
    path.iter().all(|el| match el {
        PathEl::MoveTo(p) | PathEl::LineTo(p) => pt(p),
        PathEl::QuadTo(p1, p2) => pt(p1) && pt(p2),
        PathEl::CurveTo(p1, p2, p3) => pt(p1) && pt(p2) && pt(p3),
        PathEl::ClosePath => true,
    })
}

/// Under an affine map: the outline moved into px of the frame and stroked
/// there, drawn under the map back.
fn affine(
    path: &BezPath,
    style: &StrokeStyle,
    transform: Affine,
    to_frame: Affine,
    window: Rect,
) -> Option<Laid> {
    let det = to_frame.determinant();
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let back = to_frame.inverse();
    let leaf = to_frame * transform;
    if !leaf.as_coeffs().iter().all(|c| c.is_finite()) {
        return None;
    }
    let path = leaf * path.clone();
    if !path_is_finite(&path) {
        return None;
    }
    Some(match &style.taper {
        None => Laid::Stroke {
            path,
            transform: back,
            leaf,
        },
        Some(shape) => Laid::Fill {
            outline: taper::outline_in(
                &path,
                style,
                shape,
                taper::tolerance(back),
                taper::View {
                    transform: back,
                    window,
                },
            ),
            transform: back,
            leaf,
        },
    })
}

/// Under a projection: the outline flattened, mapped and cut in px of the
/// frame, stroked there, and its stroke's outline mapped back point by
/// point onto the painter's grid.
fn projected(
    path: &BezPath,
    style: &StrokeStyle,
    transform: Affine,
    screen: &Screen,
) -> Option<Laid> {
    let back = screen.map.inverse()?;
    let to_frame = screen.map * Homography::from(transform);
    if !to_frame.rows().iter().flatten().all(|c| c.is_finite()) {
        return None;
    }
    // Fine enough on the leaf that the frame sees it within the tolerance
    // where the plane's buffer is magnified the most.
    let tolerance = taper::tolerance(transform) / crate::projected::MAX_SCALE;
    let seen = seen(path, to_frame, tolerance, window(screen.size));
    let stroked = match &style.taper {
        None => kurbo::stroke(
            seen.iter(),
            &style.to_vello(),
            &kurbo::StrokeOpts::default(),
            DEVICE_TOLERANCE,
        ),
        Some(shape) => taper::outline(&seen, style, shape, DEVICE_TOLERANCE),
    };
    let mut outline = BezPath::new();
    kurbo::flatten(stroked.iter(), DEVICE_TOLERANCE, |el| match el {
        PathEl::MoveTo(p) => outline.move_to(onto(back, p)),
        PathEl::LineTo(p) => outline.line_to(onto(back, p)),
        PathEl::ClosePath => outline.close_path(),
        // Flattening leaves only moves, lines and closes.
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
    Some(Laid::Fill {
        outline,
        transform: Affine::IDENTITY,
        leaf: transform,
    })
}

/// Where `back` takes a point of the frame on the painter's grid; points
/// of a stroke's outline lie in the window, in front of the camera.
fn onto(back: Homography, p: Point) -> Point {
    let [x, y, w] = back.map(p);
    Point::new(x / w, y / w)
}

/// The part of the frame a projected line is kept within: the frame
/// widened by [`WINDOW_MARGIN`] on every side, as `[x0, y0, x1, y1]`.
pub(crate) fn window((width, height): (u16, u16)) -> [f64; 4] {
    let margin = WINDOW_MARGIN * f64::from(width.max(height));
    [
        -margin,
        -margin,
        f64::from(width) + margin,
        f64::from(height) + margin,
    ]
}

/// The lines of `path`, flattened to `tolerance` in its own units, as
/// `map` shows them in px of the frame, cut to `window` in front of the
/// camera. A line that leaves the window goes on as a line of its own
/// where it comes back; a closed line that is cut opens at its cuts.
pub(crate) fn seen(path: &BezPath, map: Homography, tolerance: f64, window: [f64; 4]) -> BezPath {
    let mut lines: Vec<(Vec<[f64; 3]>, bool)> = Vec::new();
    let mut start = Point::ZERO;
    kurbo::flatten(path.iter(), tolerance, |el| match el {
        PathEl::MoveTo(p) => {
            start = p;
            lines.push((vec![map.map(p)], false));
        }
        PathEl::LineTo(p) => {
            if lines.last().is_none_or(|(_, closed)| *closed) {
                lines.push((vec![map.map(start)], false));
            }
            if let Some((points, _)) = lines.last_mut() {
                points.push(map.map(p));
            }
        }
        PathEl::ClosePath => {
            if let Some((points, closed)) = lines.last_mut() {
                *closed = true;
                if points.len() > 1 {
                    points.push(points[0]);
                }
            }
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
    let mut out = BezPath::new();
    for (points, closed) in lines {
        let pieces = cut(&points, window);
        let whole = pieces.len() == 1 && pieces[0].len() == points.len();
        let pieces = match closed && !whole {
            // The piece through the seam runs on from the last into the
            // first, so the seam is not a cut.
            true => seam(pieces, &points),
            false => pieces,
        };
        for piece in pieces {
            let Some((first, rest)) = piece.split_first() else {
                continue;
            };
            out.move_to(*first);
            match closed && whole {
                true => {
                    for p in &rest[..rest.len().saturating_sub(1)] {
                        out.line_to(*p);
                    }
                    out.close_path();
                }
                false => {
                    if rest.is_empty() {
                        // A line of no length still draws its caps.
                        out.line_to(*first);
                    }
                    for p in rest {
                        out.line_to(*p);
                    }
                }
            }
        }
    }
    out
}

/// The pieces of the polyline `points`, homogeneous, inside `window` and in
/// front of the camera, each as points of the frame.
fn cut(points: &[[f64; 3]], window: [f64; 4]) -> Vec<Vec<Point>> {
    let [x0, y0, x1, y1] = window;
    // Each bound is `a · (x, y, w) ≥ 0`, linear along a straight piece.
    let bounds: [[f64; 3]; 5] = [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, -x0],
        [-1.0, 0.0, x1],
        [0.0, 1.0, -y0],
        [0.0, -1.0, y1],
    ];
    let side = |b: &[f64; 3], p: &[f64; 3]| b[0] * p[0] + b[1] * p[1] + b[2] * p[2];
    let seen = |p: [f64; 3]| Point::new(p[0] / p[2], p[1] / p[2]);
    let at = |a: &[f64; 3], b: &[f64; 3], t: f64| -> [f64; 3] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    };
    let inside = |p: &[f64; 3]| p[2] > 0.0 && bounds.iter().all(|b| side(b, p) >= 0.0);
    let mut pieces: Vec<Vec<Point>> = Vec::new();
    let mut open = false;
    if let [only] = points {
        if inside(only) {
            pieces.push(vec![seen(*only)]);
        }
        return pieces;
    }
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        // Cyrus–Beck: the share of the piece inside every bound.
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        for bound in &bounds {
            let (sa, sb) = (side(bound, a), side(bound, b));
            match (sa >= 0.0, sb >= 0.0) {
                (true, true) => {}
                (false, false) => {
                    leave = -1.0;
                    break;
                }
                (true, false) => leave = leave.min(sa / (sa - sb)),
                (false, true) => enter = enter.max(sa / (sa - sb)),
            }
        }
        // In front strictly: a point at the camera's own depth is seen
        // nowhere.
        let (pa, pb) = (at(a, b, enter), at(a, b, leave));
        if enter > leave || pa[2] <= 0.0 || pb[2] <= 0.0 {
            open = false;
            continue;
        }
        if !(open && enter == 0.0) {
            pieces.push(vec![seen(pa)]);
        }
        if let Some(piece) = pieces.last_mut() {
            let p = seen(pb);
            if piece.last() != Some(&p) {
                piece.push(p);
            }
        }
        open = leave == 1.0;
    }
    pieces
}

/// `pieces` of the closed line `points` with the last joined onto the
/// first, when both run through its seam, its first point.
fn seam(mut pieces: Vec<Vec<Point>>, points: &[[f64; 3]]) -> Vec<Vec<Point>> {
    let first = points[0];
    let start = Point::new(first[0] / first[2], first[1] / first[2]);
    let through = pieces.len() > 1
        && pieces[0].first() == Some(&start)
        && pieces.last().and_then(|p| p.last()) == Some(&start);
    if through {
        let head = pieces.remove(0);
        if let Some(last) = pieces.last_mut() {
            last.extend(head.into_iter().skip(1));
        }
    }
    pieces
}

#[cfg(test)]
#[path = "../tests/unit/screen.rs"]
mod tests;
