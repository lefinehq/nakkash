//! Text set along an outline ([D302]): where each character of a `path`
//! text stands, and which way it faces.
//!
//! The outline is one of the text layer's masks, at the layer's own time.
//! A character's middle goes as far along the outline, by arc length, as
//! it is along its line from where its line is aligned, the line's
//! alignment point going to the first margin (left), the last margin
//! (right) or halfway between them (centred). Past the ends of an open
//! outline a character goes on straight along the way the outline leaves;
//! round a closed one it wraps.
//!
//! [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md

use kurbo::{Affine, BezPath, ParamCurve, ParamCurveArclen, PathSeg, Point, Vec2};
use nakkash_format::text::{Align, TextPath};

use crate::ride::{closed, way};
use crate::track::ARC_ACCURACY;

/// An outline measured for setting text along it.
#[derive(Debug, Clone)]
pub(crate) struct Along {
    /// Its segments, in order, those of no length left out.
    segments: Vec<PathSeg>,
    /// Each segment's arc length.
    lengths: Vec<f64>,
    /// Their sum.
    total: f64,
    /// Whether it is one subpath that closes, so that text wraps round it.
    closed: bool,
}

impl Along {
    /// `path` measured, run backwards when `reverse`; `None` for one with no
    /// length, along which nothing can stand.
    pub(crate) fn new(path: &BezPath, reverse: bool) -> Option<Along> {
        let path = match reverse {
            true => path.reverse_subpaths(),
            false => path.clone(),
        };
        let (segments, lengths): (Vec<PathSeg>, Vec<f64>) = path
            .segments()
            .map(|s| (s, s.arclen(ARC_ACCURACY)))
            .filter(|(_, l)| *l > 0.0 && l.is_finite())
            .unzip();
        let total: f64 = lengths.iter().sum();
        (total > 0.0 && total.is_finite()).then(|| Along {
            segments,
            lengths,
            total,
            closed: closed(&path),
        })
    }

    /// Its whole length, in px.
    pub(crate) fn length(&self) -> f64 {
        self.total
    }

    /// The point `s` px along it and the unit way it runs there. Round a
    /// closed outline `s` wraps; before an open one's start or past its
    /// end, the point goes on straight along the way it starts or ends.
    pub(crate) fn at(&self, s: f64) -> (Point, Vec2) {
        let s = match self.closed {
            true => s.rem_euclid(self.total),
            false => s,
        };
        if s < 0.0 {
            let first = self.segments[0];
            let way = way(first, 0.0);
            return (first.eval(0.0) + way * s, way);
        }
        let mut left = s;
        let last = self.segments.len() - 1;
        for (i, (segment, &length)) in self.segments.iter().zip(&self.lengths).enumerate() {
            if left <= length {
                let t = segment.inv_arclen(left, ARC_ACCURACY);
                return (segment.eval(t), way(*segment, t));
            }
            if i == last {
                let way = way(*segment, 1.0);
                return (segment.eval(1.0) + way * (left - length), way);
            }
            left -= length;
        }
        unreachable!("an outline with length has a segment")
    }
}

/// One line of the text, as the outline sets it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineOnPath {
    /// Where on the line, across, it is aligned: its start (left), its
    /// middle or its end (right), in the layout's coordinates.
    pub origin: f64,
    /// How far along the outline that point goes, in px.
    pub start: f64,
    /// Space added after each glyph of the line, in px, when the line is
    /// forced to fill the outline between its margins.
    pub spread: f64,
}

/// How `along` sets a line of alignment `align`, whose glyphs cover
/// `extent` across (from the first's start to the last's end) and number
/// `count`, under `path`'s margins; `frame` is the text's box across, if it
/// is box text, whose sides and middle lines align to.
pub(crate) fn line_on_path(
    along: &Along,
    path: &TextPath,
    align: Align,
    extent: (f64, f64),
    count: usize,
    frame: Option<(f64, f64)>,
) -> LineOnPath {
    let [first, last] = path.margins;
    let end = along.length() - last;
    if path.force_align {
        let room = end - first - (extent.1 - extent.0);
        let spread = match count > 1 {
            true => room / (count - 1) as f64,
            false => 0.0,
        };
        return LineOnPath {
            origin: extent.0,
            start: first,
            spread,
        };
    }
    let (left, right) = frame.unwrap_or((0.0, 0.0));
    let (origin, start) = match align {
        Align::Center | Align::JustifyCenter => ((left + right) / 2.0, (first + end) / 2.0),
        Align::Right | Align::JustifyRight => (right, end),
        _ => (left, first),
    };
    LineOnPath {
        origin,
        start,
        spread: 0.0,
    }
}

/// Where a glyph whose middle is at `middle` across, moved `moved` px
/// further along its line, goes: the transform from the line as laid out
/// (after the glyph's own moves) to the outline, its middle on the point as
/// far along as it is from the line's alignment point, and its baseline
/// along the outline there, or upright unless `perpendicular`. `nth` is its
/// place on its line, for a spread line.
pub(crate) fn onto(
    along: &Along,
    line: LineOnPath,
    perpendicular: bool,
    middle: f64,
    moved: f64,
    nth: usize,
) -> Affine {
    let s = line.start + (middle - line.origin) + moved + line.spread * nth as f64;
    let (point, way) = along.at(s);
    let turn = match perpendicular && way != Vec2::ZERO {
        true => way.y.atan2(way.x),
        false => 0.0,
    };
    Affine::translate(point.to_vec2())
        * Affine::rotate(turn)
        * Affine::translate(Vec2::new(-(middle + moved), 0.0))
}

#[cfg(test)]
#[path = "../tests/unit/along.rs"]
mod tests;
