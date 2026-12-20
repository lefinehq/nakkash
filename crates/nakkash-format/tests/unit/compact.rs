use super::*;
use crate::parse_document;
use serde_json::json;

fn same_scene(a: &Json, b: &Json) {
    let a = parse_document(&a.to_string()).unwrap();
    let b = parse_document(&b.to_string()).unwrap();
    assert_eq!(a.scene(), b.scene());
}

fn scene(layers: Json) -> Json {
    json!({"nakkash":1,"size":"200x100","dur":"2s","layers":layers})
}

#[test]
fn values_at_their_rest_are_left_out_and_the_scene_stays_the_same() {
    let raw = scene(json!([
        {"id":"a","rect":"10x10","opacity":1,"rotate":0,"scale":[1,1],"fx":[{"glow":30,"threshold":0.6}]},
        {"id":"b","rect":"10x10","opacity":0.5}
    ]));
    let (compacted, done) = compact(
        &raw,
        Parts {
            defaults: true,
            styles: false,
            eases: false,
        },
    )
    .unwrap();
    assert!(done.defaults >= 3, "{done:?}");
    let a = compacted["layers"][0].as_object().unwrap();
    assert!(!a.contains_key("opacity") && !a.contains_key("rotate") && !a.contains_key("scale"));
    assert_eq!(compacted["layers"][1]["opacity"], 0.5);
    // The scene keeps a resting value as written, so the command proves each
    // row before leaving it out; the rows met are listed for it.
    let rows = default_rows(&raw).unwrap();
    assert!(rows.iter().any(|r| r == "layer rotate"), "{rows:?}");
    let (kept, _) = compact_keeping(
        &raw,
        Parts {
            defaults: true,
            styles: false,
            eases: false,
        },
        &|r| r == "layer rotate",
    )
    .unwrap();
    assert_eq!(kept["layers"][0]["rotate"], 0);
}

#[test]
fn repeated_effect_stacks_and_animations_become_styles_with_readable_names() {
    let fx = json!([{"glow":30},{"box-blur":14},{"levels":1,"channel":"alpha","input-white":0.1}]);
    let anim = json!({"position":[{"t":"0s","v":[0,0],"curve":"speed(0,0.95,0,0.97)"},{"t":"1s","v":[50,0],"curve":"speed(0,0.95,0,0.97)"}]});
    let layers: Vec<Json> = (0..4)
        .map(|i| json!({"id":format!("l{i}"),"rect":"10x10","fx":fx,"anim":anim,"opacity":0.5}))
        .collect();
    let raw = scene(Json::Array(layers));
    let parts = Parts {
        defaults: false,
        styles: true,
        eases: true,
    };
    let (compacted, done) = compact(&raw, parts).unwrap();
    assert_eq!(done.styles, 2, "{compacted}");
    assert_eq!(done.inheriting, 4);
    let styles = compacted["styles"].as_object().unwrap();
    assert!(styles.contains_key("fx-glow-box-blur-levels"), "{styles:?}");
    assert!(styles.contains_key("anim-position"), "{styles:?}");
    // Once in a style, the curve is written twice: too few to be worth a name.
    assert_eq!(done.eases, 0);
    assert_eq!(
        compacted["layers"][0]["inherits"],
        json!(["fx-glow-box-blur-levels", "anim-position"])
    );
    assert!(compacted.to_string().len() < raw.to_string().len());
    same_scene(&raw, &compacted);
    // Compacting the compact form again changes nothing.
    let (again, _) = compact(&compacted, parts).unwrap();
    assert_eq!(again, compacted);
}

#[test]
fn a_value_written_once_stays_on_its_layer() {
    let raw = scene(json!([{"id":"a","rect":"10x10","fx":[{"glow":30}]}]));
    let (compacted, done) = compact(&raw, Parts::ALL).unwrap();
    assert_eq!(done.styles, 0);
    assert_eq!(compacted, raw);
}

#[test]
fn curves_are_named_by_their_shape() {
    assert_eq!(
        shape_words("speed(0,0.95,0,0.97)").as_deref(),
        Some("still-to-stop-95-97")
    );
    assert_eq!(
        shape_words("speed(2,0.33,0,0.5)").as_deref(),
        Some("moving-to-stop-33-50")
    );
    assert_eq!(
        shape_words("cubic(0.4,0,0.2,1)").as_deref(),
        Some("cubic-40-0-20-100")
    );
    assert_eq!(shape_words("ease-out"), None);
}

#[test]
fn a_curve_many_keys_write_becomes_an_ease_named_by_its_shape() {
    let layers: Vec<Json> = (0..6)
        .map(|i| {
            // Long enough that a name saves bytes at each use.
            let curve = "speed(0.000057,1,0.000057,0.0001)";
            json!({"id":format!("l{i}"),"rect":"10x10",
                   "anim":{"x":[{"t":"0s","v":i,"curve":curve},{"t":"1s","v":i + 50,"curve":curve},{"t":"2s","v":i}]}})
        })
        .collect();
    let raw = scene(Json::Array(layers));
    let (compacted, done) = compact(
        &raw,
        Parts {
            defaults: false,
            styles: true,
            eases: true,
        },
    )
    .unwrap();
    assert_eq!(
        (done.styles, done.eases, done.eased),
        (0, 1, 12),
        "{compacted}"
    );
    assert_eq!(
        compacted["eases"]["moving-to-moving-100-0"],
        "speed(0.000057,1,0.000057,0.0001)"
    );
    assert_eq!(
        compacted["layers"][0]["anim"]["x"][0]["curve"],
        "moving-to-moving-100-0"
    );
    same_scene(&raw, &compacted);
}

/// A finish ([D99]) leaves out what rests at its kind's defaults, and a
/// finish two layers write the same becomes a style they inherit; the
/// compact scene reads back as the scene written.
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
#[test]
fn a_finish_compacts_to_its_defaults_and_a_style_and_reads_back_the_same() {
    let finish = json!([
        {"overlay":"#FFFFFF","opacity":1,"mode":"normal"},
        {"shadow":5,"opacity":0.75,"direction":-30,"size":15,"spread":0,"noise":0,
         "color":"#B4B8C8","mode":"multiply","knockout":"on"}
    ]);
    let layers: Vec<Json> = (0..3)
        .map(|i| json!({"id":format!("t{i}"),"text":"Sale","finish":finish}))
        .collect();
    let raw = scene(Json::Array(layers));
    let (defaults, done) = compact(
        &raw,
        Parts {
            defaults: true,
            styles: false,
            eases: false,
        },
    )
    .unwrap();
    // Opacity 1 and `normal` on the overlay; opacity, spread, noise,
    // `multiply` and `on` on the shadow, whose key holds its distance and
    // stays; on each layer.
    assert_eq!(done.defaults, 3 * 7, "{done:?}");
    assert_eq!(
        defaults["layers"][0]["finish"],
        json!([{"overlay":"#FFFFFF"},{"shadow":5,"direction":-30,"size":15,"color":"#B4B8C8"}])
    );
    let rows = default_rows(&raw).unwrap();
    for row in ["overlay mode", "shadow knockout", "shadow noise"] {
        assert!(rows.iter().any(|r| r == row), "{row}: {rows:?}");
    }
    // What was left out rests where it was written.
    let finish_of = |json: &Json| {
        parse_document(&json.to_string())
            .unwrap()
            .scene()
            .root
            .layers[0]
            .finish
            .clone()
    };
    for (written, left) in finish_of(&raw).iter().zip(finish_of(&defaults).iter()) {
        assert_eq!(written.settings, left.settings);
        for prop in written.kind.registry.props() {
            assert_eq!(written.rest(prop), left.rest(prop), "{}", prop.name());
        }
    }

    let (styled, done) = compact(&raw, Parts::ALL).unwrap();
    assert_eq!((done.styles, done.inheriting), (1, 3), "{done:?}");
    let style = &styled["styles"]["finish-overlay-shadow"];
    assert_eq!(style["finish"], defaults["layers"][0]["finish"]);
    for layer in styled["layers"].as_array().unwrap() {
        assert_eq!(layer["inherits"], "finish-overlay-shadow");
        assert!(layer.get("finish").is_none(), "{layer}");
    }
    same_scene(&styled, &defaults);
}

/// An effect stack and a finish that repeat apart are each one style, and
/// a layer inherits both, its effects first.
#[test]
fn an_effect_stack_and_a_finish_are_styles_of_their_own() {
    let fx = json!([{"glow":30},{"box-blur":14},{"levels":1,"channel":"alpha","input-white":0.1}]);
    let finish = json!([{"shadow":12,"size":40,"color":"#B4B8C8","noise":0.02}]);
    let layers: Vec<Json> = (0..4)
        .map(|i| json!({"id":format!("l{i}"),"rect":"10x10","fx":fx,"finish":finish}))
        .collect();
    let raw = scene(Json::Array(layers));
    let (styled, _) = compact(&raw, Parts::ALL).unwrap();
    assert_eq!(
        styled["layers"][0]["inherits"],
        json!(["fx-glow-box-blur-levels", "finish-shadow"])
    );
    same_scene(&styled, &raw);
}

#[test]
fn effect_mix_is_dropped_at_rest_and_kept_otherwise() {
    let raw = scene(json!([{
        "id": "a",
        "rect": "10x10",
        "fx": [
            {"glow": 10, "mix": 1},
            {"fill": "#FF0000", "mix": 0.5}
        ]
    }]));
    let (compacted, _) = compact(
        &raw,
        Parts {
            defaults: true,
            styles: false,
            eases: false,
        },
    )
    .unwrap();
    assert_eq!(
        compacted["layers"][0]["fx"],
        json!([{"glow": 10}, {"fill": "#FF0000", "mix": 0.5}])
    );
    let mix_of = |doc: &Json, index: usize| {
        parse_document(&doc.to_string())
            .unwrap()
            .scene()
            .root
            .layers[0]
            .fx[index]
            .rest(crate::item::props::EFFECT_MIX)
    };
    assert_eq!(mix_of(&compacted, 0), mix_of(&raw, 0));
    assert_eq!(mix_of(&compacted, 1), mix_of(&raw, 1));
}

/// Whether the first layer of `raw`, a camera or a light, aims.
fn aims(raw: &Json) -> bool {
    let doc = parse_document(&raw.to_string()).unwrap();
    match &doc.scene().root.layers[0].content {
        crate::Content::Camera(camera) => camera.aim,
        crate::Content::Light(light) => light.aim,
        other => panic!("not a camera or a light: {other:?}"),
    }
}

const DEFAULTS: Parts = Parts {
    defaults: true,
    styles: false,
    eases: false,
};

#[test]
fn an_aim_written_at_its_rest_stays_while_nothing_else_tells_the_aim() {
    for raw in [
        scene(json!([
            {"id":"l","light":"directional","target-z":0},
            {"id":"s","sphere":36.84}
        ])),
        scene(json!([
            {"id":"c","camera":true,"anim":{"position":[[2,[258.46,4.41],"in-circ"]]},"target-z":0},
            {"id":"r","rect":"250x36","3d":true}
        ])),
    ] {
        assert!(aims(&raw));
        let (compacted, done) = compact(&raw, DEFAULTS).unwrap();
        assert!(aims(&compacted), "{compacted}");
        assert_eq!(compacted["layers"][0]["target-z"], 0);
        assert_eq!(done.defaults, 0);
        assert!(default_rows(&raw).unwrap().is_empty());
    }
}

#[test]
fn an_aim_at_its_rest_is_left_out_when_another_row_tells_the_aim() {
    for raw in [
        scene(json!([{"id":"c","camera":true,"target":[50,20],"target-z":0}])),
        scene(
            json!([{"id":"c","camera":true,"target-z":0,"anim":{"target":[[0,[0,0]],[10,[40,0]]]}}]),
        ),
    ] {
        let (compacted, _) = compact(&raw, DEFAULTS).unwrap();
        assert!(aims(&compacted), "{compacted}");
        assert!(
            compacted["layers"][0].get("target-z").is_none(),
            "{compacted}"
        );
    }
}
