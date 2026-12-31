//! Unit tests for `src/lottie/decode.rs`.

use nakkash_format::Kind;
use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;
use crate::lottie::model::{Raw, Track};

/// The animation of 100 by 100 px and 30 frames with `more` keys.
fn read(more: Json) -> Animation {
    let mut json =
        json!({"v": "5.7.0", "w": 100, "h": 100, "fr": 30, "ip": 0, "op": 30, "layers": []});
    for (key, value) in more.as_object().expect("an object") {
        json[key] = value.clone();
    }
    animation(&json, "Named").expect("an animation")
}

/// The one shape of the one layer of `animation`.
fn shape(animation: &Animation) -> &Shape {
    match &animation.layers[0].content {
        Content::Shapes(shapes) => &shapes[0],
        other => panic!("not shapes: {other:?}"),
    }
}

#[test]
fn an_animation_without_a_size_or_a_length_says_so() {
    let error = |json| animation(&json, "").expect_err("no animation");
    let sizeless = error(json!({"layers": [], "op": 3}));
    assert_eq!(
        (sizeless.kind, sizeless.message.as_str()),
        (Kind::Invalid, "the animation has no size")
    );
    let endless = error(json!({"layers": [], "w": 1, "h": 1, "ip": 4, "op": 4}));
    assert_eq!(endless.message, "the animation has no length");
}

#[test]
fn colours_run_to_255_before_4_1_9() {
    let layer = json!([{"ty": 4, "shapes": [{"ty": "fl", "c": {"k": [255, 0, 51]}}]}]);
    let color = |version: &str| {
        let animation = read(json!({"v": version, "layers": layer}));
        shape(&animation).properties["c"].value.clone()
    };
    let numbers = |list: [f64; 3]| Track::Still(Raw::Numbers(list.to_vec()));
    assert_eq!(color("4.1.8"), numbers([1.0, 0.0, 0.2]));
    assert_eq!(color("4.1.9"), numbers([255.0, 0.0, 51.0]));
}

#[test]
fn a_position_may_come_in_parts() {
    let animation = read(json!({"layers": [
        {"ty": 3, "ks": {"p": {"s": true, "x": {"k": 3}, "y": {"k": 4}}}},
    ]}));
    let keys: Vec<_> = animation.layers[0].transform.keys().collect();
    assert_eq!(keys, ["px", "py"]);
}

#[test]
fn a_slot_gives_its_value_and_an_unknown_one_leaves_the_property_its_own() {
    let animation = read(json!({
        "slots": {"turn": {"p": {"a": 0, "k": 90}}},
        "layers": [{"ty": 3, "ks": {"r": {"sid": "turn", "k": 5}, "o": {"sid": "gone", "k": 40}}}],
    }));
    let transform = &animation.layers[0].transform;
    let of = |key: &str| (transform[key].value.clone(), transform[key].slot.as_deref());
    assert_eq!(
        of("r"),
        (Track::Still(Raw::Numbers(vec![90.0])), Some("turn"))
    );
    assert_eq!(of("o"), (Track::Still(Raw::Numbers(vec![40.0])), None));
}

#[test]
fn a_line_of_a_text_ends_where_the_player_ends_it() {
    let words = |text: &str| {
        let animation = read(json!({"layers": [
            {"ty": 5, "t": {"d": {"k": [{"t": 0, "s": {"t": text, "f": "Inter", "s": 10}}]}}},
        ]}));
        match &animation.layers[0].content {
            Content::Text(text) => text.documents[0].1.words.clone(),
            other => panic!("not a text: {other:?}"),
        }
    };
    assert_eq!(words("a\rb\u{3}c"), "a\nb\nc");
    assert_eq!(words("a\r\nb\nc"), "a\nbc");
}

#[test]
fn what_nobody_described_is_counted() {
    let animation = read(json!({"zoom": 1, "layers": [
        {"ty": 4, "glow": 2, "shapes": [{"ty": "fl", "shine": 1}, {"ty": "fl", "shine": 1}]},
    ]}));
    let skipped: Vec<_> = animation
        .skipped
        .iter()
        .map(|(k, n)| (k.as_str(), *n))
        .collect();
    assert_eq!(
        skipped,
        [("animation.zoom", 1), ("fill.shine", 2), ("layer.glow", 1)]
    );
}

#[test]
fn a_letter_before_4_8_is_its_first_group_with_handles_in_places() {
    let outline = |x: i32, handle: [i32; 2]| {
        json!({"ty": "gr", "it": [{"ty": "sh", "ks": {"k":
            {"c": true, "v": [[x, 5]], "i": [handle], "o": [handle]}}}]})
    };
    let chars = json!([{"ch": "a", "w": 50, "data": {"shapes": [
        outline(10, [12, 5]), outline(60, [2, 0]),
    ]}}]);
    let read = |version: &str| {
        let animation = read(json!({"v": version, "chars": chars}));
        let paths = &animation.glyphs[0].paths;
        let of = |path: &crate::model::Path| (path.vertices[0].point, path.vertices[0].in_tangent);
        paths.iter().map(of).collect::<Vec<_>>()
    };
    assert_eq!(read("4.7.1"), [([10.0, 5.0], [2.0, 0.0])]);
    assert_eq!(
        read("4.8.0"),
        [([10.0, 5.0], [12.0, 5.0]), ([60.0, 5.0], [2.0, 0.0])]
    );
}
