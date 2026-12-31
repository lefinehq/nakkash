//! Unit tests for `src/track.rs`.

use super::*;
use nakkash_format::Curve;
use proptest::prelude::*;
use rstest::rstest;

fn n(v: f64) -> Value {
    Value::Number(v)
}

fn p(x: f64, y: f64) -> Value {
    Value::Point([x, y])
}

fn key(frame: f64, value: Value, curve: Curve) -> KeySpec {
    KeySpec {
        easing: Easing::All(curve),
        ..KeySpec::linear(frame, value)
    }
}

/// A number track at 10 fps.
fn numbers(keys: Vec<KeySpec>) -> Track {
    Track::new(ValueType::Number, keys, 10.0, false)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Holds the first value before the keys and the last after them, and eases between.
#[rstest]
#[case::before(0.0, 2.0)]
#[case::on_the_first(10.0, 2.0)]
#[case::between(15.0, 3.0)]
#[case::on_the_last(20.0, 4.0)]
#[case::after(99.0, 4.0)]
fn samples_a_two_key_track(#[case] frame: f64, #[case] value: f64) {
    let t = numbers(vec![
        KeySpec::linear(10.0, n(2.0)),
        KeySpec::linear(20.0, n(4.0)),
    ]);
    assert_eq!(t.sample(frame), n(value));
}

#[test]
fn the_left_keys_curve_applies() {
    let t = numbers(vec![
        key(0.0, n(0.0), Curve::Hold),
        KeySpec::linear(10.0, n(1.0)),
    ]);
    assert_eq!(t.sample(9.9), n(0.0));
    assert_eq!(t.sample(10.0), n(1.0));
}

#[test]
fn the_last_of_same_frame_keys_wins_from_that_frame() {
    let t = numbers(vec![
        KeySpec::linear(0.0, n(0.0)),
        KeySpec::linear(5.0, n(1.0)),
        KeySpec::linear(5.0, n(9.0)),
    ]);
    assert_eq!(t.sample(4.0), n(0.8));
    assert_eq!(t.sample(5.0), n(9.0));
    assert_eq!(t.sample(6.0), n(9.0));
}

#[test]
fn a_one_key_track_is_constant() {
    let t = Track::constant(n(7.0));
    assert!(t.is_constant());
    assert_eq!(t.value_type(), ValueType::Number);
    assert_eq!((t.sample(-5.0), t.sample(1e9)), (n(7.0), n(7.0)));
    assert!(
        !numbers(vec![
            KeySpec::linear(0.0, n(0.0)),
            KeySpec::linear(1.0, n(1.0))
        ])
        .is_constant()
    );
}

#[test]
fn equal_keys_with_a_speed_still_move() {
    // Leaves at 10 units/s and comes back at -10: an excursion a normalised curve cannot hold.
    let speed = Curve::Speed {
        out_speed: 10.0,
        out_reach: 0.5,
        in_speed: -10.0,
        in_reach: 0.5,
    };
    let t = numbers(vec![key(0.0, n(0.0), speed), KeySpec::linear(10.0, n(0.0))]);
    assert!(!t.is_constant());
    let mid = t.sample(5.0).as_number().unwrap();
    // Each handle rises 10 * 0.5 * 1 s = 5; the curve peaks at 3/4 of that.
    assert!(close(mid, 3.75), "{mid}");
    assert_eq!(t.sample(10.0), n(0.0));
}

#[test]
fn a_normalised_curve_scales_with_the_change() {
    let ease = Curve::named("ease-out").unwrap();
    let t = numbers(vec![
        key(0.0, n(100.0), ease),
        KeySpec::linear(10.0, n(300.0)),
    ]);
    let at = |f| t.sample(f).as_number().unwrap();
    // ease-out at half time is about 0.684 of the way.
    assert!(
        (at(5.0) - (100.0 + 200.0 * 0.684)).abs() < 0.2,
        "{}",
        at(5.0)
    );
}

#[test]
fn each_component_can_take_its_own_curve() {
    let keys = vec![
        KeySpec {
            easing: Easing::Each(vec![Curve::Hold, Curve::Linear]),
            ..KeySpec::linear(0.0, p(0.0, 0.0))
        },
        KeySpec::linear(10.0, p(10.0, 10.0)),
    ];
    let t = Track::new(ValueType::Point, keys, 10.0, false);
    assert_eq!(t.sample(5.0), p(0.0, 5.0));
}

#[test]
fn a_spatial_track_follows_its_bent_path_at_constant_speed() {
    // A quarter turn of radius 100 made of one bézier, at a linear pace.
    let k = 0.552_284_75 * 100.0;
    let keys = vec![
        KeySpec {
            path: Some([[k, 0.0], [0.0, -k]]),
            ..KeySpec::linear(0.0, p(0.0, 0.0))
        },
        KeySpec::linear(10.0, p(100.0, 100.0)),
    ];
    let t = Track::new(ValueType::Point, keys, 10.0, true);
    let [x, y] = t.sample(5.0).as_point().unwrap();
    // Halfway along the arc is 45° round it: (100 sin 45°, 100 - 100 cos 45°).
    let h = 100.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!(
        (x - h).abs() < 0.05 && (y - (100.0 - h)).abs() < 0.05,
        "{x},{y}"
    );
    // Linear pace: equal times, equal distances along the arc.
    let at = |f: f64| {
        let [x, y] = t.sample(f).as_point().unwrap();
        (x, y)
    };
    let d = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
    assert!((d(at(0.0), at(2.0)) - d(at(8.0), at(10.0))).abs() < 0.01);
}

#[test]
fn a_straight_spatial_span_matches_plain_interpolation() {
    let ease = Curve::named("ease-in-out").unwrap();
    let keys = || {
        vec![
            key(0.0, p(0.0, 0.0), ease),
            KeySpec::linear(10.0, p(30.0, 40.0)),
        ]
    };
    let spatial = Track::new(ValueType::Point, keys(), 10.0, true);
    let plain = Track::new(ValueType::Point, keys(), 10.0, false);
    for f in [1.0, 3.0, 5.0, 7.5, 9.0] {
        let (a, b) = (
            spatial.sample(f).as_point().unwrap(),
            plain.sample(f).as_point().unwrap(),
        );
        assert!(close(a[0], b[0]) && close(a[1], b[1]), "{f}: {a:?} {b:?}");
    }
}

#[test]
fn a_spatial_speed_is_pixels_per_second_along_the_path() {
    // 50 px in 1 s, leaving at 150 px/s over the whole span and arriving at 0.
    let speed = Curve::Speed {
        out_speed: 150.0,
        out_reach: 1.0 / 3.0,
        in_speed: 0.0,
        in_reach: 1.0 / 3.0,
    };
    let t = Track::new(
        ValueType::Point,
        vec![
            key(0.0, p(0.0, 0.0), speed),
            KeySpec::linear(10.0, p(30.0, 40.0)),
        ],
        10.0,
        true,
    );
    let [x, y] = t.sample(0.01).as_point().unwrap();
    // 0.001 s in at 150 px/s is 0.15 px along the 3-4-5 line.
    assert!((x.hypot(y) - 0.15).abs() < 1e-3, "{}", x.hypot(y));
    assert!((x / y - 0.75).abs() < 1e-9);
}

#[test]
fn an_overshooting_spatial_ease_carries_on_past_the_end() {
    let back = Curve::Bezier(0.3, 0.0, 0.3, 1.6);
    let t = Track::new(
        ValueType::Point,
        vec![
            key(0.0, p(0.0, 0.0), back),
            KeySpec::linear(10.0, p(100.0, 0.0)),
        ],
        10.0,
        true,
    );
    let beyond = (1..10)
        .map(|f| t.sample(f64::from(f)).as_point().unwrap()[0])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(beyond > 100.0, "{beyond}");
    let still = Track::new(
        ValueType::Point,
        vec![
            key(0.0, p(5.0, 5.0), back),
            KeySpec::linear(10.0, p(5.0, 5.0)),
        ],
        10.0,
        true,
    );
    assert!(still.is_constant());
    assert_eq!(still.sample(4.0), p(5.0, 5.0));
}

#[test]
fn a_spatial_speed_span_ray_scales_instead_of_extending_past_the_end() {
    let fast_out = Curve::Speed {
        out_speed: 1_992.857_143,
        out_reach: 0.14,
        in_speed: 0.0,
        in_reach: 0.66,
    };
    let straight = Track::new(
        ValueType::Point,
        vec![
            key(0.0, p(0.0, 0.0), fast_out),
            KeySpec::linear(44.0, p(0.0, 186.0)),
        ],
        30.0,
        true,
    );
    let max_y = (0..=44)
        .map(|f| straight.sample(f64::from(f)).as_point().unwrap()[1])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(max_y <= 186.0 + 1e-9, "overshot to {max_y}");
    let at_14 = straight.sample(14.0).as_point().unwrap()[1];
    assert!(
        (at_14 / 186.0 - 0.9039).abs() < 1e-3,
        "at 14/44: {}",
        at_14 / 186.0
    );

    // Curved path with mild overshoot (y1 ~= 1.118): ray-scaling shifts
    // progress earlier even before the end where the raw curve is still < 1.
    let curved = PathSpan::new(
        Point::new(0.0, 0.0),
        Point::new(400.0, 0.0),
        [Vec2::new(100.0, 160.0), Vec2::new(-100.0, 160.0)],
        Curve::Speed {
            out_speed: 1_130.577_516,
            out_reach: 1.0,
            in_speed: 0.0,
            in_reach: 0.0001,
        },
        0.483,
    );
    let raw_ease = Ease::from_curve(
        Curve::Speed {
            out_speed: 1_130.577_516,
            out_reach: 1.0,
            in_speed: 0.0,
            in_reach: 0.0001,
        },
        curved.length,
        0.483,
    );
    let (_, covered) = curved.sample(25.0 / 29.0);
    let raw_covered = raw_ease.sample(0.0, curved.length, 25.0 / 29.0) / curved.length;
    assert!(covered > 0.0 && covered < 1.0, "covered={covered}");
    assert!(raw_covered < 1.0, "raw_covered={raw_covered}");
    assert!(
        covered < raw_covered - 0.005,
        "expected earlier progress: {covered} vs {raw_covered}"
    );
    assert!(
        (0..=50).all(|i| {
            let (_, s) = curved.sample(f64::from(i) / 50.0);
            (0.0..=1.0).contains(&s)
        }),
        "curved span stayed in [0, 1]"
    );
}

#[test]
fn keys_are_sorted_stably() {
    let t = numbers(vec![
        KeySpec::linear(5.0, n(1.0)),
        KeySpec::linear(0.0, n(0.0)),
        KeySpec::linear(5.0, n(2.0)),
    ]);
    let frames: Vec<f64> = t.keys().iter().map(|k| k.frame).collect();
    assert_eq!(frames, [0.0, 5.0, 5.0]);
    assert_eq!(t.sample(5.0), n(2.0));
}

#[test]
#[should_panic(expected = "at least one key")]
fn an_empty_track_is_rejected() {
    numbers(Vec::new());
}

#[test]
#[should_panic(expected = "keys of one type")]
fn keys_of_another_type_are_rejected() {
    numbers(vec![KeySpec::linear(0.0, p(0.0, 0.0))]);
}

proptest! {
    #[test]
    fn sampling_never_panics_and_stays_within_the_key_values(
        raw in proptest::collection::vec((-1e4f64..1e4, -1e4f64..1e4, any::<bool>()), 1..8),
        frame in -1e5f64..1e5,
    ) {
        let keys: Vec<KeySpec> = raw
            .iter()
            .map(|&(f, v, hold)| key(f, n(v), if hold { Curve::Hold } else { Curve::Linear }))
            .collect();
        let lo = raw.iter().map(|k| k.1).fold(f64::INFINITY, f64::min);
        let hi = raw.iter().map(|k| k.1).fold(f64::NEG_INFINITY, f64::max);
        let v = numbers(keys).sample(frame).as_number().unwrap();
        // A little slack for the interpolation's round-off.
        prop_assert!(v >= lo - 1e-6 && v <= hi + 1e-6, "{v} outside {lo}..={hi}");
    }

    #[test]
    fn a_spatial_track_never_panics(
        raw in proptest::collection::vec(
            (-1e3f64..1e3, -1e3f64..1e3, -1e3f64..1e3, prop::array::uniform4(-500f64..500.0)),
            1..6,
        ),
        frame in -1e4f64..1e4,
    ) {
        let keys: Vec<KeySpec> = raw
            .iter()
            .map(|&(f, x, y, [a, b, c, d])| KeySpec {
                path: Some([[a, b], [c, d]]),
                ..KeySpec::linear(f, p(x, y))
            })
            .collect();
        let [x, y] = Track::new(ValueType::Point, keys, 25.0, true)
            .sample(frame)
            .as_point()
            .unwrap();
        prop_assert!(x.is_finite() && y.is_finite());
    }
}

#[test]
fn a_path_span_reports_how_much_of_its_length_it_has_covered() {
    let straight = PathSpan::new(
        Point::new(0.0, 0.0),
        Point::new(100.0, 0.0),
        [Vec2::ZERO; 2],
        Curve::Linear,
        1.0,
    );
    let (point, covered) = straight.sample(0.25);
    assert!(close(point.x, 25.0) && close(point.y, 0.0));
    assert!(close(covered, 0.25));
}

#[test]
fn a_path_span_of_no_length_stays_put_and_covers_its_progress() {
    let still = PathSpan::new(
        Point::new(5.0, 5.0),
        Point::new(5.0, 5.0),
        [Vec2::ZERO; 2],
        Curve::Linear,
        1.0,
    );
    assert_eq!(still.sample(0.4), (Point::new(5.0, 5.0), 0.4));
}

/// Two keys at one point with handles that would bend a loop, timed by a
/// speed that leaves and arrives at 129 px/s (a held position between two
/// moves, as m820 keeps its title): the span holds at the point (D233).
#[rstest]
#[case(0.1)]
#[case(0.5)]
#[case(0.9)]
fn a_path_span_between_keys_at_one_point_holds_there(#[case] progress: f64) {
    let speed = Curve::Speed {
        out_speed: 129.228293,
        out_reach: 0.313402,
        in_speed: 129.228293,
        in_reach: 0.967801,
    };
    let at = Point::new(535.9, 470.4);
    let held = PathSpan::new(
        at,
        at,
        [Vec2::new(0.0, 79.37597), Vec2::new(0.0, -0.884685)],
        speed,
        5.0,
    );
    assert_eq!(held.sample(progress), (at, progress));
}

#[test]
fn a_track_holds_between_spatial_keys_at_one_point() {
    let speed = Curve::Speed {
        out_speed: 129.0,
        out_reach: 0.3,
        in_speed: 129.0,
        in_reach: 0.9,
    };
    let bent = |frame, value| KeySpec {
        path: Some([[0.0, 79.0], [0.0, -1.0]]),
        ..key(frame, value, speed)
    };
    let t = Track::new(
        ValueType::Point,
        vec![
            bent(0.0, p(10.0, 20.0)),
            bent(100.0, p(10.0, 20.0)),
            KeySpec::linear(110.0, p(10.0, 90.0)),
        ],
        25.0,
        true,
    );
    for frame in [10.0, 50.0, 90.0, 100.0] {
        assert_eq!(t.sample(frame), p(10.0, 20.0), "frame {frame}");
    }
}

/// A rate held, then cut to 0: the running total stops where the cut is,
/// and does not fall back.
#[rstest]
#[case::while_held(0.2, 20.0)]
#[case::on_the_hold(0.45, 45.0)]
#[case::at_the_cut(0.5, 50.0)]
#[case::long_after(9.0, 50.0)]
fn the_integral_of_a_rate_cut_to_zero_stops_rising(#[case] seconds: f64, #[case] total: f64) {
    let t = numbers(vec![
        key(0.0, n(100.0), Curve::Linear),
        key(4.0, n(100.0), Curve::Hold),
        key(5.0, n(0.0), Curve::Linear),
    ]);
    let integral = t.integral(10.0, Some((0.0, 100_000.0)));
    assert!(
        close(integral.at(seconds), total),
        "{} at {seconds}",
        integral.at(seconds)
    );
}

/// A value that holds is one piece from 0, `value·t`, which the rasteriser
/// reads as it reads a rate alone.
#[test]
fn the_integral_of_a_constant_is_one_piece() {
    let t = numbers(vec![key(5.0, n(40.0), Curve::Linear)]);
    assert_eq!(t.integral(10.0, None), Integral::constant(40.0));
    assert_eq!(Integral::constant(40.0).at(2.5), 100.0);
}

/// A straight span is exact, and one that starts before 0 counts from 0.
#[rstest]
#[case::from_zero(0.0, 50.0)]
#[case::from_before_zero(-10.0, 75.0)]
fn the_integral_of_a_straight_span_is_exact(#[case] from: f64, #[case] total: f64) {
    // 0 at frame `from` to 100 at frame 10, read at 1 s.
    let t = numbers(vec![
        key(from, n(0.0), Curve::Linear),
        key(10.0, n(100.0), Curve::Linear),
    ]);
    let integral = t.integral(10.0, None);
    assert!(close(integral.at(1.0), total), "{}", integral.at(1.0));
}

/// An eased span is cut into fixed parts: a symmetric ease from 0 to 100
/// over 1 s adds what the straight span does, 50, and the pieces join.
#[test]
fn the_integral_of_an_eased_span_is_close_and_continuous() {
    let t = numbers(vec![
        key(0.0, n(0.0), Curve::named("ease-in-out").unwrap()),
        key(10.0, n(100.0), Curve::Linear),
    ]);
    let integral = t.integral(10.0, None);
    assert_eq!(integral.pieces().len(), INTEGRAL_PARTS as usize + 1);
    assert!(
        (integral.at(1.0) - 50.0).abs() < 1e-3,
        "{}",
        integral.at(1.0)
    );
    for pair in integral.pieces().windows(2) {
        let u = pair[1].start - pair[0].start;
        let end = pair[0].total + u * (pair[0].rate + 0.5 * pair[0].slope * u);
        assert!(close(end, pair[1].total), "{end} then {}", pair[1].total);
        assert!(pair[1].total >= pair[0].total);
    }
}

/// An ease that overshoots below 0 is clamped to the range before it is
/// added, so the total never falls.
#[test]
fn the_integral_adds_clamped_values() {
    let t = numbers(vec![
        key(0.0, n(100.0), Curve::Bezier(0.3, 0.0, 0.3, 1.6)),
        key(10.0, n(0.0), Curve::Linear),
    ]);
    let integral = t.integral(10.0, Some((0.0, 100_000.0)));
    assert!(integral.pieces().iter().all(|p| p.rate >= 0.0));
    assert!(
        integral
            .pieces()
            .windows(2)
            .all(|w| w[1].total >= w[0].total - 1e-9)
    );
}

/// A track without jumps reads the same at a moment as at its frame.
#[rstest]
#[case::before(8.0, 10.0)]
#[case::after(12.5, 10.0)]
#[case::past_the_keys(31.0, 29.0)]
#[case::before_the_keys(-1.0, 0.5)]
fn a_moment_of_a_track_without_jumps_is_its_value_then(#[case] frame: f64, #[case] anchor: f64) {
    let t = numbers(vec![
        key(0.0, n(0.0), Curve::Bezier(0.4, 0.0, 0.2, 1.0)),
        KeySpec::linear(10.0, n(5.0)),
        KeySpec::linear(30.0, n(1.0)),
    ]);
    assert_eq!(t.sample_near(frame, anchor), t.sample(frame));
}

/// The shutter around a frame never crosses a jump: each moment keeps the
/// value on the frame's side of the jump nearest the frame, and moves
/// where the track moves.
#[rstest]
// A held span: 0 until frame 10, then 5, moving to 15 by frame 20.
#[case::held_before_the_jump(9.9, 9.8, 0.0)]
#[case::held_past_the_jump(10.1, 9.9, 0.0)]
#[case::after_the_jump_looking_back(9.8, 10.0, 5.0)]
#[case::after_the_jump_moving_on(10.4, 10.2, 5.4)]
#[case::moving_back_to_the_jump(9.9, 10.2, 5.0)]
#[case::far_past_the_jump(25.0, 5.0, 0.0)]
fn a_moment_keeps_the_frames_side_of_a_held_jump(
    #[case] frame: f64,
    #[case] anchor: f64,
    #[case] value: f64,
) {
    let t = numbers(vec![
        key(0.0, n(0.0), Curve::Hold),
        KeySpec::linear(10.0, n(5.0)),
        KeySpec::linear(20.0, n(15.0)),
    ]);
    assert!(
        close(t.sample_near(frame, anchor).as_number().unwrap(), value),
        "{frame} around {anchor}: {:?}",
        t.sample_near(frame, anchor)
    );
}

/// A move that ends in a short hold: past the hold's end a moment keeps
/// the held value, which the move reached, not the frame's.
#[test]
fn a_moment_past_a_short_hold_keeps_the_held_value() {
    let t = numbers(vec![
        KeySpec::linear(0.0, n(0.0)),
        key(10.0, n(10.0), Curve::Hold),
        KeySpec::linear(10.5, n(20.0)),
    ]);
    assert_eq!(t.sample_near(10.6, 9.9), n(10.0));
    assert_eq!(t.sample_near(10.2, 9.9), n(10.0));
    assert!(close(t.sample_near(9.8, 9.9).as_number().unwrap(), 9.8));
}

/// Steps: a moment stays on the frame's step, whichever way it lies.
#[rstest]
#[case::end_steps_ahead(Curve::Steps { count: 4, start: false }, 2.2, 1.5, 1.0)]
#[case::end_steps_behind(Curve::Steps { count: 4, start: false }, 1.9, 2.0, 2.0)]
#[case::end_steps_on_the_step(Curve::Steps { count: 4, start: false }, 1.9, 1.1, 1.0)]
#[case::start_steps_ahead(Curve::Steps { count: 4, start: true }, 2.2, 1.5, 2.0)]
#[case::start_steps_behind(Curve::Steps { count: 4, start: true }, 1.9, 2.1, 3.0)]
#[case::past_the_last_key(Curve::Steps { count: 4, start: false }, 4.2, 3.9, 3.0)]
fn a_moment_stays_on_the_frames_step(
    #[case] curve: Curve,
    #[case] frame: f64,
    #[case] anchor: f64,
    #[case] value: f64,
) {
    let t = numbers(vec![key(0.0, n(0.0), curve), KeySpec::linear(4.0, n(4.0))]);
    assert_eq!(t.sample_near(frame, anchor), n(value));
}

/// Two keys on one frame are a jump: a moment before it, around a frame
/// after it, reads the last key; one after it, around a frame before it,
/// reads the move's end at the first key.
#[test]
fn keys_on_one_frame_are_a_jump() {
    let t = numbers(vec![
        KeySpec::linear(0.0, n(0.0)),
        KeySpec::linear(5.0, n(1.0)),
        KeySpec::linear(5.0, n(9.0)),
        KeySpec::linear(10.0, n(9.0)),
    ]);
    assert_eq!(t.sample_near(4.9, 5.0), n(9.0));
    assert_eq!(t.sample_near(5.1, 4.9), n(1.0));
    assert!(close(t.sample_near(4.8, 4.9).as_number().unwrap(), 0.96));
}

/// Each component keeps its own side: a point whose x is held and whose
/// y moves keeps the frame's x past the jump and moves its y.
#[test]
fn each_component_keeps_its_own_side_of_a_jump() {
    let t = Track::new(
        ValueType::Point,
        vec![
            KeySpec {
                easing: Easing::Each(vec![Curve::Hold, Curve::Linear]),
                ..KeySpec::linear(0.0, p(0.0, 0.0))
            },
            KeySpec::linear(10.0, p(100.0, 100.0)),
        ],
        10.0,
        false,
    );
    assert_eq!(t.sample_near(10.2, 9.9), p(0.0, 100.0));
    assert_eq!(t.sample_near(9.5, 9.9), p(0.0, 95.0));
}

/// A spatial point held along its path jumps as a whole.
#[test]
fn a_held_spatial_span_jumps_as_a_whole() {
    let t = Track::new(
        ValueType::Point,
        vec![
            key(0.0, p(0.0, 0.0), Curve::Hold),
            KeySpec::linear(10.0, p(30.0, 40.0)),
        ],
        10.0,
        true,
    );
    assert_eq!(t.sample_near(10.1, 9.9), p(0.0, 0.0));
    assert_eq!(t.sample_near(9.9, 10.1), p(30.0, 40.0));
}

/// A path value read from path data.
fn path(data: &str) -> Value {
    Value::Path(data.parse().unwrap())
}

/// A linear path track at 10 fps through `keys`.
fn paths(keys: &[(f64, &str)]) -> Track {
    let keys = keys
        .iter()
        .map(|&(frame, data)| KeySpec::linear(frame, path(data)))
        .collect();
    Track::new(ValueType::Path, keys, 10.0, false)
}

/// The points of the vertices of a path value.
fn points(value: &Value) -> Vec<[f64; 2]> {
    value
        .as_path()
        .unwrap()
        .vertices()
        .map(|v| v.point)
        .collect()
}

#[test]
fn an_open_path_grows_out_of_its_end_to_a_key_with_more_vertices() {
    // The line gains a vertex of no length on its end, which then moves
    // out to the third vertex of the other key.
    let track = paths(&[(0.0, "M0,0 L100,0"), (10.0, "M0,100 L100,100 L100,200")]);
    assert_eq!(track.sample(5.0), path("M0,50 L100,50 L100,100"));
}

#[test]
fn a_closed_path_grows_out_of_its_start_to_a_key_with_more_vertices() {
    // The triangle gains a vertex on its start after its last, so the
    // square's fourth vertex moves there from the start.
    let track = paths(&[
        (0.0, "M0,0 L100,0 L100,100 Z"),
        (10.0, "M0,0 L100,0 L100,100 L0,100 Z"),
    ]);
    assert_eq!(
        points(&track.sample(5.0)),
        [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 50.0]]
    );
}

#[test]
fn every_key_draws_its_own_outline_with_the_most_vertices() {
    let track = paths(&[(0.0, "M0,0 L100,0"), (10.0, "M0,100 L100,100 L100,200")]);
    assert_eq!(track.sample(0.0), path("M0,0 L100,0 L100,0"));
    assert_eq!(track.sample(10.0), path("M0,100 L100,100 L100,200"));
}

#[test]
fn a_span_draws_with_its_first_keys_closure() {
    let track = paths(&[
        (0.0, "M0,0 L100,0 L100,100"),
        (10.0, "M0,0 L100,0 L100,100 L0,0 Z"),
    ]);
    assert!(!track.sample(9.0).as_path().unwrap().closed());
    assert!(track.sample(10.0).as_path().unwrap().closed());
}

#[test]
fn keys_apart_by_a_closing_point_on_the_start_move_vertex_by_vertex() {
    // The second key's last point lands on its start, so it reads as one
    // vertex fewer; the vertex it gains sits where the first key's last
    // point rounds off the start, and nothing sweeps across the outline.
    let track = paths(&[
        (0.0, "M10,0 C20,0 20,10 10,10 C0,10 0,0.1 10,0.1 Z"),
        (10.0, "M20,0 C40,0 40,20 20,20 C0,20 0,0 20,0 Z"),
    ]);
    let half = points(&track.sample(5.0));
    assert_eq!(half.len(), 3);
    let [x, y] = half[2];
    assert!(close(x, 15.0) && close(y, 0.05), "{x},{y}");
}

#[test]
fn keys_that_draw_one_outline_with_different_vertex_counts_are_constant() {
    // The second key is the first with a vertex of no length on its end.
    assert!(paths(&[(0.0, "M0,0 L100,0"), (10.0, "M0,0 L100,0 L100,0")]).is_constant());
    assert!(!paths(&[(0.0, "M0,0 L100,0"), (10.0, "M0,0 L100,0 L100,9")]).is_constant());
}

#[test]
#[should_panic(expected = "path keys all with vertices or none")]
fn a_path_key_without_vertices_among_keys_with_some_is_rejected() {
    paths(&[(0.0, "M0,0 L100,0 Z"), (10.0, "")]);
}

/// How a track repeats: `after` past its keys and `before` ahead of them.
fn repeat(after: &str, before: &str, count: Option<u32>) -> Option<Repeat> {
    let named = |name| nakkash_format::repeat::RepeatSpec::named(name).expect("a repeat");
    Some(Repeat {
        after: named(after),
        before: named(before),
        count,
    })
}

/// 0 to 10 straight over frames 10 to 20 at 10 fps, repeating as given.
fn ramp(after: &str, before: &str, count: Option<u32>) -> Track {
    numbers(vec![
        key(10.0, n(0.0), Curve::Linear),
        key(20.0, n(10.0), Curve::Linear),
    ])
    .repeating(repeat(after, before, count))
}

fn number_at(track: &Track, frame: f64) -> f64 {
    track.sample(frame).as_number().expect("a number")
}

#[rstest]
#[case::hold("hold", 35.0, 10.0)]
#[case::cycle("cycle", 25.0, 5.0)]
#[case::cycle_end_of_a_lap("cycle", 30.0, 10.0)]
#[case::cycle_start_of_a_lap("cycle", 31.0, 1.0)]
#[case::ping_pong_back("ping-pong", 23.0, 7.0)]
#[case::ping_pong_forth("ping-pong", 33.0, 3.0)]
#[case::continue_on("continue", 25.0, 15.0)]
#[case::continue_two_laps("continue", 45.0, 35.0)]
fn a_track_repeats_after_its_keys(#[case] name: &str, #[case] frame: f64, #[case] want: f64) {
    assert!(close(number_at(&ramp(name, "hold", None), frame), want));
}

#[rstest]
#[case::hold("hold", 5.0, 0.0)]
#[case::cycle("cycle", 5.0, 5.0)]
#[case::ping_pong("ping-pong", 7.0, 3.0)]
#[case::continue_back("continue", 5.0, -5.0)]
fn a_track_repeats_before_its_keys(#[case] name: &str, #[case] frame: f64, #[case] want: f64) {
    assert!(close(number_at(&ramp("hold", name, None), frame), want));
}

#[test]
fn a_count_holds_where_the_last_lap_ends() {
    let track = ramp("continue", "hold", Some(2));
    assert!(close(number_at(&track, 35.0), 25.0));
    assert!(close(number_at(&track, 99.0), 30.0));
}

#[test]
fn keys_that_span_no_time_do_not_repeat() {
    let track =
        numbers(vec![key(10.0, n(3.0), Curve::Linear)]).repeating(repeat("cycle", "cycle", None));
    assert!(close(number_at(&track, 50.0), 3.0));
    assert!(close(number_at(&track, 0.0), 3.0));
}

#[test]
fn points_continue_by_their_change() {
    let track = Track::new(
        ValueType::Point,
        vec![
            KeySpec::linear(0.0, p(0.0, 0.0)),
            KeySpec::linear(10.0, p(40.0, -10.0)),
        ],
        10.0,
        false,
    )
    .repeating(repeat("continue", "hold", None));
    assert_eq!(track.sample(25.0), p(100.0, -25.0));
}

#[test]
fn a_moment_does_not_cross_a_cycles_jump_back() {
    // The frame at the end of a lap; a moment a little later lies in the
    // next lap, past the jump back to 0: it keeps the lap's end.
    let track = ramp("cycle", "hold", None);
    assert!(close(
        track.sample_near(30.5, 30.0).as_number().unwrap(),
        10.0
    ));
    // Backwards from the start of a lap, it keeps the lap's start.
    assert!(close(
        track.sample_near(29.5, 30.2).as_number().unwrap(),
        0.0
    ));
    // Within one lap, it reads the lap.
    assert!(close(
        track.sample_near(25.5, 25.0).as_number().unwrap(),
        5.5
    ));
}

#[test]
fn a_moment_crosses_into_a_lap_that_joins() {
    let track = ramp("continue", "hold", None);
    assert!(close(
        track.sample_near(20.5, 19.8).as_number().unwrap(),
        10.5
    ));
    let track = ramp("ping-pong", "hold", None);
    assert!(close(
        track.sample_near(20.5, 19.8).as_number().unwrap(),
        9.5
    ));
}

#[test]
fn the_total_of_a_cycled_rate_adds_a_lap_each_lap() {
    // 0 to 10 a second over one second, from 1 s: 5 a lap.
    let integral = ramp("cycle", "hold", None).integral(10.0, None);
    for (seconds, total) in [(1.0, 0.0), (2.0, 5.0), (3.0, 10.0), (4.5, 15.0 + 1.25)] {
        assert!(
            close(integral.at(seconds), total),
            "{seconds}: {}",
            integral.at(seconds)
        );
    }
}

#[test]
fn the_total_of_a_continued_rate_grows_as_its_rate_does() {
    // The rate is 10·(t − 1) from 1 s on: the total is 5·(t − 1)².
    let integral = ramp("continue", "hold", None).integral(10.0, None);
    for seconds in [1.5, 2.0, 3.0, 4.25] {
        let want = 5.0 * (seconds - 1.0) * (seconds - 1.0);
        assert!(close(integral.at(seconds), want), "{seconds}");
    }
}

#[test]
fn the_total_of_a_rate_repeated_before_its_keys_starts_at_zero() {
    // Keys from 1 s cycled before them too: the rate is 10·frac(t) from 0.
    let integral = ramp("cycle", "cycle", None).integral(10.0, None);
    assert!(close(integral.at(0.5), 1.25));
    assert!(close(integral.at(1.0), 5.0));
    assert!(close(integral.at(2.5), 5.0 + 5.0 + 1.25));
}

#[test]
fn a_ping_pong_eased_rate_totals_the_same_each_way() {
    let track = numbers(vec![
        key(0.0, n(0.0), "in-out-cubic".parse().unwrap()),
        key(10.0, n(8.0), Curve::Linear),
    ])
    .repeating(repeat("ping-pong", "hold", None));
    let integral = track.integral(10.0, None);
    let (one, two, four) = (integral.at(1.0), integral.at(2.0), integral.at(4.0));
    assert!(close(two, 2.0 * one), "{one} {two}");
    assert!(close(four, 4.0 * one), "{one} {four}");
}

#[test]
fn a_repeated_total_is_clamped_and_held_past_its_count() {
    // `continue` would take the rate to 20 in lap one; clamped to 12.
    let integral = ramp("continue", "hold", Some(1)).integral(10.0, Some((0.0, 12.0)));
    // Lap one: 10 to 12 for 0.2 s, then 12: 2.2 + 9.6, within what its
    // straight parts make of the kink where the clamp starts.
    let lap = integral.at(3.0) - integral.at(2.0);
    assert!((lap - (2.2 + 9.6)).abs() < 2e-3, "{lap}");
    // Past the one counted lap, it holds at 20, clamped to 12.
    assert!(close(integral.at(5.0) - integral.at(4.0), 12.0));
}

#[test]
fn a_repeated_total_worked_out_up_to_a_time_is_exact_up_to_it() {
    let integral = ramp("cycle", "hold", None).integral(10.0, None);
    let until = integral.until(3.5);
    for seconds in [0.0, 1.2, 2.0, 3.5] {
        assert!(close(until.at(seconds), integral.at(seconds)));
    }
    assert!(until.pieces().windows(2).all(|w| w[0].start <= w[1].start));
    // A total that does not repeat is all there already.
    let plain = numbers(vec![
        key(0.0, n(1.0), Curve::Linear),
        key(10.0, n(2.0), Curve::Linear),
    ])
    .integral(10.0, None);
    assert_eq!(plain.until(99.0), plain);
}
