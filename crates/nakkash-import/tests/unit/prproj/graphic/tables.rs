//! Unit tests for `src/prproj/graphic/tables.rs`: texts and paints as newer
//! files keep them.

use pretty_assertions::assert_eq;

use super::*;
use crate::prproj::flat::tests::{Field, blob};

/// A colour's table.
fn rgb(r: u8, g: u8, b: u8) -> Field {
    Field::Table(vec![
        (0, Field::Byte(r)),
        (1, Field::Byte(g)),
        (2, Field::Byte(b)),
    ])
}

fn color_of(r: f64, g: f64, b: f64) -> Color {
    Color { r, g, b, a: 1.0 }
}

/// A packed value whose document or paints have `fields`.
fn held(fields: Vec<(usize, Field)>) -> Vec<u8> {
    blob(&[(0, Field::Table(fields))])
}

/// A run of `text` with a style of `style`.
fn run_of(text: &'static str, style: Vec<(usize, Field)>) -> Vec<(usize, Field)> {
    vec![
        (run::TEXT, Field::Text(text)),
        (run::STYLE, Field::Table(style)),
    ]
}

#[test]
fn a_text_is_its_runs() {
    let text = Text::packed(&held(vec![
        (
            document::RUNS,
            Field::Tables(vec![
                run_of(
                    "One\r",
                    vec![
                        (run::FONT, Field::Whole(1)),
                        (run::SIZE, Field::Number(30.0)),
                        (run::FILL[0], rgb(255, 0, 0)),
                    ],
                ),
                run_of("\ntwo", vec![]),
            ]),
        ),
        (document::FONTS, Field::Texts(vec!["Inter", "Inter-Bold"])),
        (document::JUSTIFICATION, Field::Whole(1)),
    ]))
    .expect("a text");
    assert_eq!(text.document.text, "One\ntwo");
    let runs: Vec<_> = text
        .document
        .characters
        .iter()
        .map(|run| {
            let style = &run.style;
            (
                run.range.clone(),
                style.font.as_str(),
                style.size,
                style.fill,
            )
        })
        .collect();
    assert_eq!(
        runs,
        [
            (0..4, "Inter-Bold", 30.0, Some(color_of(1.0, 0.0, 0.0))),
            (4..7, "Inter", SIZE, Some(color_of(1.0, 1.0, 1.0))),
        ]
    );
    assert_eq!(
        text.document.paragraphs[0].style.justification,
        Justification::from(1)
    );
    assert!(text.unsupported.is_empty());
}

#[test]
fn a_text_with_no_run_is_empty_not_unread() {
    let text = Text::packed(&held(vec![])).expect("a text");
    assert_eq!(text.document.text, "");
    assert_eq!(text.document.characters.len(), 1);
    assert_eq!(text.document.characters[0].style.font, "InterVariable");
}

#[test]
fn a_setting_the_reader_does_not_know_is_said() {
    let text = Text::packed(&held(vec![(
        document::RUNS,
        Field::Tables(vec![run_of("a", vec![(9, Field::Number(1.0))])]),
    )]))
    .expect("a text");
    assert_eq!(
        text.unsupported,
        [
            "a setting of its characters the reader does not know",
            NAMELESS
        ]
    );
}

#[test]
fn a_shadow_and_a_backdrop_show_when_switched_on() {
    let [_, on, opacity, ..] = document::SHADOW;
    let [paint, behind, _, size, radius] = document::BACKDROP;
    let text = Text::packed(&held(vec![
        (on, Field::Byte(1)),
        (opacity, Field::Number(20.0)),
        (paint, rgb(0, 0, 255)),
        (behind, Field::Byte(1)),
        (size, Field::Number(5.0)),
        (radius, Field::Number(3.0)),
    ]))
    .expect("a text");
    let shadow = text.shadow.expect("a shadow");
    assert_eq!((shadow.opacity, shadow.angle), (20.0, 135.0));
    let backdrop = text.backdrop.expect("a backdrop");
    assert_eq!(
        (backdrop.color, backdrop.size, backdrop.radius),
        (color_of(0.0, 0.0, 1.0), 5.0, 3.0)
    );
    let plain = Text::packed(&held(vec![])).expect("a text");
    assert_eq!((plain.shadow, plain.backdrop), (None, None));
}

#[test]
fn a_shape_without_a_colour_is_grey() {
    let style = ShapeStyle::packed(&held(vec![])).expect("paints");
    let grey = 128.0 / 255.0;
    assert_eq!(style.fill, Some(Paint::Solid(color_of(grey, grey, grey))));
    let off = ShapeStyle::packed(&held(vec![(paints::FILL[1], Field::Byte(0))])).expect("paints");
    assert_eq!(off.fill, None);
}

#[test]
fn a_shape_keeps_its_gradient_and_says_where_its_stroke_cannot_be() {
    let stop = |offset, color| {
        vec![
            (gradient::VALUE, color),
            (gradient::OFFSET, Field::Number(offset)),
        ]
    };
    let style = ShapeStyle::packed(&held(vec![
        (paints::KIND, Field::Whole(1)),
        (
            paints::GRADIENT,
            Field::Table(vec![
                (gradient::END[0], Field::Number(40.0)),
                (
                    gradient::COLORS,
                    Field::Tables(vec![stop(0.0, rgb(255, 0, 0)), stop(1.0, rgb(0, 0, 255))]),
                ),
            ]),
        ),
        (paints::STROKE[1], Field::Byte(1)),
        (paints::STROKE[2], Field::Number(2.0)),
        (paints::PLACE, Field::Whole(2)),
    ]))
    .expect("paints");
    let Some(Paint::Gradient {
        radial, end, stops, ..
    }) = style.fill
    else {
        panic!("a gradient");
    };
    assert_eq!((radial, end), (false, [40.0, 0.0]));
    assert_eq!(stops.colors[1].color, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(style.strokes[0].width, 2.0);
    assert_eq!(style.unsupported.len(), 1);
}
