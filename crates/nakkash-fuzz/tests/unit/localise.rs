use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::{LIMITS, Region, localise};
use crate::exec::Runner;
use crate::support::scratch;

/// A red square with a blue one over its far corner (later layers draw
/// on top), and a green one apart.
fn scene(red: &str) -> Value {
    json!({"nakkash": 1, "size": "64x32", "fps": 10, "dur": "1f", "bg": "#808080", "layers": [
        {"id": "red", "rect": "8x8", "fill": red, "position": [8, 8], "anchor": [0, 0]},
        {"id": "blue", "rect": "4x4", "fill": "#0000FF", "position": [14, 14], "anchor": [0, 0]},
        {"id": "green", "rect": "8x8", "fill": "#00FF00", "position": [40, 8], "anchor": [0, 0]}
    ]})
}

#[test]
fn the_cone_holds_what_draws_the_region_and_ablation_ranks_it() {
    let dir = scratch("localise");
    // The reference drew the red square white: nakkash's red is the error.
    let reference = nakkash_engine::Session::open_text("scene.json", scene("#FFFFFF").to_string())
        .unwrap()
        .render(0.0)
        .unwrap();
    std::fs::write(dir.join("ref.png"), reference.to_png().unwrap()).unwrap();
    let region = Region {
        frame: 0,
        rect: [8, 8, 8, 8],
        reference: dir.join("ref.png"),
    };
    let (localised, cone) = localise(
        scene("#FF0000"),
        &dir.join("scene.json"),
        &Runner::InProcess,
        &region,
    )
    .unwrap();
    let ids: Vec<&str> = cone["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["red", "blue"], "the green square draws elsewhere");
    assert!(localised.whole.mean > 0.0);
    // Without red the region is grey, nearer white than red is; without
    // blue its corner is red, as far as the rest.
    assert_eq!(localised.nodes[0].at, "/layers/0");
    assert!(localised.nodes[0].lowers > 0.0, "{localised:?}");
    assert_eq!(localised.limits.len(), LIMITS.len());
}

#[test]
fn a_layer_hidden_under_another_is_not_in_the_cone() {
    let dir = scratch("localise-hidden");
    let mut hidden = scene("#FF0000");
    // Blue first draws first: red covers it wholly in the region.
    hidden["layers"].as_array_mut().unwrap().swap(0, 1);
    hidden["layers"][0]["position"] = json!([10, 10]);
    let reference = nakkash_engine::Session::open_text("scene.json", hidden.to_string())
        .unwrap()
        .render(0.0)
        .unwrap();
    std::fs::write(dir.join("ref.png"), reference.to_png().unwrap()).unwrap();
    let region = Region {
        frame: 0,
        rect: [8, 8, 8, 8],
        reference: dir.join("ref.png"),
    };
    let (localised, cone) =
        localise(hidden, &dir.join("scene.json"), &Runner::InProcess, &region).unwrap();
    let ids: Vec<&str> = cone["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["red"]);
    assert_eq!(localised.whole.mean, 0.0);
}

#[test]
fn a_scene_that_does_not_draw_is_refused() {
    let dir = scratch("localise-bad");
    let region = Region {
        frame: 0,
        rect: [0, 0, 4, 4],
        reference: dir.join("missing.png"),
    };
    assert!(
        localise(
            scene("#FF0000"),
            &dir.join("scene.json"),
            &Runner::InProcess,
            &region
        )
        .is_err()
    );
}
