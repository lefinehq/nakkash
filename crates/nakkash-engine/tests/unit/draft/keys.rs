//! Motion fitted with keys passes its samples, in few keys.

use nakkash_scene::Ease;
use rstest::rstest;

use super::*;

fn channel(values: Vec<f64>, tolerance: f64) -> Channel {
    Channel { values, tolerance }
}

/// The value the keys give at `frame`, as a player of the draft reads them.
fn played(keys: &[Key], channel: usize, frame: usize) -> f64 {
    let after = keys.partition_point(|k| k.frame <= frame);
    if after == keys.len() {
        return keys[after - 1].points[channel].value;
    }
    let (a, b) = (&keys[after - 1], &keys[after]);
    let length = (b.frame - a.frame) as f64;
    let (from, to) = (a.points[channel], b.points[channel]);
    let p = (frame - a.frame) as f64 / length;
    if from.out.is_straight() && to.into.is_straight() {
        return from.value + (to.value - from.value) * p;
    }
    Ease::Bezier {
        out: (from.out.frames / length, from.out.value),
        into: (-to.into.frames / length, -to.into.value),
    }
    .sample(from.value, to.value, p)
}

fn worst(keys: &[Key], channels: &[Channel]) -> f64 {
    (0..channels.len())
        .flat_map(|c| (0..channels[c].values.len()).map(move |f| (c, f)))
        .map(|(c, f)| (played(keys, c, f) - channels[c].values[f]).abs() / channels[c].tolerance)
        .fold(0.0, f64::max)
}

#[test]
fn a_channel_that_rests_needs_no_key() {
    assert_eq!(fit(&[channel(vec![4.0; 30], 0.1)], &[10]), []);
    assert_eq!(fit(&[channel(vec![4.0], 0.1)], &[]), []);
    assert_eq!(fit(&[], &[]), []);
}

#[test]
fn a_straight_move_between_rests_keeps_the_scene_s_keys() {
    let values = (0..60).map(|f| f64::from(f.clamp(10, 40)) * 2.0).collect();
    let channels = [channel(values, 0.01)];
    let keys = fit(&channels, &[10, 25, 40]);
    // The hint at 25 changes nothing, so no key is left there.
    let frames: Vec<usize> = keys.iter().map(|k| k.frame).collect();
    assert_eq!(frames, [0, 10, 40, 59]);
    assert!(worst(&keys, &channels) <= 1.0);
}

#[rstest]
#[case::ease_out(Ease::Bezier { out: (0.0, 0.0), into: (0.42, 0.0) })]
#[case::ease_in_out(Ease::Bezier { out: (0.42, 0.0), into: (0.42, 0.0) })]
#[case::overshoot(Ease::Bezier { out: (0.3, 160.0), into: (0.4, -30.0) })]
#[case::expo(Ease::Bezier { out: (0.16, 100.0), into: (0.7, 0.0) })]
fn one_bezier_span_is_found_again_as_one_span(#[case] ease: Ease) {
    let values = (0..=30)
        .map(|f| ease.sample(0.0, 100.0, f64::from(f) / 30.0))
        .collect();
    let channels = [channel(values, 0.05)];
    let keys = fit(&channels, &[]);
    assert_eq!(keys.len(), 2, "{keys:?}");
    assert!(worst(&keys, &channels) <= 1.0);
}

#[test]
fn a_jump_takes_one_frame() {
    let values = (0..20).map(|f| if f < 8 { 0.0 } else { 1.0 }).collect();
    let keys = fit(&[channel(values, 0.001)], &[8]);
    let frames: Vec<usize> = keys.iter().map(|k| k.frame).collect();
    assert_eq!(frames, [0, 7, 8, 19]);
}

#[test]
fn channels_share_their_keys_and_a_bounce_passes_its_samples() {
    let x: Vec<f64> = (0..90).map(|f| f64::from(f) * 3.0).collect();
    let y: Vec<f64> = (0..90)
        .map(|f| (f64::from(f) * 0.35).sin().abs() * 200.0 * (-0.03 * f64::from(f)).exp())
        .collect();
    let channels = [channel(x, 0.25), channel(y, 0.25)];
    let keys = fit(&channels, &[]);
    assert!(keys.iter().all(|k| k.points.len() == 2));
    assert!(worst(&keys, &channels) <= 1.0 + 1e-6);
    assert!(keys.len() < 40, "{} keys", keys.len());
}
