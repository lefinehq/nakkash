use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{REFERENCES, Repair, Site, dangling, repair};

fn repaired(mut scene: Value) -> (Value, usize) {
    let n = repair(&mut scene);
    (scene, n)
}

#[test]
fn a_whole_scene_has_nothing_dangling() {
    let scene = json!({
        "comps": {"c": {"slots": {"tone": "#FF0000"}, "layers": [{"id": "r", "rect": "4x4", "fill": "$tone"}]}},
        "layers": [
            {"id": "p", "pivot": true},
            {"id": "m", "rect": "4x4"},
            {"id": "t", "text": "x", "parent": "p", "matte": "m luma"},
            {"id": "i", "comp": "c", "overrides": {"$tone": "#00FF00"}}
        ]
    });
    assert_eq!(dangling(&scene), vec![]);
    assert_eq!(repaired(scene.clone()), (scene, 0));
}

#[test]
fn a_parent_or_matte_that_is_gone_is_taken_off() {
    let scene =
        json!({"layers": [{"id": "t", "text": "x", "parent": "p", "matte": "m alpha-inverted"}]});
    assert_eq!(
        repaired(scene),
        (json!({"layers": [{"id": "t", "text": "x"}]}), 2)
    );
}

#[test]
fn an_instance_of_a_composition_that_is_gone_goes() {
    let scene = json!({"layers": [{"id": "i", "comp": "gone"}, {"id": "a", "rect": "4x4"}]});
    assert_eq!(
        repaired(scene),
        (json!({"layers": [{"id": "a", "rect": "4x4"}]}), 1)
    );
}

#[test]
fn repair_runs_to_a_fixed_point() {
    // The instance goes, then the layer parented to it loses its parent.
    let scene =
        json!({"layers": [{"id": "i", "comp": "gone"}, {"id": "a", "rect": "4x4", "parent": "i"}]});
    assert_eq!(
        repaired(scene),
        (json!({"layers": [{"id": "a", "rect": "4x4"}]}), 2)
    );
}

#[test]
fn an_effect_that_reads_a_layer_that_is_gone_goes() {
    let scene = json!({"layers": [{"id": "a", "rect": "4x4", "fx": [
        {"displacement-map": "gone"}, {"glow": 3}
    ]}]});
    let input = nakkash_format::item::effect_kind("displacement-map")
        .unwrap()
        .input
        .unwrap();
    let scene = {
        let mut s = scene;
        s["layers"][0]["fx"][0] = json!({"displacement-map": 10, input.key: "gone"});
        s
    };
    assert_eq!(
        repaired(scene),
        (
            json!({"layers": [{"id": "a", "rect": "4x4", "fx": [{"glow": 3}]}]}),
            1
        )
    );
}

#[test]
fn a_corner_pin_whose_corners_are_gone_goes() {
    let kind = nakkash_format::item::effect_kind("corner-pin").unwrap();
    let key = kind.pivots.unwrap();
    let with = |pivots: Value| {
        json!({"layers": [
            {"id": "q-tl", "pivot": true}, {"id": "q-tr", "pivot": true}, {"id": "q-br", "pivot": true},
            {"id": "a", "rect": "4x4", "fx": [{"corner-pin": "pivots", key: pivots}]}
        ]})
    };
    assert_eq!(
        dangling(&with(json!(["q-tl", "q-tr", "q-br", "q-tl"]))),
        vec![]
    );
    assert_eq!(dangling(&with(json!("q"))).len(), 1, "q-bl is not there");
}

#[test]
fn an_effect_on_a_mask_that_is_gone_goes() {
    let kind = nakkash_format::item::effect_kind("audio-spectrum").unwrap();
    let key = kind.outline.unwrap();
    let scene = json!({"layers": [{"id": "a", "rect": "4x4",
        "mask": [{"mask": "M0,0 L4,0 L4,4 Z", "id": "edge"}],
        "fx": [{"audio-spectrum": "a", key: "edge"}, {"audio-spectrum": "a", key: "gone"}]}]});
    let found: Vec<String> = dangling(&scene)
        .into_iter()
        .map(|d| d.at.to_string())
        .collect();
    assert_eq!(found, ["/layers/0/fx/1"]);
}

#[test]
fn an_override_of_a_slot_that_is_gone_goes() {
    let scene = json!({
        "comps": {"c": {"slots": {"tone": "#FF0000"}, "layers": []}},
        "layers": [{"id": "i", "comp": "c", "overrides": {"$tone": "#00FF00", "$gone": "x"}}]
    });
    let (out, n) = repaired(scene);
    assert_eq!(out["layers"][0]["overrides"], json!({"$tone": "#00FF00"}));
    assert_eq!(n, 1);
}

#[test]
fn references_inside_compositions_resolve_in_their_own_list() {
    let scene = json!({
        "comps": {"c": {"layers": [{"id": "x", "rect": "4x4", "parent": "top"}]}},
        "layers": [{"id": "top", "pivot": true}]
    });
    let found: Vec<String> = dangling(&scene)
        .into_iter()
        .map(|d| d.at.to_string())
        .collect();
    assert_eq!(found, ["/comps/c/layers/0/parent"]);
}

#[test]
fn every_site_has_one_repair() {
    let sites: Vec<Site> = REFERENCES.iter().map(|r| r.site).collect();
    let mut unique = sites.clone();
    unique.dedup();
    assert_eq!(sites, unique);
    assert!(REFERENCES.iter().any(|r| r.repair == Repair::DropLayer));
}
