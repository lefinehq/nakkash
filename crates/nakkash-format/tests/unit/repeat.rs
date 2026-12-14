//! Unit tests for `src/repeat.rs`.

use super::*;

/// Keys from frame 10 to frame 30: a lap is 20 frames.
const FIRST: f64 = 10.0;
const LAST: f64 = 30.0;

fn named(name: &str) -> &'static RepeatSpec {
    RepeatSpec::named(name).expect("a repeat")
}

/// Where `frame` reads the keys, and how many changes it adds, when
/// `after` and `before` repeat.
fn at(after: &str, before: &str, count: Option<u32>, frame: f64) -> Option<(f64, f64)> {
    let repeat = Repeat {
        after: named(after),
        before: named(before),
        count,
    };
    repeat
        .lap(frame, FIRST, LAST)
        .map(|lap| (lap.frame, lap.laps))
}

#[test]
fn hold_comes_first_and_every_name_is_found() {
    assert_eq!(RepeatSpec::hold().name, "hold");
    for spec in &REPEATS {
        assert_eq!(named(spec.name), spec);
    }
    let e = RepeatSpec::named("spin").unwrap_err();
    assert_eq!(e.kind, crate::Kind::UnknownName);
}

#[test]
fn within_the_keys_nothing_is_mapped() {
    for frame in [FIRST, 20.0, LAST] {
        assert_eq!(at("cycle", "cycle", None, frame), None);
    }
}

#[rstest::rstest]
#[case::hold_after("hold", 45.0, (LAST, 0.0))]
#[case::cycle_just_past("cycle", 35.0, (15.0, 0.0))]
#[case::cycle_end_of_lap_one("cycle", 50.0, (LAST, 0.0))]
#[case::cycle_lap_two("cycle", 55.0, (15.0, 0.0))]
#[case::ping_pong_back("ping-pong", 35.0, (25.0, 0.0))]
#[case::ping_pong_end_of_lap_one("ping-pong", 50.0, (FIRST, 0.0))]
#[case::ping_pong_forth("ping-pong", 55.0, (15.0, 0.0))]
#[case::continue_lap_one("continue", 35.0, (15.0, 1.0))]
#[case::continue_end_of_lap_one("continue", 50.0, (LAST, 1.0))]
#[case::continue_lap_two("continue", 55.0, (15.0, 2.0))]
fn after_the_keys(#[case] name: &str, #[case] frame: f64, #[case] want: (f64, f64)) {
    assert_eq!(at(name, "hold", None, frame), Some(want));
}

#[rstest::rstest]
#[case::hold_before("hold", 0.0, (FIRST, 0.0))]
#[case::cycle("cycle", 5.0, (25.0, 0.0))]
#[case::cycle_start_of_lap("cycle", -10.0, (FIRST, 0.0))]
#[case::ping_pong("ping-pong", 5.0, (15.0, 0.0))]
#[case::ping_pong_forth_two_back("ping-pong", -15.0, (25.0, 0.0))]
#[case::continue_back("continue", 5.0, (25.0, -1.0))]
#[case::continue_two_back("continue", -15.0, (25.0, -2.0))]
fn before_the_keys(#[case] name: &str, #[case] frame: f64, #[case] want: (f64, f64)) {
    assert_eq!(at("hold", name, None, frame), Some(want));
}

#[test]
fn laps_join_where_the_keys_would_run_on() {
    // A continuing lap starts where the last ended: the end of the keys
    // plus no change is the start of the keys plus one change.
    let (end, _) = at("continue", "hold", None, 50.0).unwrap();
    assert_eq!(end, LAST);
    let (start, laps) = at("continue", "hold", None, 50.0 + 1e-9).unwrap();
    assert!((start - FIRST).abs() < 1e-6);
    assert_eq!(laps, 2.0);
    assert!(named("continue").joins && named("ping-pong").joins);
    assert!(!named("cycle").joins);
    assert!(named("continue").adds);
    assert!(REPEATS.iter().filter(|s| s.adds).count() == 1);
}

#[test]
fn a_count_holds_where_the_last_lap_ends() {
    // Two laps after the keys: the second ends at frame 70, then holds.
    assert_eq!(at("continue", "hold", Some(2), 65.0), Some((25.0, 2.0)));
    assert_eq!(at("continue", "hold", Some(2), 90.0), Some((LAST, 2.0)));
    assert_eq!(at("cycle", "hold", Some(1), 90.0), Some((LAST, 0.0)));
    // One lap before: from frame -10, held at its start before that.
    assert_eq!(at("hold", "cycle", Some(1), -40.0), Some((FIRST, 0.0)));
    assert_eq!(at("hold", "continue", Some(1), -40.0), Some((FIRST, -1.0)));
}
