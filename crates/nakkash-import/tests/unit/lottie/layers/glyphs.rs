//! Unit tests for `src/lottie/layers/glyphs.rs`. Whether a font reads and
//! draws is tested where fonts are read, in `nakkash-engine`.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::Vertex;

/// A square `side` px wide standing on the baseline.
fn square(character: &str, side: f64) -> Glyph {
    let corner = |point| Vertex {
        point,
        in_tangent: [0.0; 2],
        out_tangent: [0.0; 2],
    };
    Glyph {
        character: character.into(),
        family: "Own".into(),
        style: "Bold".into(),
        advance: side + 10.0,
        paths: vec![Path {
            closed: true,
            vertices: vec![
                corner([0.0, 0.0]),
                corner([0.0, -side]),
                corner([side, -side]),
                corner([side, 0.0]),
            ],
        }],
    }
}

/// The table `tag` of the font `file`.
fn table<'f>(file: &'f [u8], tag: &[u8; 4]) -> &'f [u8] {
    let word = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let count = usize::from(u16::from_be_bytes([file[4], file[5]]));
    let entry = (0..count)
        .map(|i| 12 + i * 16)
        .find(|at| file[*at..*at + 4] == *tag)
        .expect("the table");
    &file[word(entry + 8)..word(entry + 8) + word(entry + 12)]
}

/// The font made of `glyphs`, with `shown` characters.
fn font(glyphs: &[Glyph], shown: &str) -> Vec<u8> {
    let named = Font {
        name: "Own-Bold".into(),
        family: "Own".into(),
        style: "Bold".into(),
        ascent: Some(70.0),
    };
    let of = |glyph: &Glyph| glyph.character.chars().next().unwrap();
    let glyphs = glyphs.iter().map(|glyph| (of(glyph), glyph)).collect();
    write(
        &named,
        "Own-Bold-Outlines",
        0.7,
        &glyphs,
        &shown.chars().collect(),
    )
}

#[test]
fn a_font_file_sums_to_what_every_font_does() {
    let file = font(&[square("a", 50.0)], "a");
    let sum = file.chunks(4).fold(0_u32, |sum, word| {
        sum.wrapping_add(u32::from_be_bytes(word.try_into().expect("whole words")))
    });
    assert_eq!(sum, 0xB1B0_AFBA);
}

#[test]
fn a_character_without_an_outline_takes_no_room() {
    let file = font(&[square("b", 50.0)], "ab");
    let hmtx = table(&file, b"hmtx");
    let advance = |glyph: usize| u16::from_be_bytes([hmtx[glyph * 4], hmtx[glyph * 4 + 1]]);
    // What is not there, `a`, `b`.
    assert_eq!(
        [0, 1, 2].map(advance),
        [0, 0, (60.0 * FINEST / KEPT).round() as u16]
    );
}

#[rstest]
#[case(50.0, 16_384)]
#[case(1_000.0, 3_200)]
fn a_large_outline_has_a_coarser_grid(#[case] side: f64, #[case] em: u16) {
    let file = font(&[square("a", side)], "a");
    let head = table(&file, b"head");
    assert_eq!(u16::from_be_bytes([head[18], head[19]]), em);
}
