//! Unit tests for `src/lottie/layers.rs`: what an animation becomes as a
//! scene.

use pretty_assertions::assert_eq;
use serde_json::{Value as Json, json};

use crate::format::Opened;
use crate::lottie::read;
use crate::lottie::test_support::{full, of};
use crate::map::{Import, Options};

/// `file` imported.
fn import(file: &Json) -> Import {
    let file = read(file.to_string().as_bytes()).expect("a file");
    file.layered().import(&Options::default()).expect("a scene")
}

/// The scene of an animation of `layers`.
fn scene(layers: Json) -> Json {
    import(&of(layers)).json
}

/// The layer `id` of `scene`.
fn layer<'s>(scene: &'s Json, id: &str) -> &'s Json {
    let layers = scene["layers"].as_array().expect("layers");
    let found = layers.iter().find(|layer| layer["id"] == id);
    found.unwrap_or_else(|| panic!("no `{id}` in {scene}"))
}

/// What the report says is not carried over.
fn noted(import: &Import) -> Vec<String> {
    let noted = import.mapping.unsupported.iter();
    noted.map(|finding| finding.what.clone()).collect()
}

#[test]
fn an_animation_becomes_a_scene_of_its_size_on_nothing() {
    let import = import(&full());
    let scene = &import.json;
    assert_eq!(
        (&scene["size"], &scene["fps"]),
        (&json!("200x100"), &json!(30))
    );
    assert_eq!(scene["bg"], "#00000000");
    assert_eq!(scene["labels"]["middle"], "0.5s");
    let ids: Vec<_> = scene["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].clone())
        .collect();
    assert_eq!(
        ids,
        [
            "paper", "photo", "inner", "title", "carrier", "drawn", "cut"
        ]
    );
}

#[test]
fn only_what_the_player_leaves_out_is_noted() {
    let noted = noted(&import(&full()));
    let ours: Vec<_> = noted
        .iter()
        .filter(|what| !what.starts_with("image footage"))
        .collect();
    assert_eq!(
        ours,
        ["`ADBE Bulge`: an effect the player does not draw (left out)"]
    );
}

#[test]
fn a_point_moves_along_its_path_by_the_ease_the_file_keeps() {
    let scene = import(&full()).json;
    let keys = &layer(&scene, "drawn")["anim"]["position"];
    assert_eq!(keys[0]["curve"], "cubic(0.3,0,0.6,1)");
    assert_eq!(keys[0]["path"], json!([[10, 20], [-10, 20]]));
    assert_eq!(keys[1]["curve"], "hold");
    assert_eq!(keys[2]["t"], "1.5s");
}

#[test]
fn a_handle_on_the_way_bends_nothing() {
    let scene = scene(
        json!([{"ty": 3, "nm": "A", "ip": 0, "op": 60, "ks": {"p": {"k": [
            {"t": 0, "s": [0, 0], "to": [10, 10], "ti": [-5, -5]}, {"t": 30, "s": [60, 60]},
        ]}}}]),
    );
    assert!(
        layer(&scene, "a")["anim"]["position"][0]
            .get("path")
            .is_none()
    );
}

#[test]
fn a_matte_is_the_layer_above_and_draws_nothing_itself() {
    let scene = import(&full()).json;
    assert_eq!(layer(&scene, "drawn")["matte"], "cut alpha");
    assert_eq!(layer(&scene, "cut")["hidden"], true);
}

#[test]
fn effects_run_before_a_layer_is_placed() {
    let scene = import(&full()).json;
    let drawn = layer(&scene, "drawn");
    assert_eq!(drawn["fx"].as_array().map(Vec::len), Some(1));
    assert!(drawn.get("collapse").is_none());
}

#[test]
fn a_bloat_keeps_its_sign_and_its_keys() {
    let bloat = |amount: Json| {
        let shapes = json!([
            {"ty": "el", "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [20, 20]}},
            {"ty": "pb", "nm": "Swell", "a": amount},
            {"ty": "fl", "c": {"a": 0, "k": [1, 0, 0]}, "o": {"a": 0, "k": 100}},
        ]);
        let import = import(&of(json!([
            {"ty": 4, "nm": "Star", "ind": 1, "ip": 0, "op": 60, "st": 0, "ks": {}, "shapes": shapes},
        ])));
        assert_eq!(noted(&import), Vec::<String>::new());
        layer(&import.json, "star")["shapes"][1].clone()
    };
    assert_eq!(bloat(json!({"a": 0, "k": -40}))["bloat"], json!(-0.4));
    let keyed = bloat(json!({"a": 1, "k": [
        {"t": 0, "s": [0], "o": {"x": [0.3], "y": [0]}, "i": {"x": [0.6], "y": [1]}},
        {"t": 30, "s": [50]},
    ]}));
    let keys = &keyed["anim"]["amount"];
    assert_eq!((&keys[0]["v"], &keys[1]["v"]), (&json!(0), &json!(0.5)));
}

#[test]
fn a_rounded_star_reaches_as_far_as_in_the_player() {
    let roundness = |points: f64| {
        let still = |value: f64| json!({"a": 0, "k": value});
        let shapes = json!([
            {"ty": "sr", "sy": 1, "p": {"a": 0, "k": [0, 0]}, "r": still(0.0), "pt": still(points),
             "ir": still(10.0), "or": still(20.0), "is": still(0.0), "os": still(50.0)},
            {"ty": "fl", "c": {"a": 0, "k": [1, 0, 0]}, "o": {"a": 0, "k": 100}},
        ]);
        let import = import(&of(json!([
            {"ty": 4, "nm": "Star", "ind": 1, "ip": 0, "op": 60, "st": 0, "ks": {}, "shapes": shapes},
        ])));
        let star = layer(&import.json, "star")["shapes"][0].clone();
        star["outer-roundness"].as_f64().expect("a roundness")
    };
    // A quarter of the arc between two points against `κ/2` of the way
    // straight between them.
    for points in [3.0, 5.0, 12.0] {
        let half = std::f64::consts::PI / points;
        let wanted = 0.5 * half / 2.0 / (nakkash_scene::KAPPA * half.sin());
        let found = roundness(points);
        assert!(
            (found - wanted).abs() < 1e-3,
            "{points}: {found}, not {wanted}"
        );
    }
}

#[test]
fn an_expression_is_evaluated() {
    let import = import(&full());
    let rotate = &layer(&import.json, "carrier")["anim"]["rotate"];
    assert_eq!(rotate[0]["v"], 0);
    let last = rotate
        .as_array()
        .and_then(|keys| keys.last())
        .expect("keys");
    assert!(last["v"].as_f64().is_some_and(|v| v > 150.0), "{last}");
}

#[test]
fn a_composition_starts_where_its_layer_says_and_ends_where_it_is_read() {
    let scene = import(&full()).json;
    let inner = layer(&scene, "inner");
    assert_eq!(
        (&inner["comp"], &inner["stretch"]),
        (&json!("inner"), &json!(2))
    );
    assert_eq!(scene["comps"]["inner"]["size"], "80x60");
    assert_eq!(scene["comps"]["inner"]["dur"], "0.666667s");
}

#[test]
fn a_text_is_set_in_the_outlines_the_file_keeps() {
    let file = read(full().to_string().as_bytes()).expect("a file");
    let layered = file.layered();
    let fonts: Vec<_> = layered
        .embedded
        .iter()
        .filter(|f| f.font)
        .map(|f| &f.name)
        .collect();
    assert_eq!(fonts, ["Own-Bold-Outlines.ttf"]);
    let import = layered.import(&Options::default()).expect("a scene");
    let title = layer(&import.json, "title");
    assert_eq!(title["font"], "Own-Bold-Outlines 20");
}

#[test]
fn a_slot_becomes_a_slot() {
    let import = import(&full());
    let panel = import.mapping.panel.as_ref().expect("a panel");
    assert_eq!(panel.ids.len(), 1);
    let slot = &import.json["slots"][panel.ids[0].as_str()];
    assert!(slot.get("color").is_some(), "{slot}");
}

#[test]
fn a_composition_inside_itself_ends() {
    let mut file =
        of(json!([{"ty": 0, "nm": "A", "refId": "a", "w": 9, "h": 9, "ip": 0, "op": 60}]));
    file["assets"] = json!([
        {"id": "a", "layers": [{"ty": 0, "nm": "B", "refId": "a", "w": 9, "h": 9, "ip": 0, "op": 60}]},
    ]);
    let noted = noted(&import(&file));
    assert_eq!(noted, ["the composition `a` inside itself (left out)"]);
}

#[test]
fn a_layer_turned_in_space_is_seen_without_perspective() {
    let scene = scene(json!([
        {"ty": 1, "nm": "Turned", "ddd": 1, "sw": 9, "sh": 9, "sc": "#fff", "ip": 0, "op": 60,
         "ks": {"ry": {"k": 60}}},
        {"ty": 1, "nm": "Deep", "ddd": 1, "sw": 9, "sh": 9, "sc": "#fff", "ip": 0, "op": 60,
         "ks": {"rz": {"k": 60}, "p": {"k": [1, 2, 3]}}},
    ]));
    assert_eq!(layer(&scene, "turned")["3d"], true);
    assert_eq!(layer(&scene, "camera")["camera"], true);
    // Depth alone changes nothing, so that layer stays flat.
    assert!(layer(&scene, "deep").get("3d").is_none());
    assert_eq!(layer(&scene, "deep")["rotate"], 60);
}

#[test]
fn the_depth_of_an_anchor_is_in_px() {
    let scene = scene(json!([
        {"ty": 1, "nm": "Turned", "ddd": 1, "sw": 40, "sh": 20, "sc": "#fff", "ip": 0, "op": 60,
         "ks": {"ry": {"k": 60}, "a": {"k": [20, 10, 30]}}},
    ]));
    assert_eq!(layer(&scene, "turned")["anchor-z"], 30);
}

#[test]
fn the_first_frame_is_the_one_the_animation_starts_on() {
    let mut file = of(
        json!([{"ty": 3, "nm": "A", "ip": 0, "op": 90, "ks": {"o": {"k": [
            {"t": 30, "s": [0]}, {"t": 60, "s": [100]},
        ]}}}]),
    );
    (file["ip"], file["op"]) = (json!(30), json!(90));
    let scene = import(&file).json;
    assert_eq!(layer(&scene, "a")["anim"]["opacity"][0]["t"], "0s");
}

#[test]
fn an_expression_finds_groups_by_their_numbers() {
    let read = |expression: &str| {
        let scene = scene(json!([{"ty": 4, "nm": "A", "ip": 0, "op": 60,
            "ks": {"r": {"k": 0, "x": expression}, "o": {"k": 40}},
            "ef": [{"ty": 5, "nm": "Turn", "mn": "ADBE Slider Control", "en": 1, "ef": [
                {"ty": 0, "nm": "Slider", "mn": "ADBE Slider Control-0001", "v": {"k": 30}},
            ]}],
            "shapes": [{"ty": "gr", "nm": "G", "it": [
                {"ty": "el", "nm": "E", "p": {"k": [0, 0]}, "s": {"k": [9, 9]}},
                {"ty": "tr", "r": {"k": 20}},
            ]}],
        }]));
        layer(&scene, "a")["rotate"].clone()
    };
    assert_eq!(read("thisLayer(4)('Turn')(1)"), 30);
    assert_eq!(read("thisLayer(2)('G')(3).rotation"), 20);
    assert_eq!(read("thisLayer(6).opacity"), 40);
}

#[test]
fn texts_colours_and_pictures_become_slots_but_nothing_behind_them_does() {
    let scene = import(&full()).json;
    let title = &layer(&scene, "title")["text"];
    let slot = title.as_str().expect("a slot").trim_start_matches('$');
    assert_eq!(scene["slots"][slot]["text"], "aa\na");
    let slots = scene["slots"].as_object().expect("slots");
    let of = |key: &str| {
        slots
            .values()
            .filter(|slot| slot.get(key).is_some())
            .count()
    };
    assert_eq!(of("image"), 1);
    assert!(of("color") > 0);
    // The black of the text is its own, not that of a page nobody painted.
    assert_eq!(scene["bg"], "#00000000");
    let fill = layer(&scene, "title")["fill"].as_str().expect("a colour");
    let slot = fill.trim_start_matches('$');
    assert_eq!(slots[slot]["color"], json!([0, 0, 0, 1]));
}

#[test]
fn a_path_may_be_that_of_another_layer() {
    let shapes = |nm: &str, x: i32, expression: Json| {
        let path = json!({"c": true, "v": [[0, 0], [x, 0], [x, x]],
            "i": [[0, 0], [0, 0], [0, 0]], "o": [[0, 0], [0, 0], [0, 0]]});
        json!({"ty": 4, "nm": nm, "ip": 0, "op": 60, "st": 0, "ks": {}, "shapes": [
            {"ty": "gr", "nm": "Shape 1", "it": [
                {"ty": "sh", "nm": "Path 1", "ks": {"a": 0, "k": path, "x": expression}},
                {"ty": "fl", "c": {"k": [1, 0, 0]}, "o": {"k": 100}},
                {"ty": "tr"},
            ]},
        ]})
    };
    let copies = "var $bm_rt;\n$bm_rt = \
        thisComp.layer('Drawn').content('Shape 1').content('Path 1').path;";
    let import = import(&of(json!([
        shapes("Copy", 10, json!(copies)),
        shapes("Drawn", 70, Json::Null),
    ])));
    let items = |id: &str| layer(&import.json, id)["shapes"].clone();
    assert_eq!(items("copy"), items("drawn"));
    assert!(items("copy").to_string().contains("70"));
    assert_eq!(noted(&import), Vec::<String>::new());
}
