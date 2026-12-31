//! Unit tests for `src/map/layer.rs`: 3D layers, cameras and what they
//! report.

use pretty_assertions::assert_eq;
use serde_json::{Value as Json, json};

use crate::map::{Import, Options, import};
use crate::model::{
    AutoOrient, Child, Composition, Ease, Interpolation, Keyframe, Layer, LayerKind, Renderer,
    Spatial, Stream, Value,
};
use crate::test_support::build::{
    comp, expressed, group, layer, number, project, property, transform,
};

/// `layers` imported as the scene of a 200 by 100 composition at 10 fps.
fn imported_comp(main: Composition) -> Import {
    import(&project(vec![(1, "Main", main)]), &Options::default()).expect("it imports")
}

/// `layers` imported as the scene of a 200 by 100 composition.
fn imported(layers: Vec<Layer>) -> Import {
    imported_comp(comp(layers, 2.0))
}

/// What the import reported as unsupported.
fn reported(import: &Import) -> Vec<&str> {
    import
        .mapping
        .unsupported
        .iter()
        .map(|finding| finding.what.as_str())
        .collect()
}

/// A 3D vector all the time.
fn vector(x: f64, y: f64, z: f64) -> Stream {
    Stream::Static(Value::Vector3([x, y, z]))
}

/// A layer with the 3D switch `on`, whose transform holds `properties`.
fn spatial_layer(on: bool, properties: Vec<crate::model::Property>) -> Layer {
    let mut card = layer(1, "Card", vec![transform(properties)]);
    card.switches.three_d = on;
    card
}

/// The transform a 3D layer and a flat one take from the same properties.
fn turned() -> Vec<crate::model::Property> {
    vec![
        property("ADBE Anchor Point", vector(10.0, 20.0, 5.0)),
        property("ADBE Position", vector(100.0, 50.0, -300.0)),
        property("ADBE Scale", vector(1.0, 1.0, 2.0)),
        property("ADBE Orientation", vector(0.0, 90.0, 0.0)),
        property("ADBE Rotate X", number(30.0)),
        property("ADBE Rotate Y", number(-45.0)),
    ]
}

/// The keys of a layer that are not its id, in the order written.
fn transform_keys(layer: &Json) -> Json {
    let mut keys = layer.as_object().expect("a layer").clone();
    keys.remove("id");
    keys.remove("pivot");
    Json::Object(keys)
}

#[test]
fn a_3d_layer_keeps_its_depth_and_turns() {
    let import = imported(vec![spatial_layer(true, turned())]);
    assert_eq!(
        transform_keys(&import.json["layers"][0]),
        json!({
            "anchor": [10, 20], "anchor-z": 5,
            "position": [100, 50], "z": -300,
            "scale": [1, 1], "scale-z": 2,
            "orient": [0, 90, 0], "rotate-x": 30, "rotate-y": -45,
            "3d": true,
        })
    );
    assert!(reported(&import).is_empty(), "{:?}", reported(&import));
}

#[test]
fn a_flat_layer_drops_what_only_a_3d_layer_takes() {
    let import = imported(vec![spatial_layer(false, turned())]);
    assert_eq!(
        transform_keys(&import.json["layers"][0]),
        json!({"anchor": [10, 20], "position": [100, 50], "scale": [1, 1]})
    );
    assert!(reported(&import).is_empty(), "{:?}", reported(&import));
}

#[test]
fn a_separated_position_keeps_its_depth_on_a_3d_layer() {
    // A separated position is stored whole too, hidden.
    let whole = crate::model::Property {
        hidden: true,
        separated: true,
        ..property("ADBE Position", vector(10.0, 20.0, -40.0))
    };
    let parts = vec![
        whole,
        property("ADBE Position_0", number(10.0)),
        property("ADBE Position_1", number(20.0)),
        property("ADBE Position_2", number(-40.0)),
    ];
    let import = imported(vec![spatial_layer(true, parts.clone())]);
    let layer = &import.json["layers"][0];
    assert_eq!(
        (&layer["position"], &layer["z"]),
        (&json!([10, 20]), &json!(-40))
    );
    let flat = imported(vec![spatial_layer(false, parts)]);
    assert!(flat.json["layers"][0].get("z").is_none());
}

/// A linear key at `time` at `value`.
fn linear(time: f64, value: Value) -> Keyframe {
    Keyframe {
        time,
        value,
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: vec![Ease {
            speed: 0.0,
            influence: 0.0,
        }],
        out_ease: vec![Ease {
            speed: 0.0,
            influence: 0.0,
        }],
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    }
}

#[test]
fn a_position_that_bends_in_depth_is_keyed_at_every_frame() {
    let bend = |out: [f64; 3], into: [f64; 3]| {
        Some(Spatial {
            in_tangent: into.to_vec(),
            out_tangent: out.to_vec(),
            continuous: false,
            auto_bezier: false,
        })
    };
    let mut from = linear(0.0, Value::Vector3([0.0, 0.0, 0.0]));
    let mut to = linear(1.0, Value::Vector3([100.0, 0.0, 100.0]));
    from.spatial = bend([55.0, 0.0, 0.0], [0.0; 3]);
    to.spatial = bend([0.0; 3], [0.0, 0.0, -55.0]);
    let keys = Stream::Animated(vec![from, to]);
    let import = imported(vec![spatial_layer(
        true,
        vec![property("ADBE Position", keys.clone())],
    )]);
    let anim = &import.json["layers"][0]["anim"];
    // At 10 fps over a second: the two keys and the nine frames between.
    assert_eq!(anim["position"].as_array().map(Vec::len), Some(11));
    assert_eq!(anim["z"].as_array().map(Vec::len), Some(11));
    let Value::Vector3([x, y, z]) = keys.value_at(0.5) else {
        panic!("a vector");
    };
    let close = |json: &Json, n: f64| (json.as_f64().expect("a number") - n).abs() < 1e-5;
    assert!(close(&anim["position"][5]["v"][0], x) && close(&anim["position"][5]["v"][1], y));
    assert!(close(&anim["z"][5]["v"], z));
}

#[test]
fn orientation_keys_turn_by_one_curve() {
    let keys = Stream::Animated(vec![
        linear(0.0, Value::Vector3([0.0, 0.0, 0.0])),
        linear(1.0, Value::Vector3([90.0, 0.0, 45.0])),
    ]);
    let import = imported(vec![spatial_layer(
        true,
        vec![property("ADBE Orientation", keys)],
    )]);
    assert_eq!(
        import.json["layers"][0]["anim"]["orient"],
        json!([
            {"t": "0s", "v": [0, 0, 0], "curve": "linear"},
            {"t": "1s", "v": [90, 0, 45]},
        ])
    );
}

/// A camera turning towards its point of interest or not, whose transform
/// holds `properties` and whose options hold `options`.
fn camera(
    orient: AutoOrient,
    properties: Vec<crate::model::Property>,
    options: Vec<crate::model::Property>,
) -> Layer {
    let options = Child::Group(group(
        "ADBE Camera Options Group",
        options.into_iter().map(Child::Property).collect(),
    ));
    let mut camera = layer(1, "Camera", vec![transform(properties), options]);
    camera.kind = LayerKind::Camera;
    camera.switches.three_d = true;
    camera.switches.orient = orient;
    camera
}

#[test]
fn a_two_node_camera_looks_at_its_point_of_interest() {
    let import = imported(vec![camera(
        AutoOrient::TowardsPoint,
        vec![
            property("ADBE Anchor Point", vector(100.0, 50.0, 10.0)),
            property("ADBE Position", vector(100.0, 50.0, -500.0)),
            property("ADBE Scale", vector(1.0, 1.0, 1.0)),
            property("ADBE Opacity", number(1.0)),
        ],
        vec![property("ADBE Camera Zoom", number(500.0))],
    )]);
    assert_eq!(
        transform_keys(&import.json["layers"][0]),
        json!({
            "camera": true,
            "target": [100, 50], "target-z": 10,
            "position": [100, 50], "z": -500,
            "zoom": 500,
        })
    );
    assert!(reported(&import).is_empty(), "{:?}", reported(&import));
}

#[test]
fn a_camera_left_at_its_defaults_sees_the_plane_at_depth_0_at_full_size() {
    // A 50 mm lens on 36 mm film over the composition's 200 px.
    let zoom = 200.0 * 50.0 / 36.0;
    let one_node = imported(vec![camera(
        AutoOrient::Off,
        vec![property("ADBE Anchor Point", vector(5.0, 5.0, 0.0))],
        vec![],
    )]);
    let layer = &one_node.json["layers"][0];
    assert_eq!(
        (&layer["position"], &layer["z"], &layer["zoom"]),
        (
            &json!([100, 50]),
            &json!(crate::map::keys::num(-zoom)),
            &json!(crate::map::keys::num(zoom))
        )
    );
    assert!(
        layer.get("target").is_none(),
        "a one-node camera aims nowhere"
    );
}

#[test]
fn depth_of_field_is_mapped_where_it_is_on() {
    let options = |on: f64| {
        vec![
            property("ADBE Camera Depth of Field", number(on)),
            property("ADBE Camera Focus Distance", number(900.0)),
            property("ADBE Camera Aperture", number(25.3)),
            property("ADBE Camera Blur Level", number(150.0)),
        ]
    };
    let on = imported(vec![camera(AutoOrient::TowardsPoint, vec![], options(1.0))]);
    assert!(reported(&on).is_empty(), "{:?}", reported(&on));
    let cam = &on.json["layers"][0];
    assert_eq!(cam["focus-distance"], json!(900));
    assert_eq!(cam["aperture"], json!(25.3));
    assert_eq!(cam["blur-level"], json!(1.5));

    let off = imported(vec![camera(AutoOrient::TowardsPoint, vec![], options(0.0))]);
    assert!(reported(&off).is_empty(), "{:?}", reported(&off));
    let cam_off = &off.json["layers"][0];
    assert!(cam_off.get("aperture").is_none());
    assert!(cam_off.get("focus-distance").is_none());
}

#[test]
fn a_light_maps_to_a_scene_light_and_turning_by_itself_is_carried() {
    let mut light = layer(
        1,
        "Light",
        vec![Child::Group(group(
            "ADBE Light Options Group",
            vec![
                Child::Property(property("ADBE Light Intensity", number(150.0))),
                Child::Property(property("ADBE Light Cone Angle", number(60.0))),
                Child::Property(property("ADBE Light Cone Feather 2", number(50.0))),
                Child::Property(property("ADBE Light Falloff Type", number(2.0))),
                Child::Property(property("ADBE Light Falloff Distance", number(800.0))),
            ],
        ))],
    );
    light.kind = LayerKind::Light;
    light.light_type = Some(crate::model::LightType::Spot);
    light.switches.three_d = true;
    light.switches.orient = AutoOrient::TowardsPoint;
    let mut along = layer(2, "Arrow", vec![]);
    along.switches.orient = AutoOrient::AlongPath;
    let mut facing = spatial_layer(true, vec![]);
    facing.id = 3;
    facing.switches.orient = AutoOrient::TowardsCamera;
    let mut flat = spatial_layer(false, vec![]);
    flat.id = 4;
    flat.switches.orient = AutoOrient::TowardsCamera;
    let import = imported(vec![light, along, facing, flat]);
    assert!(reported(&import).is_empty(), "{:?}", reported(&import));
    let imported_light = import.json["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .find(|l| l.get("light").is_some())
        .expect("imported light layer");
    assert_eq!(imported_light["light"], json!("spot"));
    assert_eq!(imported_light["intensity"], json!(1.5));
    assert_eq!(imported_light["cone"], json!(60));
    assert_eq!(imported_light["cone-feather"], json!(15));
    assert_eq!(imported_light["falloff"], json!("smooth"));
    assert_eq!(imported_light["radius"], json!(800));
    // The flat layer facing the camera takes nothing: the original ignores
    // the setting there.
    let mut orients: Vec<&Json> = import.json["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .filter_map(|layer| layer.get("auto-orient"))
        .collect();
    orients.sort_by_key(|v| v.to_string());
    assert_eq!(orients, [&json!("camera"), &json!("path")]);
}

#[test]
fn a_renderer_other_than_the_classic_one_is_reported_where_it_draws_3d_layers() {
    let renderer = Some(Renderer {
        match_name: "ADBE Calder".into(),
        name: "Advanced 3D".into(),
    });
    let with = |three_d: bool| {
        imported_comp(Composition {
            renderer: renderer.clone(),
            ..comp(vec![spatial_layer(three_d, vec![])], 2.0)
        })
    };
    assert_eq!(
        reported(&with(true)),
        ["the `Advanced 3D` renderer (drawn as the classic renderer draws)"]
    );
    assert!(reported(&with(false)).is_empty());
}

#[test]
fn time_remapping_becomes_remap_on_a_composition_layer_alone() {
    // Main shows Inner (item 2) through a layer that runs its second 1 back
    // to its start, and a null whose remapping changes nothing it shows.
    let remapped = |id, name| Layer {
        source: (id == 1).then_some(2),
        ..layer(
            id,
            name,
            vec![Child::Property(property(
                "ADBE Time Remapping",
                Stream::Animated(vec![
                    linear(0.0, Value::Number(1.0)),
                    linear(1.0, Value::Number(0.0)),
                ]),
            ))],
        )
    };
    let main = comp(vec![remapped(1, "Shown"), remapped(3, "Null")], 2.0);
    let inner = comp(Vec::new(), 2.0);
    let import = import(
        &project(vec![(1, "Main", main), (2, "Inner", inner)]),
        &Options::default(),
    )
    .expect("it imports");
    let by_id = |id: &str| {
        import.json["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["id"] == id))
            .expect("the layer")
    };
    let remap = &by_id("shown")["anim"]["remap"];
    assert_eq!(
        (
            remap[0]["v"].clone(),
            remap[1]["t"].clone(),
            remap[1]["v"].clone()
        ),
        (json!(1), json!("1s"), json!(0))
    );
    let null = by_id("null");
    assert!(null.get("remap").is_none() && null.get("anim").is_none());
    assert!(
        !reported(&import)
            .iter()
            .any(|what| what.contains("time remapping"))
    );
}

#[test]
fn a_collapsed_composition_shows_a_time_its_remap_expression_makes_one_frame_late() {
    // D165: Main (10 fps) shows Inner through three layers whose remap
    // expressions run Inner at twice the speed for a second. The one that
    // collapses Inner and makes its time from `time` alone is a frame late;
    // the one that reads its own value, and the one that does not
    // collapse, are not.
    let keys = Stream::Animated(vec![
        linear(0.0, Value::Number(0.0)),
        linear(1.0, Value::Number(2.0)),
    ]);
    let remapped = |id, name, collapse, source: &str| {
        let mut out = Layer {
            source: Some(9),
            ..layer(
                id,
                name,
                vec![Child::Property(expressed(
                    "ADBE Time Remapping",
                    keys.clone(),
                    source,
                ))],
            )
        };
        out.switches.collapse = collapse;
        out
    };
    let made = "linear(time, 0, 1, 0, 2)";
    let main = comp(
        vec![
            remapped(1, "Made", true, made),
            remapped(2, "Own", true, "value"),
            remapped(3, "Flat", false, made),
        ],
        2.0,
    );
    let import = import(
        &project(vec![(1, "Main", main), (9, "Inner", comp(Vec::new(), 4.0))]),
        &Options::default(),
    )
    .expect("it imports");
    // The remap at `t`, from the layer's linear keys.
    let at = |id: &str, t: f64| {
        let layer = import.json["layers"]
            .as_array()
            .and_then(|layers| layers.iter().find(|l| l["id"] == id))
            .expect("the layer");
        let keys: Vec<(f64, f64)> = layer["anim"]["remap"]
            .as_array()
            .expect("remap keys")
            .iter()
            .map(|k| {
                let time = k["t"].as_str().and_then(|t| t.strip_suffix('s'));
                (
                    time.and_then(|t| t.parse().ok()).expect("a time"),
                    k["v"].as_f64().expect("a value"),
                )
            })
            .collect();
        let after = keys.iter().position(|k| k.0 > t).unwrap_or(keys.len());
        match (after.checked_sub(1).map(|i| keys[i]), keys.get(after)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0),
            (Some(a), None) => a.1,
            (None, b) => b.expect("a key").1,
        }
    };
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let shown = |id: &str| [0.0, 0.1, 0.5, 1.1].map(|t| round(at(id, t)));
    assert_eq!(shown("made"), [0.0, 0.0, 0.8, 2.0]);
    assert_eq!(shown("own"), [0.0, 0.2, 1.0, 2.0]);
    assert_eq!(shown("flat"), [0.0, 0.2, 1.0, 2.0]);
}

/// Whether each layer of `import`'s scene is hidden, by its id, in id
/// order.
fn hidden(import: &Import) -> Vec<(String, bool)> {
    let mut layers: Vec<(String, bool)> = import.json["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .map(|layer| {
            let id = layer["id"].as_str().expect("an id").to_owned();
            (id, layer.get("hidden") == Some(&json!(true)))
        })
        .collect();
    layers.sort();
    layers
}

/// Layers named `names`, numbered from 1, soloed where `solo` says.
fn layers_soloed(names: &[(&str, bool)]) -> Vec<Layer> {
    names
        .iter()
        .zip(1..)
        .map(|(&(name, solo), id)| {
            let mut l = layer(id, name, vec![]);
            l.switches.solo = solo;
            l
        })
        .collect()
}

#[test]
fn a_solo_leaves_the_other_layers_out() {
    let import = imported(layers_soloed(&[("A", true), ("B", false), ("C", true)]));
    assert_eq!(
        hidden(&import),
        [("a".into(), false), ("b".into(), true), ("c".into(), false)]
    );
    assert!(!reported(&import).iter().any(|what| what.contains("solo")));
}

#[test]
fn without_a_solo_every_layer_draws() {
    let import = imported(layers_soloed(&[("A", false), ("B", false)]));
    assert_eq!(hidden(&import), [("a".into(), false), ("b".into(), false)]);
}

#[test]
fn a_soloed_light_leaves_the_layers_that_draw_as_they_are() {
    let mut layers = layers_soloed(&[("Light", true), ("Card", false)]);
    layers[0].kind = LayerKind::Light;
    layers[0].switches.three_d = true;
    let card = &layers[1];
    let composition = comp(layers.clone(), 2.0);
    assert!(!crate::map::layer::soloed_out(card, &composition));
    assert!(crate::map::layer::soloed_out(
        card,
        &comp(layers_soloed(&[("A", true), ("Card", false)]), 2.0)
    ));
}

#[test]
fn a_soloed_layer_with_its_video_off_stays_hidden() {
    let mut layers = layers_soloed(&[("A", true), ("B", false)]);
    layers[0].switches.enabled = false;
    let import = imported(layers);
    assert_eq!(hidden(&import), [("a".into(), true), ("b".into(), true)]);
}

#[test]
fn a_3d_layer_with_a_source_scales_anchor_depth_by_source_height() {
    let mut card = Layer {
        source: Some(2),
        ..spatial_layer(
            true,
            vec![property(
                "ADBE Anchor Point",
                vector(0.5, 0.5, 196.0 / 1080.0),
            )],
        )
    };
    card.id = 1;
    card.name = "Card".into();
    let mut pivot = Layer {
        source: Some(3),
        ..spatial_layer(
            true,
            vec![property("ADBE Anchor Point", vector(0.0, 0.0, 2.43))],
        )
    };
    pivot.id = 2;
    pivot.name = "Pivot".into();
    pivot.switches.null = true;
    let mut shape = spatial_layer(
        true,
        vec![property("ADBE Anchor Point", vector(10.0, 20.0, 121.5))],
    );
    shape.id = 3;
    shape.name = "Shape".into();
    let mut proj = project(vec![(1, "Main", comp(vec![card, pivot, shape], 2.0))]);
    proj.items
        .push(crate::test_support::build::solid(2, 1920, 1080));
    proj.items
        .push(crate::test_support::build::solid(3, 100, 100));
    let import = import(&proj, &Options::default()).expect("it imports");
    let by_id = |id: &str| {
        import.json["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .find(|l| l["id"] == id)
            .expect("layer")
    };
    assert_eq!(by_id("card")["anchor"], json!([960, 540]));
    assert_eq!(by_id("card")["anchor-z"], json!(196));
    assert_eq!(by_id("pivot")["anchor"], json!([0, 0]));
    assert_eq!(by_id("pivot")["anchor-z"], json!(243));
    assert_eq!(by_id("shape")["anchor"], json!([10, 20]));
    assert_eq!(by_id("shape")["anchor-z"], json!(121.5));
}

#[test]
fn an_animated_sourced_anchor_scales_depth_and_straight_speed_by_height() {
    let flat_tangent = || {
        Some(Spatial {
            in_tangent: vec![0.0; 3],
            out_tangent: vec![0.0; 3],
            continuous: false,
            auto_bezier: false,
        })
    };
    let mut from = linear(0.0, Value::Vector3([0.5, 0.5, 196.0 / 1080.0]));
    from.out_interpolation = Interpolation::Bezier;
    from.out_ease = vec![Ease {
        speed: 0.1,
        influence: 1.0 / 3.0,
    }];
    from.spatial = flat_tangent();
    let mut to = linear(1.0, Value::Vector3([0.5, 0.5, 0.0]));
    to.in_interpolation = Interpolation::Bezier;
    to.in_ease = vec![Ease {
        speed: 0.0,
        influence: 1.0 / 3.0,
    }];
    to.spatial = flat_tangent();
    let card = Layer {
        source: Some(2),
        ..spatial_layer(
            true,
            vec![property(
                "ADBE Anchor Point",
                Stream::Animated(vec![from, to]),
            )],
        )
    };
    let mut proj = project(vec![(1, "Main", comp(vec![card], 2.0))]);
    proj.items
        .push(crate::test_support::build::solid(2, 1920, 1080));
    let import = import(&proj, &Options::default()).expect("it imports");
    let anim = &import.json["layers"][0]["anim"];
    assert_eq!(anim["anchor-z"][0]["v"], json!(196));
    assert_eq!(anim["anchor-z"][1]["v"], json!(0));
    assert_eq!(
        anim["anchor-z"][0]["curve"],
        json!("speed(-108,0.333333,0,0.333333)")
    );
}

#[test]
fn a_baked_anchor_expression_on_a_sourced_layer_keeps_depth_in_px() {
    let card = Layer {
        source: Some(2),
        ..spatial_layer(
            true,
            vec![expressed(
                "ADBE Anchor Point",
                vector(0.5, 0.5, 196.0 / 1080.0),
                "value + [0, 0, 50]",
            )],
        )
    };
    let mut proj = project(vec![(1, "Main", comp(vec![card], 2.0))]);
    proj.items
        .push(crate::test_support::build::solid(2, 1920, 1080));
    let import = import(&proj, &Options::default()).expect("it imports");
    assert_eq!(import.json["layers"][0]["anchor"], json!([960, 540]));
    assert_eq!(import.json["layers"][0]["anchor-z"], json!(246));
}
