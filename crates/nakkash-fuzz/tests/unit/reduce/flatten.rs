use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::flattenings;
use crate::reduce::edit::{Edit, apply_except};

fn flat(scene: &Value) -> Value {
    let doc = nakkash_format::Document::from_value(scene.clone()).unwrap();
    let edits = flattenings(scene, &doc);
    apply_except(scene, &edits, &Default::default())
}

#[test]
fn an_instance_becomes_its_layers_under_a_pivot() {
    let scene = json!({"nakkash": 1, "size": "400x200", "dur": "10f",
        "comps": {"card": {"size": "100x50", "dur": "20f", "layers": [
            {"id": "box", "rect": "100x50", "fill": "#FF0000"},
            {"id": "word", "text": "Hi", "parent": "box", "matte": "box luma"}
        ]}},
        "layers": [{"id": "inst", "comp": "card", "position": [200, 100], "blend": "add",
                    "anim": {"rotate": [[0, 0], [9, 90]]}}]
    });
    let out = flat(&scene);
    assert_eq!(
        out["layers"],
        json!([
            {"id": "inst-box", "rect": "100x50", "fill": "#FF0000", "parent": "inst"},
            {"id": "inst-word", "text": "Hi", "parent": "inst-box", "matte": "inst-box luma"},
            {"id": "inst", "position": [200, 100], "anim": {"rotate": [[0, 0], [9, 90]]}, "anchor": [50.0, 25.0], "pivot": true}
        ])
    );
    nakkash_format::Document::from_value(out).unwrap();
}

#[test]
fn ids_the_list_takes_get_a_number() {
    let scene = json!({"nakkash": 1, "dur": "5f",
        "comps": {"c": {"size": "10x10", "dur": "5f", "layers": [{"id": "a", "rect": "4x4"}]}},
        "layers": [{"id": "i-a", "rect": "4x4"}, {"id": "i", "comp": "c"}]
    });
    let out = flat(&scene);
    assert_eq!(out["layers"][1]["id"], json!("i-a-2"));
}

#[test]
fn a_composition_with_slots_is_left() {
    let scene = json!({"nakkash": 1, "dur": "5f",
        "comps": {"c": {"size": "10x10", "dur": "5f", "slots": {"t": "#FF0000"}, "layers": [{"id": "a", "rect": "4x4", "fill": "$t"}]}},
        "layers": [{"id": "i", "comp": "c"}]
    });
    let doc = nakkash_format::Document::from_value(scene.clone()).unwrap();
    assert_eq!(flattenings(&scene, &doc), Vec::<Edit>::new());
}

#[test]
fn an_anchor_the_instance_sets_is_kept() {
    let scene = json!({"nakkash": 1, "dur": "5f",
        "comps": {"c": {"size": "10x10", "dur": "5f", "layers": [{"id": "a", "rect": "4x4"}]}},
        "layers": [{"id": "i", "comp": "c", "anchor": [0, 0]}]
    });
    assert_eq!(flat(&scene)["layers"][1]["anchor"], json!([0, 0]));
}
