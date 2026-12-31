//! Unit tests for `src/typeset.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use kurbo::Size;
use nakkash_format::Kind;
use proptest::prelude::*;
use rstest::rstest;
use skrifa::instance::{LocationRef, Size as FontSize};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::*;
use crate::set::FontQuery;
use crate::style::{
    AUTO_LEADING, Caps, CharacterStyle, SUBSCRIPT_SCALE, SUBSCRIPT_SHIFT, SUPERSCRIPT_SCALE,
    SUPERSCRIPT_SHIFT, Script, StyledRun,
};
use crate::test_support::FIXTURE;

const REGULAR: &str = "InterVariable";
const BOLD: &str = "InterVariable-Bold";

fn style(name: &str, size: f64) -> CharacterStyle {
    CharacterStyle::new(FontQuery::PostScript(name.into()), size)
}

fn setter() -> Typesetter {
    Typesetter::new(FontSet::builtin())
}

fn lay(text: &StyledText) -> TextLayout {
    setter().layout(text).expect("the text lays out")
}

fn plain(text: &str, name: &str, size: f64) -> TextLayout {
    lay(&StyledText::plain(text, style(name, size)))
}

fn boxed(text: &str, name: &str, size: f64, justification: Justification) -> StyledText {
    let mut styled = StyledText::plain(text, style(name, size));
    styled.frame = TextFrame::Box {
        left: 10.0,
        top: 20.0,
        width: 300.0,
        height: 400.0,
    };
    styled
        .paragraphs
        .iter_mut()
        .for_each(|p| p.justification = justification);
    styled
}

/// The height of Inter's `d`, in ems, to whole thousandths: how far below a
/// box's top its first baseline sits.
const INTER_D: f64 = 0.728;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// The face `name` of the built-in set, its font and the location of its instance.
fn instance(name: &str) -> (Face, Vec<i16>) {
    let face = FontSet::builtin()
        .find(&FontQuery::PostScript(name.into()))
        .unwrap()
        .clone();
    let font = FontRef::from_index(face.data.data.as_ref(), face.data.index).unwrap();
    let location = font.axes().location(face.variations.iter().copied());
    let coords = location.coords().iter().map(|c| c.to_bits()).collect();
    (face, coords)
}

#[rstest]
#[case::regular(REGULAR)]
#[case::bold(BOLD)]
#[case::black_italic("InterVariableItalic-Black")]
fn advances_are_the_fonts_own(#[case] name: &str) {
    let (face, coords) = instance(name);
    let font = FontRef::from_index(face.data.data.as_ref(), face.data.index).unwrap();
    let skrifa_coords: Vec<_> = coords
        .iter()
        .map(|&c| skrifa::instance::NormalizedCoord::from_bits(c))
        .collect();
    let metrics = font.glyph_metrics(FontSize::new(100.0), LocationRef::new(&skrifa_coords));
    let charmap = font.charmap();
    for c in "Hamburgefonstiv".chars() {
        let layout = plain(&c.to_string(), name, 100.0);
        let run = &layout.runs[0];
        let glyph = &run.glyphs[0];
        let id = charmap.map(c).unwrap();
        assert_eq!(glyph.id, id.to_u32(), "{c}");
        let expected = f64::from(metrics.advance_width(GlyphId::new(glyph.id)).unwrap());
        assert!(
            close(glyph.advance, expected),
            "{c}: {} vs {expected}",
            glyph.advance
        );
        assert!(close(layout.lines[0].advances[0], expected));
        // Zero coordinates are the font's default instance, which Parley leaves out.
        let trimmed: Vec<i16> = match coords.iter().all(|&c| c == 0) {
            true => Vec::new(),
            false => coords.clone(),
        };
        assert_eq!(run.coords, trimmed);
    }
}

#[test]
fn a_heavier_instance_sets_wider() {
    let regular = plain("Hello", REGULAR, 100.0).lines[0].width;
    let bold = plain("Hello", BOLD, 100.0).lines[0].width;
    assert!(bold > regular + 1.0, "{bold} vs {regular}");
}

#[test]
fn point_text_starts_at_the_first_baseline() {
    let layout = plain("Hello world", REGULAR, 100.0);
    let line = &layout.lines[0];
    assert_eq!(
        (line.x, line.baseline, line.range.clone()),
        (0.0, 0.0, 0..11)
    );
    assert_eq!(line.characters, 11);
    assert_eq!(line.advances.len(), 11);
    assert!(close(*line.advances.last().unwrap(), line.width));
    // Glyphs follow on from one another, from the origin.
    let glyphs = &layout.runs[0].glyphs;
    assert_eq!(glyphs[0].x, 0.0);
    for pair in glyphs.windows(2) {
        assert!(close(pair[0].x + pair[0].advance, pair[1].x));
    }
    for (glyph, i) in glyphs.iter().zip(0..) {
        assert_eq!(glyph.cluster, i..i + 1);
        assert_eq!(glyph.y, 0.0);
    }
}

#[rstest]
#[case::none(0.0)]
#[case::loose(100.0)]
#[case::tight(-50.0)]
fn tracking_follows_every_character(#[case] tracking: f64) {
    let text = "Track";
    let base = plain(text, REGULAR, 80.0);
    let mut styled = StyledText::plain(text, style(REGULAR, 80.0));
    styled.runs[0].style.tracking = tracking;
    let tracked = lay(&styled);
    let per = tracking / 1000.0 * 80.0;
    for (a, b) in base.runs[0].glyphs.iter().zip(&tracked.runs[0].glyphs) {
        assert!(close(b.advance - a.advance, per));
    }
    let gained = tracked.lines[0].width - base.lines[0].width;
    assert!(close(gained, per * text.len() as f64), "{gained}");
}

#[test]
fn box_text_breaks_between_words_that_do_not_fit() {
    let text = "The quick brown fox jumps over the lazy dog";
    let layout = lay(&boxed(text, BOLD, 40.0, Justification::Left));
    let ranges: Vec<_> = layout.lines.iter().map(|l| l.range.clone()).collect();
    assert_eq!(ranges, [0..10, 10..20, 20..35, 35..43]);
    for (i, line) in layout.lines.iter().enumerate() {
        assert!(line.width <= 300.0);
        assert_eq!(line.x, 10.0);
        // A line that wraps has no room for the next word.
        if let Some(next) = layout.lines.get(i + 1) {
            let word = text[next.range.clone()].split(' ').next().unwrap();
            let longer = format!("{}{word}", &text[line.range.clone()]);
            assert!(plain(&longer, BOLD, 40.0).lines[0].width > 300.0);
        }
    }
    // The first baseline is the face's `d` below the box's top.
    assert!(close(layout.lines[0].baseline, 20.0 + INTER_D * 40.0));
    for pair in layout.lines.windows(2) {
        assert!(close(
            pair[1].baseline - pair[0].baseline,
            40.0 * AUTO_LEADING
        ));
    }
}

#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::right(Justification::Right, 1.0)]
#[case::center(Justification::Center, 0.5)]
fn lines_align_in_their_box_and_about_the_origin(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    let in_box = lay(&boxed("Hello", REGULAR, 50.0, justification));
    let line = &in_box.lines[0];
    assert!(
        close(line.x, 10.0 + anchor * (300.0 - line.width)),
        "{}",
        line.x
    );
    assert!(close(in_box.runs[0].glyphs[0].x, line.x));
    let mut point = StyledText::plain("Hello", style(REGULAR, 50.0));
    point.paragraphs[0].justification = justification;
    let point = lay(&point);
    let line = &point.lines[0];
    assert!(close(line.x, -anchor * line.width));
    assert!(close(point.runs[0].glyphs[0].x, line.x));
}

#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::right(Justification::Right, 1.0)]
#[case::center(Justification::Center, 0.5)]
fn tracked_point_lines_align_without_the_tracking_after_their_last_character(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    let mut point = StyledText::plain("Track ", style(REGULAR, 50.0));
    point.runs[0].style.tracking = 200.0;
    point.paragraphs[0].justification = justification;
    let point = lay(&point);
    let line = &point.lines[0];
    // The line aligns on all it advances, the trailing space included, less
    // the tracking after its last character, the space.
    let after = 200.0 / 1000.0 * 50.0;
    let full = *line.advances.last().unwrap();
    assert!(full > line.width, "the width leaves the space out");
    assert!(close(line.x, -anchor * (full - after)), "{}", line.x);
    // Faux bold's extra advance is not tracking: it aligns like an advance.
    let mut bold = StyledText::plain("Track", style(REGULAR, 50.0));
    bold.runs[0].style.faux_bold = true;
    bold.paragraphs[0].justification = justification;
    let bold = lay(&bold);
    let line = &bold.lines[0];
    assert!(close(line.x, -anchor * line.width), "{}", line.x);
}

#[rstest]
#[case::left_pos(Justification::Left, 0.0, 200.0)]
#[case::right_pos(Justification::Right, 1.0, 200.0)]
#[case::center_pos(Justification::Center, 0.5, 200.0)]
#[case::center_neg(Justification::Center, 0.5, -100.0)]
#[case::right_neg(Justification::Right, 1.0, -100.0)]
fn multi_script_composer_point_lines_subtract_twice_trailing_tracking(
    #[case] justification: Justification,
    #[case] anchor: f64,
    #[case] tracking: f64,
) {
    let mut point = StyledText::plain("Track ", style(REGULAR, 50.0));
    point.runs[0].style.tracking = tracking;
    point.paragraphs[0].justification = justification;
    point.paragraphs[0].composer = crate::style::Composer::MultiScript;
    let point = lay(&point);
    let line = &point.lines[0];
    let after = tracking / 1000.0 * 50.0;
    let full = *line.advances.last().unwrap();
    assert!(close(line.x, -anchor * (full - 2.0 * after)), "{}", line.x);
    // Faux bold's extra advance is not tracking: it is never doubled.
    let mut bold = StyledText::plain("Track", style(REGULAR, 50.0));
    bold.runs[0].style.faux_bold = true;
    bold.paragraphs[0].justification = justification;
    bold.paragraphs[0].composer = crate::style::Composer::MultiScript;
    let bold = lay(&bold);
    let line = &bold.lines[0];
    assert!(close(line.x, -anchor * line.width), "{}", line.x);
}

#[test]
fn multi_script_composer_does_not_change_box_text_alignment() {
    let mut latin = boxed("Track", REGULAR, 50.0, Justification::Center);
    latin.runs[0].style.tracking = 200.0;
    let mut multi = latin.clone();
    multi.paragraphs[0].composer = crate::style::Composer::MultiScript;
    assert!(close(lay(&latin).lines[0].x, lay(&multi).lines[0].x));
}

/// Stored layouts of point text with start and end indents (53 px
/// each in `.aep` projects): flush left starts at the start indent, flush
/// right ends at minus the end indent, centred sits on the origin.
#[rstest]
#[case::left(Justification::Left, 0.0, 20.0)]
#[case::right(Justification::Right, 1.0, -30.0)]
#[case::center(Justification::Center, 0.5, 0.0)]
#[case::last_left(Justification::JustifyLastLeft, 0.0, 20.0)]
#[case::last_right(Justification::JustifyLastRight, 1.0, -30.0)]
#[case::last_center(Justification::JustifyLastCenter, 0.5, 0.0)]
#[case::all(Justification::JustifyAll, 0.0, 20.0)]
fn point_lines_move_by_the_indent_of_the_side_they_are_anchored_on(
    #[case] justification: Justification,
    #[case] anchor: f64,
    #[case] shift: f64,
) {
    let mut point = StyledText::plain("Hello\nworld", style(REGULAR, 50.0));
    for paragraph in &mut point.paragraphs {
        paragraph.justification = justification;
        paragraph.start_indent = 20.0;
        paragraph.end_indent = 30.0;
    }
    let point = lay(&point);
    for (i, line) in point.lines.iter().enumerate() {
        assert!(close(line.x, shift - anchor * line.width), "{}", line.x);
        let first = point.runs.iter().find(|run| run.line == i).unwrap();
        assert!(close(first.glyphs[0].x, line.x));
    }
}

/// A box line aligns as a point line does, on its width
/// less the tracking after its last character: a centred line moves right
/// by half that tracking, a flush right one by all of it, and a flush left
/// or justified one not at all.
#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::right(Justification::Right, 1.0)]
#[case::center(Justification::Center, 0.5)]
#[case::last_right(Justification::JustifyLastRight, 1.0)]
#[case::last_center(Justification::JustifyLastCenter, 0.5)]
fn tracked_box_lines_align_without_the_tracking_after_their_last_character(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    let mut styled = boxed("Track", REGULAR, 50.0, justification);
    styled.runs[0].style.tracking = 200.0;
    styled.paragraphs[0].start_indent = 20.0;
    styled.paragraphs[0].end_indent = 30.0;
    let layout = lay(&styled);
    let line = &layout.lines[0];
    let after = 200.0 / 1000.0 * 50.0;
    let free = 300.0 - 20.0 - 30.0 - (line.width - after);
    assert!(close(line.x, 10.0 + 20.0 + anchor * free), "{}", line.x);
    assert!(close(layout.runs[0].glyphs[0].x, line.x));
}

/// A point line's trailing white space counts when it is aligned: `I Love You ` in m549 is centred on all 220.96 px it advances, and
/// `creators ` in m596 ends its 282.67 px, space included, on the origin.
#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::right(Justification::Right, 1.0)]
#[case::center(Justification::Center, 0.5)]
fn point_lines_align_on_their_trailing_white_space(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    let mut point = StyledText::plain("Hello  \nworld", style(REGULAR, 50.0));
    point
        .paragraphs
        .iter_mut()
        .for_each(|p| p.justification = justification);
    let point = lay(&point);
    let spaced = &point.lines[0];
    let full = *spaced.advances.last().unwrap();
    assert!(full > spaced.width + 20.0, "two spaces: {full}");
    assert!(close(spaced.x, -anchor * full), "{}", spaced.x);
    let plain = &point.lines[1];
    assert!(close(plain.x, -anchor * plain.width), "{}", plain.x);
}

/// A point line a fit wraps lets the space it wrapped at hang, as a box
/// line does; only the paragraph's last line counts its trailing space.
#[test]
fn a_wrapped_point_line_lets_its_space_hang() {
    let mut point = StyledText::plain("Hello world again ", style(REGULAR, 50.0));
    point.paragraphs[0].justification = Justification::Center;
    let layout = setter().set(&point, Some(200.0)).unwrap();
    let (last, wrapped) = layout.lines.split_last().unwrap();
    assert!(!wrapped.is_empty());
    for line in wrapped {
        assert!(
            *line.advances.last().unwrap() > line.width,
            "it ends in a space"
        );
        assert!(close(line.x, -0.5 * line.width), "{}", line.x);
    }
    let full = *last.advances.last().unwrap();
    assert!(close(last.x, -0.5 * full), "{}", last.x);
}

/// In a box, a line's trailing white space hangs past the
/// edge it aligns to, at a paragraph's end as at a wrap: `Ultra-slim &
/// screwless ` in m618 ends its letters on the box's right edge and its
/// space 10.2 px past it.
#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::right(Justification::Right, 1.0)]
#[case::center(Justification::Center, 0.5)]
#[case::last_right(Justification::JustifyLastRight, 1.0)]
fn box_lines_hang_their_trailing_white_space(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    let text = "Hello  \nThe quick brown fox jumps over the lazy dog";
    let layout = lay(&boxed(text, REGULAR, 40.0, justification));
    let ends: Vec<bool> = (0..layout.lines.len())
        .map(|i| {
            layout
                .lines
                .get(i + 1)
                .is_none_or(|next| next.paragraph != layout.lines[i].paragraph)
        })
        .collect();
    assert!(layout.lines.len() > 3, "the second paragraph wraps");
    for (line, ends) in layout.lines.iter().zip(ends) {
        // A justified paragraph's lines before its last fill the box.
        let anchor = match justification {
            Justification::JustifyLastRight if !ends => continue,
            _ => anchor,
        };
        assert!(
            close(line.x, 10.0 + anchor * (300.0 - line.width)),
            "{} {}",
            line.x,
            line.width
        );
    }
    let spaced = &layout.lines[0];
    assert!(*spaced.advances.last().unwrap() > spaced.width + 15.0);
}

#[test]
fn a_box_line_too_wide_to_align_starts_at_the_box() {
    let mut styled = boxed("Overflowing", REGULAR, 80.0, Justification::Center);
    styled.runs[0].style.tracking = 200.0;
    let layout = lay(&styled);
    assert!(layout.lines[0].width > 300.0);
    assert!(close(layout.lines[0].x, 10.0), "{}", layout.lines[0].x);
}

#[rstest]
#[case::last_left(Justification::JustifyLastLeft, Some(0.0))]
#[case::last_right(Justification::JustifyLastRight, Some(1.0))]
#[case::last_center(Justification::JustifyLastCenter, Some(0.5))]
#[case::all(Justification::JustifyAll, None)]
fn justified_lines_fill_the_box(#[case] justification: Justification, #[case] last: Option<f64>) {
    let text = "The quick brown fox jumps over the lazy dog";
    let layout = lay(&boxed(text, BOLD, 40.0, justification));
    let (end, rest) = layout.lines.split_last().unwrap();
    for line in rest {
        assert!(close(line.width, 300.0), "{}", line.width);
        assert!(close(
            *line.advances.last().unwrap() - line.advances[line.advances.len() - 2],
            line.advances.last().unwrap() - line.advances[line.advances.len() - 2]
        ));
        assert_eq!(line.x, 10.0);
    }
    match last {
        Some(anchor) => assert!(close(end.x, 10.0 + anchor * (300.0 - end.width))),
        None => assert!(close(end.width, 300.0) && end.x == 10.0),
    }
    // Justification widens the spaces: the line's last glyph ends at its width.
    let line_runs: Vec<_> = layout.runs.iter().filter(|r| r.line == 0).collect();
    let last_glyph = line_runs
        .last()
        .unwrap()
        .glyphs
        .iter()
        .rev()
        .nth(1)
        .unwrap();
    assert!(close(last_glyph.x + last_glyph.advance, 10.0 + 300.0));
}

#[test]
fn indents_narrow_and_move_box_lines() {
    let text = "The quick brown fox jumps over the lazy dog";
    let mut styled = boxed(text, REGULAR, 30.0, Justification::Left);
    let paragraph = &mut styled.paragraphs[0];
    paragraph.start_indent = 20.0;
    paragraph.end_indent = 30.0;
    paragraph.first_line_indent = 40.0;
    let layout = lay(&styled);
    assert!(close(layout.lines[0].x, 10.0 + 20.0 + 40.0));
    assert!(layout.lines[0].width <= 300.0 - 20.0 - 30.0 - 40.0);
    for line in &layout.lines[1..] {
        assert!(close(line.x, 30.0));
        assert!(line.width <= 250.0);
    }
}

#[test]
fn characters_scaled_across_widen_their_advances_and_tracking() {
    let text = "Wide\nset";
    let base = plain(text, REGULAR, 80.0);
    let mut styled = StyledText::plain(text, style(REGULAR, 80.0));
    styled.runs[0].style.tracking = 50.0;
    let tracked = lay(&styled);
    styled.runs[0].style.horizontal_scale = 0.5;
    let narrow = lay(&styled);
    // Every advance, its tracking included, halves; the lines keep their
    // baselines, as automatic leading stays a multiple of the unscaled size.
    for (a, b) in tracked.runs.iter().zip(&narrow.runs) {
        assert!(close(b.size, a.size * 0.5) && b.stretch == 2.0);
        for (a, b) in a.glyphs.iter().zip(&b.glyphs) {
            assert!(
                close(b.advance, a.advance * 0.5),
                "{} {}",
                a.advance,
                b.advance
            );
        }
    }
    for ((a, b), plain) in tracked.lines.iter().zip(&narrow.lines).zip(&base.lines) {
        assert!(close(b.width, a.width * 0.5) && close(b.baseline, plain.baseline));
        // The glyphs drawn twice as tall as their laid-out size reach as high
        // as the unscaled ones.
        assert!(close(b.ascent, plain.ascent) && close(b.descent, plain.descent));
    }
}

#[test]
fn characters_scaled_up_keep_their_advances_and_grow_their_lines() {
    let base = plain("Tall", REGULAR, 80.0);
    let mut styled = StyledText::plain("Tall", style(REGULAR, 80.0));
    styled.runs[0].style.vertical_scale = 1.5;
    let tall = lay(&styled);
    assert!(close(tall.lines[0].width, base.lines[0].width));
    assert!(close(tall.lines[0].ascent, base.lines[0].ascent * 1.5));
    assert!(close(tall.lines[0].baseline, base.lines[0].baseline));
    let (inks, plain_inks) = (tall.runs[0].inks(), base.runs[0].inks());
    let (t, p) = (inks[0].unwrap(), plain_inks[0].unwrap());
    assert!(close(t.height(), p.height() * 1.5) && close(t.y1, p.y1));
}

#[rstest]
#[case::regular(REGULAR, 100.0)]
#[case::bold(BOLD, 37.0)]
fn box_texts_first_baseline_is_its_faces_d_below_the_top(#[case] name: &str, #[case] size: f64) {
    let layout = lay(&boxed("Hxg", name, size, Justification::Left));
    let line = &layout.lines[0];
    assert!(
        close(line.baseline, 20.0 + INTER_D * size),
        "{}",
        line.baseline
    );
    // Less than an ascent down: capitals and accents may rise above the top.
    assert!(line.baseline < 20.0 + line.ascent);
}

#[test]
fn a_first_line_of_several_sizes_sits_below_the_top_by_its_largest() {
    let mut styled = boxed("ab\ncd", REGULAR, 30.0, Justification::Left);
    styled.runs = vec![
        StyledRun {
            range: 0..1,
            style: style(REGULAR, 30.0),
        },
        StyledRun {
            range: 1..5,
            style: style(BOLD, 60.0),
        },
    ];
    let layout = lay(&styled);
    assert!(close(layout.lines[0].baseline, 20.0 + INTER_D * 60.0));
    // Only the first line: the next is a leading below it.
    assert!(close(
        layout.lines[1].baseline - layout.lines[0].baseline,
        60.0 * AUTO_LEADING
    ));
}

#[test]
fn faux_bold_lowers_the_first_baseline_by_half_its_added_space() {
    let mut styled = boxed("Bold", REGULAR, 54.0, Justification::Left);
    styled.runs[0].style.faux_bold = true;
    let layout = lay(&styled);
    let rise = FAUX_BOLD_TRACKING / 2.0 / 1000.0;
    assert!(close(
        layout.lines[0].baseline,
        20.0 + (INTER_D + rise) * 54.0
    ));
}

#[test]
fn an_empty_first_paragraph_sits_below_the_top_by_its_own_run() {
    let mut styled = boxed("\nWord", REGULAR, 50.0, Justification::Left);
    styled.runs = vec![
        StyledRun {
            range: 0..1,
            style: style(REGULAR, 50.0),
        },
        StyledRun {
            range: 1..5,
            style: style(REGULAR, 20.0),
        },
    ];
    let layout = lay(&styled);
    assert!(close(layout.lines[0].baseline, 20.0 + INTER_D * 50.0));
}

#[test]
fn scales_leave_the_first_baseline_where_the_written_size_puts_it() {
    let plain = lay(&boxed("Wide", REGULAR, 80.0, Justification::Left));
    let mut scaled = boxed("Wide", REGULAR, 80.0, Justification::Left);
    scaled.runs[0].style.horizontal_scale = 1.5;
    scaled.runs[0].style.vertical_scale = 1.5;
    let scaled = lay(&scaled);
    assert!(close(scaled.lines[0].baseline, plain.lines[0].baseline));
    assert!(close(plain.lines[0].baseline, 20.0 + INTER_D * 80.0));
}

#[rstest]
#[case::as_written(1.0)]
#[case::stretched(1.5)]
fn box_text_in_a_face_without_a_d_sits_its_line_ascent_below_the_top(#[case] vertical_scale: f64) {
    let mut set = FontSet::new();
    set.add_bytes(crate::test_support::without('d'), "no-d.ttf")
        .expect("the fixture is a font");
    let mut styled = boxed("AB", "FixtureSans-Black", 40.0, Justification::Left);
    styled.runs[0].style.vertical_scale = vertical_scale;
    let layout = Typesetter::new(set).layout(&styled).expect("lays out");
    let line = &layout.lines[0];
    // The rule before the `d`'s: the line's ascent, vertical scale applied.
    assert!(line.ascent > 40.0 * 0.5 * vertical_scale, "{}", line.ascent);
    assert_eq!(line.baseline, 20.0 + line.ascent);
}

#[rstest]
#[case::auto(Leading::Auto, [0.0, 60.0, 120.0])]
#[case::fixed(Leading::Px(80.0), [0.0, 80.0, 160.0])]
fn baselines_step_by_the_leading(#[case] leading: Leading, #[case] baselines: [f64; 3]) {
    let mut styled = StyledText::plain("A\nB\nC", style(REGULAR, 50.0));
    styled.runs[0].style.leading = leading;
    let layout = lay(&styled);
    let found: Vec<f64> = layout.lines.iter().map(|l| l.baseline).collect();
    assert!(
        found.iter().zip(baselines).all(|(&a, b)| close(a, b)),
        "{found:?}"
    );
    let paragraphs: Vec<usize> = layout.lines.iter().map(|l| l.paragraph).collect();
    assert_eq!(paragraphs, [0, 1, 2]);
}

#[test]
fn paragraph_space_comes_between_paragraphs() {
    let mut styled = StyledText::plain("A\nB\nC", style(REGULAR, 50.0));
    styled.paragraphs[0].space_before = 1000.0;
    styled.paragraphs[1].space_before = 10.0;
    styled.paragraphs[1].space_after = 5.0;
    let layout = lay(&styled);
    let found: Vec<f64> = layout.lines.iter().map(|l| l.baseline).collect();
    assert!(
        close(found[0], 0.0) && close(found[1], 70.0) && close(found[2], 135.0),
        "{found:?}"
    );
}

#[test]
fn baseline_shift_raises_glyphs() {
    let mut styled = StyledText::plain("x2", style(REGULAR, 40.0));
    styled.runs = vec![
        StyledRun {
            range: 0..1,
            style: style(REGULAR, 40.0),
        },
        StyledRun {
            range: 1..2,
            style: CharacterStyle {
                baseline_shift: 12.0,
                ..style(REGULAR, 40.0)
            },
        },
    ];
    let layout = lay(&styled);
    let ys: Vec<f64> = layout.runs.iter().map(|r| r.glyphs[0].y).collect();
    assert_eq!(ys, [0.0, -12.0]);
    assert_eq!(
        layout.runs.iter().map(|r| r.style_run).collect::<Vec<_>>(),
        [0, 1]
    );
}

#[test]
fn runs_keep_their_own_faces() {
    let mut styled = StyledText::plain("ab", style(REGULAR, 40.0));
    styled.runs = vec![
        StyledRun {
            range: 0..1,
            style: style(REGULAR, 40.0),
        },
        StyledRun {
            range: 1..2,
            style: style(BOLD, 40.0),
        },
    ];
    let layout = lay(&styled);
    let set = FontSet::builtin();
    let faces: Vec<&str> = layout
        .runs
        .iter()
        .map(|r| set.faces()[r.face].postscript_name.as_str())
        .collect();
    assert_eq!(faces, [REGULAR, BOLD]);
    assert_eq!(layout.runs[1].coords, instance(BOLD).1);
}

#[test]
fn all_caps_upper_cases_before_shaping() {
    let mut styled = StyledText::plain("Straße", style(REGULAR, 40.0));
    styled.runs[0].style.caps = Caps::All;
    let layout = lay(&styled);
    let upper = plain("STRASSE", REGULAR, 40.0);
    let ids = |l: &TextLayout| l.runs[0].glyphs.iter().map(|g| g.id).collect::<Vec<_>>();
    assert_eq!(ids(&layout), ids(&upper));
    // `ß` is two bytes of the source and sets as two glyphs; each shows it.
    let clusters: Vec<_> = layout.runs[0]
        .glyphs
        .iter()
        .map(|g| g.cluster.clone())
        .collect();
    assert_eq!(clusters[4..], [4..6, 4..6, 6..7]);
    let line = &layout.lines[0];
    assert_eq!((line.range.clone(), line.advances.len()), (0..7, 6));
    assert!(close(line.advances[5], upper.lines[0].width));
}

#[test]
fn small_caps_set_lower_case_smaller() {
    let mut styled = StyledText::plain("Ab", style(REGULAR, 100.0));
    styled.runs[0].style.caps = Caps::Small;
    let layout = lay(&styled);
    let sizes: Vec<f64> = layout.runs.iter().map(|r| r.size).collect();
    assert!(close(sizes[0], 100.0) && close(sizes[1], 70.0), "{sizes:?}");
    let b = plain("B", REGULAR, 70.0).runs[0].glyphs[0].id;
    assert_eq!(layout.runs[1].glyphs[0].id, b);
}

#[test]
fn empty_paragraphs_still_take_a_line() {
    let layout = plain("A\n\nB", REGULAR, 50.0);
    let lines: Vec<_> = layout
        .lines
        .iter()
        .map(|l| (l.range.clone(), l.advances.len()))
        .collect();
    assert_eq!(lines, [(0..1, 1), (2..2, 0), (3..4, 1)]);
    assert!(close(layout.lines[2].baseline, 120.0));
    let trailing = plain("A\n", REGULAR, 50.0);
    assert_eq!(trailing.lines.len(), 2);
}

#[test]
fn an_empty_text_has_no_lines() {
    let empty = StyledText {
        runs: Vec::new(),
        ..StyledText::plain("", style(REGULAR, 10.0))
    };
    let mut setter = setter();
    assert_eq!(setter.layout(&empty).unwrap().lines, []);
    assert_eq!(setter.measure(&empty).unwrap(), Size::ZERO);
}

#[test]
fn measure_is_the_size_of_the_bounds() {
    let mut setter = setter();
    let text = boxed(
        "The quick brown fox jumps",
        REGULAR,
        30.0,
        Justification::Left,
    );
    let layout = setter.layout(&text).unwrap();
    assert_eq!(setter.measure(&text).unwrap(), layout.size());
    // From the first line's ascent, which may rise above the box's top, to
    // the last line's descent.
    let (first, last) = (&layout.lines[0], layout.lines.last().unwrap());
    let height = last.baseline + last.descent - (first.baseline - first.ascent);
    assert!(close(layout.size().height, height));
}

#[test]
fn control_characters_show_nothing() {
    let layout = plain("a\tb", REGULAR, 40.0);
    let clusters: Vec<_> = layout.runs[0]
        .glyphs
        .iter()
        .map(|g| g.cluster.clone())
        .collect();
    assert_eq!(clusters, [0..1, 2..3]);
    assert_eq!(layout.lines[0].advances.len(), 3);
}

#[test]
fn a_line_separator_breaks_the_line_inside_its_paragraph() {
    let layout = plain("AB\u{2028}C", REGULAR, 50.0);
    let lines: Vec<_> = layout
        .lines
        .iter()
        .map(|l| (l.paragraph, l.range.clone()))
        .collect();
    assert_eq!(lines, [(0, 0..5), (0, 5..6)]);
    assert!(close(layout.lines[1].baseline, 60.0));
    let clusters: Vec<_> = layout
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter().map(|g| g.cluster.clone()))
        .collect();
    assert_eq!(clusters, [0..1, 1..2, 5..6]);
}

#[test]
fn utf16_lengths_count_characters() {
    let layout = plain("Ωé", REGULAR, 40.0);
    assert_eq!(
        (layout.lines[0].range.clone(), layout.lines[0].characters),
        (0..4, 2)
    );
}

#[test]
fn an_unknown_font_is_an_error() {
    let text = StyledText::plain("a", style("Nope-Bold", 10.0));
    let error = setter().layout(&text).unwrap_err();
    assert_eq!(
        (error.kind, error.path_text().as_deref()),
        (Kind::UnknownName, Some("runs[0].style.font"))
    );
    assert!(error.expected.unwrap().contains(REGULAR));
}

#[rstest]
#[case::cjk("a日")]
#[case::emoji("ok 🙂")]
fn a_character_without_a_glyph_is_an_error(#[case] text: &str) {
    let error = setter()
        .layout(&StyledText::plain(text, style(REGULAR, 10.0)))
        .unwrap_err();
    assert_eq!(
        (
            error.kind,
            error.path_text().as_deref(),
            error.expected.as_deref()
        ),
        (
            Kind::Missing,
            Some("runs[0]"),
            Some("a font that covers every character of its run")
        )
    );
}

#[test]
fn an_invalid_text_is_refused_before_layout() {
    let mut text = StyledText::plain("ab", style(REGULAR, 10.0));
    text.runs[0].range = 0..1;
    let error = setter().layout(&text).unwrap_err();
    assert_eq!(
        (error.kind, error.path_text().as_deref()),
        (Kind::Invalid, Some("runs"))
    );
}

#[test]
fn error_messages() {
    let mut setter = setter();
    let mut report = Vec::new();
    let mut push = |what: &str, text: StyledText| {
        let error = setter.layout(&text).unwrap_err();
        report.push(format!("{what}: {error}"));
    };
    push(
        "unknown font",
        StyledText::plain("a", style("Nope-Bold", 10.0)),
    );
    push(
        "missing glyph",
        StyledText::plain("a日", style(REGULAR, 10.0)),
    );
    let mut bad = StyledText::plain("a", style(REGULAR, 0.0));
    push("zero size", bad.clone());
    bad.runs[0].style.size = 10.0;
    bad.paragraphs.clear();
    push("paragraph count", bad);
    let mut font = FontSet::new();
    report.push(format!(
        "not a font: {}",
        font.add_bytes(b"nope".to_vec(), "nope.ttf").unwrap_err()
    ));
    insta::assert_snapshot!(report.join("\n"));
}

#[test]
fn a_character_without_a_glyph_may_be_the_fonts_own_box() {
    let mut text = StyledText::plain("a日b", style(REGULAR, 10.0));
    text.runs[0].style.missing_glyphs = MissingGlyphs::Box;
    let layout = lay(&text);
    let glyphs: Vec<_> = layout.runs.iter().flat_map(|run| &run.glyphs).collect();
    let [a, box_of_it, b] = glyphs.as_slice() else {
        panic!("{glyphs:?}");
    };
    assert_eq!((box_of_it.id, box_of_it.cluster.clone()), (0, 1..4));
    // It takes its place in the line as any other does.
    assert!(box_of_it.advance > 0.0 && a.x < box_of_it.x && box_of_it.x < b.x);
    assert!(a.id != 0 && b.id != 0);
}

#[test]
fn glyph_runs_draw_with_the_renderer() {
    use vello_cpu::peniko::color::palette::css::BLACK;
    use vello_cpu::{Pixmap, RenderContext, Resources};

    let (left, top) = (10.0, 80.0);
    let mut styled = StyledText::plain("Hello", style(BOLD, 64.0));
    styled.frame = TextFrame::Box {
        left,
        top: top - 60.0,
        width: 300.0,
        height: 100.0,
    };
    let layout = lay(&styled);
    let (width, height) = (320u16, 120u16);
    let mut ctx = RenderContext::new(width, height);
    let mut resources = Resources::new();
    ctx.set_paint(BLACK);
    for run in &layout.runs {
        // The font data and the coordinates are the renderer's own types.
        let font: &vello_cpu::peniko::FontData = &run.font;
        ctx.glyph_run(&mut resources, font)
            .font_size(run.size as f32)
            .normalized_coords(&run.coords)
            .fill_glyphs(run.glyphs.iter().map(|g| vello_cpu::Glyph {
                id: g.id,
                x: g.x as f32,
                y: g.y as f32,
            }))
            .unwrap();
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(width, height);
    ctx.render(&mut pixmap, &mut resources);
    let inked: Vec<(usize, usize)> = pixmap
        .data()
        .iter()
        .enumerate()
        .filter(|(_, p)| p.a > 128)
        .map(|(i, _)| (i % usize::from(width), i / usize::from(width)))
        .collect();
    assert!(inked.len() > 500, "{} pixels", inked.len());
    let line = &layout.lines[0];
    let (min_x, max_x) = inked
        .iter()
        .fold((usize::MAX, 0), |(a, b), &(x, _)| (a.min(x), b.max(x)));
    let (min_y, max_y) = inked
        .iter()
        .fold((usize::MAX, 0), |(a, b), &(_, y)| (a.min(y), b.max(y)));
    // The ink sits on the line: from its start to its width, between its ascent and baseline.
    assert!(
        (min_x as f64) >= line.x && (min_x as f64) < line.x + 10.0,
        "{min_x}"
    );
    assert!((max_x as f64) <= line.x + line.width && (max_x as f64) > line.x + line.width - 10.0);
    assert!((min_y as f64) >= line.baseline - line.ascent);
    assert!((max_y as f64) <= line.baseline + 1.0 && (max_y as f64) > line.baseline - 2.0);
}

#[test]
fn debug_names_the_face_count() {
    let setter = setter();
    assert_eq!(setter.fonts().faces().len(), 18);
    assert_eq!(format!("{setter:?}"), "Typesetter { faces: 18, .. }");
}

/// A styled text of `chars`, cut into runs at `cuts` (taken as fractions).
fn arbitrary_text(chars: Vec<char>, cuts: Vec<f64>, sizes: Vec<f64>) -> StyledText {
    let text: String = chars.into_iter().collect();
    let boundaries: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(1).collect();
    let mut ends: Vec<usize> = cuts
        .iter()
        .filter_map(|f| {
            boundaries
                .get((f * boundaries.len() as f64) as usize)
                .copied()
        })
        .collect();
    ends.push(text.len());
    ends.sort_unstable();
    ends.dedup();
    let faces = [REGULAR, BOLD, "InterVariableItalic-Light"];
    let mut start = 0;
    let runs = ends
        .into_iter()
        .filter(|&end| end > 0)
        .enumerate()
        .map(|(i, end)| {
            let run = StyledRun {
                range: start..end,
                style: CharacterStyle {
                    caps: [Caps::Normal, Caps::All, Caps::Small, Caps::AllSmall][i % 4],
                    tracking: sizes[i % sizes.len()] * 3.0 - 200.0,
                    baseline_shift: sizes[i % sizes.len()] / 10.0,
                    ..style(faces[i % faces.len()], sizes[i % sizes.len()])
                },
            };
            start = end;
            run
        })
        .collect();
    StyledText {
        runs,
        ..StyledText::plain(text, style(REGULAR, 10.0))
    }
}

fn justification() -> impl Strategy<Value = Justification> {
    prop::sample::select(vec![
        Justification::Left,
        Justification::Right,
        Justification::Center,
        Justification::JustifyLastLeft,
        Justification::JustifyLastRight,
        Justification::JustifyLastCenter,
        Justification::JustifyAll,
    ])
}

/// Checks what every layout promises about its source text.
fn check_layout(text: &StyledText, layout: &TextLayout) {
    for line in &layout.lines {
        assert!(text.text.is_char_boundary(line.range.start));
        assert!(text.text.is_char_boundary(line.range.end));
        assert_eq!(
            line.advances.len(),
            text.text[line.range.clone()].chars().count()
        );
        assert!(line.width.is_finite() && line.baseline.is_finite());
    }
    for run in &layout.runs {
        for glyph in &run.glyphs {
            assert!(text.text.get(glyph.cluster.clone()).is_some());
            assert!(glyph.x.is_finite() && glyph.y.is_finite());
        }
    }
}

proptest! {
    #[test]
    fn layout_never_panics(
        chars in prop::collection::vec(any::<char>(), 0..24),
        cuts in prop::collection::vec(0.0..1.0f64, 0..4),
        sizes in prop::collection::vec(1.0..200.0f64, 1..4),
        width in 1.0..400.0f64,
        boxed in any::<bool>(),
        justification in justification(),
    ) {
        let mut text = arbitrary_text(chars, cuts, sizes);
        text.paragraphs = vec![ParagraphStyle { justification, ..ParagraphStyle::default() }; text.paragraphs.len()];
        if boxed {
            text.frame = TextFrame::Box { left: 0.0, top: 0.0, width, height: 100.0 };
        }
        if let Ok(layout) = setter().layout(&text) {
            check_layout(&text, &layout);
        }
    }

    #[test]
    fn latin_text_always_lays_out(
        chars in prop::collection::vec(prop::sample::select(" \n\tabcxyzABCßéÆ.,!-0129fiffl".chars().collect::<Vec<_>>()), 0..60),
        cuts in prop::collection::vec(0.0..1.0f64, 0..4),
        sizes in prop::collection::vec(4.0..120.0f64, 1..4),
        width in 1.0..400.0f64,
        justification in justification(),
    ) {
        let mut text = arbitrary_text(chars, cuts, sizes);
        text.paragraphs = vec![ParagraphStyle { justification, first_line_indent: 12.0, start_indent: 5.0, ..ParagraphStyle::default() }; text.paragraphs.len()];
        text.frame = TextFrame::Box { left: 0.0, top: 0.0, width, height: 100.0 };
        let layout = setter().layout(&text).unwrap();
        check_layout(&text, &layout);
        prop_assert_eq!(layout.lines.len() >= text.paragraphs.len(), !text.runs.is_empty());
    }
}

/// A collection of the fixture and the built-in upright Inter, in that order.
fn fixture_and_inter() -> FontSet {
    let bytes =
        crate::test_support::collection(&[crate::test_support::FIXTURE, crate::set::BUILTIN[0].1]);
    let mut set = FontSet::new();
    set.add_bytes(bytes, "pair.ttc").expect("a collection");
    set
}

#[test]
fn a_face_of_a_collection_sets_its_text_in_itself() {
    let set = fixture_and_inter();
    assert_eq!(set.faces()[0].postscript_name, "FixtureSans-Black");
    assert_eq!(set.faces()[0].data.index, 0);
    assert_eq!(set.faces()[7].postscript_name, BOLD);
    assert_eq!(set.faces()[7].data.index, 1);
    let mut typesetter = Typesetter::new(set);
    // The fixture has no `H`: text set in the collection's other face would
    // fail as a glyph its face lacks.
    let layout = typesetter
        .layout(&StyledText::plain("Hello", style(BOLD, 40.0)))
        .expect("the second face sets its text");
    let inter = plain("Hello", BOLD, 40.0);
    let ids = |l: &TextLayout| {
        l.runs
            .iter()
            .flat_map(|r| r.glyphs.iter().map(|g| g.id))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&layout), ids(&inter));
    assert!(close(layout.lines[0].width, inter.lines[0].width));
    typesetter
        .layout(&StyledText::plain("AB", style("FixtureSans-Black", 40.0)))
        .expect("the first face sets its text too");
}

#[test]
fn a_face_of_a_collection_is_registered_alone() {
    let set = fixture_and_inter();
    let face = &set.faces()[7].data;
    let own = alone(face);
    let bytes = own.data.data();
    let original = face.data.data();
    assert_eq!(own.index, 0);
    assert_eq!(&bytes[..12], b"ttcf\0\x01\0\0\0\0\0\x01");
    assert_eq!(bytes[12..16], original[16..20]);
    assert_eq!(bytes[20..], original[20..]);
    let font = FontRef::from_index(bytes, 0).expect("the copy is a font");
    assert!(font.charmap().map('H').is_some());
    // A lone font is registered as it is.
    let builtin = FontSet::builtin();
    let lone = &builtin.faces()[0].data;
    assert_eq!(alone(lone).data.id(), lone.data.id());
}

#[test]
fn without_kerning_each_character_advances_by_its_own_width() {
    // Inter kerns `T` and `o` together.
    let kerned = plain("To", REGULAR, 100.0);
    let mut styled = StyledText::plain("To", style(REGULAR, 100.0));
    styled.runs[0].style.kerning = Kerning::None;
    let apart = lay(&styled);
    let (face, coords) = instance(REGULAR);
    let font = FontRef::from_index(face.data.data.as_ref(), face.data.index).unwrap();
    let coords: Vec<_> = coords
        .iter()
        .map(|&c| skrifa::instance::NormalizedCoord::from_bits(c))
        .collect();
    let metrics = font.glyph_metrics(FontSize::new(100.0), LocationRef::new(&coords));
    for glyph in &apart.runs[0].glyphs {
        let own = f64::from(metrics.advance_width(GlyphId::new(glyph.id)).unwrap());
        assert!(close(glyph.advance, own), "{} vs {own}", glyph.advance);
    }
    assert!(kerned.lines[0].width < apart.lines[0].width - 1.0);
}

/// The fixture closes a space up to a `T` by 30.5 thousandths of an em, and to
/// an `n` not at all.
#[rstest]
#[case::kerned("nT", Kerning::Font, -30.5)]
#[case::not_kerned("Tn", Kerning::Font, 0.0)]
#[case::its_space_is_there("nT ", Kerning::Font, 0.0)]
#[case::without_kerning("nT", Kerning::None, 0.0)]
#[case::optical("nT", Kerning::Optical, 0.0)]
fn a_paragraph_ends_kerned_with_its_break(
    #[case] words: &str,
    #[case] kerning: Kerning,
    #[case] kern: f64,
) {
    let mut set = FontSet::builtin();
    set.add_bytes(FIXTURE.to_vec(), "FixtureSans-Black.ttf")
        .expect("the fixture is a font");
    let mut setter = Typesetter::new(set);
    let mut lay = |words: &str| {
        let mut text = StyledText::plain(words, style("FixtureSans-Black", 200.0));
        text.runs[0].style.kerning = kerning;
        text.runs[0].style.horizontal_scale = 1.5;
        for paragraph in &mut text.paragraphs {
            paragraph.justification = Justification::Right;
        }
        setter.layout(&text).expect("the text lays out")
    };
    // A line's glyphs end, right-aligned, where its last character's
    // advance does: past the origin by what the break is drawn in.
    let ends = |layout: &TextLayout, line: usize| {
        let run = layout.runs.iter().rfind(|run| run.line == line).unwrap();
        let last = run.glyphs.last().unwrap();
        last.x + last.advance
    };
    let past = -kern / 1000.0 * 200.0 * 1.5;
    let alone = lay(words);
    assert!(close(ends(&alone, 0), past), "{}", ends(&alone, 0));
    // Every paragraph has its break.
    let two = lay(&format!("{words}\n{words}"));
    for line in 0..2 {
        assert!(close(ends(&two, line), past), "{}", ends(&two, line));
    }
}

#[test]
fn a_pair_given_its_kern_is_not_measured() {
    let mut styled = StyledText::plain("ATo", style(REGULAR, 100.0));
    styled.runs[0].style.kerning = Kerning::Optical;
    let measured = lay(&styled);
    styled.runs[0].style.optical_pairs = Arc::new(BTreeMap::from([(('A', 'T'), -200.0)]));
    let given = lay(&styled);
    styled.runs[0].style.kerning = Kerning::None;
    let apart = lay(&styled);
    let advances = |layout: &TextLayout| -> Vec<f64> {
        let glyphs = layout.runs.iter().flat_map(|run| &run.glyphs);
        glyphs.map(|g| g.advance).collect()
    };
    let (measured, given, apart) = (advances(&measured), advances(&given), advances(&apart));
    // 200 thousandths of 100 px; the pair it does not name is as before.
    assert!(close(given[0], apart[0] - 20.0), "{given:?} {apart:?}");
    assert!(close(given[1], measured[1]), "{given:?} {measured:?}");
}

#[test]
fn multi_run_line_uses_the_largest_run_leading() {
    let mut mixed = StyledText::plain("top\nsat 18th", style(REGULAR, 100.0));
    mixed.paragraphs = vec![ParagraphStyle::default(), ParagraphStyle::default()];
    let mut r_auto = CharacterStyle {
        script: Script::Superscript,
        ..style(REGULAR, 110.0)
    };
    r_auto.leading = Leading::Auto;
    let mut r_px_mid = CharacterStyle {
        script: Script::Superscript,
        ..style(REGULAR, 110.0)
    };
    r_px_mid.leading = Leading::Px(129.0);
    let mut r_px_low = CharacterStyle {
        script: Script::Superscript,
        ..style(REGULAR, 74.0)
    };
    r_px_low.leading = Leading::Px(89.0);
    mixed.runs = vec![
        StyledRun {
            range: 0..4,
            style: style(REGULAR, 100.0),
        },
        StyledRun {
            range: 4..8,
            style: r_auto,
        },
        StyledRun {
            range: 8..10,
            style: r_px_mid,
        },
        StyledRun {
            range: 10..12,
            style: r_px_low,
        },
    ];
    let layout = lay(&mixed);
    assert_eq!(layout.lines.len(), 2);
    // Max run leading on line 1 is 110 * 1.2 = 132.0, unscaled by superscript.
    let step = layout.lines[1].baseline - layout.lines[0].baseline;
    assert!(close(step, 132.0), "baseline step {step}");
}

#[test]
fn superscript_and_subscript_scale_size_tracking_and_shift_but_keep_leading_and_box_top() {
    let mut sup = style(REGULAR, 100.0);
    sup.tracking = 50.0;
    let mut sup_run = sup.clone();
    sup_run.script = Script::Superscript;
    let mut sub_run = sup.clone();
    sub_run.script = Script::Subscript;

    let mut text = StyledText::plain("x23", sup.clone());
    text.runs = vec![
        StyledRun {
            range: 0..1,
            style: sup.clone(),
        },
        StyledRun {
            range: 1..2,
            style: sup_run,
        },
        StyledRun {
            range: 2..3,
            style: sub_run,
        },
    ];
    let layout = lay(&text);
    assert!(close(layout.runs[1].size, 100.0 * SUPERSCRIPT_SCALE));
    assert!(close(layout.runs[2].size, 100.0 * SUBSCRIPT_SCALE));
    assert!(close(
        layout.runs[1].glyphs[0].y,
        -100.0 * SUPERSCRIPT_SHIFT
    ));
    assert!(close(layout.runs[2].glyphs[0].y, -100.0 * SUBSCRIPT_SHIFT));
    // Tracking of the subscript glyph matches its scaled size.
    let expected_sub_track = 50.0 / 1000.0 * 100.0 * SUBSCRIPT_SCALE;
    let mut manual_sub = style(REGULAR, 100.0 * SUBSCRIPT_SCALE);
    manual_sub.tracking = 50.0;
    let plain_sub = lay(&StyledText::plain("3", manual_sub));
    let sub_adv = layout.lines[0].advances[2] - layout.lines[0].advances[1];
    assert!(
        close(sub_adv, plain_sub.lines[0].advances[0]),
        "{sub_adv} vs {}",
        plain_sub.lines[0].advances[0]
    );
    assert!(sub_adv > expected_sub_track);

    // Box top and line leading stay at the unscaled font size.
    let mut plain_box = StyledText::plain("Hi\nLo", sup.clone());
    plain_box.frame = TextFrame::Box {
        left: 0.0,
        top: 10.0,
        width: 400.0,
        height: 400.0,
    };
    let mut sup_box = plain_box.clone();
    sup_box.runs[0].style.script = Script::Superscript;
    let plain_layout = lay(&plain_box);
    let sup_layout = lay(&sup_box);
    assert!(close(
        sup_layout.lines[0].baseline,
        plain_layout.lines[0].baseline
    ));
    assert!(close(
        sup_layout.lines[1].baseline - sup_layout.lines[0].baseline,
        100.0 * AUTO_LEADING
    ));
}

const ARABIC_FONT: &[u8] = include_bytes!("../fixtures/FixtureArabic-Regular.ttf");
const ARABIC_FACE: &str = "FixtureArabic-Regular";

fn arabic_setter() -> Typesetter {
    let mut fonts = FontSet::builtin();
    fonts
        .add_bytes(ARABIC_FONT.to_vec(), "FixtureArabic-Regular.ttf")
        .expect("Arabic fixture font loads");
    Typesetter::new(fonts)
}

#[test]
fn rtl_mixed_line_preserves_visual_order_and_ligature_clusters() {
    let text = "إعلان مباشر 01:24 Nakkash";
    let layout = arabic_setter()
        .layout(&StyledText::plain(text, style(ARABIC_FACE, 48.0)))
        .expect("mixed RTL line lays out");
    assert_eq!(layout.lines.len(), 1);
    let line = &layout.lines[0];
    assert_eq!(line.range, 0..text.len());
    // Visual left-to-right order of an Arabic-base line: Latin, timestamp, Arabic.
    let latin_start = text.find("Nakkash").unwrap();
    let time_start = text.find("01:24").unwrap();
    let arabic_start = 0;
    let first_x = |byte: usize| {
        layout
            .runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .find(|g| g.cluster.contains(&byte))
            .map(|g| g.x)
            .expect("glyph for byte")
    };
    assert!(first_x(latin_start) < first_x(time_start));
    assert!(first_x(time_start) < first_x(arabic_start));

    // Mandatory Arabic lam-alef ("لا") and contextual ligatures must cover
    // every source byte of the ligature, not only the start character (D363).
    let lam_alef = text.find("لا").unwrap();
    let lam_alef_glyph = layout
        .runs
        .iter()
        .flat_map(|r| &r.glyphs)
        .find(|g| g.cluster.contains(&lam_alef))
        .expect("lam-alef glyph");
    assert_eq!(lam_alef_glyph.cluster, lam_alef..lam_alef + "لا".len());

    // Every non-control byte in the line belongs to at least one glyph's cluster.
    let mut covered = vec![false; text.len()];
    for glyph in layout.runs.iter().flat_map(|r| &r.glyphs) {
        for slot in &mut covered[glyph.cluster.clone()] {
            *slot = true;
        }
    }
    assert!(
        covered.iter().all(|&b| b),
        "uncovered bytes in RTL clusters: {:?}",
        layout
            .runs
            .iter()
            .flat_map(|r| r.glyphs.iter().map(|g| g.cluster.clone()))
            .collect::<Vec<_>>()
    );
}

#[rstest]
#[case::left(Justification::Left)]
#[case::center(Justification::Center)]
#[case::right(Justification::Right)]
fn rtl_wrapped_box_hangs_trailing_space_on_the_visual_left(#[case] justification: Justification) {
    let text = "إعلان مباشر 01:24 Nakkash";
    let mut styled = StyledText::plain(text, style(ARABIC_FACE, 48.0));
    // Narrower than line 0 with its trailing break space (~352 px) yet wider
    // than its visible glyphs (~341 px), so line 0 fits only when the visual-left
    // trailing space hangs past the box's left edge (D363).
    styled.frame = TextFrame::Box {
        left: 0.0,
        top: 0.0,
        width: 345.0,
        height: 200.0,
    };
    styled.paragraphs[0].justification = justification;
    let layout = arabic_setter().layout(&styled).unwrap();
    assert_eq!(layout.lines.len(), 2);

    let line0 = &layout.lines[0];
    let line1 = &layout.lines[1];
    assert!(line0.width <= 345.0, "line0 width {}", line0.width);
    assert!(line0.x >= -1e-6, "line0 x {}", line0.x);
    assert!(
        line0.x + line0.width <= 345.0 + 1e-6,
        "line0 right edge {}",
        line0.x + line0.width
    );

    // Every visible glyph on line 0 lies inside `[line0.x, line0.x + line0.width]`.
    let line0_ink = layout
        .runs
        .iter()
        .filter(|r| r.line == 0)
        .flat_map(GlyphRun::inks)
        .flatten()
        .reduce(|a, b| a.union(b))
        .expect("line 0 ink");
    assert!(
        line0_ink.x0 >= line0.x - 1.0 && line0_ink.x1 <= line0.x + line0.width + 1.0,
        "line0 ink {line0_ink:?} vs line0 {}..{}",
        line0.x,
        line0.x + line0.width
    );

    if justification == Justification::Right {
        assert!(
            close(line0.x + line0.width, 345.0) && close(line1.x + line1.width, 345.0),
            "right edges differ: {} vs {}",
            line0.x + line0.width,
            line1.x + line1.width
        );
    }
}

#[test]
fn rtl_fit_wrap_does_not_shrink_or_shift_for_hanging_space() {
    let text = "إعلان مباشر 01:24 Nakkash";
    let mut styled = StyledText::plain(text, style(ARABIC_FACE, 48.0));
    styled.fit = Some(crate::Fit::Wrap {
        width: 345.0,
        height: 200.0,
    });
    let layout = arabic_setter().layout(&styled).unwrap();
    assert_eq!(layout.lines.len(), 2);
    assert_eq!(
        layout.scale, 1.0,
        "visible wrapped line already fits 345 px"
    );
    assert!(
        close(layout.lines[0].x, 0.0),
        "line0.x={}",
        layout.lines[0].x
    );
    assert!(layout.lines[0].width <= 345.0);
}

#[test]
fn rtl_point_text_trailing_space_stays_out_of_line_width_and_bounds() {
    let bare = arabic_setter()
        .layout(&StyledText::plain("عرض مباشر", style(ARABIC_FACE, 48.0)))
        .unwrap();
    let spaced = arabic_setter()
        .layout(&StyledText::plain("عرض مباشر ", style(ARABIC_FACE, 48.0)))
        .unwrap();
    assert!(
        close(bare.lines[0].width, spaced.lines[0].width),
        "visible width {} vs {}",
        bare.lines[0].width,
        spaced.lines[0].width
    );
    assert!(
        spaced.lines[0].x > 5.0,
        "visual-left trailing space sits left of visible line.x: {}",
        spaced.lines[0].x
    );
    let ink_of = |layout: &TextLayout| {
        layout
            .runs
            .iter()
            .flat_map(GlyphRun::inks)
            .flatten()
            .reduce(|a, b| a.union(b))
            .expect("ink")
    };
    let bare_ink = ink_of(&bare);
    let spaced_ink = ink_of(&spaced);
    let bare_bounds = bare.bounds();
    let spaced_bounds = spaced.bounds();
    // Sidebearing offsets relative to `bounds()` are identical with or without
    // the trailing space (no phantom space width added to `bounds()`).
    assert!(
        close(
            spaced_ink.x0 - spaced_bounds.x0,
            bare_ink.x0 - bare_bounds.x0
        ) && close(
            spaced_ink.x1 - spaced_bounds.x1,
            bare_ink.x1 - bare_bounds.x1
        ),
        "bare ink {bare_ink:?} vs {bare_bounds:?}; spaced ink {spaced_ink:?} vs {spaced_bounds:?}"
    );
}

fn fixture_setter() -> Typesetter {
    let mut set = FontSet::new();
    set.add_bytes(crate::test_support::FIXTURE.to_vec(), "fixture.ttf")
        .expect("the fixture is a font");
    Typesetter::new(set)
}

fn fixture_style(size: f64) -> CharacterStyle {
    style("FixtureSans-Black", size)
}

fn fixture_lay(text: &StyledText) -> TextLayout {
    fixture_setter().layout(text).expect("fixture lays out")
}

#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::center(Justification::Center, 0.5)]
#[case::right(Justification::Right, 1.0)]
fn paragraph_end_glyph_kerns_against_space_on_point_lines(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    // FixtureSans-Black (upem 2000) kerns ('L', ' ') by -60 units = -3.0 px at 100 px.
    let mut bare = StyledText::plain("ALL", fixture_style(100.0));
    bare.paragraphs[0].justification = justification;
    let bare_layout = fixture_lay(&bare);

    let mut spaced = StyledText::plain("ALL ", fixture_style(100.0));
    spaced.paragraphs[0].justification = justification;
    let spaced_layout = fixture_lay(&spaced);

    let mut unkerned = bare.clone();
    unkerned.runs[0].style.kerning = Kerning::None;
    let unkerned_layout = fixture_lay(&unkerned);

    let expected_kern = -60.0 / 2000.0 * 100.0;
    let line = &bare_layout.lines[0];
    let spaced_line = &spaced_layout.lines[0];
    let unkerned_line = &unkerned_layout.lines[0];
    assert!(
        close(line.width, unkerned_line.width + expected_kern),
        "bare width {} vs {}",
        line.width,
        unkerned_line.width + expected_kern
    );
    // An explicit trailing space already shapes ('L', ' ') once; it must not double-kern.
    assert!(
        close(line.width, spaced_line.width),
        "double-kerned: {} vs {}",
        line.width,
        spaced_line.width
    );
    assert!(close(*line.advances.last().unwrap(), line.width));
    assert!(close(line.x, -anchor * line.width));
    assert!(close(
        line.x - unkerned_line.x,
        -anchor * (line.width - unkerned_line.width)
    ));
}

#[rstest]
#[case::left(Justification::Left, 0.0)]
#[case::center(Justification::Center, 0.5)]
#[case::right(Justification::Right, 1.0)]
fn paragraph_end_glyph_kerns_against_space_in_boxes_without_double_kerning_wraps(
    #[case] justification: Justification,
    #[case] anchor: f64,
) {
    // Hard-ended lines ('L' = -60, 'T' = -61 at 50 px -> -1.50, -1.525 px).
    let mut hard = StyledText::plain("ALL\nCAT", fixture_style(50.0));
    hard.frame = TextFrame::Box {
        left: 10.0,
        top: 20.0,
        width: 300.0,
        height: 400.0,
    };
    hard.paragraphs
        .iter_mut()
        .for_each(|p| p.justification = justification);
    let hard_layout = fixture_lay(&hard);
    let mut hard_none = hard.clone();
    hard_none.runs[0].style.kerning = Kerning::None;
    let hard_none_layout = fixture_lay(&hard_none);
    let last_char_advance = |layout: &TextLayout, line: usize| {
        let adv = &layout.lines[line].advances;
        adv[adv.len() - 1] - adv.get(adv.len().wrapping_sub(2)).copied().unwrap_or(0.0)
    };
    assert!(close(
        last_char_advance(&hard_layout, 0) - last_char_advance(&hard_none_layout, 0),
        -60.0 / 2000.0 * 50.0
    ));
    assert!(close(
        last_char_advance(&hard_layout, 1) - last_char_advance(&hard_none_layout, 1),
        -61.0 / 2000.0 * 50.0
    ));
    for line in &hard_layout.lines {
        assert!(close(line.x, 10.0 + anchor * (300.0 - line.width)));
    }

    // Soft-wrapped line ends in a real space shaped by HarfRust; do not double-kern it.
    let mut wrap = StyledText::plain("ALL ALL", fixture_style(100.0));
    wrap.frame = TextFrame::Box {
        left: 0.0,
        top: 0.0,
        width: 240.0,
        height: 400.0,
    };
    let wrap_layout = fixture_lay(&wrap);
    assert_eq!(wrap_layout.lines.len(), 2);
    assert!(
        close(wrap_layout.lines[0].width, wrap_layout.lines[1].width),
        "soft wrap {} vs hard end {}",
        wrap_layout.lines[0].width,
        wrap_layout.lines[1].width
    );
}

#[test]
fn justify_all_box_line_does_not_apply_trailing_space_kern() {
    let mut styled = StyledText::plain("ALL CAT", fixture_style(50.0));
    styled.frame = TextFrame::Box {
        left: 0.0,
        top: 0.0,
        width: 300.0,
        height: 200.0,
    };
    styled.paragraphs[0].justification = Justification::JustifyAll;
    let layout = fixture_lay(&styled);
    let last_glyph = layout.runs[0].glyphs.last().unwrap();
    assert!(close(last_glyph.x + last_glyph.advance, 300.0));
}

#[test]
fn kerning_none_and_optical_skip_trailing_space_kern() {
    let mut none = StyledText::plain("ALL", fixture_style(100.0));
    none.runs[0].style.kerning = Kerning::None;
    let none_layout = fixture_lay(&none);
    let (face, coords) = {
        let mut set = FontSet::new();
        set.add_bytes(crate::test_support::FIXTURE.to_vec(), "fixture.ttf")
            .unwrap();
        let f = set.faces()[0].clone();
        (f, Vec::new())
    };
    let font = FontRef::from_index(face.data.data.as_ref(), face.data.index).unwrap();
    let metrics = font.glyph_metrics(FontSize::new(100.0), LocationRef::new(&coords));
    let last = none_layout.runs[0].glyphs.last().unwrap();
    let raw_l = f64::from(metrics.advance_width(GlyphId::new(last.id)).unwrap());
    assert!(close(last.advance, raw_l));

    let mut opt = StyledText::plain("L", fixture_style(100.0));
    opt.runs[0].style.kerning = Kerning::Optical;
    let opt_layout = fixture_lay(&opt);
    assert!(close(opt_layout.lines[0].width, raw_l));
}

#[test]
fn line_separator_kerns_closing_glyph_against_space() {
    let layout = fixture_lay(&StyledText::plain("ALL\u{2028}CAT", fixture_style(100.0)));
    assert_eq!(layout.lines.len(), 2);
    let mut unkerned = StyledText::plain("ALL\u{2028}CAT", fixture_style(100.0));
    unkerned.runs[0].style.kerning = Kerning::None;
    let raw = fixture_lay(&unkerned);
    let third_char_advance = |l: &TextLayout, line: usize| {
        let adv = &l.lines[line].advances;
        adv[2] - adv[1]
    };
    assert!(close(
        third_char_advance(&layout, 0) - third_char_advance(&raw, 0),
        -60.0 / 2000.0 * 100.0
    ));
    assert!(close(
        third_char_advance(&layout, 1) - third_char_advance(&raw, 1),
        -61.0 / 2000.0 * 100.0
    ));
}

#[test]
fn trailing_space_kern_scales_with_horizontal_scale_and_stays_independent_of_tracking() {
    let mut tracked = StyledText::plain("ALL", fixture_style(100.0));
    tracked.runs[0].style.tracking = 100.0;
    tracked.runs[0].style.horizontal_scale = 0.5;
    tracked.paragraphs[0].justification = Justification::Center;
    let mut unkerned = tracked.clone();
    unkerned.runs[0].style.kerning = Kerning::None;
    let a = fixture_lay(&tracked);
    let b = fixture_lay(&unkerned);
    let expected = -60.0 / 2000.0 * 50.0;
    assert!(close(a.lines[0].width - b.lines[0].width, expected));
    let trailing_tracking = 100.0 / 1000.0 * 50.0;
    assert!(close(
        a.lines[0].x,
        -0.5 * (a.lines[0].width - trailing_tracking)
    ));
    // Multi-script composer still subtracts twice trailing tracking.
    let mut multi = tracked.clone();
    multi.paragraphs[0].composer = crate::style::Composer::MultiScript;
    let m = fixture_lay(&multi);
    assert!(close(m.lines[0].width, a.lines[0].width));
    assert!(close(
        m.lines[0].x,
        -0.5 * (m.lines[0].width - 2.0 * trailing_tracking)
    ));
}

#[test]
fn font_without_space_glyph_skips_trailing_space_kern() {
    let mut set = FontSet::new();
    set.add_bytes(crate::test_support::without(' '), "no-space.ttf")
        .expect("fixture without space");
    let mut setter = Typesetter::new(set);
    let kerned = setter
        .layout(&StyledText::plain("ALL", fixture_style(100.0)))
        .unwrap();
    let mut none = StyledText::plain("ALL", fixture_style(100.0));
    none.runs[0].style.kerning = Kerning::None;
    let raw = setter.layout(&none).unwrap();
    assert!(close(kerned.lines[0].width, raw.lines[0].width));
}

#[test]
fn legacy_kern_table_fallback_and_gpos_precedence() {
    // Without GPOS, the legacy format-0 kern table supplies ('L', ' ') = -60.
    let mut legacy_set = FontSet::new();
    legacy_set
        .add_bytes(
            crate::test_support::with_kern_table(false, &[('L', ' ', -60)]),
            "legacy.ttf",
        )
        .expect("legacy kern fixture");
    let mut legacy = Typesetter::new(legacy_set);
    let kerned = legacy
        .layout(&StyledText::plain("ALL", fixture_style(100.0)))
        .unwrap();
    let mut none = StyledText::plain("ALL", fixture_style(100.0));
    none.runs[0].style.kerning = Kerning::None;
    let raw = legacy.layout(&none).unwrap();
    assert!(close(
        kerned.lines[0].width - raw.lines[0].width,
        -60.0 / 2000.0 * 100.0
    ));

    // When GPOS defines kern, the legacy kern table must not also apply.
    let mut both_set = FontSet::new();
    both_set
        .add_bytes(
            crate::test_support::with_kern_table(true, &[('L', ' ', -200)]),
            "both.ttf",
        )
        .expect("both GPOS and kern fixture");
    let mut both = Typesetter::new(both_set);
    let both_layout = both
        .layout(&StyledText::plain("ALL", fixture_style(100.0)))
        .unwrap();
    let gpos_only = fixture_lay(&StyledText::plain("ALL", fixture_style(100.0)));
    assert!(close(both_layout.lines[0].width, gpos_only.lines[0].width));

    // Direct check of kern::before_space on matching and non-matching glyphs.
    let run = &gpos_only.runs[0];
    let l_id = run.glyphs.last().unwrap().id;
    assert!(close(
        crate::kern::before_space(&run.font, &run.coords, 100.0, l_id),
        -3.0
    ));
    let b_id = fixture_lay(&StyledText::plain("B", fixture_style(100.0))).runs[0].glyphs[0].id;
    assert_eq!(
        crate::kern::before_space(&run.font, &run.coords, 100.0, b_id),
        0.0
    );
}
