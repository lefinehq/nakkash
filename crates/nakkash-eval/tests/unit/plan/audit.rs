//! Unit tests for `src/plan/audit.rs`: the audit takes 1 % of the
//! unaffected frames and at least 3, all of them when there are fewer, and
//! its seed reproduces its pick.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// `n` frames of one sample.
fn frames(n: usize) -> Vec<FrameRef> {
    (0..n)
        .map(|index| FrameRef {
            sample: "m001".to_owned(),
            index,
        })
        .collect()
}

#[rstest]
#[case::none(0, 0)]
#[case::fewer_than_the_least(2, 2)]
#[case::the_least(3, 3)]
#[case::just_under_three_hundred(299, 3)]
#[case::three_hundred(300, 3)]
#[case::a_thousand(1000, 10)]
fn the_audit_takes_one_percent_and_at_least_three(#[case] n: usize, #[case] taken: usize) {
    assert_eq!(count(n, RATE, MIN), taken);
    let picked = pick(&frames(n), RATE, MIN, 7);
    assert_eq!(picked.len(), taken);
    assert!(picked.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn the_audit_seed_is_logged_and_reproduces_the_pick() {
    let all = frames(1000);
    let logged = seed();
    assert_eq!(pick(&all, RATE, MIN, logged), pick(&all, RATE, MIN, logged));
    // Seeds from the system differ, and so, almost always, do their picks.
    let seeds: Vec<u64> = (0..8).map(|_| seed()).collect();
    let picks: std::collections::BTreeSet<Vec<FrameRef>> =
        seeds.iter().map(|&s| pick(&all, RATE, MIN, s)).collect();
    assert!(picks.len() > 1, "eight seeds gave one pick");
    // The pick depends on the seed alone, not on the order it was given.
    let mut reversed = all.clone();
    reversed.reverse();
    assert_eq!(pick(&reversed, RATE, MIN, 11), pick(&all, RATE, MIN, 11));
}

proptest! {
    /// Any pick is that many distinct frames of those given.
    #[test]
    fn a_pick_is_its_count_of_the_frames_given(n in 0usize..400, rate in 0.0f64..=1.0, min in 0usize..8, seed in any::<u64>()) {
        let all = frames(n);
        let picked = pick(&all, rate, min, seed);
        prop_assert_eq!(picked.len(), count(n, rate, min));
        prop_assert!(picked.windows(2).all(|pair| pair[0] < pair[1]));
        prop_assert!(picked.iter().all(|f| all.contains(f)));
    }
}
