use pretty_assertions::assert_eq;
use proptest::prelude::*;

use super::Rng;

#[test]
fn one_seed_one_stream() {
    let draw = |seed| {
        let mut rng = Rng::new(seed);
        (0..4).map(|_| rng.next_u64()).collect::<Vec<_>>()
    };
    assert_eq!(draw(7), draw(7));
    assert_ne!(draw(7), draw(8));
    // SplitMix64's first output for seed 0.
    assert_eq!(Rng::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
}

#[test]
fn picks_none_of_nothing() {
    assert_eq!(Rng::new(1).pick::<u8>(&[]), None);
    assert_eq!(Rng::new(1).pick(&[5]), Some(&5));
}

proptest! {
    #[test]
    fn draws_stay_in_their_ranges(seed in any::<u64>(), lo in -1000i64..1000, span in 0i64..1000) {
        let mut rng = Rng::new(seed);
        let n = rng.int(lo, lo + span);
        prop_assert!((lo..=lo + span).contains(&n));
        let u = rng.unit();
        prop_assert!((0.0..1.0).contains(&u));
        prop_assert!(rng.below(7) < 7);
    }
}
