//! A generator that draws one filled rectangle. The file names its template
//! and does not hold it, but states every value that says what it draws, so
//! it is drawn from those ([D387]).
//!
//! [D387]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D387-a-generator-that-states-its-rectangle-is-drawn.md

use super::{Lowering, Place, Stage};
use crate::fcpxml::model::Template;
use crate::fcpxml::value;
use crate::model::{Color, Composition, ItemKind, Layer, LayerKind, Span, Stream, Value};
use crate::timeline::{self, grouped, property, shown_at};

/// The keys of its values, which no other template has: two corners in
/// fractions of the frame, y up from its bottom left, its colour and how
/// opaque it is.
const RIGHT_TOP: &str = "9999/3191888958/3191889159/3/3296647477/2";
const LEFT_BOTTOM: &str = "9999/3191888958/3191889159/3/3296647477/3";
const FILL: &str =
    "9999/3298577735/3298577563/3296684920/3296685085/3323204807/3296692804/2/353/113/111";
const OPACITY: &str = "9999/3298577735/3298577563/1/200/202";

/// How round its corners are, and whether it moves in and out. At 0 they do
/// nothing; of any other value the file does not say what it does.
const ROUNDNESS: &str = "9999/3192238800/100/3296679287/2/100";
const BUILDS: [&str; 2] = ["9999/3191505825/2/101", "9999/3191505825/2/102"];

/// A filled rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rectangle {
    /// Its corners, in fractions of the frame with y down.
    left_top: [f64; 2],
    right_bottom: [f64; 2],
    color: Color,
    opacity: f64,
    square: bool,
    still: bool,
}

impl Rectangle {
    /// The rectangle `template` draws; none for another template, or one
    /// that leaves out a value it needs or changes it over time.
    pub(super) fn of(template: &Template) -> Option<Rectangle> {
        let text = |key: &str| {
            let param = template
                .params
                .iter()
                .find(|param| param.key.as_deref() == Some(key))?;
            param.value.as_deref().filter(|_| param.keys == 0)
        };
        let is_off = |key: &str| {
            let value = text(key).and_then(value::numbers::<1>);
            value.is_some_and(|[n]| n == 0.0)
        };
        let [right, top] = value::numbers::<2>(text(RIGHT_TOP)?)?;
        let [left, bottom] = value::numbers::<2>(text(LEFT_BOTTOM)?)?;
        let [opacity] = value::numbers::<1>(text(OPACITY)?)?;
        Some(Rectangle {
            left_top: [left.min(right), 1.0 - top.max(bottom)],
            right_bottom: [left.max(right), 1.0 - top.min(bottom)],
            color: value::color(text(FILL)?)?,
            opacity: opacity.clamp(0.0, 1.0),
            square: is_off(ROUNDNESS),
            still: BUILDS.into_iter().all(is_off),
        })
    }
}

impl<'p> Lowering<'p> {
    /// The composition of `rectangle`, as large as the frame, which lasts as
    /// long as the generator at `place` shows.
    pub(super) fn rectangle(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        rectangle: &Rectangle,
    ) -> u32 {
        for (known, what) in [
            (
                rectangle.square,
                "how round the corners of a rectangle are, on a scale the file does not state \
                 (drawn square)",
            ),
            (
                rectangle.still,
                "how a rectangle comes in and goes out, which the file does not state (it is \
                 there at once)",
            ),
        ] {
            if !known {
                self.note(&place.at, what);
            }
        }
        let shows = place.shows();
        let span = Span {
            start: 0.0,
            end: shows.end - shows.start,
        };
        let name = &place.clip.name;
        // A colour as large as the frame, made as small as the rectangle.
        let source = self.coloured(name, stage.size, rectangle.color);
        let ([left, top], [right, bottom]) = (rectangle.left_top, rectangle.right_bottom);
        let transform = vec![
            property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
            property(
                "ADBE Position",
                Value::Vector3([
                    (left + right) / 2.0 * stage.size[0],
                    (top + bottom) / 2.0 * stage.size[1],
                    0.0,
                ]),
            ),
            property(
                "ADBE Scale",
                Value::Vector3([right - left, bottom - top, 1.0]),
            ),
            shown_at(Stream::Static(Value::Number(rectangle.opacity))),
        ];
        let mut layer = Layer::new(self.numbers.next(), name, LayerKind::Av, span);
        layer.source = Some(source);
        layer.properties.children = grouped(transform, Vec::new(), Vec::new());
        let composition = Composition {
            layers: vec![layer],
            ..Composition::new(timeline::whole(stage.size), stage.rate, span.end)
        };
        self.item(name, ItemKind::Composition(composition))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/rectangle.rs"]
mod tests;
