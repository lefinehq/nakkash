//! Unit tests for `src/fcpxml/layers/stream.rs`: keys on the composition's
//! time, and how a value moves between them.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

const CLOCK: Clock = Clock {
    at: 10.0,
    shows: 1.0,
};

fn keys<T: Copy>(ease: KeyEase, values: &[(f64, T)]) -> Stated<T> {
    Stated::Keyed(
        values
            .iter()
            .map(|&(time, value)| Key {
                time,
                value,
                ease,
                bends: true,
            })
            .collect(),
    )
}

fn number(stream: &Stream, time: f64) -> f64 {
    match stream.value_at(time) {
        Value::Number(value) => value,
        other => panic!("{other:?}"),
    }
}

#[test]
fn keys_move_onto_the_composition_s_time() {
    let stream = numbers(
        &keys(KeyEase::Linear, &[(1.0, 0.0), (3.0, 4.0)]),
        CLOCK,
        |n| n / 2.0,
    );
    assert_eq!(
        [10.0, 11.0, 12.0].map(|time| number(&stream, time)),
        [0.0, 1.0, 2.0]
    );
}

/// A quarter of the way through a segment, each ease has come as far as a
/// cubic with its speeds does.
#[rstest]
#[case::linear(KeyEase::Linear, 0.25)]
#[case::both(KeyEase::Both, 0.156_25)]
#[case::smooth_between_two(KeyEase::Smooth, 0.156_25)]
#[case::held(KeyEase::Hold, 0.0)]
#[case::out_of_the_first(KeyEase::Out, 0.109_375)]
#[case::into_the_last(KeyEase::In, 0.296_875)]
fn an_ease_moves_as_a_cubic(#[case] ease: KeyEase, #[case] quarter: f64) {
    let stream = numbers(&keys(ease, &[(1.0, 0.0), (5.0, 1.0)]), CLOCK, |n| n);
    let found = number(&stream, 11.0);
    // `In` slows into a key, `Out` speeds up out of one.
    assert!((found - quarter).abs() < 1e-3, "{found}");
}

#[test]
fn a_smooth_value_never_passes_its_keys() {
    let stated = keys(
        KeyEase::Smooth,
        &[(1.0, 0.0), (2.0, 0.1), (3.0, 10.0), (4.0, 10.0)],
    );
    let stream = numbers(&stated, CLOCK, |n| n);
    let mut last = 0.0;
    for frame in 0..=300 {
        let now = number(&stream, 10.0 + f64::from(frame) / 100.0);
        assert!(
            (last - 1e-6..=10.0 + 1e-6).contains(&now),
            "{now} after {last}"
        );
        last = now;
    }
}

#[test]
fn a_path_bends_through_the_keys_between_its_ends() {
    let stated = keys(
        KeyEase::Linear,
        &[(1.0, [0.0, 0.0]), (2.0, [6.0, 6.0]), (3.0, [12.0, 0.0])],
    );
    let Stream::Animated(made) = points(&stated, CLOCK, [1.0; 2], 1.0, |point| point) else {
        panic!("keys");
    };
    let out: Vec<_> = made
        .iter()
        .map(|key| key.spatial.as_ref().expect("a path").out_tangent.clone())
        .collect();
    assert_eq!(out, [[0.0; 3], [2.0, 0.0, 0.0], [0.0; 3]]);
    assert!(is_guessed(&stated));
}

#[test]
fn a_line_between_two_keys_is_what_the_file_says() {
    assert!(!is_guessed(&keys(
        KeyEase::Linear,
        &[(0.0, 0.0), (1.0, 1.0)]
    )));
    assert!(is_guessed(&keys(KeyEase::Both, &[(0.0, 0.0), (1.0, 1.0)])));
    assert!(!is_guessed(&Stated::Still(1.0)));
}

#[test]
fn keys_at_one_time_do_not_break_the_speeds() {
    let stream = numbers(
        &keys(KeyEase::Smooth, &[(1.0, 0.0), (1.0, 1.0), (2.0, 3.0)]),
        CLOCK,
        |n| n,
    );
    let Stream::Animated(keys) = stream else {
        panic!("keys");
    };
    let speeds = keys
        .iter()
        .flat_map(|key| key.in_ease.iter().chain(&key.out_ease));
    assert!(speeds.map(|ease| ease.speed).all(f64::is_finite));
}
