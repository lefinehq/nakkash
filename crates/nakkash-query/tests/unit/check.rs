//! Unit tests for `src/check.rs`.

use crate::check;
use crate::report::{Code, Measure, Report, Severity, Unit, Violation};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::ops::RangeInclusive;

/// A typesetter with the built-in fonts.
fn typesetter() -> nakkash_text::Typesetter {
    nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin())
}

/// Checks the scene in `json`.
fn check_json(json: &str) -> Report {
    check_scene(nakkash_format::parse_document(json).unwrap().scene())
}

/// Checks `scene`.
fn check_scene(scene: &nakkash_format::Scene) -> Report {
    let graph = nakkash_scene::compile(scene, &mut typesetter()).unwrap();
    check(scene, &graph)
}

/// Checks a one-second scene with one layer.
fn one(layer: &str) -> Report {
    check_json(&format!(r#"{{"nakkash":1,"dur":"1s","layers":[{layer}]}}"#))
}

fn report(violations: Vec<Violation>, passed: usize) -> Report {
    Report { violations, passed }
}

fn offscreen(
    id: &str,
    frames: RangeInclusive<u32>,
    amount_px: f64,
    fix: Option<&str>,
) -> Violation {
    violation(Severity::Error, Code::Offscreen, id, frames, amount_px, fix)
}

fn unsafe_area(
    id: &str,
    frames: RangeInclusive<u32>,
    amount_px: f64,
    fix: Option<&str>,
) -> Violation {
    violation(Severity::Warning, Code::Unsafe, id, frames, amount_px, fix)
}

/// A move at one speed over `frames`: a peak no higher than its mean.
fn linear(id: &str, frames: RangeInclusive<u32>) -> Violation {
    Violation {
        measure: Measure::Below {
            value: 1.0,
            limit: 1.4,
            unit: Unit::Number,
        },
        ..violation(Severity::Warning, Code::Easing, id, frames, 0.0, None)
    }
}

fn violation(
    severity: Severity,
    code: Code,
    id: &str,
    frames: RangeInclusive<u32>,
    amount_px: f64,
    fix: Option<&str>,
) -> Violation {
    Violation {
        copies: Vec::new(),
        severity,
        code,
        address: id.parse().unwrap(),
        first_frame: *frames.start(),
        last_frame: *frames.end(),
        measure: Measure::Overshoot(amount_px),
        fix: fix.map(String::from),
        with: None,
    }
}

/// The `at` value of the first fix hint in `report`.
fn fixed_at(report: &Report) -> &str {
    let fix = report
        .violations
        .iter()
        .find_map(|v| v.fix.as_deref())
        .expect("a fix hint");
    let (_, at) = fix.split_once("at=").expect("an `at` edit");
    at.trim_matches('"')
}

fn has_hint(report: &Report) -> bool {
    report.violations.iter().any(|v| v.fix.is_some())
}

#[rstest]
#[case::clean_scene_reports_ok_count(
    include_str!("../../../../crates/nakkash-format/tests/fixtures/title-and-card.json"),
    // Bounds on both layers, a judder, a jump and an easing pass on each
    // entrance, a text hold, no crowd.
    report(vec![], 12)
)]
#[case::offscreen_reports_range_amount_and_fix(
    r#"{"nakkash":1,"dur":"5s","layers":[{"id":"card","rect":"300x400","at":"center 1000"}]}"#,
    report(vec![offscreen("card", 0..=149, 120.0, Some(r#"card at="center 826""#))], 0)
)]
#[case::unsafe_area_is_a_warning(
    r#"{"nakkash":1,"dur":"5s","layers":[{"id":"card","rect":"300x100","at":"center 1010"}]}"#,
    report(vec![unsafe_area("card", 0..=149, 34.0, Some(r#"card at="center 976""#))], 1)
)]
// 10.5 frames: frames 0..=10 are evaluated.
#[case::fractional_duration_evaluates_frames_up_to_the_last_partial_one(
    r#"{"nakkash":1,"dur":"10.5f","layers":[{"id":"a","rect":"100x100","at":"30 center"}]}"#,
    report(vec![offscreen("a", 0..=10, 20.0, Some(r#"a at="146 center""#))], 0)
)]
// Moving `at` only moves the end of a track that starts at x=1900, so a
// hint on x would never converge.
#[case::absolute_preset_start_gets_no_hint_on_that_axis(
    r#"{"nakkash":1,"dur":"1s","presets":{"swoop":{"x":1900}},"layers":[{"id":"a","rect":"300x100","at":"center center","in":"swoop 12f linear"}]}"#,
    // It swoops in from x 1900 in 12 frames at one speed: about 79 px a
    // frame, through the right edge for two frames, which is brief.
    report(
        vec![
            Violation {
                measure: Measure::Above {
                    value: 79.0,
                    limit: 11.0,
                    unit: Unit::PxPerFrame,
                },
                ..violation(
                    Severity::Warning,
                    Code::Judder,
                    "a",
                    1..=12,
                    0.0,
                    Some("a mblur=true"),
                )
            },
            linear("a", 0..=12),
        ],
        // The crowd, both layout rules and the steps beside one another pass.
        4,
    )
)]
#[case::empty_scene_is_ok_zero(r#"{"nakkash":1,"dur":"1s","layers":[]}"#, report(vec![], 0))]
fn reports(#[case] json: &str, #[case] expected: Report) {
    assert_eq!(check_json(json), expected);
}

/// A one-second scene with the one layer in each case.
#[rstest]
#[case::an_entrance_rising_through_the_edge_is_not_offscreen(
    r#"{"id":"card","rect":"300x100","at":"center 1000","in":"fade-up 60px 12f linear @0f"}"#,
    // It crosses the bottom edge for frames 1 to 5 of its rise, then rests
    // inside, though past the safe area: a brief pass in motion, then a rest.
    // The 60 px rise takes 5 px a frame, at one speed: a judder pass, a
    // jump pass, an easing finding and a crowd pass.
    report(
        vec![
            Violation {
                measure: Measure::Overshoot(79.0),
                ..violation(
                    Severity::Warning,
                    Code::Unsafe,
                    "card",
                    1..=29,
                    0.0,
                    Some(r#"card at="center 921""#),
                )
            },
            linear("card", 1..=12),
        ],
        4,
    )
)]
#[case::left_edge_fix_adds_and_resolves_only_the_moving_axis(
    r#"{"id":"a","rect":"200x100","at":"50 center"}"#,
    report(vec![offscreen("a", 0..=29, 50.0, Some(r#"a at="196 center""#))], 0)
)]
// Right edge 130 px out, bottom edge 20 px out.
#[case::corner_overshoot_fixes_both_axes_in_one_hint(
    r#"{"id":"c","rect":"300x200","at":"1900 1000"}"#,
    report(vec![offscreen("c", 0..=29, 130.0, Some(r#"c at="1674 926""#))], 0)
)]
#[case::right_edge_fix_subtracts(
    r#"{"id":"r","rect":"200x100","at":"1900 center"}"#,
    report(vec![offscreen("r", 0..=29, 80.0, Some(r#"r at="1724 center""#))], 0)
)]
#[case::top_edge_fix_adds(
    r#"{"id":"t","rect":"200x100","at":"center 20"}"#,
    report(vec![offscreen("t", 0..=29, 30.0, Some(r#"t at="center 104""#))], 0)
)]
// 2000 wide on a 1920 canvas is bleed.
#[case::oversize_axis_is_not_measured(
    r#"{"id":"w","rect":"2000x100","at":"center center"}"#,
    report(vec![], 2)
)]
#[case::oversize_axis_is_not_measured_and_the_other_still_is(
    r#"{"id":"w","rect":"2000x100","at":"center 1070"}"#,
    report(vec![offscreen("w", 0..=29, 40.0, Some(r#"w at="center 976""#))], 0)
)]
#[case::full_bleed_background_has_no_violations(
    r#"{"id":"bg","rect":"1920x1080","at":"center center"}"#,
    report(vec![], 2)
)]
// 400x40 turned 90 degrees is 400 tall: from y=100 it reaches 100 px above
// the canvas, and the fix aims at the safe area, 54 px in.
#[case::a_rotated_box_leaving_the_canvas_is_caught(
    r#"{"id":"r","rect":"400x40","at":"150 100","anim":{"rotate":"90 -> 90 @0-10f"}}"#,
    report(vec![offscreen("r", 0..=29, 100.0, Some(r#"r at="150 254""#))], 0)
)]
// x is driven by anim, so only y moves: from 10 px out at the top into the safe area.
#[case::an_anim_driven_axis_gets_no_fix_shift(
    r#"{"id":"a","rect":"100x100","at":"500 40","anim":{"x":"500 -> 500 @0-10f"}}"#,
    report(vec![offscreen("a", 0..=29, 10.0, Some(r#"a at="500 104""#))], 0)
)]
// x is anim-driven and off the left edge: moving y alone would not clear it.
#[case::no_hint_that_only_clears_one_axis(
    r#"{"id":"a","rect":"100x100","at":"500 40","anim":{"x":"-20 -> -20 @0-10f"}}"#,
    report(vec![offscreen("a", 0..=29, 70.0, None)], 0)
)]
// x is anim-driven and off the left edge; y is fine.
#[case::no_hint_when_no_axis_can_move(
    r#"{"id":"a","rect":"100x100","at":"500 250","anim":{"x":"-20 -> -20 @0-10f"}}"#,
    report(vec![offscreen("a", 0..=29, 70.0, None)], 0)
)]
fn one_layer_reports(#[case] layer: &str, #[case] expected: Report) {
    assert_eq!(one(layer), expected);
}

#[rstest]
#[case("300x200", "1900 1000")]
#[case("300x400", "center 1000")]
#[case("200x100", "50 center")]
#[case("200x100", "center 20")]
#[case("300x100", "center 1010")]
#[case("1700x100", "1000 center")]
fn applying_a_fix_makes_the_rules_pass(#[case] rect: &str, #[case] at: &str) {
    let before = one(&format!(r#"{{"id":"n","rect":"{rect}","at":"{at}"}}"#));
    let moved = fixed_at(&before);
    let after = one(&format!(r#"{{"id":"n","rect":"{rect}","at":"{moved}"}}"#));
    assert_eq!(after, report(vec![], 2), "moved to {moved}");
}

/// An entrance sweeps a larger box than any one frame. After one edit there
/// is no error and no hint (a warning is fine when the sweep cannot fit).
#[rstest]
#[case("300x950", "center 560", "fade-up 60px 12f linear")]
#[case("1700x100", "center center", "fade-left 60px 12f linear")]
#[case("300x200", "1900 1150", "fade-right 60px 12f linear")]
#[case("300x100", "center 1000", "fade-up 60px 12f linear")]
fn hints_for_animated_layers_settle_in_one_edit(
    #[case] rect: &str,
    #[case] at: &str,
    #[case] enter: &str,
) {
    let layer = |at: &str| {
        one(&format!(
            r#"{{"id":"n","rect":"{rect}","at":"{at}","in":"{enter}"}}"#
        ))
    };
    let mut found = layer(at);
    if has_hint(&found) {
        found = layer(fixed_at(&found));
    }
    assert!(!has_hint(&found) && !found.has_errors(), "{found:?}");
}

#[test]
fn a_hint_also_clears_the_safe_area_on_the_other_axis() {
    // Off the canvas on the right, only outside the safe area at the bottom.
    let before = one(r#"{"id":"c","rect":"300x200","at":"1900 980"}"#);
    assert_eq!(
        before,
        report(
            vec![offscreen("c", 0..=29, 130.0, Some(r#"c at="1674 926""#))],
            0
        )
    );
    let after = one(&format!(
        r#"{{"id":"c","rect":"300x200","at":"{}"}}"#,
        fixed_at(&before)
    ));
    assert_eq!(after, report(vec![], 2));
}

#[test]
fn run_shows_the_worst_overshoot_not_the_first() {
    // At rest 20 px past the bottom; the entrance slides down towards it, so
    // the overshoot grows frame by frame.
    let found = one(
        r#"{"id":"card","rect":"300x100","at":"center 1050","in":"fade-down 60px 12f linear @0f"}"#,
    );
    let runs: Vec<&Violation> = found
        .violations
        .iter()
        .filter(|v| v.code == Code::Offscreen)
        .collect();
    let [run] = runs[..] else {
        panic!("one run: {found:?}");
    };
    assert_eq!(
        (run.code, run.last_frame, run.measure, run.fix.as_deref()),
        (
            Code::Offscreen,
            29,
            Measure::Overshoot(20.0),
            Some(r#"card at="center 976""#)
        )
    );
}

/// The one test that pins the report's text format (`cargo insta review`).
#[test]
fn report_with_several_violations_snapshot() {
    let report = check_json(concat!(
        r#"{"nakkash":1,"dur":"1s","layers":["#,
        r#"{"id":"a","rect":"300x400","at":"center 1000"},"#,
        r#"{"id":"b","rect":"300x100","at":"center 1010"},"#,
        r#"{"id":"c","rect":"200x100","at":"50 center"}"#,
        r#"]}"#
    ))
    .to_string();
    insta::assert_snapshot!(report);
}

/// The fix of the first violation of `report`.
fn first_fix(report: &Report) -> Option<&str> {
    report.violations.first().and_then(|v| v.fix.as_deref())
}

#[test]
fn a_fix_under_a_scaled_parent_moves_at_in_the_parents_units() {
    // The parent triples everything: the child spans 990..1050 on the canvas.
    let r = check_json(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
        {"id":"box","rect":"100x100","at":"0 0","anchor":[0,0],"scale":3},
        {"id":"kid","rect":"20x20","parent":"box","at":"340 50"}]}"#,
    );
    let kid = r
        .violations
        .iter()
        .find(|v| v.address.to_string() == "kid")
        .unwrap();
    assert_eq!(kid.code, Code::Offscreen);
    // The safe area ends at 950: 100 canvas px back is 33.33 of the
    // parent's units. Printed to two decimals, 306.67 would leave it
    // 0.01 px out, so it is rounded the way that lands it.
    let fix = kid.fix.as_deref().unwrap();
    assert!(fix.starts_with(r#"kid at="306.66 "#), "{fix}");
}

#[test]
fn a_fix_under_a_turned_parent_follows_its_axes() {
    // Turned a quarter: the child's own x runs down the canvas.
    let r = check_json(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
        {"id":"box","rect":"100x100","at":"500 500","anchor":[0,0],"rotate":90},
        {"id":"kid","rect":"20x20","parent":"box","at":"490 0"}]}"#,
    );
    // Too low on the canvas, so its own x must shrink.
    let fix = first_fix(&r).unwrap();
    assert!(fix.starts_with(r#"kid at="440 "#), "{fix}");
}

/// A 1000x1000 scene whose `kid` sits past the right edge in `box`, which
/// has `anim`.
fn kid_of(anim: &str) -> String {
    format!(
        r#"{{"nakkash":1,"size":"1000x1000","fps":10,"dur":"1s","layers":[
        {{"id":"box","rect":"100x100","at":"0 0","anchor":[0,0],"anim":{{{anim}}}}},
        {{"id":"kid","rect":"20x20","parent":"box","at":"2000 50"}}]}}"#
    )
}

/// The fix of the first finding on the layer at `address` in `report`.
fn fix_of<'r>(report: &'r Report, address: &str) -> Option<&'r str> {
    report
        .violations
        .iter()
        .find(|v| v.address.to_string() == address)
        .and_then(|v| v.fix.as_deref())
}

#[test]
fn a_parent_that_only_moves_shifts_every_frame_alike_so_a_fix_is_given() {
    // The box slides 100 px right; one edit of the kid's `at` moves each of
    // its frames by the same amount, and its sweep, 1990..2110 by 40..60,
    // fits the safe area.
    let r = check_json(&kid_of(r#""x":"0 -> 100 @0-10f""#));
    assert_eq!(fix_of(&r, "kid"), Some(r#"kid at="850 60""#), "{r}");
}

#[rstest]
#[case::scales(r#""scale":"1 -> 2 @0-10f""#)]
#[case::turns(r#""rotate":"0 -> 30 @0-10f""#)]
fn no_fix_while_the_parent_scales_or_turns(#[case] anim: &str) {
    let r = check_json(&kid_of(anim));
    assert!(
        r.violations.iter().any(|v| v.address.to_string() == "kid"),
        "{r}"
    );
    assert_eq!(fix_of(&r, "kid"), None, "{r}");
}

/// The repro of a title placed by `position` (`fix-position.json`).
const BY_POSITION: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"30f","bg":"#F1EEE7",
"layers":[{"id":"title","text":"Every frame, checked.","font":"Inter Variable 150 800","fill":"#15171C","anchor":[0,0],"position":[320,600]}]}"##;

/// The repro of a title too wide for the safe area (`unsafe-static.json`),
/// centred at `x`.
fn too_wide(x: u32) -> String {
    format!(
        r##"{{"nakkash":1,"size":"1920x1080","fps":30,"dur":"60f","bg":"#F1EEE7","layers":[{{"id":"title","font":"Inter Variable 168 800","fill":"#15171C","style":{{"tracking":-30}},"text":"Every frame, checked.","at":"{x} 520"}}]}}"##
    )
}

/// The repro of a title under a pivot that drifts (`drift.json`).
const DRIFT: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"180f","bg":"#F1EEE7","layers":[{"id":"drift","pivot":true,"position":[0,0],"anim":{"x":[[0,0,"in-out-sine"],[179,-150]]}},{"id":"title","parent":"drift","text":"Every frame.","font":"Inter Variable 168 800","fill":"#15171C","style":{"tracking":-30},"at":"960 500","anim":{"text":[[0,"Every frame."],[37,"Every frame, checked."]]}},{"id":"deck","parent":"title","text":"One line of copy changed at 37f.","font":"Inter Variable 60 500","fill":"#15171C","anchor":[0,0],"position":[0,330]}]}"##;

#[test]
fn a_layer_placed_by_position_is_fixed_by_its_position() {
    // `at` would clash with its `position`; the fix moves that instead, in
    // its own coordinates: 63 px past the right edge, back to 1824.
    let r = check_json(BY_POSITION);
    assert_eq!(fix_of(&r, "title"), Some("title position=[161,600]"), "{r}");
}

#[rstest]
// Centred, 1755.6 px of words in a 1728 px safe area: 13.8 px past each
// side. It needs no move.
#[case::centred_in_the_canvas(960, Code::Unsafe, 14.0, "title scale=0.98")]
// The shipped fix: on the canvas, still 91.8 px past the safe area.
#[case::where_a_move_alone_left_it(1038, Code::Unsafe, 92.0, r#"title at="963 520" scale=0.98"#)]
// The repro: 23 px past the canvas.
#[case::past_the_canvas(1065, Code::Offscreen, 23.0, r#"title at="963 520" scale=0.98"#)]
fn text_wider_than_the_safe_area_is_unsafe_and_its_fix_scales_it(
    #[case] x: u32,
    #[case] code: Code,
    #[case] amount: f64,
    #[case] fix: &str,
) {
    let r = check_json(&too_wide(x));
    assert_eq!(
        layout(&r),
        [("title".into(), code, 0..=59, Measure::Overshoot(amount))],
        "{r}"
    );
    // Moving cannot bring it in: the fix scales it to fit, and moves it in.
    assert_eq!(fix_of(&r, "title"), Some(fix), "{r}");
}

#[test]
fn a_shape_wider_than_the_safe_area_still_bleeds() {
    // 1800 px wide inside the canvas: a backdrop, not cut.
    let r = one(r#"{"id":"band","rect":"1800x100","at":"center center"}"#);
    assert_eq!(r, report(vec![], 2));
}

#[test]
fn a_title_under_a_drifting_pivot_gets_a_fix() {
    // The repro gave no fix; the drift only moves the pivot. The sweep of
    // the words and the drift, 1906 px, is wider than the safe area, so the
    // fix scales them too.
    let r = check_json(DRIFT);
    assert_eq!(
        layout(&r),
        [(
            "title".into(),
            Code::Offscreen,
            37..=179,
            Measure::Overshoot(280.0)
        )]
    );
    assert_eq!(
        fix_of(&r, "title"),
        Some(r#"title at="709 500" scale=0.9"#),
        "{r}"
    );
}

#[test]
fn text_whose_scale_moves_is_moved_onto_the_canvas_only() {
    // Its scale is animated, if to where it rests, so the fix cannot
    // write one that would draw: it brings the
    // words onto the canvas, which clears `offscreen`, and `unsafe` then
    // says they are still past the safe area, with no fix.
    let json = too_wide(1065).replace(
        r#""at":"1065 520""#,
        r#""at":"1065 520","anim":{"scale":"1 -> 1 @0-10f"}"#,
    );
    let r = check_json(&json);
    let fix = fix_of(&r, "title").expect("a fix onto the canvas");
    let after = edited(&json, fix);
    assert_eq!(
        layout(&after)
            .into_iter()
            .map(|(_, code, ..)| code)
            .collect::<Vec<_>>(),
        [Code::Unsafe],
        "{fix}\n{after}"
    );
    assert_eq!(fix_of(&after, "title"), None, "{after}");
}

/// `json` checked after the edit `line`, applied as `nakkash edit` applies it.
fn edited(json: &str, line: &str) -> Report {
    let doc = nakkash_format::parse_document(json).unwrap();
    let doc = nakkash_edit::edit_line(&doc, line).unwrap_or_else(|e| panic!("{line}: {e}"));
    check_scene(doc.scene())
}

/// Every layout finding with a fix in `json`'s check is cleared by its fix,
/// applied as printed through the edit path: the line applies, and the
/// layer then has no layout finding left.
#[rstest]
#[case::placed_by_at(
    r#"{"nakkash":1,"dur":"1s","layers":[{"id":"c","rect":"300x200","at":"1900 1000"}]}"#
)]
#[case::only_unsafe(
    r#"{"nakkash":1,"dur":"1s","layers":[{"id":"b","rect":"300x100","at":"center 1010"}]}"#
)]
#[case::placed_by_position(BY_POSITION)]
#[case::under_a_scaled_parent(
    r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
    {"id":"box","rect":"100x100","at":"0 0","anchor":[0,0],"scale":3},
    {"id":"kid","rect":"20x20","parent":"box","at":"340 50"}]}"#
)]
#[case::placed_by_position_under_a_turned_parent(
    r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
    {"id":"box","rect":"100x100","at":"500 500","anchor":[0,0],"rotate":90},
    {"id":"kid","rect":"20x20","parent":"box","position":[490,0]}]}"#
)]
#[case::under_a_parent_that_moves(&kid_of(r#""x":"0 -> 100 @0-10f""#))]
#[case::inside_an_instance(
    r#"{"nakkash":1,"size":"1000x1000","dur":"1s",
    "comps":{"card":{"size":"400x200","dur":"1s","layers":[{"id":"title","rect":"10x10","at":"395 100"}]}},
    "layers":[{"id":"card","comp":"card","position":[850,500]}]}"#
)]
#[case::placed_by_position_inside_an_instance(
    r#"{"nakkash":1,"size":"1000x1000","dur":"1s",
    "comps":{"card":{"size":"400x200","dur":"1s","layers":[{"id":"title","rect":"10x10","position":[395,100]}]}},
    "layers":[{"id":"card","comp":"card","position":[850,500]}]}"#
)]
#[case::text_wider_than_the_safe_area(&too_wide(1065))]
#[case::text_moved_onto_the_canvas_by_the_old_fix(&too_wide(1038))]
#[case::text_under_a_drifting_pivot(DRIFT)]
#[case::text_keyed_wider(
    r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"60f","bg":"#F1EEE7","layers":[{"id":"title","font":"Inter Variable 168 800","fill":"#15171C","style":{"tracking":-30},"text":"Every frame.","at":"661 520","anim":{"text":[[0,"Every frame."],[10,"Every frame, checked."]]}}]}"##
)]
#[case::the_layout_under_a_push_in(&push_in_json(
    "480 100",
    r#","anim":{"scale":[["0f",1,"cubic(.65,0,.35,1)"],["30f",1.3]]}"#,
))]
fn a_fix_applies_as_printed_and_clears_its_finding(#[case] json: &str) {
    let before = check_json(json);
    let fixes: Vec<(String, &str)> = before
        .violations
        .iter()
        .filter(|v| matches!(v.code, Code::Offscreen | Code::Unsafe))
        .filter_map(|v| Some((v.address.to_string(), v.fix.as_deref()?)))
        .collect();
    assert!(!fixes.is_empty(), "no fix to apply: {before}");
    for (address, fix) in fixes {
        let after = edited(json, fix);
        let left: Vec<_> = layout(&after)
            .into_iter()
            .filter(|(at, ..)| *at == address)
            .collect();
        assert_eq!(left, [], "{fix}\n{after}");
    }
}

/// A 1000x1000 scene whose `card` layer, centred at `card_x`, shows the
/// 400x200 composition `card`, which holds a 10x10 `title` centred at
/// `title_x` in the composition's canvas.
fn nested(card_x: u32, title_x: u32) -> Report {
    nested_with(card_x, title_x, "")
}

/// [`nested`], with `kv` on the `card` layer.
fn nested_with(card_x: u32, title_x: u32, kv: &str) -> Report {
    check_json(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","dur":"1s",
        "comps":{{"card":{{"size":"400x200","dur":"1s",
          "layers":[{{"id":"title","rect":"10x10","at":"{title_x} 100"}}]}}}},
        "layers":[{{"id":"card","comp":"card","position":[{card_x},500]{kv}}}]}}"#
    ))
}

#[test]
fn a_layer_inside_a_comp_is_checked_in_scene_space_by_its_address() {
    // The card runs 650..1050, the title 1040..1050: both 50 px past the
    // edge. The card shows a composition, so what it draws is the title,
    // which is found at its own address; the card's canvas is not measured.
    let r = nested(850, 395);
    let found: Vec<(String, Code, Measure, bool)> = r
        .violations
        .iter()
        .map(|v| (v.address.to_string(), v.code, v.measure, v.fix.is_some()))
        .collect();
    assert_eq!(
        found,
        [(
            "card/title".into(),
            Code::Offscreen,
            Measure::Overshoot(50.0),
            true
        )]
    );
}

#[test]
fn what_a_comp_clips_away_is_never_offscreen() {
    // Inside the canvas, the title sits past the composition's own edge.
    assert_eq!(nested(500, 395).violations, []);
    assert_eq!(nested(500, 420).violations, []);
    assert_eq!(nested(500, 420).passed, 4);
}

/// The layout findings of `report`: each layer's address, rule, frames and amount.
fn layout(report: &Report) -> Vec<(String, Code, RangeInclusive<u32>, Measure)> {
    report
        .violations
        .iter()
        .filter(|v| matches!(v.code, Code::Offscreen | Code::Unsafe))
        .map(|v| {
            let frames = v.first_frame..=v.last_frame;
            (v.address.to_string(), v.code, frames, v.measure)
        })
        .collect()
}

/// A one-second 1000x1000 scene with `layers`.
fn square(layers: &str) -> Report {
    check_json(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[{layers}]}}"#
    ))
}

#[rstest]
// The title runs 910..1010 and the slot 850..950: it shows inside the slot.
#[case::shown_inside_its_matte("slot", vec![])]
#[case::inverted_shows_it_outside(
    "slot alpha-inverted",
    vec![("title".into(), Code::Offscreen, 0..=29, Measure::Overshoot(10.0))]
)]
fn what_a_matte_hides_is_never_offscreen(
    #[case] matte: &str,
    #[case] found: Vec<(String, Code, RangeInclusive<u32>, Measure)>,
) {
    let r = square(&format!(
        r#"{{"id":"slot","rect":"400x100","position":[500,900],"hidden":true}},
        {{"id":"title","rect":"400x100","position":[500,960],"matte":"{matte}"}}"#
    ));
    assert_eq!(layout(&r), found);
}

#[test]
fn a_text_rising_inside_its_matte_is_never_offscreen() {
    // It rises from wholly below the slot, so first nothing of it shows.
    let r = square(
        r#"{"id":"slot","rect":"400x100","position":[500,900],"hidden":true},
        {"id":"title","rect":"400x100","position":[500,900],"matte":"slot",
         "anim":{"y":"1010 -> 900 @0-10f"}}"#,
    );
    assert_eq!(layout(&r), []);
}

#[rstest]
#[case::pushed_in_from_below(r#""anim":{"y":"1500 -> 500 @5-15f"}"#)]
#[case::pushed_out_at_the_top(r#""anim":{"y":"500 -> -500 @15-25f"}"#)]
#[case::pushed_through(r#""anim":{"y":"1500 -> -500 @0-29f"}"#)]
fn a_layer_moving_in_from_off_the_canvas_or_out_to_it_is_not_offscreen(#[case] anim: &str) {
    let r = square(&format!(r#"{{"id":"card","rect":"400x100",{anim}}}"#));
    assert_eq!(layout(&r), []);
}

#[test]
fn a_layer_that_comes_in_and_stops_across_the_edge_is_offscreen_once_it_rests() {
    // It comes to rest at 930..1030 at frame 10, then stays there.
    let r = square(r#"{"id":"card","rect":"400x100","anim":{"y":"1500 -> 980 @0-10f"}}"#);
    assert_eq!(
        layout(&r),
        [(
            "card".into(),
            Code::Offscreen,
            11..=29,
            Measure::Overshoot(30.0)
        )]
    );
}

#[rstest]
// A copy zooms through the right edge and is gone after a third of a
// second, as a glitch's copies do; at half the size it is judged alike.
#[case::a_zoom_through_the_edge(
    r#""rect":"400x100","position":[700,500],"span":"0f-10f","anim":{"scale":"1 -> 3 @0-10f"}"#
)]
#[case::the_same_zoom_at_half_the_size(
    r#""rect":"200x50","position":[850,500],"span":"0f-10f","anim":{"scale":"1 -> 3 @0-10f"}"#
)]
// It swings past the edge for a few frames and settles inside.
#[case::an_overshoot_past_the_edge(r#""rect":"400x100","anim":{"x":"500 -> 850 -> 700 @0-20f"}"#)]
fn a_layer_moving_briefly_across_the_edge_is_not_offscreen(#[case] keys: &str) {
    let r = square(&format!(r#"{{"id":"card",{keys}}}"#));
    assert_eq!(layout(&r), []);
}

#[test]
fn a_layer_moving_across_the_edge_for_longer_is_offscreen() {
    // It drifts out past the right edge for the whole second.
    let r = square(r#"{"id":"card","rect":"400x100","anim":{"x":"800 -> 1000 @0-29f"}}"#);
    assert_eq!(
        layout(&r),
        [(
            "card".into(),
            Code::Offscreen,
            1..=29,
            Measure::Overshoot(200.0)
        )]
    );
}

#[test]
fn a_pivot_draws_nothing_so_it_may_wait_anywhere() {
    // It waits far below, carrying the card up into view at the end.
    let r = square(
        r#"{"id":"push","pivot":true,"position":[500,500],"anim":{"y":"2500 -> 500 @20-29f"}},
        {"id":"card","rect":"400x100","parent":"push"}"#,
    );
    assert_eq!(layout(&r), []);
}

#[test]
fn a_layer_that_never_comes_onto_the_canvas_is_offscreen() {
    let r = square(r#"{"id":"card","rect":"400x100","position":[500,1500]}"#);
    assert_eq!(
        layout(&r),
        [(
            "card".into(),
            Code::Offscreen,
            0..=29,
            Measure::Overshoot(550.0)
        )]
    );
}

#[test]
fn the_fix_for_an_inner_layer_is_an_edit_of_its_instance() {
    let r = nested(850, 395);
    let title = r
        .violations
        .iter()
        .find(|v| v.address.to_string() == "card/title")
        .unwrap();
    let fix = title.fix.as_deref().unwrap();
    // The title must come 100 px in, to the safe area's edge at 950.
    assert_eq!(fix, r#"card/title at="295 100""#);
    // Written as the edit writes it, the override clears the title.
    let after = nested_with(850, 395, r#","overrides":{"title":{"at":"295 100"}}"#);
    assert!(
        after
            .violations
            .iter()
            .all(|v| v.address.to_string() != "card/title"),
        "{after}"
    );
}

/// The craft findings of `report`: everything but the layout rules.
fn craft(report: &Report) -> Vec<&Violation> {
    report
        .violations
        .iter()
        .filter(|v| !matches!(v.code, Code::Offscreen | Code::Unsafe))
        .collect()
}

#[test]
fn a_fast_move_judders_until_motion_blur_is_on() {
    // 1700 px in 10 frames: 170 px a frame, past the 11 px limit.
    let fast = r#""anim":{"x":"200 -> 1700 @0-10f"}"#;
    let found = one(&format!(r#"{{"id":"card","rect":"100x100",{fast}}}"#));
    let measure = Measure::Above {
        value: 150.0,
        limit: 11.0,
        unit: Unit::PxPerFrame,
    };
    let judders: Vec<&Violation> = craft(&found)
        .into_iter()
        .filter(|v| v.code == Code::Judder)
        .collect();
    assert_eq!(
        judders,
        [&violation(
            Severity::Warning,
            Code::Judder,
            "card",
            1..=10,
            0.0,
            Some("card mblur=true")
        )]
        .map(|v| Violation {
            measure,
            ..v.clone()
        })
        .iter()
        .collect::<Vec<_>>()
    );
    let blurred = one(&format!(
        r#"{{"id":"card","rect":"100x100","mblur":true,{fast}}}"#
    ));
    assert!(craft(&blurred).iter().all(|v| v.code != Code::Judder));
}

#[test]
fn text_shown_too_briefly_is_found_with_its_reading_time() {
    // 11 characters need 0.55 s; shown for 10 frames, a third of a second.
    let found = one(r#"{"id":"title","text":"Launch week","span":"0f-10f"}"#);
    let [hold] = craft(&found)[..] else {
        panic!("one finding: {found}");
    };
    assert_eq!(
        (hold.code, hold.first_frame, hold.last_frame, hold.measure),
        (
            Code::TextHold,
            0,
            9,
            Measure::Below {
                value: 0.3,
                limit: 0.6,
                unit: Unit::Seconds
            }
        )
    );
    let long_enough = one(r#"{"id":"title","text":"Launch week"}"#);
    assert_eq!(craft(&long_enough), Vec::<&Violation>::new());
}

#[test]
fn a_move_at_one_speed_is_found_and_an_eased_one_passes() {
    let linear = one(r#"{"id":"card","rect":"100x100","anim":{"x":"300 -> 900 @0-20f"}}"#);
    let found: Vec<(Code, Measure)> = craft(&linear).iter().map(|v| (v.code, v.measure)).collect();
    assert!(
        found.contains(&(
            Code::Easing,
            Measure::Below {
                value: 1.0,
                limit: 1.4,
                unit: Unit::Number
            }
        )),
        "{linear}"
    );
    let eased = one(r#"{"id":"card","rect":"100x100","anim":{"x":"300 -> 900 @0-20f out-cubic"}}"#);
    assert!(
        craft(&eased).iter().all(|v| v.code != Code::Easing),
        "{eased}"
    );
}

#[test]
fn five_layers_moving_at_once_crowd_the_scene() {
    let layer = |i: usize| {
        format!(
            r#"{{"id":"l{i}","rect":"50x50","at":"200 {}","anim":{{"x":"200 -> 400 @0-20f out-cubic"}}}}"#,
            150 + i * 150
        )
    };
    let five = (0..5).map(layer).collect::<Vec<_>>().join(",");
    let found = check_json(&format!(r#"{{"nakkash":1,"dur":"1s","layers":[{five}]}}"#));
    let crowds: Vec<&Violation> = craft(&found)
        .into_iter()
        .filter(|v| v.code == Code::Crowd)
        .collect();
    let [crowd] = crowds[..] else {
        panic!("one crowd: {found}");
    };
    assert_eq!(
        (crowd.address.to_string(), crowd.measure),
        (
            "scene".into(),
            Measure::Above {
                value: 5.0,
                limit: 4.0,
                unit: Unit::Number
            }
        )
    );
    let four = (0..4).map(layer).collect::<Vec<_>>().join(",");
    let calm = check_json(&format!(r#"{{"nakkash":1,"dur":"1s","layers":[{four}]}}"#));
    assert!(craft(&calm).iter().all(|v| v.code != Code::Crowd), "{calm}");
}

#[test]
fn the_peak_of_an_ease_is_too_brief_to_judder() {
    // Out of a sharp ease, the card steps 21, 16 and 13 px, then slows
    // under 11: 3 frames, under an eighth of a second.
    let brief = one(r#"{"id":"card","rect":"100x100","anim":{"x":"300 -> 400 @0-30f out-expo"}}"#);
    assert!(
        craft(&brief).iter().all(|v| v.code != Code::Judder),
        "{brief}"
    );
}

#[test]
fn text_read_long_enough_once_holds_whatever_its_brief_stretches() {
    // Read for 2 frames, then too fast to read for 10, then for 19.
    let r = one(
        r#"{"id":"title","text":"Launch week","at":"center 500","anim":{"y":[["0f",500],["1f",500],["6f",1500],["11f",500]]}}"#,
    );
    assert!(r.violations.iter().all(|v| v.code != Code::TextHold), "{r}");
}

/// Two lines of 100 px type, `title` over `sub`, with `sub` at `sub_y` and
/// `kv` on it.
fn two_lines(sub_y: u32, kv: &str) -> Report {
    check_json(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {{"id":"sub","text":"8 haftada.","font":"Inter Variable 100 900","at":"center {sub_y}"{kv}}},
          {{"id":"title","text":"Sıfırdan 5K'ya,","font":"Inter Variable 100 900","at":"center 400"}}]}}"#
    ))
}

/// The `overlap` findings of `report`, as printed.
fn overlaps(report: &Report) -> Vec<String> {
    report
        .violations
        .iter()
        .filter(|v| v.code == Code::Overlap)
        .map(|v| format!("{} over {}", v.address, v.with.as_ref().unwrap()))
        .collect()
}

#[rstest]
#[case::apart(600, "", &[])]
#[case::run_into_each_other(430, "", &["title over sub"])]
// Faint text is not read, so it runs into nothing.
#[case::one_faint(430, r#","opacity":0.5"#, &[])]
#[case::hidden(430, r#","hidden":true"#, &[])]
fn text_running_into_text_is_found(#[case] sub_y: u32, #[case] kv: &str, #[case] found: &[&str]) {
    assert_eq!(overlaps(&two_lines(sub_y, kv)), found);
}

/// A mask far from any ink of the layer it cuts, with the extra keys `more`.
fn far_mask(more: &str) -> String {
    format!(r#","mask":[{{"mask":"M-5000,-5000 L-4900,-5000 L-4900,-4900 L-5000,-4900 Z"{more}}}]"#)
}

#[rstest]
// A mask that keeps none of `sub` where `title` is leaves no ink to run in.
#[case::masked_away(far_mask(""), &[])]
#[case::intersected_away(far_mask(r#","mode":"intersect""#), &[])]
// One that takes away, or keeps the outside, may leave all of it.
#[case::subtracted(far_mask(r#","mode":"subtract""#), &["title over sub"])]
#[case::kept_outside(far_mask(r#","keep":"outside""#), &["title over sub"])]
#[case::not_cutting(far_mask(r#","mode":"none""#), &["title over sub"])]
fn only_ink_masks_let_show_overlaps(#[case] kv: String, #[case] found: &[&str]) {
    assert_eq!(overlaps(&two_lines(430, &kv)), found);
}

/// [`two_lines`] at 430 with `sub` matted by `matte`, a 1000x100 rect at
/// `y` that draws nothing of its own.
fn matted_lines(y: u32, matte: &str) -> Report {
    check_json(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {{"id":"m","rect":"1000x100","hidden":true,"at":"center {y}"}},
          {{"id":"sub","text":"8 haftada.","font":"Inter Variable 100 900","at":"center 430","matte":"{matte}"}},
          {{"id":"title","text":"Sıfırdan 5K'ya,","font":"Inter Variable 100 900","at":"center 400"}}]}}"#
    ))
}

#[rstest]
// The matte's layer draws far below both lines: nothing of `sub` shows.
#[case::alpha(900, "m", &[])]
#[case::luma(900, "m luma", &[])]
// An inverted one shows it where the matte's layer does not draw.
#[case::alpha_inverted(900, "m alpha-inverted", &["title over sub"])]
// Over both lines, it lets them run in.
#[case::over_both(430, "m", &["title over sub"])]
fn only_ink_a_matte_lets_show_overlaps(
    #[case] y: u32,
    #[case] matte: &str,
    #[case] found: &[&str],
) {
    assert_eq!(overlaps(&matted_lines(y, matte)), found);
}

#[test]
fn ink_past_the_canvas_does_not_overlap() {
    // Both lines sit wholly past the right edge.
    let r = check_json(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {"id":"sub","text":"8 haftada.","font":"Inter Variable 100 900","at":"2500 430"},
          {"id":"title","text":"Sıfırdan 5K'ya,","font":"Inter Variable 100 900","at":"2500 400"}]}"#,
    );
    assert_eq!(overlaps(&r), Vec::<String>::new(), "{r}");
}

#[test]
fn ink_a_composition_cuts_away_does_not_overlap() {
    // `sub` sits in a composition whose 1000x100 canvas lands at y 850 to
    // 950, far below where it would meet the title.
    let r = check_json(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s",
          "comps":{"strip":{"size":"1000x100","dur":"1s","layers":[
            {"id":"sub","text":"8 haftada.","font":"Inter Variable 100 900","at":"center -420"}]}},
          "layers":[
          {"id":"strip","comp":"strip","at":"center 900"},
          {"id":"title","text":"Sıfırdan 5K'ya,","font":"Inter Variable 100 900","at":"center 400"}]}"#,
    );
    assert_eq!(overlaps(&r), Vec::<String>::new(), "{r}");
}

/// Finding 6 of the showcase triage (`wipe-overlap.json`): two texts in a
/// wipe whose hidden track mattes never let them draw over each other were
/// `W overlap b 18-20f +79px over a`.
const WIPE: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"40f","bg":"#F1EEE7",
"layers":[
{"id":"ma","rect":"1920x1080","fill":"#FFFFFF","hidden":true,"anchor":[0,540],"position":[0,540],"anim":{"x":[[10,0,"cubic(.65,0,.35,1)"],[28,1920]],"scale-x":[[10,1,"cubic(.65,0,.35,1)"],[28,0.001]]}},
{"id":"a","text":"Draft one.","font":"Inter Variable 168 800","fill":"#15171C","at":"960 540","matte":"ma alpha"},
{"id":"mb","rect":"1920x1080","fill":"#FFFFFF","hidden":true,"anchor":[0,540],"position":[0,540],"span":"10f-40f","anim":{"scale-x":[[10,0.001,"cubic(.65,0,.35,1)"],[28,1]]}},
{"id":"b","text":"Final cut.","font":"Inter Variable 168 800","fill":"#15171C","at":"960 540","span":"10f-40f","matte":"mb alpha"}
]}"##;

#[test]
fn texts_a_wipe_keeps_apart_do_not_overlap() {
    let r = check_json(WIPE);
    assert_eq!(overlaps(&r), Vec::<String>::new(), "{r}");
    // Without the mattes, the two titles run into each other.
    let bare = WIPE
        .replace(r#","matte":"ma alpha""#, "")
        .replace(r#","matte":"mb alpha""#, "");
    assert_eq!(overlaps(&check_json(&bare)), ["b over a"]);
}

#[test]
fn an_overlap_prints_both_layers_and_how_deep() {
    let r = two_lines(430, "");
    let line = r
        .violations
        .iter()
        .find(|v| v.code == Code::Overlap)
        .unwrap()
        .to_string();
    assert!(line.starts_with("W overlap title 0-29f +"), "{line}");
    assert!(line.ends_with("px over sub"), "{line}");
}

/// A one-second scene at 30 fps whose `ui` rect is pinned by its corner
/// pivots; `br` animates the bottom-right pivot.
fn pinned(br: &str) -> Report {
    check_json(&format!(
        r#"{{"nakkash":1,"dur":"1s","fps":30,"layers":[
        {{"id":"screen-tl","pivot":true,"position":[700,300]}},
        {{"id":"screen-tr","pivot":true,"position":[1200,320]}},
        {{"id":"screen-br","pivot":true,"position":[1180,760]{br}}},
        {{"id":"screen-bl","pivot":true,"position":[720,740]}},
        {{"id":"ui","rect":"300x600","at":"center center","fx":[{{"corner-pin":[0,0],"pivots":"screen"}}]}}]}}"#
    ))
}

#[test]
fn a_corner_pin_onto_a_quad_passes() {
    let report = pinned("");
    assert!(
        report.violations.iter().all(|v| v.code != Code::Pin),
        "{report}"
    );
}

#[test]
fn a_pivot_that_crosses_its_neighbours_is_a_pin_error_for_the_frames_it_does() {
    // The bottom-right pivot swings past the bottom-left one from frame 10
    // to 20, crossing the quad's sides, and back.
    let report = pinned(
        r#","anim":{"x":[{"t":"10f","v":1180},{"t":"11f","v":400},{"t":"20f","v":400},{"t":"21f","v":1180}]}"#,
    );
    let pins: Vec<String> = report
        .violations
        .iter()
        .filter(|v| v.code == Code::Pin)
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        pins,
        ["E pin ui 11-20f crossed: top-right–bottom-right meets bottom-left–top-left"]
    );
    assert!(report.has_errors());
}

#[test]
fn a_layer_without_a_corner_pin_runs_no_pin_rule() {
    let without = one(r#"{"id":"a","rect":"100x100","at":"center center"}"#);
    let with =
        one(r#"{"id":"a","rect":"100x100","at":"center center","fx":[{"corner-pin":[0,0]}]}"#);
    assert_eq!(with.passed, without.passed + 1);
}

#[test]
fn a_text_wider_than_the_canvas_is_offscreen_though_a_shape_that_wide_is_bleed() {
    let report = one(
        r#"{"id":"t","text":"WIDER THAN THE FRAME","font":"Inter Variable 300 800","at":"center center"}"#,
    );
    let off: Vec<&Violation> = report
        .violations
        .iter()
        .filter(|v| v.code == Code::Offscreen)
        .collect();
    assert_eq!(off.len(), 1, "{report}");
    assert_eq!(off[0].address.to_string(), "t");
}

#[test]
fn an_adjustment_layer_past_the_edge_is_not_offscreen() {
    // An adjustment layer draws nothing of its own: past the edge it only
    // adjusts less of the canvas. The same rect drawn is offscreen.
    let rect = r#""rect":"400x300","position":[1800,540],"fx":[{"sharpen":5}]"#;
    let adjusting = one(&format!(r#"{{"id":"a",{rect},"adjust":true}}"#));
    assert!(
        adjusting
            .violations
            .iter()
            .all(|v| !matches!(v.code, Code::Offscreen | Code::Unsafe)),
        "{adjusting}"
    );
    let drawn = one(&format!(r##"{{"id":"a",{rect},"fill":"#FFFFFF"}}"##));
    assert!(
        drawn.violations.iter().any(|v| v.code == Code::Offscreen),
        "{drawn}"
    );
}

/// The scene of #306: a pivot pushes in on `t2` from 1 to `zoom` and
/// holds, drifting to `held`; `t1` sits next to it at `t1_at` in the
/// pivot's units, and `rig_kv` is on the pivot.
fn push_in(t1_at: &str, rig_kv: &str) -> Report {
    check_json(&push_in_json(t1_at, rig_kv))
}

/// The scene [`push_in`] checks.
fn push_in_json(t1_at: &str, rig_kv: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"1080x1920","fps":30,"dur":"4s","bg":"#0b0b0b","layers":[
          {{"id":"rig","pivot":true,"at":"540 960"{rig_kv}}},
          {{"id":"t1","text":"Total 43,90","font":"Inter Variable 40 600","fill":"#f5f4f0","parent":"rig","at":"{t1_at}"}},
          {{"id":"t2","text":"Pay","font":"Inter Variable 40 600","fill":"#f5f4f0","parent":"rig","at":"0 0"}}]}}"##
    )
}

/// The pivot's push-in of #306: 1 to 2.8 over a second, then a drift to 2.88.
const PUSH_IN: &str =
    r#","anim":{"scale":[["0f",1,"cubic(.65,0,.35,1)"],["30f",2.8],["120f",2.88]]}"#;

#[test]
fn a_held_push_in_crops_the_neighbours_of_its_focus_on_purpose() {
    // At scale 1 `t1` runs 580..800 of 1080; the push-in carries it 211 px
    // past the right edge, where the layout did not put it.
    let r = push_in("150 100", PUSH_IN);
    assert_eq!(layout(&r), [], "{r}");
    assert!(!r.has_errors(), "{r}");
}

#[test]
fn a_layer_the_layout_puts_across_the_edge_is_offscreen_under_a_push_in() {
    // At scale 1 `t1` already runs 51 px past the right edge; the push-in
    // to 1.3 does not excuse it, and the rule measures it where the layout
    // put it.
    let r = push_in(
        "480 100",
        r#","anim":{"scale":[["0f",1,"cubic(.65,0,.35,1)"],["30f",1.3]]}"#,
    );
    assert_eq!(
        layout(&r),
        [(
            "t1".into(),
            Code::Offscreen,
            0..=119,
            Measure::Overshoot(51.0)
        )]
    );
}

#[test]
fn a_pivot_scaled_up_for_good_is_the_layout() {
    // A pivot at 2.8 from the start never pushed in: what it crops is cut.
    let r = push_in("150 100", r#","scale":2.8"#);
    let found: Vec<(String, Code)> = layout(&r)
        .into_iter()
        .map(|(address, code, ..)| (address, code))
        .collect();
    assert_eq!(found, [("t1".into(), Code::Offscreen)]);
}

/// Two beats, as in #305: `b1` leaves by `push-up 12f` at frames 11-23
/// and `b2` arrives by `in`, its span and its time starting at `b2_from`.
/// Each beat's composition is 80 px taller than the canvas it pushes a
/// whole canvas across, so `b1`'s text, at the foot of its beat, meets
/// `b2`'s, at the top of its own, inside both compositions while the two
/// push.
fn beats(b2_from: &str, b2_in: &str) -> String {
    format!(
        r#"{{"nakkash":1,"size":"1080x1920","fps":30,"dur":"2s",
        "comps":{{
          "one":{{"size":"1080x2000","dur":"2s","layers":[
            {{"id":"k","text":"Kart 12","font":"Inter Variable 100 700","at":"540 1950"}}]}},
          "two":{{"size":"1080x2000","dur":"2s","layers":[
            {{"id":"code","text":"JA 0042","font":"Inter Variable 100 700","at":"540 60"}}]}}}},
        "layers":[
          {{"id":"b1","comp":"one","span":"0f-24f","out":"push-up 12f in-out-cubic","mblur":true}},
          {{"id":"b2","comp":"two","span":"{b2_from}-2s","offset":"{b2_from}","in":"{b2_in}","mblur":true}}]}}"#
    )
}

#[test]
fn the_two_beats_of_a_matched_push_are_not_compared_while_it_runs() {
    let r = check_json(&beats("11f", "push-up 12f in-out-cubic"));
    assert_eq!(overlaps(&r), Vec::<String>::new(), "{r}");
}

#[rstest]
// The incoming beat starts 3 frames before the outgoing one leaves.
#[case::the_in_leads("8f", "push-up 12f in-out-cubic")]
#[case::another_curve("11f", "push-up 12f out-cubic")]
#[case::another_length("11f", "push-up 10f in-out-cubic")]
fn beats_that_cross_out_of_step_still_overlap(#[case] b2_from: &str, #[case] b2_in: &str) {
    let r = check_json(&beats(b2_from, b2_in));
    assert_eq!(
        overlaps(&r),
        ["b2/code over b1/k", "b2/code over b1/k"],
        "{r}"
    );
}

#[test]
fn a_matched_push_leaves_text_of_one_beat_against_itself_compared() {
    // A second line in the incoming beat runs into its first: the push
    // does not excuse that.
    let json = beats("11f", "push-up 12f in-out-cubic").replace(
        r#""at":"540 60"}"#,
        r#""at":"540 60"},{"id":"sub","text":"JA 0042","font":"Inter Variable 100 700","at":"540 90"}"#,
    );
    let r = check_json(&json);
    assert!(
        overlaps(&r).iter().all(|o| o == "b2/sub over b2/code"),
        "{r}"
    );
    assert!(!overlaps(&r).is_empty(), "{r}");
}

#[test]
fn an_edit_that_matches_a_push_checks_as_the_scene_from_scratch() {
    let compiled = |json: &str| {
        let scene = nakkash_format::parse_document(json)
            .unwrap()
            .scene()
            .clone();
        let graph = nakkash_scene::compile(&scene, &mut typesetter()).unwrap();
        (scene, graph)
    };
    let threads = std::num::NonZero::<usize>::MIN;
    let (before, was) = compiled(&beats("8f", "push-up 12f in-out-cubic"));
    let (after, graph) = compiled(&beats("11f", "push-up 12f in-out-cubic"));
    let kept = crate::Checked::new(&before, &was, threads);
    assert!(!overlaps(kept.report()).is_empty());
    let edited = kept.after((&before, &was), (&after, &graph), threads);
    assert_eq!(edited.report(), &check(&after, &graph));
    assert_eq!(overlaps(edited.report()), Vec::<String>::new());
}

/// The repro of a push-in in a composition around the layer
/// (`unsafe-nested-comp.json`): `cam` pushes in from 1 to 1.1 and carries
/// `inst`, which shows `c`, whose `t` sits near its top-left corner.
const PUSH_IN_AROUND: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"60f","bg":"#F1EEE7","comps":{"c":{"size":"1920x1080","dur":"60f","layers":[{"id":"t","text":"Edge words here","font":"Inter Variable 100 800","fill":"#15171C","anchor":[0,0],"position":[140,180]}]}},"layers":[{"id":"cam","pivot":true,"anchor":[960,540],"position":[960,540],"anim":{"scale":[[0,1],[59,1.1]]}},{"id":"inst","comp":"c","parent":"cam","anchor":[960,540],"position":[960,540]}]}"##;

#[test]
fn a_push_in_in_a_composition_around_the_layer_is_measured_as_the_layout() {
    // As drawn, `inst/t` runs 38 px past the safe area from frame 32; at
    // the pivot's scale 1 it is inside.
    let r = check_json(PUSH_IN_AROUND);
    assert_eq!(layout(&r), [], "{r}");
    // Without the push-in, scaled up for good, the same crop is the layout.
    let held = check_json(
        &PUSH_IN_AROUND.replace(r#""anim":{"scale":[[0,1],[59,1.1]]}"#, r#""scale":1.1"#),
    );
    assert_eq!(
        layout(&held)
            .into_iter()
            .map(|(address, code, ..)| (address, code))
            .collect::<Vec<_>>(),
        [("inst/t".into(), Code::Unsafe)],
        "{held}"
    );
}

/// A 1000x1000 scene: `cam` pushes in about the centre with `cam_kv`, and
/// carries `inst`, which shows the 800x800 composition `c` centred, whose
/// 200x100 `t` sits at 850 400, past its right edge.
fn clipped_push_in(cam_kv: &str) -> Report {
    check_json(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","fps":30,"dur":"1s",
        "comps":{{"c":{{"size":"800x800","dur":"1s","layers":[{{"id":"t","rect":"200x100","at":"850 400"}}]}}}},
        "layers":[{{"id":"cam","pivot":true,"anchor":[500,500],"position":[500,500]{cam_kv}}},
        {{"id":"inst","comp":"c","parent":"cam","position":[500,500]}}]}}"#
    ))
}

#[test]
fn a_push_in_around_a_composition_also_lays_out_its_canvas() {
    // At scale 1 the composition's canvas ends at 900, so `t` draws
    // 850..900, inside the safe area. Pushed in to 1.3, the canvas reaches
    // 1020 and `t` draws 955..1020: past the edge as drawn, and past it
    // still if only `t`, not the canvas that clips it, were laid out.
    let pushed = clipped_push_in(r#","anim":{"scale":"1 -> 1.3 @0-29f"}"#);
    assert_eq!(layout(&pushed), [], "{pushed}");
    let held = clipped_push_in(r#","scale":1.3"#);
    assert_eq!(
        layout(&held),
        [(
            "inst/t".into(),
            Code::Offscreen,
            0..=29,
            Measure::Overshoot(20.0)
        )],
        "{held}"
    );
}

#[test]
fn a_pivot_laid_out_above_1_pushes_in_from_its_first_key() {
    // The repro `unsafe-start-above.json`: 1.02 rising to 1.1. Measured at
    // 1.02, where the layout puts it, `t` is inside the safe area.
    let r = check_json(
        r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"60f","bg":"#F1EEE7","layers":[{"id":"cam","pivot":true,"anchor":[960,540],"position":[960,540],"anim":{"scale":[[0,1.02],[59,1.1]]}},{"id":"t","text":"Edge words here","font":"Inter Variable 100 800","fill":"#15171C","anchor":[0,0],"position":[140,180],"parent":"cam"}]}"##,
    );
    assert_eq!(layout(&r), [], "{r}");
}

/// The offscreen findings on `t1` of [`push_in`] with `t1` 51 px past the
/// right edge at scale 1, under a pivot whose scale runs `from` to 1.3.
fn cut_by_the_layout(from: f64) -> Vec<Measure> {
    let r = push_in(
        "480 100",
        &format!(r#","anim":{{"scale":[["0f",{from},"cubic(.65,0,.35,1)"],["30f",1.3]]}}"#),
    );
    r.violations
        .iter()
        .filter(|v| v.address.to_string() == "t1" && v.code == Code::Offscreen)
        .map(|v| v.measure)
        .collect()
}

#[rstest]
// Laid out at 0.8, the push-in is measured at 1, not 0.8, which would
// pass what 1 cuts: the 51 px are found.
#[case::laid_out_below_1(0.8, 51.0)]
#[case::laid_out_at_1(1.0, 51.0)]
// Laid out at 1.1, the layout itself reaches farther: its right edge,
// 540 px plus the overshoot at 1 from the pivot, lands 1.1 times as far,
// 54 px plus 1.1 times that overshoot past the edge.
#[case::laid_out_above_1(1.1, 110.0)]
fn what_the_layout_cuts_is_found_under_a_push_in(#[case] from: f64, #[case] amount: f64) {
    assert_eq!(cut_by_the_layout(from), [Measure::Overshoot(amount)]);
}

/// Scenes the fuzz campaign reduced, each with a fix line that did not
/// clear its finding: the composition's canvas or a matte cut the layer
/// and stays as it moves, one frame bled past the canvas and another did
/// not, frames off the canvas came onto it, or a camera saw the layer.
/// Every fix printed now applies and clears its finding; where no one move
/// does, none is printed.
#[rstest]
// `relation-fix-clears-10f24dff`
#[case::a_3d_layer_seen_through_the_default_camera(
    r##"{"nakkash":1,"size":"16x115","dur":"22f","layers":[{"id":"l3","shapes":[{"path":"M26.68,135.51 L29.22,138.61 L15.09,226.11 L7.95,101.1 Z"},{"stroke":"#FFFFFF"}],"3d":true,"rotate-x":1}]}"##
)]
// `relation-fix-clears-9416e8a5`
#[case::a_star_cut_by_its_compositions_canvas(
    r##"{"nakkash":1,"size":"120x62","dur":"14f","comps":{"w0":{"size":"240x124","dur":"14f","layers":[{"id":"l1","shapes":[{"group":[{"group":[{"star":78},{"gradient-stroke":[]}]}]}],"anchor":[215,81]}]}},"layers":[{"id":"l1","comp":"w0"}]}"##
)]
// `relation-fix-clears-8d33fd68`
#[case::a_layer_cut_by_its_matte(
    r##"{"nakkash":1,"size":"70x234","dur":"11f","layers":[{"id":"l0","text":"Привет","fit":"wrap 57x144","at":"43 19"},{"id":"l3","rect":"33x6","out":"spin-in","fx":[{"posterize-time":1}],"matte":"l0 luma","scale":[4,24]}]}"##
)]
// `relation-fix-clears-d208bbff`
#[case::text_whose_frames_off_the_canvas_would_come_on(
    r##"{"nakkash":1,"size":"138x76","dur":"20f","layers":[{"id":"l0","text":"1234 the Öl Привет","anim":{"anchor":[[1,[122,52.64],"in-out-cubic"],[15,[77.08,47.05],"out-sine"]]}}]}"##
)]
// `relation-fix-clears-44311fd8`
#[case::a_stroke_cut_by_its_compositions_canvas(
    r##"{"nakkash":1,"size":"78x71","dur":"23f","comps":{"w0":{"size":"312x286","dur":"23f","layers":[{"id":"l2","shapes":[{"rect":[2,56]},{"gradient-stroke":[]}],"anim":{"anchor":[[21,[89.6,144.16],"ease"]]}}]}},"layers":[{"id":"l2","comp":"w0"}]}"##
)]
// `relation-fix-clears-06cd94df`
#[case::words_cut_by_their_compositions_canvas(
    r##"{"nakkash":1,"size":"30x28","dur":"8f","comps":{"w0":{"size":"122x114","dur":"8f","layers":[{"id":"l2","text":"Öl Привет Привет"}]}},"layers":[{"id":"l2","comp":"w0"}]}"##
)]
// `relation-fix-clears-dc79d9be`
#[case::a_turning_shape_wider_than_the_canvas_at_some_frames(
    r##"{"nakkash":1,"size":"80x106","dur":"22f","layers":[{"id":"l4","shapes":[{"path":"M56.17,14.46 L76.04,15.95 L30.65,17.64 Z"},{"path":"M54.67,61.52 L28.72,83.98 L63.51,58.2 L13.04,24.59 L44.46,33.99 Z"},{"gradient-stroke":[]}],"anim":{"rotate":[[6,-0.66],[14,14,"out-in-back"]]}}]}"##
)]
// `relation-fix-clears-067dca43`
#[case::a_dot_after_a_line_that_bleeds(
    r##"{"nakkash":1,"size":"320x252","dur":"20f","layers":[{"id":"l0","shapes":[{"rect":[0,0]},{"trim":0,"anim":{"end":[[10,0.86,"out-in-cubic"],[12,0.65,"in-out-cubic"]],"start":[[14,0.65,"in-quart"]]}},{"stroke":"#FFFFFF"},{"repeater":45}],"at":"332 8"}]}"##
)]
// `relation-fix-clears-92c51e8e`
#[case::a_layer_that_carries_the_camera(
    r##"{"nakkash":1,"size":"210x312","dur":"1f","layers":[{"id":"l0","sphere":97.46},{"id":"l2","camera":true,"at":"250 362","parent":"l0"}]}"##
)]
// `relation-fix-clears-63` in the fuzz cases
#[case::text_in_a_composition_larger_than_the_canvas(
    r##"{"nakkash":1,"size":"17x153","dur":"4f","comps":{"c0":{"size":"236x284","dur":"7f","layers":[{"id":"l1","text":"1234 brown çağ"}]}},"layers":[{"id":"l1","comp":"c0"}]}"##
)]
// `relation-fix-clears-5416ab1a0dc7` in the fuzz cases
#[case::a_shape_as_tall_as_the_canvas(
    r##"{"nakkash":1,"size":"150x116","dur":"14f","layers":[{"id":"l4","shapes":[{"group":[{"rect":[0,0]}],"position":[112,114]},{"rect":[0,0]},{"stroke":"#FFFFFF"}]}]}"##
)]
fn a_printed_fix_clears_its_finding(#[case] json: &str) {
    let before = check_json(json);
    for v in &before.violations {
        let Some(fix) = v.fix.as_deref() else {
            continue;
        };
        let address = v.address.to_string();
        let after = edited(json, fix);
        let left: Vec<_> = after
            .violations
            .iter()
            .filter(|w| w.code == v.code && w.address.to_string() == address)
            .collect();
        assert!(left.is_empty(), "{fix}\n{after}");
    }
}

#[test]
fn a_shape_between_the_safe_area_and_canvas_gets_a_fix_that_clears_offscreen() {
    let repro = r##"{"nakkash":1,"size":"150x116","dur":"14f","layers":[{"id":"l4","shapes":[{"group":[{"rect":[0,0]}],"position":[112,114]},{"rect":[0,0]},{"stroke":"#FFFFFF"}]}]}"##;
    let before = check_json(repro);
    let fix = before
        .violations
        .iter()
        .find_map(|v| v.fix.as_deref())
        .expect("a fix hint");
    assert_eq!(fix, r#"l4 at="29 1""#);
    assert!(edited(repro, fix).violations.is_empty());

    let wide = r##"{"nakkash":1,"size":"1000x500","dur":"1s","layers":[{"id":"s","rect":"960x100","at":"600 center"}]}"##;
    let before = check_json(wide);
    let fix = before
        .violations
        .iter()
        .find_map(|v| v.fix.as_deref())
        .expect("a fix hint");
    assert_eq!(fix, r#"s at="520 center""#);
    assert!(edited(wide, fix).violations.is_empty());
}

/// A camera is not measured by the layout rules: it draws nothing, so it
/// may sit anywhere, as a pivot may. Its world transform holds its turn in
/// 3D, so a fix line computed for it moved it further off (case
/// `relation-fix-clears-camera-458`, reduced by the fuzz campaign).
#[rstest]
#[case::the_reduced_repro_parented_to_a_rect_that_rises_out(
    r#"{"id":"l0","rect":"133x41","out":"rise 19f"},
    {"id":"l1","camera":true,"parent":"l0","orient":[59,-129,170]}"#
)]
#[case::turned_and_placed_off_the_canvas(
    r#"{"id":"l0","rect":"133x41"},
    {"id":"l1","camera":true,"position":[78,-26],"orient":[59,-129,170]}"#
)]
#[case::unturned_under_a_parent_off_the_canvas(
    r#"{"id":"l0","rect":"133x41","out":"rise 19f"},{"id":"l1","camera":true,"parent":"l0"}"#
)]
fn a_camera_off_the_canvas_is_not_checked(#[case] layers: &str) {
    let r = check_json(&format!(
        r#"{{"nakkash":1,"size":"156x28","dur":"1f","layers":[{layers}]}}"#
    ));
    assert!(
        r.violations.iter().all(|v| v.address.to_string() != "l1"),
        "{:?}",
        r.violations
    );
}

/// A light is not measured by the layout rules: it draws nothing, and its
/// world transform holds its 3D orientation, so a 2D fix line computed for
/// it fails to clear or moves it further off (`relation-fix-clears-light-19`,
/// [D503]).
#[rstest]
#[case::point_light_with_orient_and_anchor(
    r#"{"id":"l1","light":"point","at":"center 300","anchor":[62.01,89.18],"orient":[-120,-158,86]}"#
)]
#[case::directional_light_with_tilt_and_target(
    r#"{"id":"l1","light":"directional","at":"center -100","rotate-x":-11,"target-z":0}"#
)]
#[case::spot_light_with_orient(
    r#"{"id":"l1","light":"spot","position":[-50,300],"orient":[45,-120,30]}"#
)]
#[case::ambient_light_parented_to_rising_rect(
    r#"{"id":"l0","rect":"133x41","out":"rise 19f"},{"id":"l1","light":"ambient","parent":"l0","at":"center 300","anchor":[9.06,31.66],"orient":[-71,62,167]}"#
)]
fn a_light_off_the_canvas_is_not_checked(#[case] layers: &str) {
    let r = check_json(&format!(
        r#"{{"nakkash":1,"size":"168x252","dur":"1s","layers":[{layers}]}}"#
    ));
    assert!(
        r.violations
            .iter()
            .all(|v| v.address.to_string() != "l1"
                || !matches!(v.code, Code::Offscreen | Code::Unsafe)),
        "{:?}",
        r.violations
    );
}

#[test]
fn a_filter_layer_off_the_canvas_is_not_checked() {
    let r = check_json(
        r#"{"nakkash":1,"size":"168x252","dur":"1s","layers":[{"id":"l1","position":[500,500],"fx":[{"tint":0.5}]}]}"#,
    );
    assert!(
        r.violations
            .iter()
            .all(|v| !matches!(v.code, Code::Offscreen | Code::Unsafe)),
        "{:?}",
        r.violations
    );
}

#[test]
fn an_offscreen_light_does_not_hide_an_offscreen_rect_fix() {
    let scene = r#"{"nakkash":1,"size":"200x200","dur":"1s","layers":[{"id":"l1","light":"point","at":"center 300","orient":[-120,-158,86]},{"id":"box","rect":"40x40","at":"210 100"}]}"#;
    let r = check_json(scene);
    assert!(
        r.violations
            .iter()
            .all(|v| v.address.to_string() != "l1"
                || !matches!(v.code, Code::Offscreen | Code::Unsafe)),
        "{:?}",
        r.violations
    );
    let rect = r
        .violations
        .iter()
        .find(|v| v.address.to_string() == "box" && v.code == Code::Offscreen)
        .expect("offscreen rect finding");
    let fix = rect.fix.as_deref().expect("a fix hint for the rect");
    let after = edited(scene, fix);
    assert!(
        after
            .violations
            .iter()
            .all(|v| !matches!(v.code, Code::Offscreen | Code::Unsafe)),
        "{:?}",
        after.violations
    );
}

// A layer whose mask keeps only what is on the canvas does not run off it
// ([D132]); without the mask it does.
#[rstest]
#[case::cropped(r#","mask":[{"mask":"M0,0 L200,0 L200,100 L0,100 Z"}]"#, false)]
#[case::overflowing("", true)]
fn masks_cut_what_runs_off(#[case] mask: &str, #[case] off: bool) {
    let found = one(&format!(
        r#"{{"id":"photo","rect":"400x100","at":"1820 540"{mask}}}"#
    ));
    let codes: Vec<Code> = found.violations.iter().map(|v| v.code).collect();
    assert_eq!(codes.contains(&Code::Offscreen), off, "{found:?}");
}

/// Two layers of one size running off together, a card and its shadow
/// 8 px to the side, and a narrower tag beside them.
const TWINS: &str = r##"{"nakkash":1,"dur":"1s","layers":[
    {"id":"shadow","rect":"300x100","at":"968 1050","fill":"#000"},
    {"id":"card","rect":"300x100","at":"center 1050"},
    {"id":"tag","rect":"200x100","at":"center 1050"}
]}"##;

#[test]
fn copies_of_one_finding_are_told_once() {
    let found = check_json(TWINS);
    let offscreen: Vec<&Violation> = found
        .violations
        .iter()
        .filter(|v| v.code == Code::Offscreen)
        .collect();
    let told: Vec<(String, Vec<String>)> = offscreen
        .iter()
        .map(|v| {
            (
                v.address.to_string(),
                v.copies.iter().map(ToString::to_string).collect(),
            )
        })
        .collect();
    // `tag` is narrower, so it is its own finding, not a copy.
    assert_eq!(
        told,
        [
            ("shadow".to_string(), vec!["card".to_string()]),
            ("tag".to_string(), vec![])
        ],
        "{found:?}"
    );
    assert!(offscreen[0].to_string().contains("(the same on card)"));
}

// A layer that says it leaves the title-safe area on purpose is not reported, nor
// is a layer inside a composition layer that says so ([D132]); the rules
// it does not name still are.
#[rstest]
#[case::named(r#""check":{"unsafe":"intended"},"#, "", &[])]
#[case::other_rule(r#""check":{"easing":"intended"},"#, "", &[Code::Unsafe])]
#[case::inherited("", r#""check":{"unsafe":"intended"},"#, &[])]
#[case::none("", "", &[Code::Unsafe])]
fn what_a_layer_intends_is_not_reported(
    #[case] on_prop: &str,
    #[case] on_holder: &str,
    #[case] expected: &[Code],
) {
    let found = check_json(&format!(
        r#"{{"nakkash":1,"dur":"1s",
            "comps":{{"set":{{"size":"1920x1080","dur":"1s","layers":[
                {{"id":"prop",{on_prop}"rect":"300x100","at":"center 1050"}}]}}}},
            "layers":[{{"id":"stage",{on_holder}"comp":"set"}}]}}"#
    ));
    let codes: Vec<Code> = found.violations.iter().map(|v| v.code).collect();
    assert_eq!(codes, expected, "{found:?}");
}
