//! Unit tests for `src/prproj/graphic.rs`: texts and paints as older files
//! spell them, and the four layouts of an outline.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::prproj::test_support::{PAINTS, TEXT, corners, spelled};

const RED: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// A text whose document sets `param`.
fn text(param: &str) -> Text {
    Text::read(&spelled(&format!("{{\"mTextParam\":{{{param}}}}}"))).expect("a text")
}

#[test]
fn a_text_has_a_run_wherever_a_style_changes() {
    let text = Text::read(&spelled(TEXT)).expect("a text");
    assert_eq!(text.document.text, "Big small");
    let runs: Vec<_> = text
        .document
        .characters
        .iter()
        .map(|run| (run.range.clone(), run.style.size, run.style.fill))
        .collect();
    let white = Color {
        g: 1.0,
        b: 1.0,
        ..RED
    };
    assert_eq!(runs, [(0..4, 40.0, Some(RED)), (4..9, 20.0, Some(white))]);
    assert!(
        text.document
            .characters
            .iter()
            .all(|run| run.style.font == "Inter-Bold")
    );
    assert_eq!(text.document.frame, TextFrame::Point);
}

#[test]
fn runs_count_in_utf_16_and_breaks_are_one_character() {
    // The astronaut is two units, the break two characters.
    let text =
        text(r#""mStyleSheet":{"mText":"👩\r\nab","mFontSize":{"mParamValues":[[0,10],[4,30]]}}"#);
    assert_eq!(text.document.text, "👩\nab");
    let ranges: Vec<_> = text
        .document
        .characters
        .iter()
        .map(|run| (run.range.clone(), run.style.size))
        .collect();
    assert_eq!(ranges, [(0..5, 10.0), (5..7, 30.0)]);
}

#[test]
fn a_text_keeps_its_box_leading_shadow_and_backdrop() {
    let text = text(
        r#""mWidth":300,"mHeight":80,"mLeading":6,"mBackFillVisible":true,"mBackFillColor":16711680,"mBackFillSize":4,
        "mShadowVisible":true,"mShadowOpacity":50,"mShadowAngle":90,"mShadowOffset":3,"mShadowBlur":2,
        "mStyleSheet":{"mText":"a","mFontName":{"mParamValues":[[0,"Inter"]]},"mFontSize":{"mParamValues":[[0,10]]},"mUnderline":{"mParamValues":[[0,true]]}}"#,
    );
    assert_eq!(
        text.document.frame,
        TextFrame::Box {
            left: 0.0,
            top: 0.0,
            width: 300.0,
            height: 80.0
        }
    );
    let style = &text.document.characters[0].style;
    assert_eq!((style.leading, style.auto_leading), (18.0, false));
    assert_eq!(text.backdrop.map(|b| (b.color, b.size)), Some((RED, 4.0)));
    assert_eq!(
        text.shadow
            .map(|s| (s.opacity, s.angle, s.distance, s.blur)),
        Some((50.0, 90.0, 3.0, 2.0))
    );
    assert_eq!(
        text.unsupported,
        ["underlined text (drawn without its line)"]
    );
}

#[test]
fn a_font_the_file_leaves_out_is_the_built_in_one() {
    let font = |text: &Text| text.document.characters[0].style.font.clone();
    let nameless = text(r#""mStyleSheet":{"mText":"a"}"#);
    assert_eq!(font(&nameless), "InterVariable");
    assert_eq!(nameless.unsupported, [NAMELESS]);
    let empty = text(r#""mStyleSheet":{}"#);
    assert_eq!(font(&empty), "InterVariable");
    assert!(empty.unsupported.is_empty());
}

#[test]
fn a_shape_is_filled_stroked_or_both() {
    let solid = ShapeStyle::read(&spelled(PAINTS)).expect("paints");
    let blue = Color {
        r: 0.0,
        b: 1.0,
        ..RED
    };
    assert_eq!(solid.fill, Some(Paint::Solid(blue)));
    assert!(solid.strokes.is_empty());
    let stroked = ShapeStyle::read(&spelled(
        r#"{"mStyle":{"mFillVisible":false,"mStrokeVisible":true,"mStrokeColor":16711680,"mStrokeWidth":3,
        "mAdditionalStrokes":[{"mStrokeVisible":true,"mStrokeColor":255,"mStrokeWidth":5},{"mStrokeVisible":false}]}}"#,
    ))
    .expect("paints");
    assert_eq!(stroked.fill, None);
    let strokes: Vec<_> = stroked.strokes.iter().map(|s| (s.color, s.width)).collect();
    assert_eq!(strokes, [(RED, 3.0), (blue, 5.0)]);
}

#[test]
fn a_gradient_keeps_its_line_and_its_stops() {
    let style = ShapeStyle::read(&spelled(
        r#"{"mStyle":{"mFillVisible":true,"mFillColorType":2,"mGradientInfo":{"mStartX":1,"mStartY":2,"mEndX":3,"mEndY":4,
        "mColorStops":[{"mColor":16711680,"mMidPoint":0.5,"mRampPoint":0},{"mColor":255,"mMidPoint":0.5,"mRampPoint":1}],
        "mOpacityStops":[{"mOpacity":0.5,"mMidPoint":0.5,"mRampPoint":0}]}}}"#,
    ))
    .expect("paints");
    let Some(Paint::Gradient {
        radial,
        start,
        end,
        stops,
    }) = style.fill
    else {
        panic!("a gradient");
    };
    assert_eq!((radial, start, end), (true, [1.0, 2.0], [3.0, 4.0]));
    let offsets: Vec<f64> = stops.colors.iter().map(|stop| stop.offset).collect();
    assert_eq!(offsets, [0.0, 1.0]);
    assert_eq!(stops.alphas[0].alpha, 0.5);
}

/// A mask's outline of one corner at 0.5, 0.25: `head`, then the vertex,
/// `pad` bytes after it and `tail` at the end.
fn mask(head: &[u8], pad: usize, tail: usize) -> Vec<u8> {
    let mut blob = head.to_vec();
    blob.extend(0_u32.to_le_bytes());
    for n in [0.5_f32, 0.25, 0.4, 0.25, 0.6, 0.25] {
        blob.extend(n.to_le_bytes());
    }
    blob.resize(blob.len() + pad + tail, 0);
    blob
}

#[rstest]
#[case::first(mask(b"kcin\x01\0\0\0\x01\0\0\0", 0, 0))]
#[case::second(mask(b"2cin\x02\0\0\0\0\0\0\0\x01\0\0\0", 4, 0))]
#[case::newest(mask(b"\x02\0\0\0\x01\0\0\0\x56\0\0\0\0\x02\0\0\0\x01\0\0\0", 0, 1))]
fn a_mask_is_a_closed_outline_in_each_layout(#[case] blob: Vec<u8>) {
    let path = outline(&blob).expect("an outline");
    assert!(path.closed);
    let [vertex] = path.vertices.as_slice() else {
        panic!("one vertex");
    };
    assert_eq!(vertex.point, [0.5, 0.25]);
    assert!((vertex.in_tangent[0] + 0.1).abs() < 1e-6);
    assert!((vertex.out_tangent[0] - 0.1).abs() < 1e-6);
}

#[test]
fn a_shape_says_whether_it_is_closed() {
    let points = [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]];
    for closed in [true, false] {
        let path = outline(&corners(&points, closed)).expect("an outline");
        assert_eq!((path.closed, path.vertices.len()), (closed, 3));
    }
}

#[test]
fn an_outline_of_another_length_is_none() {
    let blob = corners(&[[0.0, 0.0], [1.0, 1.0]], true);
    assert!(outline(&blob[..blob.len() - 1]).is_none());
    let mut many = blob;
    many[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(outline(&many).is_none());
    assert!(outline(&[]).is_none());
}

proptest! {
    #[test]
    fn no_blob_panics(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = (Text::read(&bytes), ShapeStyle::read(&bytes), outline(&bytes));
    }

    #[test]
    fn no_text_panics(changes in prop::collection::vec((any::<prop::sample::Index>(), "[\\[\\]{},:0-9\"-]"), 1..4)) {
        let mut json = TEXT.to_owned();
        for (at, put) in changes {
            let at = at.index(json.len());
            json.replace_range(at..=at, &put);
        }
        let _ = Text::read(&spelled(&json));
    }
}
