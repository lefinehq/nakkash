use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::json;

use super::{Candidate, Predicate, Signature, Spec, Verdict, Witness};

#[rstest]
#[case::crash(Spec::Crash, json!("crash"))]
#[case::finding(
    Spec::Finding { rule: "offscreen".into(), layer: Some("title".into()), witness: None },
    json!({"finding": {"rule": "offscreen", "layer": "title"}})
)]
#[case::finding_any_layer(
    Spec::Finding { rule: "overlap".into(), layer: None, witness: None },
    json!({"finding": {"rule": "overlap"}})
)]
#[case::finding_unseen(
    Spec::Finding { rule: "contrast".into(), layer: Some("w".into()), witness: Some(Witness::Unseen) },
    json!({"finding": {"rule": "contrast", "layer": "w", "witness": "unseen"}})
)]
#[case::finding_apart(
    Spec::Finding { rule: "overlap".into(), layer: Some("b".into()), witness: Some(Witness::Apart { other: "a".into() }) },
    json!({"finding": {"rule": "overlap", "layer": "b", "witness": {"apart": {"other": "a"}}}})
)]
#[case::relation(Spec::Relation { name: "threads".into() }, json!({"relation": {"name": "threads"}}))]
#[case::threads(Spec::Threads { counts: vec![1, 2, 14] }, json!({"threads": {"counts": [1, 2, 14]}}))]
#[case::region(
    Spec::Region { frame: "f.png".into(), rect: [1, 2, 3, 4], max: 2 },
    json!({"region": {"frame": "f.png", "rect": [1, 2, 3, 4], "max": 2}})
)]
#[case::limit(
    Spec::Limit { limit: crate::exec::Limit::Memory, budget_mib: Some(512) },
    json!({"limit": {"limit": "memory", "budget-mib": 512}})
)]
#[case::limit_without_a_budget(
    Spec::Limit { limit: crate::exec::Limit::Time, budget_mib: None },
    json!({"limit": {"limit": "time"}})
)]
fn specs_write_and_read_back(#[case] spec: Spec, #[case] written: serde_json::Value) {
    assert_eq!(serde_json::to_value(&spec).unwrap(), written);
    assert_eq!(serde_json::from_value::<Spec>(written).unwrap(), spec);
}

#[test]
fn an_unknown_field_is_refused() {
    let read = serde_json::from_value::<Spec>(json!({"finding": {"rule": "x", "frames": 3}}));
    assert!(read.is_err());
}

#[test]
fn a_closure_is_a_predicate() {
    let scene = json!({"layers": []});
    let mut seen = Vec::new();
    let mut predicate = |c: Candidate<'_>| {
        seen.push(c.frames.to_vec());
        Verdict::Holds(Signature("x".into()))
    };
    let verdict = predicate.test(Candidate {
        scene: &scene,
        frames: &[3, 4],
    });
    assert_eq!(verdict, Verdict::Holds(Signature("x".into())));
    assert_eq!(seen, vec![vec![3, 4]]);
}
