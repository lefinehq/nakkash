//! Unit tests for `src/layout.rs`.

use super::*;

fn line(x: f64, baseline: f64, width: f64) -> Line {
    Line {
        paragraph: 0,
        range: 0..0,
        characters: 0,
        x,
        baseline,
        width,
        ascent: 8.0,
        descent: 2.0,
        advances: Vec::new(),
    }
}

#[test]
fn bounds_cover_every_line_box() {
    let layout = TextLayout {
        lines: vec![line(-5.0, 0.0, 20.0), line(3.0, 12.0, 40.0)],
        ..TextLayout::empty()
    };
    assert_eq!(layout.bounds(), Rect::new(-5.0, -8.0, 43.0, 14.0));
    assert_eq!(layout.size(), Size::new(48.0, 22.0));
}

#[test]
fn no_lines_cover_nothing() {
    let layout = TextLayout::empty();
    assert_eq!(layout.bounds(), Rect::ZERO);
    assert_eq!(layout.size(), Size::ZERO);
}

#[test]
fn inks_cover_each_glyph_s_outline_and_nothing_for_a_space() {
    let mut typesetter = crate::Typesetter::new(crate::FontSet::builtin());
    let style =
        crate::CharacterStyle::new(crate::FontQuery::PostScript("InterVariable".into()), 100.0);
    let layout = typesetter
        .layout(&crate::StyledText::plain("Hy x", style))
        .unwrap();
    let run = &layout.runs[0];
    let inks = run.inks();
    assert_eq!(inks.len(), run.glyphs.len());
    let [h, y, space, x] = inks.as_slice() else {
        panic!("four glyphs: {inks:?}");
    };
    let (h, y, x) = (h.unwrap(), y.unwrap(), x.unwrap());
    assert_eq!(*space, None);
    // Y grows downwards from the baseline at 0: a capital stands above it,
    // a descender reaches below, and a lower-case x is shorter than H.
    assert!(h.y0 < -60.0 && h.y1.abs() < 1.0, "{h:?}");
    assert!(y.y1 > 15.0, "{y:?}");
    assert!(x.y0 > h.y0 + 15.0, "{x:?}");
    // Each sits after its glyph's origin, inside its advance.
    let g = &run.glyphs[3];
    assert!(x.x0 >= g.x && x.x1 <= g.x + g.advance, "{x:?} {g:?}");
}

/// One run of `text` in the built-in Inter at 100 px.
fn inter_run(text: &str) -> GlyphRun {
    let mut typesetter = crate::Typesetter::new(crate::FontSet::builtin());
    let style =
        crate::CharacterStyle::new(crate::FontQuery::PostScript("InterVariable".into()), 100.0);
    let layout = typesetter
        .layout(&crate::StyledText::plain(text, style))
        .unwrap();
    layout.runs[0].clone()
}

#[test]
fn a_run_s_font_gives_the_glyph_and_advance_of_any_character_it_has() {
    let run = inter_run("iW");
    let glyphs = run.glyphs().expect("the built-in font reads");
    // The glyphs it was laid out with are the ones the font gives.
    assert_eq!(glyphs.of('i'), Some(run.glyphs[0].id));
    assert_eq!(glyphs.of('W'), Some(run.glyphs[1].id));
    // Without tracking, a glyph's advance is the one the layout gave it.
    for g in &run.glyphs {
        assert!((glyphs.advance(g.id) - g.advance).abs() < 1e-6, "{g:?}");
    }
    // A character it was not laid out with has its own glyph and advance.
    let m = glyphs.of('m').expect("Inter has an m");
    assert!(glyphs.advance(m) > glyphs.advance(run.glyphs[0].id));
}

#[test]
fn a_character_the_font_lacks_has_no_glyph_and_no_advance() {
    let run = inter_run("a");
    let glyphs = run.glyphs().unwrap();
    // A C1 control character and a Han character are not in Inter.
    assert_eq!(glyphs.of('\u{9B}'), None);
    assert_eq!(glyphs.of('\u{4E00}'), None);
    assert_eq!(glyphs.advance(u32::from(u16::MAX)), 0.0);
}

/// An OpenType file with one table, `tag`, of four zero bytes: enough for
/// what the table directory alone decides.
fn font_with(tag: &[u8; 4]) -> FontData {
    let mut data = b"OTTO".to_vec();
    // One table; the search fields are not read.
    data.extend([0, 1, 0, 16, 0, 0, 0, 0]);
    data.extend(tag);
    // Checksum, offset and length.
    for word in [0_u32, 28, 4] {
        data.extend(word.to_be_bytes());
    }
    data.extend([0; 4]);
    FontData::new(data.into(), 0)
}

#[rstest::rstest]
#[case::cff(b"CFF ", Outlines::Font, CFF_OUTLINE_SCALE)]
#[case::variable_cff(b"CFF2", Outlines::Font, 1.0)]
#[case::truetype(b"glyf", Outlines::Font, 1.0)]
#[case::truetype_as_cff(b"glyf", Outlines::Cff, CFF_OUTLINE_SCALE)]
#[case::cff_as_truetype(b"CFF ", Outlines::TrueType, 1.0)]
fn only_cff_outlines_are_drawn_larger(
    #[case] tag: &[u8; 4],
    #[case] outlines: Outlines,
    #[case] scale: f64,
) {
    let run = GlyphRun {
        line: 0,
        style_run: 0,
        face: 0,
        font: font_with(tag),
        size: 100.0,
        stretch: 1.0,
        outlines,
        coords: Vec::new(),
        glyphs: Vec::new(),
    };
    assert_eq!(run.outline_scale(), scale);
}
