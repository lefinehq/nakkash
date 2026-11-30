use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::{Outcome, ddmin, split};

/// A test that holds when every element of `needed` is in the subset, and
/// records every subset it was asked about.
fn needs(needed: &[u32]) -> impl FnMut(&[u32]) -> Outcome + '_ {
    move |subset: &[u32]| match needed.iter().all(|n| subset.contains(n)) {
        true => Outcome::Holds,
        false => Outcome::Fails,
    }
}

#[rstest]
#[case::one(&[7], &[7])]
#[case::two_apart(&[2, 9], &[2, 9])]
#[case::three(&[0, 5, 11], &[0, 5, 11])]
#[case::none(&[], &[])]
fn finds_exactly_the_elements_a_test_needs(#[case] needed: &[u32], #[case] expected: &[u32]) {
    let items: Vec<u32> = (0..12).collect();
    let mut test = needs(needed);
    assert_eq!(ddmin(&items, &mut test), expected);
}

#[test]
fn an_empty_list_is_not_tested() {
    let mut calls = 0;
    let found = ddmin(&[] as &[u32], &mut |_| {
        calls += 1;
        Outcome::Holds
    });
    assert_eq!((found, calls), (Vec::<u32>::new(), 0));
}

#[test]
fn the_empty_subset_is_tried_first() {
    let mut asked = Vec::new();
    let found = ddmin(&[1, 2, 3, 4], &mut |subset: &[u32]| {
        asked.push(subset.to_vec());
        Outcome::Holds
    });
    assert_eq!((found, asked), (vec![], vec![vec![]]));
}

#[test]
fn the_whole_list_is_never_tested() {
    let items: Vec<u32> = (0..9).collect();
    let mut whole = 0;
    ddmin(&items, &mut |subset: &[u32]| {
        whole += usize::from(subset.len() == 9);
        match subset.contains(&4) {
            true => Outcome::Holds,
            false => Outcome::Fails,
        }
    });
    assert_eq!(whole, 0);
}

#[test]
fn unresolved_counts_as_a_failure() {
    // Every subset holding 3 but not 8 is unresolved: only [3, 8] stays.
    let items: Vec<u32> = (0..10).collect();
    let found = ddmin(
        &items,
        &mut |subset: &[u32]| match (subset.contains(&3), subset.contains(&8)) {
            (true, true) => Outcome::Holds,
            (true, false) => Outcome::Unresolved,
            _ => Outcome::Fails,
        },
    );
    assert_eq!(found, vec![3, 8]);
}

#[test]
fn keeps_the_order_of_the_list() {
    let items = ["d", "a", "c", "b"];
    let found = ddmin(&items, &mut |subset: &[&str]| match subset.contains(&"c")
        && subset.contains(&"d")
    {
        true => Outcome::Holds,
        false => Outcome::Fails,
    });
    assert_eq!(found, vec!["d", "c"]);
}

#[test]
fn a_test_of_pairs_reaches_a_one_minimal_subset() {
    // Holds when the subset has two neighbours of the same parity: any
    // pair of them is 1-minimal, and ddmin must stop at one.
    let items: Vec<u32> = (0..16).collect();
    let mut test =
        |subset: &[u32]| match subset.iter().any(|a| subset.iter().any(|b| b == &(a + 2))) {
            true => Outcome::Holds,
            false => Outcome::Fails,
        };
    let found = ddmin(&items, &mut test);
    assert_eq!(found.len(), 2);
    assert_eq!(test(&found), Outcome::Holds);
}

#[rstest]
#[case(10, 2, vec![0..5, 5..10])]
#[case(10, 3, vec![0..4, 4..7, 7..10])]
#[case(3, 5, vec![0..1, 1..2, 2..3])]
#[case(1, 2, vec![0..1])]
#[case(0, 2, vec![])]
fn splits_into_near_equal_chunks(
    #[case] len: usize,
    #[case] n: usize,
    #[case] expected: Vec<std::ops::Range<usize>>,
) {
    assert_eq!(split(len, n), expected);
}

proptest! {
    /// Whatever a monotone test needs, ddmin finds exactly that set, and
    /// the result is 1-minimal.
    #[test]
    fn finds_any_needed_set(needed in proptest::collection::btree_set(0u32..40, 0..6)) {
        let items: Vec<u32> = (0..40).collect();
        let needed: Vec<u32> = needed.into_iter().collect();
        let mut test = needs(&needed);
        let found = ddmin(&items, &mut test);
        prop_assert_eq!(&found, &needed);
        for i in 0..found.len() {
            let mut less = found.clone();
            less.remove(i);
            prop_assert_eq!(test(&less), Outcome::Fails);
        }
    }

    /// The result of any test is 1-minimal and holds.
    #[test]
    fn any_result_is_one_minimal(modulus in 2u64..12) {
        // A test that holds on the non-empty subsets whose sum leaves the
        // whole list's remainder: not monotone, so only 1-minimality holds.
        let items: Vec<u64> = (1..24).collect();
        let target = items.iter().sum::<u64>() % modulus;
        let mut test = |subset: &[u64]| match subset.iter().sum::<u64>() % modulus == target && !subset.is_empty() {
            true => Outcome::Holds,
            false => Outcome::Fails,
        };
        let found = ddmin(&items, &mut test);
        prop_assert_eq!(test(&found), Outcome::Holds);
        let distinct: BTreeSet<u64> = found.iter().copied().collect();
        prop_assert_eq!(distinct.len(), found.len());
        for i in 0..found.len() {
            let mut less = found.clone();
            less.remove(i);
            prop_assert_ne!(test(&less), Outcome::Holds);
        }
    }
}
