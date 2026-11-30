//! Unit tests for `src/campaign/features.rs`: functions that ran are
//! features alone and under their condition, a feature is novel once, and
//! rarity falls as cases reach a feature.

use super::*;

/// A function's counters: `ran` decides whether one is non-zero.
fn counted(name: &str, ran: bool) -> Counted {
    Counted {
        name: name.to_owned(),
        hash: 1,
        counters: vec![0, u64::from(ran)],
    }
}

#[test]
fn a_function_that_ran_is_a_feature_alone_and_under_its_condition() {
    let mut features = Features::default();
    let reached = features.of(&[counted("a", true), counted("b", false)], 2);
    assert_eq!(
        reached,
        [
            Feature {
                function: 0,
                slot: 0
            },
            Feature {
                function: 0,
                slot: 3
            },
        ]
    );
    // The same function under another condition keeps its id.
    let again = features.of(&[counted("a", true)], 0);
    assert_eq!(
        again[1],
        Feature {
            function: 0,
            slot: 1
        }
    );
}

#[test]
fn a_feature_is_novel_the_first_time_a_case_reaches_it() {
    let mut features = Features::default();
    let first = features.of(&[counted("a", true), counted("b", true)], 0);
    assert_eq!(features.add(&first).len(), 4);
    assert_eq!((features.functions(), features.reached()), (2, 4));
    // The same functions again: nothing new.
    assert!(features.add(&first).is_empty());
    // One of them under another condition: only that pair is new.
    let other = features.of(&[counted("a", true)], 1);
    assert_eq!(
        features.add(&other),
        [Feature {
            function: 0,
            slot: 2
        }]
    );
    assert_eq!((features.functions(), features.reached()), (2, 5));
}

#[test]
fn rarity_falls_as_more_cases_reach_a_feature() {
    let mut features = Features::default();
    let reached = features.of(&[counted("a", true)], 0);
    features.add(&reached);
    assert!((features.rarity(&reached) - 2.0).abs() < 1e-12);
    features.add(&reached);
    assert!((features.rarity(&reached) - 1.0).abs() < 1e-12);
    // What no case reached, or no feature at all, weighs nothing.
    assert_eq!(features.rarity(&[]), 0.0);
    assert_eq!(
        features.rarity(&[Feature {
            function: 7,
            slot: 0
        }]),
        0.0
    );
}

#[test]
fn an_unknown_condition_counts_as_the_last() {
    let mut features = Features::default();
    let reached = features.of(&[counted("a", true)], 99);
    assert_eq!(reached[1].slot as usize, CONDITIONS.len());
}
