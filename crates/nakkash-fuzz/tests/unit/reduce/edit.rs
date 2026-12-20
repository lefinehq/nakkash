use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use serde_json::json;

use super::{Edit, apply_except};
use crate::pointer::Pointer;

fn layers() -> Pointer {
    Pointer::root().key("layers")
}

#[test]
fn applies_every_edit_but_the_kept_from_the_greatest_place_down() {
    let base = json!({"layers": [{"id": "a"}, {"id": "b"}, {"id": "c"}, {"id": "d"}]});
    let edits = [
        Edit::Remove(layers().index(0)),
        Edit::Remove(layers().index(2)),
        Edit::Remove(layers().index(3)),
    ];
    let kept = BTreeSet::from([1]);
    let out = apply_except(&base, &edits, &kept);
    assert_eq!(out, json!({"layers": [{"id": "b"}, {"id": "c"}]}));
}

#[test]
fn replaces_and_splices() {
    let base = json!({"dur": "2s", "layers": [{"id": "a"}, {"id": "i", "comp": "c"}, {"id": "z"}]});
    let edits = [
        Edit::Replace(Pointer::root().key("dur"), json!("5f")),
        Edit::Splice(
            layers().index(1),
            vec![json!({"id": "i-x"}), json!({"id": "i", "pivot": true})],
        ),
    ];
    let out = apply_except(&base, &edits, &BTreeSet::new());
    assert_eq!(
        out,
        json!({"dur": "5f", "layers": [{"id": "a"}, {"id": "i-x"}, {"id": "i", "pivot": true}, {"id": "z"}]})
    );
}

#[test]
fn splices_in_one_list_keep_their_places() {
    let base = json!({"layers": [{"id": "a"}, {"id": "b"}, {"id": "c"}]});
    let edits = [
        Edit::Splice(
            layers().index(0),
            vec![json!({"id": "a1"}), json!({"id": "a2"})],
        ),
        Edit::Splice(
            layers().index(2),
            vec![json!({"id": "c1"}), json!({"id": "c2"})],
        ),
    ];
    let out = apply_except(&base, &edits, &BTreeSet::new());
    assert_eq!(
        out,
        json!({"layers": [{"id": "a1"}, {"id": "a2"}, {"id": "b"}, {"id": "c1"}, {"id": "c2"}]})
    );
}

#[test]
fn a_removal_is_followed_by_its_repair() {
    let base = json!({"layers": [{"id": "p", "pivot": true}, {"id": "t", "rect": "10x10", "parent": "p"}]});
    let out = apply_except(&base, &[Edit::Remove(layers().index(0))], &BTreeSet::new());
    assert_eq!(out, json!({"layers": [{"id": "t", "rect": "10x10"}]}));
}

#[test]
fn a_place_that_is_gone_is_left() {
    let base = json!({"layers": [{"id": "a"}]});
    let edits = [
        Edit::Splice(layers().index(4), vec![json!(1)]),
        Edit::Splice(Pointer::root().key("layers"), vec![json!(1)]),
        Edit::Replace(Pointer::root().key("x").key("y"), json!(1)),
    ];
    assert_eq!(apply_except(&base, &edits, &BTreeSet::new()), base);
}
