use nakkash_format::Document;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::*;

fn simple() -> Value {
    json!({"nakkash": 1, "size": "64x48", "fps": 10, "dur": "6f", "bg": "#202020", "layers": [
        {"id": "a", "rect": "20x10", "fill": "#FF8000", "at": "20 20"},
        {"id": "b", "text": "Hi", "font": "Inter Variable 12", "fill": "#FFFFFF", "at": "48 36", "parent": "a"}
    ]})
}

fn valid(scene: &Value) {
    if let Err(e) = Document::from_value(scene.clone()) {
        panic!("{e}\n{scene}");
    }
}

#[test]
fn precomp_moves_every_root_layer_into_one_composition_of_the_canvas() {
    let other = precomp(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.view, View::Same);
    assert_eq!(other.scene["layers"], json!([{"id": RUN, "comp": RUN}]));
    let comp = &other.scene["comps"][RUN];
    assert_eq!(comp["size"], json!("64x48"));
    assert_eq!(comp["fps"], json!(10));
    assert_eq!(comp["layers"], simple()["layers"]);
}

#[test]
fn a_layer_that_reads_what_is_below_it_keeps_the_run_in_place() {
    for (key, value) in [
        ("blend", json!("multiply")),
        ("adjust", json!(true)),
        ("3d", json!(true)),
    ] {
        let mut scene = simple();
        scene["layers"][0][key] = value;
        assert!(precomp(&scene).is_none(), "{key}");
        assert!(translate(&scene).is_none(), "{key}");
    }
    let mut camera = simple();
    camera["layers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "c", "camera": true}));
    assert!(supersample(&camera).is_none());
}

#[test]
fn translate_shows_the_run_moved_by_its_shift() {
    let other = translate(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["position"], json!([35.0, 26.0]));
    assert_eq!(
        other.view,
        View::Shift {
            dx: SHIFT.0,
            dy: SHIFT.1,
            margin: MARGIN
        }
    );
}

#[test]
fn supersample_doubles_the_canvas_and_the_instance() {
    let other = supersample(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["size"], json!("128x96"));
    assert_eq!(other.scene["layers"][0]["scale"], json!([2, 2]));
    assert_eq!(other.view, View::Half);
}

#[test]
fn remap_identity_maps_the_layer_s_time_to_itself() {
    let other = remap_identity(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(
        other.scene["layers"][0]["anim"]["remap"],
        json!([[0, 0, "linear"], [6, 0.6]])
    );
}

#[test]
fn rest_explicit_writes_the_first_free_rest_as_a_value_or_a_one_key_track() {
    let other = rest_explicit(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["opacity"], json!(1.0));
    let mut tracked = simple();
    tracked["layers"][0]["anim"] = json!({"opacity": [[0, 0], [5, 1]]});
    let other = rest_explicit(&tracked).unwrap();
    valid(&other.scene);
    assert_eq!(
        other.scene["layers"][0]["anim"]["rotate"],
        json!([[0, 0.0]])
    );
}

#[test]
fn still_blur_blurs_the_first_layer_nothing_moves() {
    let mut scene = simple();
    scene["layers"][0]["anim"] = json!({"rotate": [[0, 0], [5, 90]]});
    // `a` turns, and `b` is carried by it; nothing is still.
    assert!(still_blur(&scene).is_none());
    let other = still_blur(&simple()).unwrap();
    valid(&other.scene);
    assert_eq!(other.scene["layers"][0]["mblur"], json!(true));
}

#[test]
fn an_instance_s_slot_values_are_written_into_a_copy_of_its_composition() {
    let scene = json!({"nakkash": 1, "dur": "1f", "comps": {"c": {"size": "10x10", "dur": "1f", "bg": "$g",
        "slots": {"g": {"color": "#FF0000"}}, "layers": []}},
        "layers": [{"id": "a", "comp": "c", "overrides": {"$g": "#0000FF"}}]});
    let other = override_inline(&scene).unwrap();
    valid(&other.scene);
    assert_eq!(
        other.scene["comps"]["c-inlined"]["slots"]["g"]["color"],
        json!("#0000FF")
    );
    assert_eq!(
        other.scene["layers"][0],
        json!({"id": "a", "comp": "c-inlined"})
    );
    assert!(override_inline(&simple()).is_none());
}

#[test]
fn roundtrip_reads_back_a_scene_the_format_takes() {
    let other = roundtrip(&simple()).unwrap();
    valid(&other.scene);
}

#[test]
fn neighbours_that_name_each_other_do_not_trade() {
    // `b` is parented to `a`.
    assert!(neighbours(&simple()).is_none());
    let mut free = simple();
    free["layers"][1].as_object_mut().unwrap().remove("parent");
    assert_eq!(neighbours(&free), Some((0, "a".to_owned(), "b".to_owned())));
    let traded = reorder_at(&free, 0).unwrap();
    assert_eq!(traded.scene["layers"][0]["id"], json!("b"));
}

#[test]
fn an_edit_halves_a_written_number_or_sets_opacity_and_its_inverse_undoes_it() {
    assert_eq!(
        edit_lines(&simple()),
        Some(("a opacity=0.5".to_owned(), "a opacity=none".to_owned()))
    );
    let mut written = simple();
    written["layers"][0]["rotate"] = json!(30);
    assert_eq!(
        edit_lines(&written),
        Some(("a rotate=15".to_owned(), "a rotate=30".to_owned()))
    );
}
