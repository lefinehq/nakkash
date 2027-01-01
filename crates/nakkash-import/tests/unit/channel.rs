//! Unit tests for `src/channel.rs`: the streams the keys of a spline
//! become move as the spline does.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::model::Color;

const CLOCK: Clock = Clock {
    start: 10.0,
    rate: 25.0,
    end: 110.0,
    looks: 1,
};

/// A key with its handles, each a frame and a value.
fn key(frame: f64, number: f64, left: Option<[f64; 2]>, right: Option<[f64; 2]>) -> Key {
    Key {
        frame,
        number,
        value: None,
        left,
        right,
        linear: false,
        steps_in: false,
        flags: Vec::new(),
    }
}

fn channel(keys: &[Key]) -> Channel {
    Channel::of(keys, CLOCK).expect("keys").0
}

/// From `a` to `b` over frames 10 to 30, eased by `x1, y1, x2, y2`.
fn eased(a: f64, b: f64, [x1, y1, x2, y2]: [f64; 4]) -> Channel {
    let at = |x: f64, y: f64| [10.0 + 20.0 * x, a + (b - a) * y];
    channel(&[
        key(10.0, a, None, Some(at(x1, y1))),
        key(30.0, b, Some(at(x2, y2)), None),
    ])
}

fn numbers(value: &Value) -> Vec<f64> {
    value.numbers().expect("numbers")
}

fn pair(v: &[f64]) -> Value {
    Value::Vector2([v[0], v[1]])
}

/// The farthest the stream of `channels` is from them over the frames.
fn farthest(channels: &[&Channel], kind: Kind) -> f64 {
    let made = stream(channels, kind, CLOCK, &mut Budget(10_000), pair);
    (5..60)
        .flat_map(|frame| {
            let frame = f64::from(frame);
            let drawn = numbers(&made.value_at(CLOCK.seconds(frame)));
            channels
                .iter()
                .zip(drawn)
                .map(|(channel, n)| (channel.at(frame) - n).abs())
                .collect::<Vec<f64>>()
        })
        .fold(0.0, f64::max)
}

fn keys_of(stream: &Stream) -> &[Keyframe] {
    match stream {
        Stream::Animated(keys) => keys,
        Stream::Static(_) => &[],
    }
}

#[test]
fn a_channel_goes_through_its_handles() {
    let up = eased(0.0, 1.0, [0.5, 0.0, 0.5, 1.0]);
    assert_eq!(up.at(0.0), 0.0);
    assert!((up.at(20.0) - 0.5).abs() < 1e-9);
    assert!((up.at(15.0) - 0.105893).abs() < 1e-5, "{}", up.at(15.0));
    assert_eq!(up.at(99.0), 1.0);
    let down = up.scaled(-2.0, 3.0);
    assert!((down.at(20.0) - 2.0).abs() < 1e-9);
}

#[test]
fn a_stepped_key_holds_the_value_before_it() {
    let mut last = key(30.0, 1.0, None, None);
    last.steps_in = true;
    let held = channel(&[key(10.0, 0.0, None, None), last]);
    assert_eq!((held.at(29.9), held.at(30.0)), (0.0, 1.0));
    let made = stream(&[&held], Kind::Numbers, CLOCK, &mut Budget(9), |v| {
        Value::Number(v[0])
    });
    let keys = keys_of(&made);
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].out_interpolation, Interpolation::Hold);
}

#[test]
fn keys_that_stay_at_one_value_are_no_keys() {
    let level = channel(&[key(10.0, 2.0, None, None), key(30.0, 2.0, None, None)]);
    assert_eq!(level.still(), Some(2.0));
    assert_eq!(Channel::of(&[], CLOCK), None);
}

#[test]
fn a_flag_it_does_not_follow_is_given_back() {
    let mut first = key(10.0, 0.0, None, None);
    first.flags = vec!["Loop".into(), "PingPong".into()];
    let keys = [first, key(30.0, 1.0, None, None)];
    let (_, passed) = Channel::of(&keys, CLOCK).expect("keys");
    assert_eq!(passed, ["PingPong"]);
}

#[rstest]
#[case::over("Loop", 45.0, 0.75)]
#[case::three_times("Loop", 65.0, 0.75)]
#[case::on_and_on("LoopRel", 45.0, 1.75)]
fn a_loop_repeats_to_the_end(#[case] flag: &str, #[case] frame: f64, #[case] expected: f64) {
    let mut last = key(30.0, 1.0, None, None);
    last.flags = vec!["Loop".into(), flag.into()];
    let looped = channel(&[key(10.0, 0.0, None, None), last]);
    assert!(
        (looped.at(frame) - expected).abs() < 1e-3,
        "{}",
        looped.at(frame)
    );
}

#[test]
fn a_loop_before_the_first_key_repeats_from_the_start() {
    let mut last = key(60.0, 1.0, None, None);
    last.flags = vec!["PreLoop".into()];
    let looped = channel(&[key(40.0, 0.0, None, None), last]);
    assert!((looped.at(25.0) - 0.25).abs() < 1e-3, "{}", looped.at(25.0));
    assert_eq!(looped.at(90.0), 1.0);
}

/// An uneven ease with an overshoot, and a level one.
const UNEVEN: [f64; 4] = [0.2, -0.4, 0.6, 1.3];
const LEVEL_OUT: [f64; 4] = [0.6, 0.0, 0.3, 1.0];

#[rstest]
#[case::numbers(Kind::Numbers, UNEVEN, LEVEL_OUT, true)]
#[case::one_ease_along_a_line(Kind::Along, UNEVEN, UNEVEN, true)]
#[case::two_eases_bend_the_line(Kind::Along, UNEVEN, LEVEL_OUT, false)]
#[case::level(Kind::Straight, LEVEL_OUT, LEVEL_OUT, true)]
#[case::even(Kind::Straight, EVEN, EVEN, true)]
#[case::uneven(Kind::Straight, UNEVEN, UNEVEN, false)]
#[case::bent(Kind::Bent, EVEN, EVEN, false)]
fn keys_carry_over_where_the_ease_can_be_stated(
    #[case] kind: Kind,
    #[case] x: [f64; 4],
    #[case] y: [f64; 4],
    #[case] carried: bool,
) {
    let (x, y) = (eased(-10.0, 50.0, x), eased(8.0, 4.0, y));
    let made = stream(&[&x, &y], kind, CLOCK, &mut Budget(1000), pair);
    assert_eq!(keys_of(&made).len() == 2, carried);
    if matches!(kind, Kind::Numbers | Kind::Along) || !carried {
        assert!(farthest(&[&x, &y], kind) < 1e-3);
    }
}

#[test]
fn a_point_goes_along_its_line_at_the_speed_of_both_sides() {
    let (x, y) = (eased(0.0, 30.0, UNEVEN), eased(0.0, 40.0, UNEVEN));
    let made = stream(&[&x, &y], Kind::Along, CLOCK, &mut Budget(0), pair);
    let ease = keys_of(&made)[0].out_ease[0];
    // 50 px in 0.8 s, -0.4 of the way over a fifth of the time.
    assert!((ease.speed + 0.4 / 0.2 * 50.0 / 0.8).abs() < 1e-9);
    assert!((ease.influence - 0.2).abs() < 1e-9);
}

#[test]
fn a_point_states_the_way_where_it_passes_an_end_of_its_line() {
    let across = |ease: [f64; 4]| {
        let (x, y) = (eased(0.0, 30.0, ease), eased(0.0, 40.0, ease));
        let made = stream(&[&x, &y], Kind::Along, CLOCK, &mut Budget(0), pair);
        keys_of(&made)[0].progress.clone()
    };
    let passes = across(UNEVEN);
    assert_eq!(passes.len(), 1);
    for (got, stated) in passes[0].iter().zip(UNEVEN) {
        assert!((got - stated).abs() < 1e-9, "{passes:?}");
    }
    assert_eq!(across(LEVEL_OUT), Vec::<[f64; 4]>::new());
}

#[test]
fn a_side_that_stays_leaves_the_ease_to_the_other() {
    let (x, y) = (Channel::Still(3.0), eased(0.0, 40.0, LEVEL_OUT));
    let made = stream(&[&x, &y], Kind::Straight, CLOCK, &mut Budget(0), pair);
    let keys = keys_of(&made);
    assert_eq!(keys.len(), 2);
    assert!((keys[0].out_ease[0].influence - 0.6).abs() < 1e-9);
    assert!((keys[1].in_ease[0].influence - 0.7).abs() < 1e-9);
}

#[test]
fn a_colour_keyed_evenly_keeps_its_keys() {
    let red = eased(0.0, 1.0, EVEN);
    let still = Channel::Still(0.5);
    let made = stream(
        &[&red, &still, &still],
        Kind::Straight,
        CLOCK,
        &mut Budget(0),
        |v| {
            Value::Color(Color {
                r: v[0],
                g: v[1],
                b: v[2],
                a: 1.0,
            })
        },
    );
    assert_eq!(keys_of(&made).len(), 2);
    assert_eq!(keys_of(&made)[0].out_interpolation, Interpolation::Linear);
}

#[test]
fn frames_stay_within_the_budget() {
    let mut budget = Budget(4);
    assert_eq!(frames(0.0, 8.0, &mut budget), [0.0, 2.0, 4.0, 6.0, 8.0]);
    assert_eq!(budget, Budget(0));
    assert_eq!(frames(0.0, 8.0, &mut budget), [0.0, 8.0]);
}

proptest! {
    /// However a spline is keyed, its stream is where it is at every frame.
    #[test]
    fn a_stream_moves_as_its_spline(
        steps in proptest::collection::vec(
            (1u8..15, -100.0f64..100.0, 0.01f64..1.0, -50.0f64..50.0, any::<[bool; 2]>()),
            2..6,
        ),
    ) {
        let mut frame = 10.0;
        let mut keys: Vec<Key> = Vec::new();
        for (step, value, reach, rise, [linear, steps_in]) in steps {
            let before = f64::from(step);
            let left = Some([frame - before * reach, value - rise]);
            if let Some(last) = keys.last_mut() {
                let at = last.number + rise;
                last.right = Some([last.frame + before * reach, at]);
            }
            keys.push(Key { linear, steps_in, ..key(frame, value, left, None) });
            frame += f64::from(step);
        }
        // A frame's own length sets the next key's handle.
        for i in 1..keys.len() {
            let length = keys[i].frame - keys[i - 1].frame;
            let (from, to) = (keys[i - 1].frame, keys[i].frame);
            let right = keys[i - 1].right.map(|[_, v]| [from + length * 0.4, v]);
            let left = keys[i].left.map(|[_, v]| [to - length * 0.7, v]);
            keys[i - 1].right = right;
            keys[i].left = left;
        }
        let one = channel(&keys);
        let made = stream(&[&one], Kind::Numbers, CLOCK, &mut Budget(1000), |v| {
            Value::Number(v[0])
        });
        for frame in 5..120 {
            let frame = f64::from(frame);
            let drawn = numbers(&made.value_at(CLOCK.seconds(frame)))[0];
            prop_assert!((drawn - one.at(frame)).abs() < 1e-3, "frame {frame}: {drawn} {}", one.at(frame));
        }
    }
}

#[test]
fn a_sampled_channel_takes_as_few_keys_as_come_close() {
    let still = Channel::sampled(5.0, &[2.0; 30], 1e-5);
    assert_eq!(still, (Channel::Still(2.0), 0.0));
    let curve: Vec<f64> = (0..60).map(|i| (f64::from(i) / 20.0).sin()).collect();
    let (channel, error) = Channel::sampled(5.0, &curve, 1e-4);
    assert!(error <= 1e-4, "{error}");
    assert!(channel.keys().count() < 12, "{}", channel.keys().count());
    for (i, value) in curve.iter().enumerate() {
        let got = channel.at(5.0 + i as f64);
        assert!((got - value).abs() <= 1.01e-4, "{i}: {got} for {value}");
    }
    // A long one is fitted a stretch at a time, without a seam.
    let long: Vec<f64> = (0..4500).map(|i| (f64::from(i) / 200.0).sin()).collect();
    let (channel, error) = Channel::sampled(0.0, &long, 1e-4);
    assert!(error <= 3e-4, "{error}");
    assert!(channel.keys().count() < 100, "{}", channel.keys().count());
    for (i, value) in long.iter().enumerate() {
        assert!((channel.at(i as f64) - value).abs() <= error + 1e-9, "{i}");
    }
    // What is far away may be as much further off.
    let (_, error) = Channel::sampled(
        0.0,
        &curve.iter().map(|v| v * 1000.0).collect::<Vec<_>>(),
        1e-4,
    );
    assert!(error <= 0.2);
}

/// How close is said in the values' own unit, however far they go.
#[rstest]
#[case::a_short_way(80.0)]
#[case::a_long_way(4000.0)]
fn what_is_computed_at_each_frame_is_kept_as_close_as_asked(#[case] far: f64) {
    let clock = Clock {
        start: 0.0,
        rate: 24.0,
        end: 60.0,
        looks: 1,
    };
    let value = |frame: f64| far * libm::sin(frame / 9.0) * (frame / 60.0);
    let made = Channel::each_frame(clock, 0.01, value);
    for frame in 0..=60 {
        let frame = f64::from(frame);
        assert!((made.at(frame) - value(frame)).abs() <= 0.03, "{frame}");
    }
}

#[test]
fn a_key_marked_straight_leaves_by_bent_handles() {
    let straight = |right: [f64; 2]| Key {
        linear: true,
        ..key(10.0, 0.0, None, Some(right))
    };
    let to = key(40.0, 3.0, Some([30.0, 2.0]), None);
    let line = channel(&[straight([20.0, 1.0]), to.clone()]);
    assert!((line.at(17.5) - 0.75).abs() < 1e-9);
    // Flat at both ends.
    let to = key(40.0, 3.0, Some([30.0, 3.0]), None);
    let bent = channel(&[straight([20.0, 0.0]), to]);
    assert!((bent.at(17.5) - 0.468_75).abs() < 1e-6);
}

#[test]
fn a_handle_past_the_other_key_is_followed_as_it_is() {
    // As a title of the original states it, which is 0.7535 of its way at 4.
    let made = channel(&[
        key(0.0, 0.0, None, Some([5.0, 1.0 / 3.0])),
        key(15.0, 1.0, Some([-1.8, 1.0]), None),
    ]);
    assert!((made.at(4.0) - 0.7535).abs() < 1e-3, "{}", made.at(4.0));
    assert!(made.keys().count() > 10);
}

#[test]
fn what_moves_fast_is_no_straight_line_between_two_looks() {
    let clock = Clock {
        start: 0.0,
        rate: 24.0,
        end: 30.0,
        looks: 4,
    };
    // As a text of the original comes to its place.
    let value = |frame: f64| 1920.0 * (1.0 - (frame * 5.0 / 29.0).min(1.0)).powi(5);
    let made = Channel::each_frame(clock, 0.01, value);
    for frame in [1.137, 3.137, 4.863] {
        let off = (made.at(frame) - value(frame)).abs();
        assert!(off < 0.4, "{off} at {frame}");
    }
}
