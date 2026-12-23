//! Unit tests for `src/prproj/layers/stream.rs`: keys on another clock, in
//! other units, and what makes them move as the file says.

use pretty_assertions::assert_eq;

use super::*;

/// A clip that starts at 10 s with its source's second 2, at its speed.
const CLOCK: Clock = Clock {
    start: 10.0,
    in_point: 2.0,
    speed: 1.0,
    backwards: false,
};

fn key(time: f64, value: Stored, mode: Mode) -> Key {
    Key {
        time,
        value,
        mode,
        arrive: [0.0; 2],
        leave: [0.0; 2],
        handles: None,
    }
}

fn number(time: f64, value: f64, mode: Mode) -> Key {
    key(time, Stored::Number(value), mode)
}

fn point(time: f64, at: [f64; 2]) -> Key {
    key(time, Stored::Point(at), Mode::Bezier)
}

fn keys(stream: Option<Stream>) -> Vec<Keyframe> {
    match stream {
        Some(Stream::Animated(keys)) => keys,
        other => panic!("{other:?}"),
    }
}

#[test]
fn keys_move_from_the_source_clock_to_the_composition() {
    let twice = Clock {
        speed: 2.0,
        ..CLOCK
    };
    let mut first = number(2.0, 50.0, Mode::Bezier);
    first.leave = [10.0, 0.5];
    let param = Param::Keyed(vec![first, number(4.0, 100.0, Mode::Bezier)]);
    let made = keys(numbers(&param, 0.01, twice));
    let at: Vec<_> = made.iter().map(|k| (k.time, k.value.clone())).collect();
    assert_eq!(at, [(10.0, Value::Number(0.5)), (11.0, Value::Number(1.0))]);
    // Ten a second of the source, in hundredths, twice as fast.
    assert!((made[0].out_ease[0].speed - 0.2).abs() < 1e-12);
    assert_eq!(made[0].out_ease[0].influence, 0.5);
}

#[test]
fn a_segment_is_straight_only_when_both_its_ends_are() {
    use Interpolation::{Bezier, Hold, Linear};
    let param = Param::Keyed(vec![
        number(0.0, 0.0, Mode::Linear),
        number(1.0, 1.0, Mode::Linear),
        number(2.0, 2.0, Mode::Bezier),
        number(3.0, 3.0, Mode::Hold),
        number(4.0, 4.0, Mode::Linear),
    ]);
    let made: Vec<_> = keys(numbers(&param, 1.0, CLOCK))
        .iter()
        .map(|k| (k.in_interpolation, k.out_interpolation))
        .collect();
    assert_eq!(
        made,
        [
            (Linear, Linear),
            (Linear, Bezier),
            (Bezier, Bezier),
            (Linear, Hold),
            (Linear, Linear),
        ]
    );
}

#[test]
fn a_layer_that_plays_backwards_has_its_keys_the_other_way_round() {
    let clock = Clock {
        backwards: true,
        ..CLOCK
    };
    let mut first = number(2.0, 1.0, Mode::Bezier);
    first.leave = [3.0, 0.25];
    let made = keys(numbers(
        &Param::Keyed(vec![first, number(3.0, 4.0, Mode::Bezier)]),
        1.0,
        clock,
    ));
    let times: Vec<f64> = made.iter().map(|key| key.time).collect();
    assert_eq!(times, [11.0, 10.0]);
    assert_eq!(
        made[1].in_ease,
        [Ease {
            speed: -3.0,
            influence: 0.25
        }]
    );
}

#[test]
fn a_speed_along_a_path_is_in_px_of_the_frame() {
    // Across half a frame 200 px wide: 100 px, at half a frame a second.
    let mut first = point(2.0, [0.25, 0.5]);
    first.leave = [0.5, 0.3];
    let param = Param::Keyed(vec![first, point(3.0, [0.75, 0.5])]);
    let made = keys(points(
        &param,
        [200.0, 100.0],
        [200.0, 100.0],
        1.0,
        CLOCK,
        3,
    ));
    assert_eq!(made[0].value, Value::Vector3([50.0, 50.0, 0.0]));
    assert!((made[0].out_ease[0].speed - 100.0).abs() < 1e-6);
}

#[test]
fn a_path_bends_only_by_handles_off_its_line() {
    let handles = |out: [f64; 2]| {
        let mut first = point(2.0, [0.25, 0.5]);
        first.handles = Some([[0.0; 2], out]);
        let mut second = point(3.0, [0.75, 0.5]);
        second.handles = Some([[0.0; 2]; 2]);
        let param = Param::Keyed(vec![first, second]);
        let made = keys(points(
            &param,
            [200.0, 100.0],
            [200.0, 100.0],
            1.0,
            CLOCK,
            2,
        ));
        made[0].spatial.clone().expect("a path").out_tangent
    };
    assert_eq!(handles([0.1, 0.0]), [0.0, 0.0]);
    assert_eq!(handles([0.0, 0.2]), [0.0, 20.0]);
}

#[test]
fn a_scale_whose_sides_are_keyed_apart_is_keyed_at_every_frame() {
    let width = Param::Keyed(vec![
        number(2.0, 0.0, Mode::Linear),
        number(3.0, 100.0, Mode::Linear),
    ]);
    let height = Param::Still(Stored::Number(50.0));
    let mut frames = 1000;
    let made = keys(scale(&width, &height, 0.01, CLOCK, 4.0, &mut frames));
    let values: Vec<_> = made.iter().map(|k| (k.time, k.value.clone())).collect();
    let at = |time, w| (time, Value::Vector3([w, 0.5, 1.0]));
    assert_eq!(
        values,
        [
            at(10.0, 0.0),
            at(10.25, 0.25),
            at(10.5, 0.5),
            at(10.75, 0.75),
            at(11.0, 1.0)
        ]
    );
    assert_eq!(frames, 996);
    let together = keys(scale(&width, &width, 0.01, CLOCK, 4.0, &mut frames));
    assert_eq!(together.len(), 2);
}

#[test]
fn frames_run_out_before_memory_does() {
    let far = Param::Keyed(vec![
        number(0.0, 0.0, Mode::Linear),
        number(1e9, 1.0, Mode::Linear),
    ]);
    let still = Param::Still(Stored::Number(1.0));
    let mut frames = 10;
    let made = keys(scale(&far, &still, 1.0, CLOCK, 25.0, &mut frames));
    assert_eq!((made.len(), frames), (11, 0));
    let made = keys(scale(&far, &still, 1.0, CLOCK, 25.0, &mut frames));
    assert_eq!(made.len(), 2);
}

#[test]
fn a_level_in_decibels_is_never_below_silence() {
    let level = |gain: f64| match decibels(Stream::Static(Value::Number(gain))) {
        Stream::Static(Value::Vector2([left, _])) => left,
        other => panic!("{other:?}"),
    };
    assert_eq!(level(1.0), 0.0);
    assert_eq!(level(0.1), -20.0);
    assert_eq!(level(0.0), SILENCE);
    assert_eq!(level(1e-30), SILENCE);
}
