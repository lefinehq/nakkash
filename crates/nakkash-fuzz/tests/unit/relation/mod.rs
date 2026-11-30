use std::collections::HashSet;

use crate::compare::Distance;

use super::{RELATIONS, Rule, named};

/// D103's relations, in its order.
const D103: [&str; 15] = [
    "threads",
    "split",
    "rest-explicit",
    "translate",
    "precomp",
    "reorder",
    "edit-inverse",
    "vary-seed",
    "supersample",
    "remap-identity",
    "quality",
    "still-blur",
    "override-inline",
    "fix-clears",
    "roundtrip",
];

#[test]
fn every_relation_is_one_of_d103_in_its_order_and_named_once() {
    let names: Vec<&str> = RELATIONS.iter().map(|r| r.name).collect();
    let ours: Vec<&str> = D103.iter().copied().filter(|n| names.contains(n)).collect();
    assert_eq!(names, ours);
    assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
    // The plan's target: twelve of the fifteen.
    assert!(names.len() >= 12);
    for relation in &RELATIONS {
        assert!(!relation.reason.is_empty(), "{}", relation.name);
        assert_eq!(named(relation.name).map(|r| r.name), Some(relation.name));
    }
    assert!(named("vary-seed").is_none());
}

#[test]
fn a_rule_weakened_from_exact_says_why_in_its_reason() {
    for relation in RELATIONS.iter().filter(|r| r.rule != Rule::Exact) {
        let why = ["level", "rounds", "coverage", "bit"];
        assert!(
            why.iter().any(|w| relation.reason.contains(w)),
            "{}",
            relation.name
        );
    }
}

#[test]
fn rules_keep_what_is_near_enough_and_no_more() {
    let d = |largest: u8, mean: f64, past: f64| Distance {
        largest,
        mean,
        past,
        channels: 100,
    };
    assert!(Rule::Exact.keeps(&d(0, 0.0, 0.0)));
    assert!(!Rule::Exact.keeps(&d(1, 0.01, 0.01)));
    assert!(Rule::Level(2).keeps(&d(2, 1.0, 0.5)));
    assert!(!Rule::Level(2).keeps(&d(3, 0.01, 0.01)));
    let spread = Rule::Spread {
        level: 8,
        mean: 1.0,
        past: 0.01,
    };
    assert!(spread.keeps(&d(255, 0.5, 0.005)));
    assert!(!spread.keeps(&d(1, 1.5, 0.0)));
    assert!(!spread.keeps(&d(1, 0.5, 0.02)));
    assert_eq!((Rule::Exact.level(), spread.level()), (0, 8));
}
