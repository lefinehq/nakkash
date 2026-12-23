use skrifa::{FontRef, MetadataProvider};
use vello_cpu::kurbo::{Affine, Rect, Shape};
use vello_cpu::peniko::{Blob, FontData};

use super::outlines;
use crate::list::{Frame, Glyph, GlyphDraw, Node};
use crate::render::render;
use crate::style::{Color, DrawStyle, Paint, StrokeStyle};

const FONT: &[u8] = include_bytes!("../fixtures/FixtureSans-Black.ttf");

/// A stroked `H` of 20 px at (10, 60) in a 40 x 80 frame, shaped by `shape`.
fn stroked(shape: Option<Affine>) -> GlyphDraw {
    let id = FontRef::new(FONT).unwrap().charmap().map('H').unwrap();
    GlyphDraw {
        font: FontData::new(Blob::new(std::sync::Arc::new(FONT)), 0),
        size: 20.0,
        glyphs: vec![Glyph {
            id: id.to_u32(),
            x: 10.0,
            y: 60.0,
        }],
        glyph_transform: shape,
        coords: Vec::new(),
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Stroke(StrokeStyle::new(4.0)),
    }
}

/// The box `draw` inks, each side to the share of its edge pixel it covers.
fn inked(draw: GlyphDraw) -> Rect {
    let (width, height) = (40, 80);
    let frame = Frame {
        nodes: vec![Node::Glyphs(draw)],
        ..Frame::default()
    };
    let image = render(&frame, width, height).unwrap();
    let alpha = |x: u32, y: u32| f64::from(image.pixel(x, y).unwrap()[3]) / 255.0;
    let columns: Vec<f64> = (0..width)
        .map(|x| (0..height).map(|y| alpha(x, y)).fold(0.0, f64::max))
        .collect();
    let rows: Vec<f64> = (0..height)
        .map(|y| (0..width).map(|x| alpha(x, y)).fold(0.0, f64::max))
        .collect();
    let ends = |line: &[f64]| {
        let first = line.iter().position(|&a| a > 0.0).unwrap();
        let last = line.iter().rposition(|&a| a > 0.0).unwrap();
        (first as f64 + 1.0 - line[first], last as f64 + line[last])
    };
    let ((x0, x1), (y0, y1)) = (ends(&columns), ends(&rows));
    Rect::new(x0, y0, x1, y1)
}

fn near(a: Rect, b: Rect) -> bool {
    let off = |a: f64, b: f64| (a - b).abs() < 0.05;
    off(a.x0, b.x0) && off(a.y0, b.y0) && off(a.x1, b.x1) && off(a.y1, b.y1)
}

#[test]
fn outlines_are_shaped_about_their_origins() {
    let plain = outlines(&stroked(None)).unwrap()[0].bounding_box();
    let tall =
        outlines(&stroked(Some(Affine::scale_non_uniform(1.0, 2.0)))).unwrap()[0].bounding_box();
    assert_eq!((plain.x0, plain.x1), (tall.x0, tall.x1));
    assert!((60.0 - tall.y0 - 2.0 * (60.0 - plain.y0)).abs() < 1e-9);
}

#[test]
fn a_stroke_is_as_wide_on_every_side_of_a_stretched_glyph() {
    let shape = Affine::scale_non_uniform(1.0, 2.0);
    let outline = outlines(&stroked(Some(shape))).unwrap()[0].bounding_box();
    let drawn = inked(stroked(Some(shape)));
    assert!(
        near(drawn, outline.inflate(2.0, 2.0)),
        "{drawn:?} {outline:?}"
    );
}

#[test]
fn a_shape_that_changes_nothing_strokes_as_none_does() {
    let (plain, shaped) = (inked(stroked(None)), inked(stroked(Some(Affine::IDENTITY))));
    assert!(near(plain, shaped), "{plain:?} {shaped:?}");
}

#[test]
fn a_glyph_the_font_does_not_hold_has_no_outlines() {
    let mut draw = stroked(None);
    draw.glyphs[0].id = 60_000;
    assert_eq!(outlines(&draw), None);
}
