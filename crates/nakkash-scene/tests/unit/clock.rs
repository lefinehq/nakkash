//! Unit tests for `src/clock.rs`.

use rstest::rstest;

use super::*;

/// A frame is held at the last step at or before it; a step on a whole
/// frame is that frame exactly.
#[rstest]
#[case::on_twos_on_a_step(2.0, 24.0, 12.0, 2.0)]
#[case::on_twos_between_steps(3.0, 24.0, 12.0, 2.0)]
#[case::on_threes(5.0, 24.0, 8.0, 3.0)]
#[case::before_the_first_step(1.0, 25.0, 15.0, 0.0)]
#[case::a_step_between_frames(2.0, 25.0, 15.0, 25.0 / 15.0)]
#[case::steps_of_a_tenth_of_a_second(10.0, 30.0, 10.0, 9.0)]
#[case::a_rate_above_the_frames(1.0, 25.0, 30.0, 25.0 / 30.0)]
#[case::before_its_start(-1.0, 24.0, 12.0, -2.0)]
fn a_frame_is_held_at_its_step(
    #[case] frame: f64,
    #[case] fps: f64,
    #[case] rate: f64,
    #[case] held: f64,
) {
    assert_eq!(step(frame, fps, rate), held);
}

/// A frame a rate's rounding puts a hair below its step is on it: 29.97
/// frames a second held at 29.97 steps a second change nothing.
#[test]
fn a_step_at_the_frame_rate_holds_every_frame() {
    let fps = 30_000.0 / 1001.0;
    for frame in 0..300 {
        assert_eq!(step(f64::from(frame), fps, fps), f64::from(frame));
    }
}
