//! Curves as lines, broken finer than the rasteriser breaks them ([D443]).
//!
//! The rasteriser takes a curve for a line where the two are no further
//! than a quarter of a px apart. Coverage is exact from there on, so along
//! such a curve a pixel is up to a quarter off, which shows most on small
//! round things: letters, dots, corners. It has no setting for that, and
//! leaves lines alone, so what it is given is lines that lie close enough
//! for no level of eight bits to tell.
//!
//! [D443]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D443-curves-are-broken-into-lines-a-256th-of-a-px-close.md

use std::borrow::Cow;

use vello_cpu::RenderContext;
use vello_cpu::kurbo::{self, Affine, BezPath, PathEl, Stroke, StrokeOpts};

use crate::taper::stretch;

/// How far a line may lie from the curve it stands for, in px of the grid
/// drawn on.
pub(crate) const CLOSE: f64 = 1.0 / 256.0;

/// The finest a line follows a curve, as a share of the path's size: past
/// it, lines would be more than any grid has pixels.
const FINEST: f64 = 1e-7;

/// How close lines follow `path` drawn under `transform`, in its own units;
/// none where nothing sensible can be said.
fn close(path: &BezPath, transform: Affine) -> Option<f64> {
    let stretch = stretch(transform);
    let bounds = path.control_box();
    let size = bounds.width().max(bounds.height());
    let close = (CLOSE / stretch).max(size * FINEST);
    (close.is_finite() && close > 0.0 && size.is_finite()).then_some(close)
}

/// `path`, drawn under `transform`, with its curves as lines.
pub(crate) fn lines(path: &BezPath, transform: Affine) -> Cow<'_, BezPath> {
    let curved = |el: &PathEl| matches!(el, PathEl::QuadTo(..) | PathEl::CurveTo(..));
    if !path.elements().iter().any(curved) {
        return Cow::Borrowed(path);
    }
    let Some(close) = close(path, transform) else {
        return Cow::Borrowed(path);
    };
    let mut lines = BezPath::new();
    kurbo::flatten(path.iter(), close, |el| lines.push(el));
    Cow::Owned(lines)
}

/// Fills `path` in the coordinates `transform` takes to the grid.
pub(crate) fn fill(ctx: &mut RenderContext, path: &BezPath, transform: Affine) {
    ctx.set_transform(transform);
    ctx.fill_path(&lines(path, transform));
}

/// Strokes `path` with `stroke` in the coordinates `transform` takes to the
/// grid: the outline of the stroke, filled.
pub(crate) fn stroke(ctx: &mut RenderContext, path: &BezPath, stroke: &Stroke, transform: Affine) {
    ctx.set_transform(transform);
    let Some(close) = close(path, transform) else {
        ctx.set_stroke(stroke.clone());
        ctx.stroke_path(path);
        return;
    };
    let outline = kurbo::stroke(path.iter(), stroke, &StrokeOpts::default(), close);
    ctx.set_fill_rule(vello_cpu::peniko::Fill::NonZero);
    ctx.fill_path(&lines(&outline, transform));
}

#[cfg(test)]
#[path = "../tests/unit/fine.rs"]
mod tests;
