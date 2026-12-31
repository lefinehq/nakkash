//! Unit tests for `src/curve.rs`.

use super::*;

/// Eased progress: `curve` over a span from 0 to 1 lasting one second.
fn sample(curve: Curve, p: f64) -> f64 {
    Ease::from_curve(curve, 1.0, 1.0).sample(0.0, 1.0, p)
}

/// A curve from the table, by name.
fn named(name: &str) -> Curve {
    Curve::named(name).unwrap()
}

#[test]
fn easings_hit_endpoints_and_known_midpoints() {
    for e in [
        Curve::Linear,
        named("ease-in"),
        named("ease-out"),
        named("ease-in-out"),
    ] {
        assert!(sample(e, 0.0).abs() < 1e-9 && (sample(e, 1.0) - 1.0).abs() < 1e-9);
    }
    assert_eq!(sample(Curve::Linear, 0.25), 0.25);
    assert!((sample(named("ease-out"), 0.5) - 0.684).abs() < 1e-3);
    assert!((sample(named("ease-in-out"), 0.5) - 0.5).abs() < 1e-6);
    assert!(
        (0..=100)
            .map(|i| sample(named("ease-in"), i as f64 / 100.0))
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[1] >= w[0])
    );
    assert_eq!(sample(named("ease-out"), -1.0), 0.0); // clamps
}

#[test]
fn clamps_above_one() {
    assert_eq!(sample(named("ease-in"), 2.0), 1.0);
}

#[test]
fn ease_in_is_slow_at_first_and_ease_out_fast() {
    assert!(sample(named("ease-in"), 0.25) < 0.25);
    assert!(sample(named("ease-out"), 0.25) > 0.25);
}

#[test]
fn named_easings_equal_their_cubic_curves() {
    for (named, cubic) in [
        (named("ease-in"), Curve::Bezier(0.42, 0.0, 1.0, 1.0)),
        (named("ease-out"), Curve::Bezier(0.0, 0.0, 0.58, 1.0)),
        (named("ease-in-out"), Curve::Bezier(0.42, 0.0, 0.58, 1.0)),
    ] {
        for p in [0.1, 0.25, 0.5, 0.9] {
            assert_eq!(sample(named, p), sample(cubic, p));
        }
    }
}

#[test]
fn a_cubic_curve_can_overshoot_and_still_ends_at_one() {
    let back = Curve::Bezier(0.3, 0.0, 0.3, 1.6);
    let peak = (1..100)
        .map(|i| sample(back, i as f64 / 100.0))
        .fold(f64::MIN, f64::max);
    assert!(peak > 1.05, "{peak}");
    assert_eq!(sample(back, 1.0), 1.0);
    assert_eq!(sample(back, 0.0), 0.0);
}

#[test]
fn hold_stays_at_zero_until_the_end() {
    assert_eq!(sample(Curve::Hold, 0.0), 0.0);
    assert_eq!(sample(Curve::Hold, 0.99), 0.0);
    assert_eq!(sample(Curve::Hold, 1.0), 1.0);
    assert_eq!(sample(Curve::Hold, 2.0), 1.0);
}

#[test]
fn every_named_bezier_equals_its_cubic_form() {
    for (name, curve) in nakkash_format::NAMED_CURVES {
        let Curve::Bezier(a, b, c, d) = *curve else {
            continue;
        };
        let cubic = format!("cubic({a},{b},{c},{d})").parse::<Curve>().unwrap();
        for p in [0.1, 0.25, 0.5, 0.9] {
            assert_eq!(sample(*curve, p), sample(cubic, p), "{name}");
        }
    }
}

#[test]
fn a_normalised_curve_becomes_handles_scaled_by_the_change() {
    assert_eq!(
        Ease::from_curve(Curve::Bezier(0.2, 0.1, 0.6, 1.0), -50.0, 2.0),
        Ease::Bezier {
            out: (0.2, -5.0),
            into: (0.4, 0.0)
        }
    );
}

#[test]
fn a_speed_becomes_handles_in_value_units() {
    let speed = Curve::Speed {
        out_speed: 300.0,
        out_reach: 0.25,
        in_speed: -40.0,
        in_reach: 0.5,
    };
    // Over 2 s: the out handle spans 0.5 s at 300/s, the in handle 1 s at -40/s.
    assert_eq!(
        Ease::from_curve(speed, 123.0, 2.0),
        Ease::Bezier {
            out: (0.25, 150.0),
            into: (0.5, -40.0)
        }
    );
}

#[test]
fn a_bezier_ease_passes_through_its_ends_and_is_smooth_between() {
    // The arriving handle rises by -10, so it sits 10 above the end: a bump.
    let ease = Ease::Bezier {
        out: (0.5, 10.0),
        into: (0.5, -10.0),
    };
    assert_eq!(ease.sample(0.0, 0.0, 0.0), 0.0);
    assert_eq!(ease.sample(0.0, 0.0, 1.0), 0.0);
    // Symmetric handles that rise and come back peak at the middle, at 3/4 of the rise.
    assert!((ease.sample(0.0, 0.0, 0.5) - 7.5).abs() < 1e-9);
}

#[test]
fn linear_and_hold_ignore_the_span_length() {
    assert_eq!(Ease::from_curve(Curve::Linear, 5.0, 9.0), Ease::Linear);
    assert_eq!(Ease::from_curve(Curve::Hold, 5.0, 9.0), Ease::Hold);
    assert_eq!(Ease::Linear.sample(10.0, 20.0, 0.25), 12.5);
    assert_eq!(Ease::Hold.sample(10.0, 20.0, 0.99), 10.0);
}

/// A family's curve by its token.
fn family(token: &str) -> Curve {
    token.parse().unwrap()
}

#[test]
fn every_family_meets_both_ends_in_every_shape() {
    for (s, _) in nakkash_format::SHAPES {
        for (f, _) in nakkash_format::FAMILIES {
            let curve = family(&format!("{s}-{f}"));
            // Circ meets its ends upright, growing as the square root of
            // the distance, so a hair from the end is a thousandth of that.
            for (p, want) in [(1e-12, 0.0), (1.0 - 1e-12, 1.0)] {
                let got = sample(curve, p);
                assert!((got - want).abs() < 1e-5, "{s}-{f} at {p}: {got}");
            }
        }
    }
}

#[test]
fn families_give_their_known_values() {
    let at = |token: &str, p: f64| sample(family(token), p);
    // Out-expo: 1 - (2^(10(1-p)) - 1)/1023.
    assert!((at("out-expo", 0.5) - (1.0 - 31.0 / 1023.0)).abs() < 1e-12);
    assert!((at("in-out-quint", 0.25) - 0.015_625).abs() < 1e-12);
    assert!((at("out-bounce", 0.5) - 0.765_625).abs() < 1e-12);
    assert!((at("in-sine", 0.5) - (1.0 - (std::f64::consts::FRAC_PI_4).cos())).abs() < 1e-12);
    assert!(at("in-back", 0.3) < 0.0, "back winds up first");
    assert!(at("out-back", 0.7) > 1.0, "and overshoots on the way out");
    assert!(at("out-elastic", 0.15) > 1.3, "elastic swings past the end");
    assert!((at("in(1.5)", 0.25) - 0.125).abs() < 1e-12);
}

#[test]
fn shapes_mirror_one_another() {
    for (f, _) in nakkash_format::FAMILIES {
        for i in 1..20 {
            let p = f64::from(i) / 20.0;
            let in_ = sample(family(&format!("in-{f}")), p);
            let out = sample(family(&format!("out-{f}")), 1.0 - p);
            assert!((in_ - (1.0 - out)).abs() < 1e-12, "{f} at {p}");
            let in_out = sample(family(&format!("in-out-{f}")), p);
            let mirrored = sample(family(&format!("in-out-{f}")), 1.0 - p);
            assert!(
                (in_out - (1.0 - mirrored)).abs() < 1e-12,
                "in-out-{f} at {p}"
            );
        }
    }
}

#[test]
fn families_that_do_not_overshoot_never_run_backwards() {
    for f in ["quad", "cubic", "quart", "quint", "sine", "circ", "expo"] {
        for s in ["in", "out", "in-out", "out-in"] {
            let values: Vec<f64> = (0..=200)
                .map(|i| sample(family(&format!("{s}-{f}")), f64::from(i) / 200.0))
                .collect();
            assert!(values.windows(2).all(|w| w[1] >= w[0]), "{s}-{f}");
            assert!(values.iter().all(|v| (0.0..=1.0).contains(v)), "{s}-{f}");
        }
    }
}

#[test]
fn steps_jump_at_the_end_or_the_start_of_each_step() {
    let end = Curve::Steps {
        count: 4,
        start: false,
    };
    let start = Curve::Steps {
        count: 4,
        start: true,
    };
    assert_eq!(sample(end, 0.2), 0.0);
    assert_eq!(sample(end, 0.25), 0.25);
    assert_eq!(sample(end, 0.99), 0.75);
    assert_eq!(sample(end, 1.0), 1.0);
    assert_eq!(sample(start, 0.01), 0.25);
    assert_eq!(sample(start, 0.75), 0.75);
    assert_eq!(sample(start, 0.76), 1.0);
}

#[test]
fn a_family_scales_with_the_change_so_equal_keys_hold() {
    let ease = Ease::from_curve(family("out-elastic"), 0.0, 1.0);
    assert!(ease.is_still());
    assert_eq!(ease.sample(5.0, 5.0, 0.4), 5.0);
}

#[test]
fn a_zero_speed_bezier_between_equal_values_holds_without_ulp_drift() {
    let ease = Ease::from_curve(
        Curve::Speed {
            out_speed: 0.0,
            out_reach: 0.333333,
            in_speed: 0.0,
            in_reach: 0.333333,
        },
        0.0,
        7.15 - 1.133333,
    );
    assert!(ease.is_still());
    // This `p` makes `cubic(v, v, v, v, t)` round up by 1 ULP without short-circuiting.
    let p = (1.1833336666666666 - 1.133333) / (7.15 - 1.133333);
    assert_eq!(ease.sample(1.133333, 1.133333, p), 1.133333);
}

/// Progress on one stretch has one value, and the value jumps between
/// stretches; an ease that moves without jumps has none.
#[rstest::rstest]
#[case::hold_before_the_end(Curve::Hold, 0.0, Some(0))]
#[case::hold_just_short_of_the_end(Curve::Hold, 0.999, Some(0))]
#[case::hold_at_the_end(Curve::Hold, 1.0, Some(1))]
#[case::steps_on_the_first(Curve::Steps { count: 4, start: false }, 0.2, Some(0))]
#[case::steps_on_a_step(Curve::Steps { count: 4, start: false }, 0.25, Some(1))]
#[case::steps_before_the_end(Curve::Steps { count: 4, start: false }, 0.99, Some(3))]
#[case::steps_at_the_end(Curve::Steps { count: 4, start: false }, 1.0, Some(4))]
#[case::start_steps_at_the_start(Curve::Steps { count: 4, start: true }, 0.0, Some(0))]
#[case::start_steps_just_after(Curve::Steps { count: 4, start: true }, 0.01, Some(1))]
#[case::start_steps_on_a_step(Curve::Steps { count: 4, start: true }, 0.75, Some(3))]
#[case::start_steps_at_the_end(Curve::Steps { count: 4, start: true }, 1.0, Some(4))]
#[case::past_the_end(Curve::Hold, 1.5, Some(1))]
#[case::linear(Curve::Linear, 0.5, None)]
#[case::a_bezier(Curve::Bezier(0.4, 0.0, 0.2, 1.0), 0.5, None)]
fn a_stretch_is_a_run_of_one_value(
    #[case] curve: Curve,
    #[case] p: f64,
    #[case] stretch: Option<u32>,
) {
    let ease = Ease::from_curve(curve, 1.0, 1.0);
    assert_eq!(ease.stretch(p), stretch);
}

/// Two progresses on one stretch sample to one value.
#[test]
fn a_stretch_holds_one_value() {
    let ease = Ease::from_curve(
        Curve::Steps {
            count: 5,
            start: true,
        },
        1.0,
        1.0,
    );
    let at = |p: f64| (ease.stretch(p), ease.sample(0.0, 1.0, p));
    for k in 1..100 {
        let (p, q) = (f64::from(k) / 100.0, f64::from(k + 1) / 100.0);
        let ((a, va), (b, vb)) = (at(p), at(q));
        assert_eq!(a == b, va == vb, "{p} and {q}");
    }
}

#[test]
fn along_path_ray_scales_overshooting_out_handle_and_preserves_speed() {
    let length = 186.0;
    let seconds = 44.0 / 30.0;
    let out_speed = 1_992.857_143;
    let out_reach = 0.14;
    let curve = Curve::Speed {
        out_speed,
        out_reach,
        in_speed: 0.0,
        in_reach: 0.66,
    };
    let ease = Ease::along_path(curve, length, seconds);
    let expected_reach = out_reach * length / (out_speed * out_reach * seconds);
    let Ease::Bezier { out, into } = ease else {
        panic!("expected bezier ease, got {ease:?}");
    };
    assert!((out.0 - expected_reach).abs() < 1e-12, "{out:?}");
    assert_eq!(out.1, length);
    assert_eq!(into, (0.66, 0.0));

    let slope = (ease.sample(0.0, length, 1e-6) - ease.sample(0.0, length, 0.0)) / (1e-6 * seconds);
    assert!(
        ((slope - out_speed) / out_speed).abs() < 1e-3,
        "slope {slope} vs {out_speed}"
    );

    let values: Vec<f64> = (0..=100)
        .map(|i| ease.sample(0.0, length, f64::from(i) / 100.0))
        .collect();
    assert!(values.windows(2).all(|w| w[1] >= w[0]));
    assert!(values.iter().all(|v| (0.0..=length).contains(v)));

    let frac = ease.sample(0.0, length, 5.0 / 44.0) / length;
    assert!((frac - 0.6432).abs() < 1e-3, "got {frac}");
}

#[test]
fn along_path_ray_scales_overshooting_in_handle_and_both_simultaneously() {
    let length = 1093.0;
    let seconds = 11.0 / 30.0;
    let in_speed = 5_634.101_507;
    let in_only = Ease::along_path(
        Curve::Speed {
            out_speed: 0.0,
            out_reach: 0.54,
            in_speed,
            in_reach: 1.0,
        },
        length,
        seconds,
    );
    let Ease::Bezier { out, into } = in_only else {
        panic!("expected bezier ease, got {in_only:?}");
    };
    assert_eq!(out, (0.54, 0.0));
    let expected_in = length / (in_speed * seconds);
    assert!((into.0 - expected_in).abs() < 1e-12, "{into:?}");
    assert_eq!(into.1, length);
    let arrive = (in_only.sample(0.0, length, 1.0) - in_only.sample(0.0, length, 1.0 - 1e-6))
        / (1e-6 * seconds);
    assert!(
        ((arrive - in_speed) / in_speed).abs() < 1e-3,
        "arrive {arrive} vs {in_speed}"
    );

    let both_len = 259.75;
    let both_sec = 40.0 / 30.0;
    let both = Ease::along_path(
        Curve::Speed {
            out_speed: 2_537.047_469,
            out_reach: 0.166_192,
            in_speed: 369.666_777,
            in_reach: 0.539_624,
        },
        both_len,
        both_sec,
    );
    let Ease::Bezier { out, into } = both else {
        panic!("expected bezier ease, got {both:?}");
    };
    assert!((out.0 - (both_len / (2_537.047_469 * both_sec))).abs() < 1e-12);
    assert_eq!(out.1, both_len);
    assert!((into.0 - (both_len / (369.666_777 * both_sec))).abs() < 1e-12);
    assert_eq!(into.1, both_len);
    let values: Vec<f64> = (0..=200)
        .map(|i| both.sample(0.0, both_len, f64::from(i) / 200.0))
        .collect();
    assert!(values.windows(2).all(|w| w[1] >= w[0]));
    assert!(values.iter().all(|v| (0.0..=both_len).contains(v)));
}

#[test]
fn along_path_handles_edge_cases_and_leaves_non_speed_curves_alone() {
    let in_bounds = Curve::Speed {
        out_speed: 100.0,
        out_reach: 0.3,
        in_speed: 50.0,
        in_reach: 0.4,
    };
    assert_eq!(
        Ease::along_path(in_bounds, 200.0, 2.0),
        Ease::from_curve(in_bounds, 200.0, 2.0)
    );

    let negative = Curve::Speed {
        out_speed: -200.0,
        out_reach: 0.35,
        in_speed: -100.0,
        in_reach: 0.45,
    };
    assert_eq!(
        Ease::along_path(negative, 100.0, 1.0),
        Ease::Bezier {
            out: (0.35, 0.0),
            into: (0.45, 0.0),
        }
    );

    let zero_len = Ease::along_path(
        Curve::Speed {
            out_speed: 500.0,
            out_reach: 0.5,
            in_speed: 0.0,
            in_reach: 0.5,
        },
        0.0,
        1.0,
    );
    assert_eq!(
        zero_len,
        Ease::Bezier {
            out: (0.0, 0.0),
            into: (0.5, 0.0),
        }
    );
    assert!(zero_len.is_still());
    assert_eq!(zero_len.sample(0.0, 0.0, 0.5), 0.0);

    let inf = Ease::along_path(
        Curve::Speed {
            out_speed: f64::INFINITY,
            out_reach: 0.5,
            in_speed: f64::NEG_INFINITY,
            in_reach: 0.5,
        },
        100.0,
        1.0,
    );
    assert_eq!(
        inf,
        Ease::Bezier {
            out: (0.0, 100.0),
            into: (0.5, 0.0),
        }
    );

    let back = Curve::Bezier(0.3, 0.0, 0.3, 1.6);
    assert_eq!(
        Ease::along_path(back, 100.0, 1.0),
        Ease::from_curve(back, 100.0, 1.0)
    );
    let peak = (1..100)
        .map(|i| Ease::along_path(back, 1.0, 1.0).sample(0.0, 1.0, f64::from(i) / 100.0))
        .fold(f64::MIN, f64::max);
    assert!(peak > 1.05, "{peak}");
}
