//! Unit tests for `src/random.rs`: the generator's stream, the lattice's
//! spread and the noise's smoothness.

use super::*;

#[test]
fn split_mix_64_gives_its_published_stream() {
    // The first outputs of SplitMix64 seeded with 1234567, as its
    // reference implementation prints them.
    let mut random = SplitMix64::new(1_234_567);
    let firsts: Vec<u64> = (0..3).map(|_| random.next()).collect();
    assert_eq!(
        firsts,
        [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423
        ]
    );
}

#[test]
fn lattice_values_are_spread_over_minus_one_to_one_and_repeat() {
    let values: Vec<f64> = (0..4000).map(|x| lattice(7, 0, x, 0)).collect();
    assert!(values.iter().all(|v| (-1.0..1.0).contains(v)));
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    assert!(mean.abs() < 0.05, "{mean}");
    // A quarter falls in each quarter of the range, within a few percent.
    for q in 0..4 {
        let lo = -1.0 + 0.5 * f64::from(q);
        let share = values
            .iter()
            .filter(|v| (lo..lo + 0.5).contains(*v))
            .count();
        assert!((900..1100).contains(&share), "quarter {q}: {share}");
    }
    assert_eq!(lattice(7, 0, 3, 4), lattice(7, 0, 3, 4));
}

#[test]
fn seed_lane_and_point_each_change_the_value() {
    let base = lattice(1, 0, 2, 3);
    assert_ne!(base, lattice(2, 0, 2, 3));
    assert_ne!(base, lattice(1, 1, 2, 3));
    assert_ne!(base, lattice(1, 0, 3, 2));
    assert_ne!(base, lattice(1, 0, -2, 3));
}

#[test]
fn noise_meets_the_lattice_at_whole_points_and_wanders_smoothly_between() {
    assert_eq!(noise(3, 0, 5.0, -2.0), lattice(3, 0, 5, -2));
    // A small step moves it a little: no jumps between lattice points.
    let mut last = noise(3, 0, 0.0, 0.25);
    for step in 1..=400 {
        let now = noise(3, 0, f64::from(step) / 100.0, 0.25);
        assert!((now - last).abs() < 0.05, "at step {step}");
        assert!((-1.0..=1.0).contains(&now));
        last = now;
    }
}
