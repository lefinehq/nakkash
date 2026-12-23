//! Mixed-direction (Arabic + timestamp + Latin) subtitle layout and clipping
//! regression fixtures (#495).
//!
//! Verifies that:
//! 1. With ample horizontal space, `nakkash check` preflight bounds and glyph
//!    outline ink bounds match the rendered frame's non-background ink across
//!    single-font and multi-run RTL/LTR subtitle lines.
//! 2. Inside a canvas, composition container, mask, or narrow wrapping box
//!    just narrow enough to clip or wrap the line, preflight bounds, clip
//!    bounds, and `nakkash-query` diagnostics (`offscreen`, `overlap`) agree
//!    with the clipped pixels in the rendered frame, including across the
//!    visual-order RTL/LTR boundary.

use std::path::PathBuf;

use nakkash_engine::{Image, RenderOptions, Session};
use nakkash_query::{Code, Report};
use nakkash_raster::kurbo::Rect;
use nakkash_scene::{ContentState, walk};
use rstest::rstest;

/// The bundled OFL-1.1 subset font covering Arabic shaping forms, digits,
/// punctuation, and basic Latin.
fn arabic_font_path() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../nakkash-text/tests/fixtures/FixtureArabic-Regular.ttf")
        .canonicalize()
        .expect("FixtureArabic-Regular.ttf exists")
        .to_string_lossy()
        .replace('\\', "/")
}

/// Tight pixel bounding box `[x0, y0, x1, y1]` of every pixel in `image` that
/// differs from the solid background `bg`, or `None` when nothing is drawn.
fn rendered_ink_bbox(image: &Image, bg: [u8; 4]) -> Option<Rect> {
    let w = image.width();
    let h = image.height();
    let px = image.pixels();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if [px[i], px[i + 1], px[i + 2], px[i + 3]] != bg {
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x + 1);
                max_y = max_y.max(y + 1);
            }
        }
    }
    any.then(|| {
        Rect::new(
            f64::from(min_x),
            f64::from(min_y),
            f64::from(max_x),
            f64::from(max_y),
        )
    })
}

/// The preflight bounds (`visit.bounds()`), clipped drawn box (`visit.drawn()`),
/// masked/clipped visible box (`visit.showing(bounds)`), and transformed glyph
/// outline ink box of text layer `address` at frame 0.
struct TextPreflight {
    bounds: Rect,
    drawn: Option<Rect>,
    showing: Option<Rect>,
    ink: Rect,
}

fn text_preflight(session: &Session, address: &str) -> TextPreflight {
    let graph = session.graph().expect("scene compiles");
    let state = session.frame(0.0).expect("frame evaluates");
    for visit in walk(graph, &state) {
        if visit.address().to_string() == address
            && matches!(visit.node.content, ContentState::Text { .. })
        {
            let bounds = visit.bounds();
            return TextPreflight {
                bounds,
                drawn: visit.drawn(),
                showing: visit.showing(bounds),
                ink: visit
                    .transform
                    .transform_rect_bbox(visit.node.content_rect(false)),
            };
        }
    }
    panic!("text layer `{address}` not found");
}

fn codes(report: &Report) -> Vec<Code> {
    report.violations.iter().map(|v| v.code).collect()
}

fn assert_rect_close(actual: Rect, expected: Rect, tol: f64, label: &str) {
    assert!(
        (actual.x0 - expected.x0).abs() <= tol
            && (actual.y0 - expected.y0).abs() <= tol
            && (actual.x1 - expected.x1).abs() <= tol
            && (actual.y1 - expected.y1).abs() <= tol,
        "{label}: actual {actual:?} vs expected {expected:?} (tol={tol})"
    );
}

#[rstest]
// Arabic-leading RTL paragraph with timestamp and Latin product name (one font).
#[case::rtl_single_font("إعلان مباشر 01:24 Nakkash", "")]
// Arabic in FixtureArabic-Regular, timestamp + Latin in built-in Inter Variable.
#[case::rtl_multi_run(
    "إعلان مباشر 01:24 Nakkash",
    r#","runs":[{"range":[12,25],"font":"Inter Variable 48"}]"#
)]
// Latin-leading LTR paragraph with timestamp and Arabic phrase.
#[case::ltr_leading_single_font("Nakkash 01:24 إعلان مباشر", "")]
fn wide_mixed_direction_subtitle_preflight_matches_rendered_ink(
    #[case] text: &str,
    #[case] runs: &str,
) {
    let font = arabic_font_path();
    let json = format!(
        r##"{{"nakkash":1,"size":"1200x200","fps":30,"dur":"3s","bg":"#000000",
        "fonts":["{font}"],
        "layers":[{{"id":"sub","text":"{text}","font":"FixtureArabic-Regular 48","fill":"#FFFFFF","at":"600 100"{runs}}}]}}"##
    );
    let session: Session = json.parse().expect("valid scene");
    let report = session.check().expect("check runs");
    assert!(
        report.violations.is_empty(),
        "expected clean wide subtitle, got: {report}"
    );

    let preflight = text_preflight(&session, "sub");
    let frame = session
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders");
    let rendered = rendered_ink_bbox(&frame, [0, 0, 0, 255]).expect("subtitle draws pixels");

    // Rendered pixel ink must match the layout's transformed glyph outline box
    // to within 1 px (antialiasing edge rounding) on every side.
    assert_rect_close(rendered, preflight.ink, 1.5, "wide subtitle ink");

    // Preflight layout bounds must tightly enclose the rendered ink horizontally
    // (sidebearings only, no bidi drift) and vertically (font ascent/descent).
    assert!(
        rendered.x0 >= preflight.bounds.x0 - 1.0 && rendered.x1 <= preflight.bounds.x1 + 1.0,
        "rendered {rendered:?} escaped preflight bounds {:?}",
        preflight.bounds
    );
    assert!(
        (rendered.x0 - preflight.bounds.x0) < 8.0 && (preflight.bounds.x1 - rendered.x1) < 8.0,
        "horizontal drift between rendered {rendered:?} and preflight {:?}",
        preflight.bounds
    );
    assert!(
        rendered.y0 >= preflight.bounds.y0 - 1.0 && rendered.y1 <= preflight.bounds.y1 + 1.0,
        "rendered {rendered:?} escaped vertical preflight bounds {:?}",
        preflight.bounds
    );
}

#[rstest]
// Both visual ends (Latin on left, Arabic on right) clipped symmetrically.
#[case::both_edges(520, "260 100", true, true)]
// Only the visual-left (Latin) edge clipped; Arabic on the right stays inside.
#[case::left_latin_edge(700, "245 100", true, false)]
// Only the visual-right (Arabic) edge clipped; Latin on the left stays inside.
#[case::right_arabic_edge(700, "455 100", false, true)]
fn narrow_canvas_clipping_agrees_with_offscreen_diagnostic_and_fix(
    #[case] width: u32,
    #[case] at: &str,
    #[case] clips_left: bool,
    #[case] clips_right: bool,
) {
    let font = arabic_font_path();
    let json = format!(
        r##"{{"nakkash":1,"size":"{width}x200","fps":30,"dur":"3s","bg":"#000000",
        "fonts":["{font}"],
        "layers":[{{"id":"sub","text":"إعلان مباشر 01:24 Nakkash","font":"FixtureArabic-Regular 48","fill":"#FFFFFF","at":"{at}"}}]}}"##
    );
    let mut session: Session = json.parse().expect("valid scene");
    let preflight = text_preflight(&session, "sub");
    let report = session.check().expect("check runs");

    let off = report
        .violations
        .iter()
        .find(|v| v.code == Code::Offscreen)
        .unwrap_or_else(|| panic!("expected offscreen violation, got: {report}"));

    let expected_left = (-preflight.bounds.x0).max(0.0);
    let expected_right = (preflight.bounds.x1 - f64::from(width)).max(0.0);
    let expected_overshoot = expected_left.max(expected_right).ceil();
    assert_eq!(
        off.measure,
        nakkash_query::Measure::Overshoot(expected_overshoot),
        "overshoot mismatch for {width}x200 at {at}: bounds={:?}",
        preflight.bounds
    );

    let frame = session
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders");
    let rendered = rendered_ink_bbox(&frame, [0, 0, 0, 255]).expect("draws pixels");
    if clips_left {
        assert_eq!(rendered.x0, 0.0, "expected ink clipped at left edge");
    } else {
        assert!(rendered.x0 > 0.0, "left edge should not be clipped");
        assert!((rendered.x0 - preflight.ink.x0).abs() <= 1.5);
    }
    if clips_right {
        assert_eq!(
            rendered.x1,
            f64::from(width),
            "expected ink clipped at right edge"
        );
    } else {
        assert!(
            rendered.x1 < f64::from(width),
            "right edge should not be clipped"
        );
        assert!((rendered.x1 - preflight.ink.x1).abs() <= 1.5);
    }

    // Applying the emitted fix hint must clear `offscreen` and bring every
    // rendered pixel inside the canvas.
    let fix = off.fix.clone().expect("offscreen emits a fix hint");
    let after = session.edit(&fix).expect("fix hint applies");
    assert!(
        !codes(&after).contains(&Code::Offscreen),
        "fix `{fix}` did not clear offscreen: {after}"
    );
    let fixed_frame = session
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders after fix");
    let fixed_ink = rendered_ink_bbox(&fixed_frame, [0, 0, 0, 255]).expect("draws pixels");
    assert!(
        fixed_ink.x0 > 0.0 && fixed_ink.x1 < f64::from(width),
        "fixed ink {fixed_ink:?} still touches canvas edge 0..{width}"
    );
}

#[test]
fn narrow_comp_clipping_at_rtl_ltr_boundary_matches_pixels_and_overlap() {
    let font = arabic_font_path();
    // Subtitle width is ~538 px (`Nakkash` ~0..186, `01:24` ~197..327, Arabic ~335..538).
    // Clip inside a 330 px wide composition placed at x=100..430: this cuts right at
    // the visual RTL/LTR boundary between `01:24` and the Arabic run, leaving the
    // Arabic portion clipped away at x=430..638.
    let scene_with_badge = |badge_x: u32| {
        format!(
            r##"{{"nakkash":1,"size":"1200x200","fps":30,"dur":"3s","bg":"#000000",
            "fonts":["{font}"],
            "comps":{{"strip":{{"size":"330x120","dur":"3s","layers":[
                {{"id":"sub","text":"إعلان مباشر 01:24 Nakkash","font":"FixtureArabic-Regular 48","fill":"#FFFFFF","anchor":[0,0],"position":[0,70]}}
            ]}}}},
            "layers":[
                {{"id":"strip","comp":"strip","anchor":[0,0],"position":[100,40]}},
                {{"id":"badge","text":"LIVE","font":"Inter Variable 32","fill":"#FFFFFF","anchor":[0,0],"position":[{badge_x},110]}}
            ]}}"##
        )
    };

    // 1. Without the badge, verify the comp clip cuts rendered ink at x=430 with no leak.
    let bare_json = format!(
        r##"{{"nakkash":1,"size":"1200x200","fps":30,"dur":"3s","bg":"#000000",
        "fonts":["{font}"],
        "comps":{{"strip":{{"size":"330x120","dur":"3s","layers":[
            {{"id":"sub","text":"إعلان مباشر 01:24 Nakkash","font":"FixtureArabic-Regular 48","fill":"#FFFFFF","anchor":[0,0],"position":[0,70]}}
        ]}}}},
        "layers":[{{"id":"strip","comp":"strip","anchor":[0,0],"position":[100,40]}}]}}"##
    );
    let bare: Session = bare_json.parse().expect("valid scene");
    let preflight = text_preflight(&bare, "strip/sub");
    let drawn = preflight.drawn.expect("partially visible inside comp");
    assert!(
        (drawn.x0 - 100.0).abs() < 1e-6 && (drawn.x1 - 430.0).abs() < 1e-6,
        "preflight drawn box {drawn:?} did not match comp clip 100..430"
    );
    assert!(
        preflight.bounds.x1 > 630.0,
        "unclipped Arabic side must extend past comp clip: {:?}",
        preflight.bounds
    );

    let frame = bare
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders");
    let rendered = rendered_ink_bbox(&frame, [0, 0, 0, 255]).expect("draws pixels");
    assert!(
        (rendered.x0 - preflight.ink.x0).abs() <= 1.5,
        "left unclipped edge mismatch: rendered {rendered:?} vs ink {:?}",
        preflight.ink
    );
    assert!(
        rendered.x1 <= 430.0 && rendered.x1 >= 423.0,
        "right edge should stop cleanly at the RTL/LTR clip boundary 430: {rendered:?}"
    );

    // 2. A badge placed at x=460 sits inside the unclipped Arabic bounds (430..638)
    //    but outside the comp clip: `overlap` must stay silent.
    let clear: Session = scene_with_badge(460).parse().expect("valid scene");
    let clear_report = clear.check().expect("check runs");
    assert!(
        !codes(&clear_report).contains(&Code::Overlap),
        "clipped-away Arabic region must not trigger overlap: {clear_report}"
    );

    // 3. Moving the badge inside the visible clipped region (x=310, over `01:24`)
    //    must trigger `overlap`.
    let colliding: Session = scene_with_badge(310).parse().expect("valid scene");
    let colliding_report = colliding.check().expect("check runs");
    assert!(
        codes(&colliding_report).contains(&Code::Overlap),
        "visible region inside comp clip must trigger overlap: {colliding_report}"
    );
}

#[test]
fn mask_clip_on_arabic_overhang_matches_offscreen_and_pixels() {
    let font = arabic_font_path();
    // Unmasked at x=480 on a 600 px wide canvas, the Arabic side reaches ~749 px
    // (149 px past the right edge).
    let make = |mask_right: u32| {
        format!(
            r##"{{"nakkash":1,"size":"600x200","fps":30,"dur":"3s","bg":"#000000",
            "fonts":["{font}"],
            "layers":[{{"id":"sub","text":"إعلان مباشر 01:24 Nakkash","font":"FixtureArabic-Regular 48","fill":"#FFFFFF","at":"480 100",
            "mask":[{{"mask":"M0,-60 L{mask_right},-60 L{mask_right},60 L0,60 Z"}}]}}]}}"##
        )
    };

    // Mask keeps local x=0..350 (canvas x=210.84..560.84, strictly inside 0..600).
    let cropped: Session = make(350).parse().expect("valid scene");
    let report = cropped.check().expect("check runs");
    assert!(
        !codes(&report).contains(&Code::Offscreen),
        "mask cropping Arabic overhang inside canvas must clear offscreen: {report}"
    );
    let preflight = text_preflight(&cropped, "sub");
    let showing = preflight.showing.expect("visible inside mask");
    let frame = cropped
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders");
    let rendered = rendered_ink_bbox(&frame, [0, 0, 0, 255]).expect("draws pixels");
    assert!(
        rendered.x1 <= showing.x1 + 1.0 && rendered.x1 <= 562.0,
        "rendered ink {rendered:?} escaped masked preflight {showing:?}"
    );

    // Mask extended to local x=410 (canvas x=~620.84, ~21 px past the 600 px canvas).
    let spilling: Session = make(410).parse().expect("valid scene");
    let spill_report = spilling.check().expect("check runs");
    assert!(
        codes(&spill_report).contains(&Code::Offscreen),
        "mask extending Arabic side past canvas edge must report offscreen: {spill_report}"
    );
    let spill_frame = spilling
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders");
    let spill_ink = rendered_ink_bbox(&spill_frame, [0, 0, 0, 255]).expect("draws pixels");
    assert_eq!(
        spill_ink.x1, 600.0,
        "spilling masked Arabic glyphs must reach right canvas edge"
    );
}

#[rstest]
#[case::left("left")]
#[case::center("center")]
#[case::right("right")]
fn narrow_wrapping_box_keeps_rtl_preflight_and_rendered_ink_aligned(#[case] align: &str) {
    let font = arabic_font_path();
    // 345 px wide box forces a wrap between `01:24` and `Nakkash`, leaving a
    // trailing space on line 0 that hangs at the visual left on RTL lines (D363).
    let json = format!(
        r##"{{"nakkash":1,"size":"600x300","fps":30,"dur":"3s","bg":"#000000",
        "fonts":["{font}"],
        "layers":[{{"id":"sub","text":"إعلان مباشر 01:24 Nakkash","font":"FixtureArabic-Regular 48","fill":"#FFFFFF","box":[0,0,345,200],"style":{{"align":"{align}"}},"at":"300 150"}}]}}"##
    );
    let session: Session = json.parse().expect("valid scene");
    let report = session.check().expect("check runs");
    assert!(
        report.violations.is_empty(),
        "wrapped RTL box ({align}) should pass check: {report}"
    );

    let preflight = text_preflight(&session, "sub");
    assert!(
        preflight.bounds.width() <= 345.0 + 1e-6,
        "wrapped RTL preflight width {} exceeded 345 px box",
        preflight.bounds.width()
    );

    let frame = session
        .render_with(0.0, RenderOptions::GOLDEN)
        .expect("renders");
    let rendered = rendered_ink_bbox(&frame, [0, 0, 0, 255]).expect("draws pixels");
    assert_rect_close(
        rendered,
        preflight.ink,
        1.5,
        &format!("wrapped box {align}"),
    );
    // No phantom left-edge gap from the hanging RTL trailing space.
    assert!(
        (rendered.x0 - preflight.bounds.x0) < 8.0 && (preflight.bounds.x1 - rendered.x1) < 8.0,
        "hanging-space drift in {align}: rendered {rendered:?} vs preflight {:?}",
        preflight.bounds
    );
}
