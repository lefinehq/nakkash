//! Unit tests for `src/graph.rs`.

use super::*;
use crate::track::KeySpec;
use nakkash_format::ValueType;

#[test]
fn always_shows_and_keeps_the_compositions_time() {
    let t = Timing::ALWAYS;
    assert!(t.shows_at(-1e9) && t.shows_at(0.0) && t.shows_at(1e9));
    assert_eq!(t.local(42.5), 42.5);
}

#[test]
fn a_span_is_half_open() {
    let t = Timing {
        span: Some((10.0, 20.0)),
        ..Timing::ALWAYS
    };
    assert_eq!(
        (
            t.shows_at(9.99),
            t.shows_at(10.0),
            t.shows_at(19.99),
            t.shows_at(20.0)
        ),
        (false, true, true, false)
    );
}

#[test]
fn local_time_starts_at_the_offset_and_runs_at_one_over_stretch() {
    let half = Timing {
        span: None,
        offset: 10.0,
        stretch: 2.0,
        remaps: false,
    };
    assert_eq!((half.local(10.0), half.local(30.0)), (0.0, 10.0));
    let back = Timing {
        stretch: -1.0,
        ..half
    };
    assert_eq!((back.local(10.0), back.local(5.0)), (0.0, 5.0));
}

#[test]
fn a_split_track_joins_its_components() {
    let x = Track::new(
        ValueType::Number,
        vec![
            KeySpec::linear(0.0, Value::Number(0.0)),
            KeySpec::linear(10.0, Value::Number(10.0)),
        ],
        10.0,
        false,
    );
    let split = PropertyTrack::Split(vec![x, Track::constant(Value::Number(7.0))]);
    assert_eq!(
        split.sample(5.0, ValueType::Point),
        Value::Point([5.0, 7.0])
    );
    assert!(!split.is_constant());
    let still = PropertyTrack::Split(vec![
        Track::constant(Value::Number(1.0)),
        Track::constant(Value::Number(2.0)),
    ]);
    assert!(still.is_constant());
    let whole = PropertyTrack::Whole(Track::constant(Value::Point([1.0, 2.0])));
    assert_eq!(
        whole.sample(3.0, ValueType::Point),
        Value::Point([1.0, 2.0])
    );
    assert!(whole.is_constant());
}

#[test]
fn content_plays_its_own_time_unless_it_remaps() {
    let own = Timing::ALWAYS;
    let remapped = Timing {
        remaps: true,
        ..own
    };
    // At its own frame 30, remapped to 0.5 s at 25 fps.
    assert_eq!(own.content(30.0, 0.5, 25.0), 30.0);
    assert_eq!(remapped.content(30.0, 0.5, 25.0), 12.5);
}

#[rstest::rstest]
// Keys of 0 and 0.12 s at 25 fps, two thirds of the way: 0.08 s, frame 2,
// which seconds times the rate make 1.9999999999999998 (case
// `relation-remap-identity-span-1118`, where a span starting at 2 did not
// show yet).
#[case::a_hair_before_a_frame(0.12 * (2.0 / 3.0), 25.0, 2.0)]
#[case::a_hair_after_a_frame(0.1 + 0.2, 10.0, 3.0)]
#[case::on_a_frame(0.08, 25.0, 2.0)]
// A time a remap means to show between frames is kept.
#[case::between_frames(0.1, 25.0, 2.5)]
#[case::a_thousandth_of_a_frame_before(1.999 / 25.0, 25.0, 1.999)]
fn a_remapped_time_on_a_frame_up_to_float_noise_is_that_frame(
    #[case] seconds: f64,
    #[case] fps: f64,
    #[case] frame: f64,
) {
    let remaps = Timing {
        remaps: true,
        ..Timing::ALWAYS
    };
    assert_eq!(remaps.content(7.0, seconds, fps), frame);
    // Its own time is kept as it is without a remap.
    assert_eq!(
        Timing::ALWAYS.content(1.0 - 1e-12, seconds, fps),
        1.0 - 1e-12
    );
}
