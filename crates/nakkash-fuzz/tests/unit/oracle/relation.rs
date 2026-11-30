use serde_json::{Value, json};

use super::super::Oracle;
use super::{Judged, verdict};
use crate::compare::View;
use crate::exec::Runner;
use crate::predicate::{Candidate, Predicate, Signature, Spec, Verdict};
use crate::probe::{Answer, Ask};
use crate::relation::{Other, RELATIONS, Test, named};
use crate::support::scratch;

fn oracle(name: &str) -> Oracle {
    let dir = scratch(&format!("relation-{name}"));
    Oracle {
        spec: Spec::Relation {
            name: name.to_owned(),
        },
        runner: Runner::InProcess,
        path: dir.join("scene.json"),
        work: dir.join("work"),
    }
}

/// Two layers apart, one over the canvas's middle, none parented.
fn scene() -> Value {
    json!({"nakkash": 1, "size": "48x32", "fps": 10, "dur": "4f", "bg": "#202020", "layers": [
        {"id": "a", "rect": "12x8", "fill": "#FF8000", "at": "12 10"},
        {"id": "b", "rect": "10x6", "fill": "#3080FF", "at": "36 24", "rotate": 30}
    ]})
}

fn candidate(scene: &Value) -> Candidate<'_> {
    Candidate {
        scene,
        frames: &[0, 3],
    }
}

#[test]
fn every_relation_that_draws_holds_on_a_plain_scene() {
    let scene = scene();
    for relation in RELATIONS
        .iter()
        .filter(|r| !matches!(r.test, Test::Threads(_) | Test::FixClears))
    {
        let verdict = oracle(relation.name).test(candidate(&scene));
        let unresolved_ok = relation.name == "override-inline";
        match verdict {
            Verdict::Fails => {}
            Verdict::Unresolved(_) if unresolved_ok => {}
            other => panic!("{}: {other:?}", relation.name),
        }
    }
}

#[test]
fn a_side_seeded_to_differ_violates_every_view() {
    let scene = scene();
    let relation = named("precomp").unwrap();
    let mut seeded = scene.clone();
    seeded["bg"] = json!("#21FF20");
    for view in [
        View::Same,
        View::Shift {
            dx: 0,
            dy: 0,
            margin: 2,
        },
    ] {
        let other = Other {
            scene: seeded.clone(),
            view,
        };
        let judged = oracle("precomp")
            .compare(candidate(&scene), relation, &other, false)
            .unwrap();
        assert!(!judged.kept, "{view:?}");
        assert!(judged.distance.unwrap().largest > 200);
    }
    let mut doubled = seeded;
    doubled["size"] = json!("96x64");
    let other = Other {
        scene: doubled,
        view: View::Half,
    };
    let judged = oracle("supersample")
        .compare(
            candidate(&scene),
            named("supersample").unwrap(),
            &other,
            false,
        )
        .unwrap();
    assert!(!judged.kept);
}

#[test]
fn a_broken_rule_holds_with_the_relation_s_name_and_a_kept_one_fails() {
    let judged = |kept| {
        Ok(Judged {
            kept,
            distance: None,
        })
    };
    assert_eq!(
        verdict("precomp", judged(false)),
        Verdict::Holds(Signature("relation precomp".to_owned()))
    );
    assert_eq!(verdict("precomp", judged(true)), Verdict::Fails);
    let unresolved = Verdict::Unresolved("why".to_owned());
    assert_eq!(verdict("precomp", Err(unresolved.clone())), unresolved);
    assert_eq!(
        oracle("nothing").relation(candidate(&scene()), "nothing"),
        Verdict::Unresolved("no relation `nothing`".to_owned())
    );
}

#[test]
fn an_edit_whose_inverse_writes_another_value_is_seen() {
    let oracle = oracle("edit-inverse");
    let scene = scene();
    let ask = |inverse: &str| Ask::EditInverse {
        line: "a opacity=0.5".to_owned(),
        inverse: inverse.to_owned(),
        frames: vec![0],
    };
    let answers = oracle
        .answers(
            &Runner::InProcess,
            &scene,
            vec![ask("a opacity=none"), ask("a opacity=0.6")],
        )
        .unwrap();
    assert_eq!(
        answers[0],
        Answer::EditInverse {
            text: true,
            frames: true
        }
    );
    assert_eq!(
        answers[1],
        Answer::EditInverse {
            text: false,
            frames: false
        }
    );
}

#[test]
fn a_scene_with_no_fix_line_leaves_fix_clears_unresolved_and_a_fix_clears_its_finding() {
    let none = oracle("fix-clears").test(candidate(&scene()));
    assert!(matches!(none, Verdict::Unresolved(_)), "{none:?}");
    let away = json!({"nakkash": 1, "size": "320x180", "fps": 10, "dur": "4f", "layers": [
        {"id": "title", "text": "Away past the edge", "font": "Inter Variable 20 700", "fill": "#FFFFFF", "position": [600, 40]}
    ]});
    assert_eq!(oracle("fix-clears").test(candidate(&away)), Verdict::Fails);
}
