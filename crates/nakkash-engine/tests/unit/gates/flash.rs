//! Unit tests for `src/gates/flash.rs`.

use super::*;
use crate::session::Session;
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::str::FromStr;

/// `flash`'s report on `session` as the gates' one pass over its frames
/// measures it, held to the straightforward reference's.
fn flash(session: &Session) -> Report {
    let passed = super::super::pass(session).expect("the gates").flash;
    let reference = super::super::tests::reference(session).expect("the reference");
    assert_eq!(passed, reference.flash, "pass and reference");
    passed
}

/// Black and white, swapping every `every` frames, for `frames` frames.
fn blinking(every: usize, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|f| {
            if (f / every).is_multiple_of(2) {
                0.0
            } else {
                1.0
            }
        })
        .collect()
}

/// The frames a cell of luminance `series` turns at.
fn turns(series: &[f32]) -> Vec<usize> {
    let mut light = Light {
        extreme: series[0],
        rising: None,
    };
    (0..series.len())
        .filter(|&f| light.turns(series[f]).is_some())
        .collect()
}

#[rstest]
#[case::each_swap_is_a_change(blinking(3, 12), vec![3, 6, 9])]
#[case::a_slow_fade_is_one_change(
    (0..30).map(|f| f as f32 / 29.0).collect(),
    vec![3]
)]
#[case::flicker_under_a_tenth_is_none(
    (0..12).map(|f| if f % 2 == 0 { 0.4 } else { 0.45 }).collect(),
    vec![]
)]
#[case::bright_flicker_is_none(
    (0..12).map(|f| if f % 2 == 0 { 0.85 } else { 1.0 }).collect(),
    vec![]
)]
fn changes_count_from_the_last_turn(#[case] series: Vec<f32>, #[case] at: Vec<usize>) {
    assert_eq!(turns(&series), at);
}

const PURE: Colour = [1.0, 0.0, 0.0];
/// As light as [`PURE`].
const GREEN: Colour = [0.0, 0.297, 0.0];
const BLACK: Colour = [0.0; 3];

/// A cell swaps between two colours every frame: how many times it goes in
/// or out of a saturated red.
#[rstest]
#[case::red_and_a_green_as_light(PURE, GREEN, 7)]
#[case::green_first(GREEN, PURE, 7)]
#[case::red_and_black(PURE, BLACK, 7)]
#[case::red_and_white(PURE, [1.0; 3], 7)]
#[case::red_and_a_darker_red(PURE, [0.3, 0.0, 0.0], 0)]
#[case::red_and_a_red_near_it(PURE, [0.8, 0.12, 0.05], 0)]
#[case::a_red_too_dim_to_tell([0.04, 0.0, 0.0], BLACK, 0)]
#[case::no_red_at_all([0.0, 0.0, 1.0], GREEN, 0)]
fn red_counts_by_its_colour(#[case] a: Colour, #[case] b: Colour, #[case] expected: usize) {
    let mut red = Cell::new(a).red;
    let changes = (1..8)
        .filter(|f| red.turns(if f % 2 == 0 { a } else { b }).is_some())
        .count();
    assert_eq!(changes, expected);
}

/// Blinking every 3 frames in `flashing` of the 64 by 64 cells of a square
/// frame, each a px, the rest black: the rates over 60 frames at 30 fps,
/// the frames taken in `order`.
fn rates_of(flashing: usize, order: impl Iterator<Item = u32>) -> Vec<usize> {
    let blink = blinking(3, 60);
    let flash = Flash::new((64, 64), 30.0);
    for f in order {
        let colours = (0..64 * 64)
            .map(|c| [if c < flashing { blink[f as usize] } else { 0.0 }; 3])
            .collect();
        flash.follow(f, colours);
    }
    flash.reel.into_inner().expect("the reel").rates
}

#[test]
fn a_quarter_of_the_frame_blinking_flashes_five_times_a_second() {
    // A change every 3 frames at 30 fps: 10 a second, 5 flashes.
    let rates = rates_of(64 * 16, 0..60);
    assert_eq!((rates.len(), rates[2], rates[59]), (60, 0, 5));
    let fewer = rates_of(64 * 16 - 1, 0..60);
    assert!(fewer.iter().all(|&r| r == 0), "{fewer:?}");
}

/// Each cell of a square frame blinks every 3 frames, as many as `late` of
/// the three begin a frame after the one before: the most flashes reached.
fn rate_when_late(late: usize) -> usize {
    let flash = Flash::new((64, 64), 30.0);
    for f in 0..60_usize {
        let colours = (0..64 * 64)
            .map(|c| {
                [if ((f + c % late) / 3).is_multiple_of(2) {
                    0.0
                } else {
                    1.0
                }; 3]
            })
            .collect();
        flash.follow(f as u32, colours);
    }
    let rates = flash.reel.into_inner().expect("the reel").rates;
    rates.into_iter().max().expect("a rate")
}

#[test]
fn cells_that_change_on_frames_of_their_own_do_not_flash() {
    assert_eq!(rate_when_late(1), 5);
    // Six ways to begin: a sixth of the frame changes at a time.
    assert_eq!(rate_when_late(6), 0);
}

#[test]
fn frames_taken_in_any_order_are_read_in_theirs() {
    let in_order = rates_of(64 * 16, 0..60);
    assert_eq!(rates_of(64 * 16, (0..60).rev()), in_order);
    assert_eq!(rates_of(64 * 16, (0..60).map(|f| f ^ 1)), in_order);
}

#[rstest]
#[case::cells_of_whole_px((480, 270), 8, 60)]
#[case::smaller_than_its_cells((40, 30), 1, 40)]
#[case::one_px((1, 1), 1, 1)]
fn the_cells_cover_the_frame_once(
    #[case] (width, height): (usize, usize),
    #[case] side: usize,
    #[case] columns: usize,
) {
    let grid = Grid::of(width, height);
    assert_eq!((grid.side, grid.columns), (side, columns));
    assert_eq!(grid.sizes.iter().sum::<u32>() as usize, width * height);
}

#[test]
fn runs_join_consecutive_frames_over_the_limit() {
    assert_eq!(runs(&[0, 4, 5, 3, 4]), vec![(1, 2, 5.0), (4, 4, 4.0)]);
}

#[test]
fn a_blinking_full_frame_is_an_error_on_the_scene() {
    let keys: Vec<String> = (0..10)
        .map(|k| format!(r#"["{}f",{},"hold"]"#, k * 3, k % 2))
        .collect();
    let json = format!(
        r##"{{"nakkash":1,"size":"320x180","fps":30,"dur":"1s","bg":"#000000","layers":[
            {{"id":"white","rect":"320x180","fill":"#FFFFFF","at":"center center","anim":{{"opacity":[{}]}}}}]}}"##,
        keys.join(",")
    );
    let report = flash(&Session::from_str(&json).expect("scene"));
    // Nine changes in the second: four flashes from frame 24 on.
    assert_eq!(report.to_string(), "E flash scene 24-29f 4/s >3\nOK 0");
    let still = r##"{"nakkash":1,"size":"320x180","dur":"1s","layers":[{"id":"white","rect":"320x180","fill":"#FFFFFF","at":"center center"}]}"##;
    let calm = flash(&Session::from_str(still).expect("scene"));
    assert_eq!(calm.to_string(), "OK 1");
}

/// A scene of `layers`, 960 by 540 px at 25 fps for 2 s, on black.
fn scene(layers: &str) -> Session {
    format!(
        r##"{{"nakkash":1,"size":"960x540","fps":25,"dur":"2s","bg":"#000000","layers":[{layers}]}}"##
    )
    .parse()
    .expect("scene")
}

/// Keys that hold `a` and `b` in turn, two frames each, for 2 s.
fn swapping(a: &str, b: &str) -> String {
    (0..25)
        .map(|k| format!(r#"[{},{},"hold"]"#, k * 2, if k % 2 == 0 { a } else { b }))
        .collect::<Vec<_>>()
        .join(",")
}

/// White bars `width` px wide, as far apart, that swap places with the gaps.
fn bars(width: u32) -> String {
    (0..960 / (2 * width))
        .map(|i| {
            let (at, next) = (2 * i * width, (2 * i + 1) * width);
            format!(
                r##"{{"id":"bar-{i}","rect":"{width}x540","fill":"#FFFFFF","anchor":[0,0],"position":[{at},0],"anim":{{"position":[{}]}}}}"##,
                swapping(&format!("[{at},0]"), &format!("[{next},0]"))
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// White bars that fill half the frame and run across it, each `step` px a
/// frame, faster than three pass a second anywhere.
fn running(width: u32, step: u32) -> String {
    (0..20)
        .map(|i| {
            let at = i64::from(i * 2 * width) - 1920;
            format!(
                r##"{{"id":"bar-{i}","rect":"{width}x540","fill":"#FFFFFF","anchor":[0,0],"position":[{at},0],"anim":{{"position":[[0,[{at},0]],[50,[{},0]]]}}}}"##,
                at + i64::from(step) * 50
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A `size` block, `a` and `b` in turn: `a` at rest, `b` over it.
fn block(size: &str, a: &str, b: &str) -> String {
    format!(
        r##"{{"id":"a","rect":"{size}","fill":"{a}","at":"center center"}},
            {{"id":"b","rect":"{size}","fill":"{b}","at":"center center","anim":{{"opacity":[{}]}}}}"##,
        swapping("0", "1")
    )
}

#[rstest]
#[case::halves_that_flash_against_each_other(&bars(480), true)]
#[case::wide_bars(&bars(120), true)]
#[case::narrow_bars(&bars(30), true)]
#[case::a_red_as_light_as_the_green(&block("960x540", "#00795A", "#FF0000"), true)]
#[case::two_colours_as_light_without_red(&block("960x540", "#00795A", "#0070FF"), false)]
#[case::a_block_of_a_thirty_sixth(&block("160x90", "#000000", "#FFFFFF"), false)]
#[case::bars_that_run_across(&running(96, 30), false)]
#[case::just_over_a_quarter(&block("496x280", "#000000", "#FFFFFF"), true)]
#[case::just_under_a_quarter(&block("448x256", "#000000", "#FFFFFF"), false)]
fn what_flashes_is_measured_by_its_area(#[case] layers: &str, #[case] flashes: bool) {
    let report = flash(&scene(layers));
    assert_eq!(report.violations.len(), usize::from(flashes), "{report}");
}
