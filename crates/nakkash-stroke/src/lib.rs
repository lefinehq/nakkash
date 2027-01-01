//! The outline of a stroke, and the dashes of a pattern.
//!
//! kurbo cuts and strokes them, but for one thing. Where one dash covers
//! the whole of a closed outline, kurbo's dashes give the outline's last
//! segment after the element that closes it: the outline is closed by a
//! straight line from where the last segment begins, and that segment is
//! drawn again from the outline's start, as a spike. [`dash`] puts the two
//! back in order, and [`stroke`] strokes the dashes it gives ([D528]).
//!
//! Every crate strokes and dashes through here: the workspace's lints
//! refuse kurbo's own functions anywhere else.
//!
//! [D528]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D528-a-dash-round-a-whole-outline-leaves-it-whole.md

use kurbo::{BezPath, PathEl, Stroke, StrokeOpts};

/// The outline of `path` stroked with `style`, its dashes cut first, within
/// `tolerance` of the exact one.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that strokes (D528)"
)]
pub fn stroke(path: &BezPath, style: &Stroke, tolerance: f64) -> BezPath {
    let opts = StrokeOpts::default();
    if style.dash_pattern.is_empty() {
        return kurbo::stroke(path.iter(), style, &opts, tolerance);
    }
    let dashes = dash(path, style.dash_offset, &style.dash_pattern);
    let mut whole = style.clone();
    whole.dash_pattern.clear();
    kurbo::stroke(dashes.iter(), &whole, &opts, tolerance)
}

/// `path` cut into its dashes: the first length of `pattern` is drawn, the
/// second left out, and so on, `offset` into the pattern at the start of
/// every subpath. A dash that covers the whole of a closed subpath is that
/// subpath, closed.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that cuts dashes (D528)"
)]
pub fn dash(path: &BezPath, offset: f64, pattern: &[f64]) -> BezPath {
    let mut cut: Vec<PathEl> = Vec::new();
    for el in kurbo::dash(path.iter(), offset, pattern) {
        // A subpath's dashes begin with a move, so a segment that follows
        // the element that closes one belongs before it.
        let late = matches!(cut.last(), Some(PathEl::ClosePath))
            && !matches!(el, PathEl::MoveTo(_) | PathEl::ClosePath);
        let at = cut.len() - usize::from(late);
        cut.insert(at, el);
    }
    BezPath::from_vec(cut)
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
