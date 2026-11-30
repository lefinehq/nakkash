use pretty_assertions::assert_eq;
use serde_json::json;

use super::{CASE, Case, SCENE, Schema, Status, folders, read, write};
use crate::predicate::{Signature, Spec};
use crate::support::scratch;

fn case() -> Case {
    Case {
        schema: Schema::V1,
        status: Status::Open,
        predicate: Spec::Finding {
            rule: "offscreen".into(),
            layer: Some("title".into()),
            witness: None,
        },
        frames: vec![0, 4],
        signature: Signature("offscreen title".into()),
        note: "a title past the edge".into(),
        reduction: None,
    }
}

fn scene() -> serde_json::Value {
    json!({"nakkash": 1, "size": "200x100", "dur": "5f", "layers": [{"id": "title", "text": "Hi"}]})
}

#[test]
fn writes_and_reads_back() {
    let dir = scratch("case-roundtrip").join("one");
    write(&dir, &case(), &scene()).unwrap();
    let folder = read(&dir).unwrap();
    assert_eq!((folder.case, folder.scene), (case(), scene()));
    let text = std::fs::read_to_string(dir.join(CASE)).unwrap();
    assert!(text.contains("\"schema\": \"nakkash.Case.1\""), "{text}");
    assert!(text.contains("\"status\": \"open\""), "{text}");
}

#[test]
fn refuses_a_scene_the_format_refuses() {
    let dir = scratch("case-invalid");
    let bad = json!({"nakkash": 1, "layers": [{"id": "a"}]});
    assert!(write(&dir, &case(), &bad).is_err());
    assert!(!dir.join(CASE).exists());
}

#[test]
fn refuses_an_unknown_schema_or_field() {
    let dir = scratch("case-schema");
    write(&dir, &case(), &scene()).unwrap();
    let text = std::fs::read_to_string(dir.join(CASE)).unwrap();
    std::fs::write(
        dir.join(CASE),
        text.replace("nakkash.Case.1", "nakkash.Case.9"),
    )
    .unwrap();
    assert!(read(&dir).is_err());
    std::fs::write(
        dir.join(CASE),
        text.replace("\"frames\"", "\"extra\": 1, \"frames\""),
    )
    .unwrap();
    assert!(read(&dir).is_err());
}

#[test]
fn lists_case_folders_in_name_order() {
    let root = scratch("case-folders");
    for name in ["b", "a"] {
        write(&root.join(name), &case(), &scene()).unwrap();
    }
    std::fs::create_dir_all(root.join("not-a-case")).unwrap();
    std::fs::write(root.join("not-a-case").join(SCENE), "{}").unwrap();
    let found = folders(&root).unwrap();
    assert_eq!(found, vec![root.join("a"), root.join("b")]);
}
