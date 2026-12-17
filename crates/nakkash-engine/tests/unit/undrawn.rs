//! Unit tests for `src/undrawn.rs`: the layers whose finish this build
//! reads and keeps but does not draw yet.

use pretty_assertions::assert_eq;

use super::*;

fn scene(json: &str) -> nakkash_format::Document {
    nakkash_format::parse_document(json).unwrap()
}

#[test]
fn a_scene_without_a_shown_finish_has_nothing_undrawn() {
    let plain = scene(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10"}]}"#);
    assert_eq!(Undrawn::of(plain.scene()), None);
    let empty =
        scene(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10","finish":[]}]}"#);
    assert_eq!(Undrawn::of(empty.scene()), None);
    let hidden = scene(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10","finish":[{"shadow":5,"hidden":true}]}]}"#,
    );
    assert_eq!(Undrawn::of(hidden.scene()), None);
}

/// A `shadow` finish and a colour overlay laid by `normal` are drawn
/// ([`drawn`]), so a layer whose finish holds only those is not named; an
/// overlay by another mode is.
#[test]
fn every_layer_with_a_shown_finish_is_named_where_it_lands() {
    let doc = scene(
        r##"{"nakkash":1,"dur":"1s",
          "comps":{"card":{"size":"100x100","dur":"1s","layers":[
            {"id":"title","text":"Hi","finish":[{"overlay":"#FFFFFF","mode":"multiply"}]}]}},
          "layers":[
            {"id":"a","rect":"10x10","finish":[{"overlay":"#FF0000","mode":"screen"}]},
            {"id":"b","rect":"10x10"},
            {"id":"drawn","rect":"10x10","finish":[{"overlay":"#FFFFFF"},{"shadow":5}]},
            {"id":"one","comp":"card"},
            {"id":"two","comp":"card","hidden":true}]}"##,
    );
    let undrawn = Undrawn::of(doc.scene()).expect("finishes");
    assert_eq!(undrawn.layers, ["a", "one/title", "two/title"]);
    assert_eq!(
        undrawn.to_string(),
        "3 layers have a `finish`, which this build reads and keeps but does not draw yet \
         (D99): a, one/title, two/title"
    );
}

#[test]
fn a_long_list_names_the_first_layers_and_counts_the_rest() {
    let layers: Vec<String> = (0..8)
        .map(|i| {
            format!(
                r##"{{"id":"l{i}","rect":"10x10","finish":[{{"overlay":"#FFFFFF","mode":"multiply"}}]}}"##
            )
        })
        .collect();
    let doc = scene(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{}]}}"#,
        layers.join(",")
    ));
    let undrawn = Undrawn::of(doc.scene()).expect("finishes");
    assert_eq!(undrawn.layers.len(), 8);
    assert!(
        undrawn
            .to_string()
            .ends_with(": l0, l1, l2, l3, l4 and 3 more"),
        "{undrawn}"
    );
    let one = scene(
        r##"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"1x1","finish":[{"overlay":"#FFFFFF","mode":"multiply"}]}]}"##,
    );
    assert_eq!(
        Undrawn::of(one.scene()).expect("a finish").to_string(),
        "1 layer has a `finish`, which this build reads and keeps but does not draw yet (D99): a"
    );
    let shadow_only = scene(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"1x1","finish":[{"shadow":5}]}]}"#,
    );
    assert_eq!(Undrawn::of(shadow_only.scene()), None);
}
