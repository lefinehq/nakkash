//! Unit tests for `src/validate/rig.rs`: bones and the rules of their `ik`
//! across a layer list ([D127]).
//!
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md

use rstest::rstest;

use crate::shorthand::{Bend, Bone, Ik, Limit};
use crate::{Content, Kind, parse_document};

/// A scene whose layers are `layers`.
fn scene(layers: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s","layers":[{layers}]}}"#)
}

/// An arm: a shoulder bone, an elbow bone on its tip, and a goal; `lower`
/// is spliced into the elbow bone and `goal` into the goal layer.
fn arm(lower: &str, goal: &str) -> String {
    scene(&format!(
        r#"{{"id":"upper","bone":"100","at":"200 200"}},
           {{"id":"lower","bone":"80","parent":"upper","at":"100 0"{lower}}},
           {{"id":"goal","pivot":true,"at":"300 260"{goal}}}"#
    ))
}

#[test]
fn a_bone_and_its_ik_are_read() {
    let doc = parse_document(&arm(r#","ik":"goal ccw stretch""#, "")).unwrap();
    let layers = &doc.scene().root.layers;
    assert_eq!(
        layers[0].content,
        Content::Bone(Bone {
            length: 100.0,
            limit: None
        })
    );
    assert_eq!(
        layers[1].ik,
        Some(Ik {
            target: "goal".into(),
            bend: Bend::Anticlockwise,
            pole: None,
            stretch: true
        })
    );
    let limited = parse_document(&scene(r#"{"id":"knee","bone":"90 limit 0 150"}"#)).unwrap();
    assert_eq!(
        limited.scene().root.layers[0].content,
        Content::Bone(Bone {
            length: 90.0,
            limit: Some(Limit {
                min: 0.0,
                max: 150.0
            })
        })
    );
}

#[rstest]
// Only a bone takes `ik`.
#[case(&scene(r#"{"id":"a","pivot":true,"ik":"a"}"#), Kind::Conflict, "a.ik")]
// A bone has a length.
#[case(&scene(r#"{"id":"a","bone":"0"}"#), Kind::OutOfRange, "a.bone")]
#[case(&scene(r#"{"id":"a","bone":"long"}"#), Kind::Syntax, "a.bone")]
// A bone is flat.
#[case(&scene(r#"{"id":"a","bone":"10","3d":true}"#), Kind::Conflict, "a.3d")]
// The chain's upper bone is the parent, and a bone.
#[case(&scene(r#"{"id":"a","bone":"10","ik":"a"}"#), Kind::Conflict, "a.ik")]
#[case(
    &scene(r#"{"id":"p","pivot":true},{"id":"a","bone":"10","parent":"p","ik":"p"}"#),
    Kind::Conflict,
    "a.ik"
)]
// The target and pole exist.
#[case(&arm(r#","ik":"nowhere""#, ""), Kind::UnknownName, "lower.ik")]
#[case(&arm(r#","ik":"goal pole nowhere""#, ""), Kind::UnknownName, "lower.ik")]
// They do not move with the chain.
#[case(&arm(r#","ik":"lower""#, ""), Kind::Invalid, "lower.ik")]
#[case(&arm(r#","ik":"goal pole upper""#, ""), Kind::Invalid, "lower.ik")]
#[case(&arm(r#","ik":"goal""#, r#","parent":"lower""#), Kind::Invalid, "lower.ik")]
// The solver alone writes the bones' turn and scale.
#[case(&arm(r#","ik":"goal","rotate":10"#, ""), Kind::Conflict, "lower.rotate")]
#[case(
    &arm(r#","ik":"goal","anim":{"scale-x":"1 -> 2 @0-10f"}"#, ""),
    Kind::Conflict,
    "lower.anim.scale-x"
)]
#[case(&arm(r#","ik":"goal","in":"spin-in""#, ""), Kind::Conflict, "lower.in")]
// A stretching chain may straighten and keeps its joint on the upper axis.
#[case(&scene(r#"{"id":"upper","bone":"100"},{"id":"lower","bone":"80 limit 10 150","parent":"upper","at":"100 0","ik":"goal stretch"},{"id":"goal","pivot":true}"#), Kind::Conflict, "lower.ik")]
#[case(
    &scene(r#"{"id":"upper","bone":"100"},{"id":"lower","bone":"80","parent":"upper","position":[100,5],"ik":"goal stretch"},{"id":"goal","pivot":true}"#),
    Kind::Conflict,
    "lower.ik"
)]
#[case(
    &arm(r#","ik":"goal stretch","anim":{"x":"100 -> 120 @0-10f"}"#, ""),
    Kind::Conflict,
    "lower.anim.x"
)]
fn a_rig_that_breaks_a_rule_is_refused_where_it_breaks_it(
    #[case] json: &str,
    #[case] kind: Kind,
    #[case] path: &str,
) {
    let e = parse_document(json).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (kind, Some(path)),
        "{e}"
    );
    assert!(e.expected.is_some(), "{e}");
}

#[test]
fn a_bone_belongs_to_one_chain_at_most() {
    let json = scene(
        r#"{"id":"a","bone":"10"},{"id":"b","bone":"10","parent":"a","at":"10 0","ik":"g"},
           {"id":"c","bone":"10","parent":"b","at":"10 0","ik":"g"},{"id":"g","pivot":true}"#,
    );
    let e = parse_document(&json).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Conflict, Some("c.ik"))
    );
}

#[test]
fn chains_that_reach_for_each_other_in_a_circle_are_refused() {
    // Each arm's goal hangs from the other arm's hand.
    let json = scene(
        r#"{"id":"a1","bone":"10"},{"id":"a2","bone":"10","parent":"a1","at":"10 0","ik":"ga"},
           {"id":"b1","bone":"10","at":"50 0"},{"id":"b2","bone":"10","parent":"b1","at":"10 0","ik":"gb"},
           {"id":"ga","pivot":true,"parent":"b2"},{"id":"gb","pivot":true,"parent":"a2"}"#,
    );
    let e = parse_document(&json).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert_eq!(e.path_text().as_deref(), Some("a2.ik"));
}

#[test]
fn a_chain_may_reach_for_what_another_chain_carries() {
    // A hand holds a goal another arm reaches for: one after the other.
    let json = scene(
        r#"{"id":"a1","bone":"10"},{"id":"a2","bone":"10","parent":"a1","at":"10 0","ik":"ga"},
           {"id":"ga","pivot":true,"at":"5 5"},
           {"id":"b1","bone":"10","at":"50 0"},{"id":"b2","bone":"10","parent":"b1","at":"10 0","ik":"gb pole ga"},
           {"id":"gb","pivot":true,"parent":"a2"}"#,
    );
    parse_document(&json).unwrap();
}

#[test]
fn a_stretching_chain_may_rest_on_its_axis_and_be_limited_through_straight() {
    let json = scene(
        r#"{"id":"upper","bone":"100 limit -90 90"},
           {"id":"lower","bone":"80 limit 0 150","parent":"upper","at":"100 0","ik":"goal stretch"},
           {"id":"goal","pivot":true,"anim":{"position":"0,0 -> 400,0 @0-10f"}}"#,
    );
    parse_document(&json).unwrap();
}
