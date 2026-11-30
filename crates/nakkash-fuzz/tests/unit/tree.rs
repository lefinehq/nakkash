use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{
    NodeKind, Owner, Size, fields, layer_pointer, nodes, nodes_at, tidy, under_layer, values,
};
use crate::pointer::Pointer;

/// A scene with a composition, an instance, an item list with a nested
/// group, tracks with keys, runs and named entries.
pub(crate) fn sample() -> Value {
    json!({
        "nakkash": 1, "size": "400x200", "fps": 30, "dur": "20f", "bg": "#101010",
        "labels": {"hit": "10f"},
        "comps": {
            "card": {"size": "100x50", "dur": "20f", "layers": [
                {"id": "box", "rect": "100x50", "fill": "#FF0000"},
                {"id": "word", "text": "Hi", "parent": "box"}
            ]}
        },
        "layers": [
            {"id": "inst", "comp": "card", "position": [200, 100]},
            {"id": "s", "shapes": [{"group": [{"rect": [10, 10]}, {"fill": "#00FF00"}]}],
             "fx": [{"gaussian-blur": 4}],
             "anim": {"opacity": [[0, 0], [10, 1]]},
             "opacity": 0.5},
            {"id": "t", "text": "Words", "runs": [{"fill": "#FFFFFF"}]}
        ]
    })
}

fn kinds_at(scene: &Value) -> Vec<(String, &'static str, usize)> {
    nodes(scene)
        .into_iter()
        .map(|n| (n.at.to_string(), n.kind.name(), n.level))
        .collect()
}

#[test]
fn reads_every_node_from_the_tables() {
    let expected: Vec<(String, &str, usize)> = [
        ("/layers/0", "layer", 0),
        ("/layers/1", "layer", 0),
        ("/layers/1/shapes/0", "group", 1),
        ("/layers/1/shapes/0/group/0", "rect", 2),
        ("/layers/1/shapes/0/group/1", "fill", 2),
        ("/layers/1/fx/0", "gaussian-blur", 1),
        ("/layers/1/anim/opacity", "track", 1),
        ("/layers/1/anim/opacity/0", "key", 2),
        ("/layers/1/anim/opacity/1", "key", 2),
        ("/layers/2", "layer", 0),
        ("/layers/2/runs/0", "run", 1),
        ("/comps/card", "comp", 0),
        ("/comps/card/layers/0", "layer", 1),
        ("/comps/card/layers/1", "layer", 1),
        ("/labels/hit", "entry", 0),
    ]
    .into_iter()
    .map(|(at, kind, level)| (at.to_owned(), kind, level))
    .collect();
    assert_eq!(kinds_at(&sample()), expected);
}

#[test]
fn nodes_at_a_level() {
    let at: Vec<String> = nodes_at(&sample(), 2)
        .into_iter()
        .map(|n| n.at.to_string())
        .collect();
    assert_eq!(
        at,
        [
            "/layers/1/shapes/0/group/0",
            "/layers/1/shapes/0/group/1",
            "/layers/1/anim/opacity/0",
            "/layers/1/anim/opacity/1"
        ]
    );
}

#[test]
fn an_item_of_no_kind_is_not_a_node() {
    let scene = json!({"layers": [{"id": "a", "fx": [{"nope": 1}, {"glow": 3}]}]});
    let found = kinds_at(&scene);
    assert_eq!(
        found,
        vec![
            ("/layers/0".into(), "layer", 0),
            ("/layers/0/fx/1".into(), "glow", 1)
        ]
    );
}

#[test]
fn fields_leave_out_what_says_what_an_object_is_and_what_holds_nodes() {
    let found: Vec<String> = fields(&sample())
        .into_iter()
        .map(|f| f.at.to_string())
        .collect();
    assert_eq!(
        found,
        [
            "/size",
            "/fps",
            "/bg",
            "/layers/0/position",
            "/layers/1/opacity",
            "/comps/card/layers/0/fill",
            "/comps/card/layers/1/parent",
        ]
    );
}

#[test]
fn fields_say_what_owns_them() {
    let scene = json!({"nakkash": 1, "fps": 30, "layers": [{"id": "a", "rect": "4x4", "fx": [{"glow": 3, "threshold": 0.4}], "blend": "add"}]});
    let found: Vec<(String, Owner)> = fields(&scene)
        .into_iter()
        .map(|f| (f.at.to_string(), f.owner))
        .collect();
    assert_eq!(
        found,
        vec![
            ("/fps".to_owned(), Owner::Scene),
            ("/layers/0/blend".to_owned(), Owner::Layer),
            (
                "/layers/0/fx/0/threshold".to_owned(),
                Owner::Item(nakkash_format::item::effect_kind("glow").unwrap())
            ),
        ]
    );
}

#[test]
fn item_fields_are_their_properties_not_their_kind_key() {
    let scene =
        json!({"layers": [{"id": "a", "rect": "4x4", "fx": [{"glow": 3, "threshold": 0.4}]}]});
    let found: Vec<String> = fields(&scene)
        .into_iter()
        .map(|f| f.at.to_string())
        .collect();
    assert_eq!(found, ["/layers/0/fx/0/threshold"]);
}

#[test]
fn values_add_the_words_of_text_layers() {
    let found: Vec<String> = values(&sample())
        .into_iter()
        .map(|f| f.at.to_string())
        .collect();
    assert!(found.contains(&"/layers/2/text".to_owned()), "{found:?}");
    assert!(
        found.contains(&"/comps/card/layers/1/text".to_owned()),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.ends_with("/comp")), "{found:?}");
}

#[test]
fn nodes_under_one_layer_take_its_place() {
    let scene = sample();
    let layer = &scene["layers"][1];
    let at = Pointer::root().key("layers").index(1);
    let under: Vec<String> = under_layer(layer, &at)
        .into_iter()
        .map(|n| n.at.to_string())
        .collect();
    assert_eq!(under[0], "/layers/1/shapes/0");
    assert!(under.iter().all(|u| u.starts_with("/layers/1/")));
    assert_eq!(
        under_layer(layer, &at)[0].kind,
        NodeKind::Item(&nakkash_format::item::SHAPES[0])
    );
}

#[test]
fn size_counts_nodes_fields_and_bytes() {
    let scene = json!({"nakkash": 1, "layers": [{"id": "a", "rect": "4x4", "opacity": 0.5}]});
    assert_eq!(
        Size::of(&scene),
        Size {
            nodes: 1,
            fields: 1,
            bytes: scene.to_string().len()
        }
    );
}

#[test]
fn tidy_takes_out_empty_holders_and_tracks_to_a_fixed_point() {
    let mut scene = json!({"nakkash": 1, "dur": "1f", "labels": {}, "comps": {"c": {"size": "4x4", "dur": "1f", "layers": [], "slots": {}}},
        "layers": [{"id": "a", "shapes": [], "fx": [], "anim": {"x": []}, "runs": []}]});
    let removed = tidy(&mut scene);
    assert_eq!(
        scene,
        json!({"nakkash": 1, "dur": "1f", "comps": {"c": {"size": "4x4", "dur": "1f", "layers": []}},
            "layers": [{"id": "a", "shapes": []}]})
    );
    assert_eq!(removed, 6);
}

#[test]
fn a_layer_is_found_by_its_address() {
    let scene = sample();
    assert_eq!(
        layer_pointer(&scene, &["s"]),
        Some(Pointer::root().key("layers").index(1))
    );
    assert_eq!(
        layer_pointer(&scene, &["inst", "word"]),
        Some(
            Pointer::root()
                .key("comps")
                .key("card")
                .key("layers")
                .index(1)
        )
    );
    assert_eq!(
        layer_pointer(&scene, &["s", "word"]),
        None,
        "s shows no composition"
    );
    assert_eq!(layer_pointer(&scene, &["nope"]), None);
    assert_eq!(layer_pointer(&scene, &[] as &[&str]), None);
}
