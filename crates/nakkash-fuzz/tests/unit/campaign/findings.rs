//! Unit tests for `src/campaign/findings.rs`: the first few of a signature
//! are reduced, a reduced case is filed as a case a test replays, later
//! cases with the same key are counted against it, two reductions that
//! keep different nodes are two findings, and folder names are safe.

use serde_json::json;

use super::*;
use crate::predicate::Signature;
use crate::reduce::Stats;
use crate::support::scratch;

/// A reduction of a relation, keeping `scene`.
fn reduced(scene: Value) -> Reduced {
    Reduced {
        scene,
        frames: vec![0, 3],
        signature: Signature("translate".to_owned()),
        stats: Stats::default(),
    }
}

/// The predicate the reductions keep.
fn spec() -> Spec {
    Spec::Relation {
        name: "translate".to_owned(),
    }
}

#[test]
fn the_first_cases_of_a_signature_are_reduced_and_the_rest_counted() {
    let mut findings = Findings::new(scratch("findings-saw")).unwrap();
    let reduce: Vec<bool> = (0..4)
        .map(|_| findings.saw("relation quality", 2))
        .collect();
    assert_eq!(reduce, [true, true, false, false]);
    assert!(findings.saw("signal 11", 2), "another signature is its own");
    let seen = findings.seen()["relation quality"];
    assert_eq!((seen.cases, seen.reductions), (4, 2));
}

#[test]
fn a_reduced_case_is_filed_as_a_case_and_counted_again_by_its_key() {
    let dir = scratch("findings-file");
    let mut findings = Findings::new(dir.clone()).unwrap();
    let scene =
        json!({"nakkash": 1, "dur": "8f", "layers": [{"id": "a", "shapes": [{"star": 1}]}]});
    let r = reduced(scene.clone());
    let key = findings
        .file(
            Violated::Relation,
            7,
            Filed::Reduced {
                spec: spec(),
                reduced: &r,
            },
        )
        .unwrap();
    let again = findings
        .file(
            Violated::Relation,
            9,
            Filed::Reduced {
                spec: spec(),
                reduced: &r,
            },
        )
        .unwrap();
    assert_eq!(key, again);
    let finding = &findings.found()[&key];
    assert_eq!(
        (finding.first, finding.cases, finding.reduced),
        (7, 2, true)
    );
    assert_eq!(finding.nodes, ["layer", "star"]);
    // The folder is a case a test replays, with its finding beside it.
    let folder = dir.join(finding.folder.as_ref().unwrap());
    let read = case::read(&folder).unwrap();
    assert_eq!(read.case.status, Status::Open);
    assert_eq!(read.case.predicate, spec());
    assert_eq!(read.case.frames, [0, 3]);
    assert_eq!(read.scene, scene);
    let written: Finding =
        serde_json::from_str(&fs::read_to_string(folder.join(FINDING)).unwrap()).unwrap();
    assert_eq!(written.first, 7);
}

#[test]
fn reductions_that_keep_different_nodes_are_different_findings() {
    let mut findings = Findings::new(scratch("findings-nodes")).unwrap();
    let star = reduced(
        json!({"nakkash": 1, "dur": "8f", "layers": [{"id": "a", "shapes": [{"star": 1}]}]}),
    );
    let text = reduced(json!({"nakkash": 1, "dur": "8f", "layers": [
        {"id": "a", "shapes": [{"star": 1}], "fx": [{"wrap": [0, 0]}]}
    ]}));
    let one = findings
        .file(
            Violated::Relation,
            1,
            Filed::Reduced {
                spec: spec(),
                reduced: &star,
            },
        )
        .unwrap();
    let two = findings
        .file(
            Violated::Relation,
            2,
            Filed::Reduced {
                spec: spec(),
                reduced: &text,
            },
        )
        .unwrap();
    assert_ne!(one, two);
    let folders: BTreeSet<_> = findings
        .found()
        .values()
        .map(|f| f.folder.clone())
        .collect();
    assert_eq!(folders.len(), 2);
}

#[test]
fn an_unreduced_violation_keeps_its_scene_and_why() {
    let dir = scratch("findings-unreduced");
    let mut findings = Findings::new(dir.clone()).unwrap();
    let scene = json!({"nakkash": 1, "layers": []});
    let key = findings
        .file(
            Violated::Limit,
            3,
            Filed::Unreduced {
                signature: "stopped by its time limit",
                scene: &scene,
                note: "no predicate holds a limit".to_owned(),
            },
        )
        .unwrap();
    let finding = &findings.found()[&key];
    assert!(!finding.reduced);
    assert!(finding.nodes.is_empty());
    let folder = dir.join(finding.folder.as_ref().unwrap());
    assert!(folder.join(case::SCENE).is_file());
    assert!(!folder.join(case::CASE).exists());
    assert_eq!(finding.note, "no predicate holds a limit");
}

#[test]
fn a_folder_name_is_lower_case_words_and_a_hash() {
    let name = slug(
        "panic crates/x/src/a.rs: index # out of range for slice of length #",
        "key",
    );
    assert!(
        name.starts_with("panic-crates-x-src-a-rs-index-out-of-range"),
        "{name}"
    );
    let (words, hash) = name.rsplit_once('-').unwrap();
    assert!(words.len() <= SLUG);
    assert_eq!(hash.len(), 8);
    assert!(
        name.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    );
    // Two keys never share a folder, even with one signature.
    assert_ne!(slug("x", "a"), slug("x", "b"));
}

#[test]
fn table_refusals_are_findings_signed_by_their_key_and_message() {
    let mut tally = Tally::default();
    tally.refused.insert(
        "layer.collapse".to_owned(),
        crate::generate::Refusal {
            count: 3,
            message: "layer 12: collapse beside adjust".to_owned(),
        },
    );
    let found = table_findings(&tally);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].violated, Violated::Table);
    assert_eq!(
        found[0].signature,
        "layer.collapse: layer #: collapse beside adjust"
    );
    assert_eq!(found[0].cases, 3);
}
