use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// What a thread holds after `steps`, each a block taken (`true`) or given
/// back, of so many bytes, from a start.
fn after(steps: &[(bool, u64)]) -> Count {
    steps
        .iter()
        .fold(Count::START, |count, &(took, bytes)| match took {
            true => count.took(bytes),
            false => count.gave(bytes),
        })
}

#[rstest]
#[case::nothing(&[], Count { now: 0, peak: 0 })]
#[case::one_block(&[(true, 8)], Count { now: 8, peak: 8 })]
#[case::two_then_one_back(&[(true, 8), (true, 4), (false, 8)], Count { now: 4, peak: 12 })]
// A block given back that was taken before the start, or on another
// thread, takes the count to nothing, never below.
#[case::more_back_than_taken(&[(true, 4), (false, 8)], Count { now: 0, peak: 4 })]
#[case::back_then_taken(&[(false, 8), (true, 4)], Count { now: 4, peak: 4 })]
fn a_count_holds_what_was_taken_less_what_was_given_back(
    #[case] steps: &[(bool, u64)],
    #[case] count: Count,
) {
    assert_eq!(after(steps), count);
}

#[test]
fn the_count_never_wraps() {
    let full = Count::START.took(u64::MAX).took(1);
    assert_eq!(
        full,
        Count {
            now: u64::MAX,
            peak: u64::MAX
        }
    );
}

proptest! {
    /// The most held is the highest of the counts along the way, and the
    /// count is what was taken less what was given back, held at nothing
    /// from below at every step.
    #[test]
    fn the_peak_is_the_most_held_along_the_way(
        steps in prop::collection::vec((any::<bool>(), 0u64..1 << 40), 0..64),
    ) {
        let mut now = 0u64;
        let mut peak = 0u64;
        for &(took, bytes) in &steps {
            now = match took {
                true => now + bytes,
                false => now.saturating_sub(bytes),
            };
            peak = peak.max(now);
        }
        prop_assert_eq!(after(&steps), Count { now, peak });
    }
}
