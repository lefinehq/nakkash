//! Unit tests for `src/anim.rs`: the string grammar, and tracks read
//! through a whole scene.

use super::*;
use crate::Kind;
use crate::ValueType;
use crate::doc::{AnimDoc, Form};
use crate::parse::scene_from_value;
use crate::parse_document;
use crate::units::SIGNED_TIME_EXPECTED;
use serde_json::{Value, json};

/// The tracks of `v` as the `anim` of the second layer of a scene.
fn anim(v: Value) -> Result<Vec<AnimTrack>> {
    let scene = json!({
        "nakkash": 1,
        "dur": "1s",
        "layers": [{"id": "z", "rect": "1x1"}, {"id": "a", "rect": "1x1", "anim": v}],
    });
    scene_from_value(&scene).map(|mut s| s.root.layers.remove(1).anim)
}

fn err(v: Value) -> Diagnostic {
    anim(v).unwrap_err()
}

/// The error of `text` written as the track `x`.
fn line_err(text: &str) -> Diagnostic {
    err(json!({ "x": text }))
}

/// Where the track `x` of [`anim`] sits.
const X: &str = "a.anim.x";

#[test]
fn string_and_array_forms_give_identical_keys() {
    let s = anim(json!({"x": "0 -> 200 @0-30f ease-out"})).unwrap();
    let a = anim(json!({"x": [["0f", 0, "ease-out"], ["30f", 200]]})).unwrap();
    assert_eq!(s, a);
    assert_eq!(s[0].keys.len(), 2);
}

#[test]
fn seconds_stay_seconds() {
    let t = anim(json!({"opacity": "0 -> 1 @1-1.5s"})).unwrap();
    assert_eq!(t[0].keys[0].time, Time::Seconds(1.0));
    assert_eq!(t[0].keys[1].time, Time::Seconds(1.5));
    let t = anim(json!({"opacity": "0 -> 1 @0.5s-1s"})).unwrap();
    assert_eq!(t[0].keys[0].time, Time::Seconds(0.5));
    let t = anim(json!({"opacity": "0 -> 1 @0f-12f"})).unwrap();
    assert_eq!(t[0].keys[1].time, Time::Frames(12.0));
    let t = anim(json!({"opacity": "0 -> 1 @0f-1s"})).unwrap();
    assert_eq!(t[0].keys[0].time, Time::Frames(0.0));
}

#[test]
fn default_curve_is_linear() {
    let t = anim(json!({"x": "0 -> 1 @0-5f", "y": [[0, 0], [5, 1]]})).unwrap();
    for track in &t {
        assert!(
            track
                .keys
                .iter()
                .all(|k| k.easing == Easing::All(Curve::Linear))
        );
    }
}

#[test]
fn bare_numbers_are_frames_and_order_follows_object() {
    let t = anim(json!({"y": [[2, 1]], "x": [[0, 1], [4.5, 2]]})).unwrap();
    assert_eq!(t[0].target.name(), "y");
    assert_eq!(t[1].target.name(), "x");
    assert_eq!(t[1].keys[1].time, Time::Frames(4.5));
}

#[test]
fn unknown_property_lists_names() {
    let e = err(json!({"glow": "0 -> 1 @0-5f"}));
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::UnknownName, Some("a.anim.glow"))
    );
    let names: Vec<&str> = crate::property::target_names().collect();
    assert_eq!(
        e.expected,
        Some(format!("one of {}", names.join(", ")).into())
    );
}

#[test]
fn out_of_range_value() {
    let e = err(json!({"opacity": [[0, 0], [5, 1], [9, 2]]}));
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::OutOfRange, Some("a.anim.opacity[2][1]"))
    );
    let e = err(json!({"opacity": "0 -> 2 @0-5f"}));
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::OutOfRange, Some("a.anim.opacity"))
    );
}

#[test]
fn string_form_errors_give_the_form_of_the_part_that_failed() {
    for text in ["0 1 @0-5f", "0 -> 1", "0 -> 1 @0-5f ease ease"] {
        let e = line_err(text);
        assert_eq!(
            (e.kind, e.path_text().as_deref(), e.expected.as_deref()),
            (Kind::Syntax, Some(X), Some(STRING_EXPECTED)),
            "{text}"
        );
    }
    // A value is read as the target's type, and says that type's form.
    let e = line_err("a -> 1 @0-5f");
    assert_eq!(
        (e.kind, e.path_text().as_deref(), e.expected.as_deref()),
        (Kind::Syntax, Some(X), Some(ValueType::Number.form()))
    );
    // A failing range or curve reports its own diagnostic, placed at the track.
    for (text, part) in [
        ("0 -> 1 @0-5", TimeSpan::from_range("@0-5").map(drop)),
        ("0 -> 1 @05f", TimeSpan::from_range("@05f").map(drop)),
        ("0 -> 1 @0-5f bouncy", "bouncy".parse::<Curve>().map(drop)),
        (
            "0 -> 1 @0-5f cubic(1,2)",
            "cubic(1,2)".parse::<Curve>().map(drop),
        ),
    ] {
        assert_eq!(
            line_err(text),
            part.unwrap_err().at(X.parse::<crate::Address>().unwrap()),
            "{text}"
        );
    }
    let e = line_err("0 -> 1 @5f-0f");
    assert_eq!(
        (e.kind, e.path_text().as_deref(), e.expected.as_deref()),
        (Kind::Invalid, Some(X), Some(RANGE_EXPECTED))
    );
}

#[test]
fn string_form_problems_are_syntax_errors_with_a_form() {
    for text in ["0 1 @0-5f", "0 -> 1 2 @0-5f", "0 -> 1 @0-5f ease ease", ""] {
        let e = text.parse::<TrackLine>().unwrap_err();
        assert_eq!(
            (e.kind, e.path, e.expected.as_deref()),
            (Kind::Syntax, None, Some(STRING_EXPECTED)),
            "{text:?}"
        );
    }
    for text in ["0 -> 1 @05f", "0 -> 1 @0-5", "0 -> 1 @x-5f"] {
        let e = text.parse::<TrackLine>().unwrap_err();
        assert_eq!(
            (e.kind, e.expected.as_deref()),
            (Kind::Syntax, Some(RANGE_EXPECTED)),
            "{text}"
        );
    }
}

#[test]
fn ranges_borrow_the_end_unit() {
    let span = |text: &str| TimeSpan::from_range(text).unwrap();
    assert_eq!(
        span("@0-30f"),
        Span {
            start: Time::Frames(0.0),
            end: Time::Frames(30.0)
        }
    );
    assert_eq!(span("@1-1.5s").start, Time::Seconds(1.0));
    assert_eq!(span("@0f-1s").start, Time::Frames(0.0));
    assert!(TimeSpan::from_range("@-1-5f").is_err());
    // Without `@` it is a layer's span.
    assert_eq!("0-30f".parse::<TimeSpan>().unwrap(), span("@0-30f"));
    assert!("@0-30f".parse::<TimeSpan>().is_err());
}

#[test]
fn array_form_errors_say_what_kind_of_problem_they_are() {
    let x0 = format!("{X}[0]");
    let x1 = format!("{X}[1]");
    for (value, kind, path, form) in [
        (json!([1]), Kind::WrongType, "a.anim", Some(AnimDoc::FORM)),
        (json!({"x": 3}), Kind::WrongType, X, Some(TRACK_EXPECTED)),
        (json!({"x": []}), Kind::Missing, X, Some(KEYS_EXPECTED)),
        (json!({"x": [5]}), Kind::WrongType, &x0, Some(KEY_EXPECTED)),
        (json!({"x": [[0]]}), Kind::Invalid, &x0, Some(KEY_EXPECTED)),
        (
            json!({"x": [[0, 1, "linear", 4]]}),
            Kind::Invalid,
            &x0,
            Some(KEY_EXPECTED),
        ),
        (
            json!({"x": [[true, 0]]}),
            Kind::WrongType,
            &format!("{x0}[0]"),
            None,
        ),
        (
            json!({"x": [["12", 0]]}),
            Kind::Syntax,
            &x0,
            Some(SIGNED_TIME_EXPECTED),
        ),
        (
            json!({"x": [[0, "a"]]}),
            Kind::Syntax,
            &format!("{x0}[1]"),
            Some(ValueType::Number.form()),
        ),
        (
            json!({"x": [{"t": 0, "v": [1, 2]}]}),
            Kind::WrongType,
            &format!("{x0}.v"),
            Some(ValueType::Number.form()),
        ),
        (
            json!({"x": [[0, 1, 3]]}),
            Kind::WrongType,
            &format!("{x0}[2]"),
            Some(EASING_EXPECTED),
        ),
        (
            json!({"x": [[0, 1, null]]}),
            Kind::WrongType,
            &format!("{x0}[2]"),
            Some(EASING_EXPECTED),
        ),
        (
            json!({"x": [[0, 1, "nope"]]}),
            Kind::UnknownName,
            &format!("{x0}[2]"),
            None,
        ),
        (json!({"x": [[5, 0], [2, 1]]}), Kind::Invalid, &x1, None),
        (
            json!({"opacity": [[0, 2]]}),
            Kind::OutOfRange,
            "a.anim.opacity[0][1]",
            None,
        ),
        (json!({"skew": []}), Kind::UnknownName, "a.anim.skew", None),
    ] {
        let e = err(value.clone());
        assert_eq!(
            (e.kind, e.path_text().as_deref()),
            (kind, Some(path)),
            "{value}"
        );
        if let Some(form) = form {
            assert_eq!(e.expected.as_deref(), Some(form), "{value}");
        }
    }
}

#[test]
fn keys_may_fall_before_the_layers_own_zero() {
    assert!(anim(json!({"x": [[-12, 0], ["-0.2s", 1], [0, 2]]})).is_ok());
    assert!(anim(json!({"x": [["-0.2s", 0], [-7, 1]]})).is_err());
}

#[test]
fn mixed_units_order_uses_fps() {
    assert!(anim(json!({"x": [["1s", 0], [31, 1]]})).is_ok());
    assert!(anim(json!({"x": [["1s", 0], [29, 1]]})).is_err());
}

fn scene(layer: &str) -> Result<crate::Document> {
    parse_document(&format!(
        r#"{{"nakkash":1,"dur":"2s","layers":[{{"id":"a","rect":"10x10",{layer}}}]}}"#
    ))
}

#[test]
fn layer_carries_anim() {
    let d = scene(r#""anim":{"x":"0 -> 5 @0-5f"}"#).unwrap();
    assert_eq!(d.scene().root.layers[0].anim.len(), 1);
    // A property the preset does not touch is fine next to `in`.
    assert!(scene(r#""in":"fade-up","anim":{"rotate":"0 -> 5 @0-5f"}"#).is_ok());
}

#[test]
fn conflict_with_in_preset() {
    let e = scene(r#""in":"fade-up","anim":{"opacity":"0 -> 1 @0-5f"}"#).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Conflict, Some("a.anim.opacity"))
    );
    // The hint starts with the edit line that moves the entrance into `anim`.
    let hint = e.expected.unwrap();
    assert!(
        hint.starts_with(r#"`a in=none anim={"opacity":"0 -> 1 @0-12f ease-out","y":"580 -> 540 @0-12f ease-out"}`"#),
        "{hint}"
    );
}

#[test]
fn conflict_hint_uses_at_tuning_and_keeps_other_tracks() {
    let e = scene(
        r#""at":"100 760","in":"fade-up 60px 0.5s linear @15f","anim":{"opacity":"0 -> 1 @0-5f","rotate":"0 -> 5 @0-5f"}"#,
    )
    .unwrap_err();
    let hint = e.expected.unwrap();
    assert!(
        hint.starts_with(r#"`a in=none anim={"opacity":"0 -> 1 @15-30f linear","y":"820 -> 760 @15-30f linear","rotate":"0 -> 5 @0-5f"}`"#),
        "{hint}"
    );
    // The hint parses back and no longer conflicts.
    let fixed = scene(
        r#""at":"100 760","anim":{"opacity":"0 -> 1 @15-30f linear","y":"820 -> 760 @15-30f linear","rotate":"0 -> 5 @0-5f"}"#,
    );
    assert!(fixed.is_ok());
}

#[test]
fn conflict_uses_scene_preset() {
    let doc = r#"{"nakkash":1,"dur":"2s","presets":{"fade-up":{"rotate":0}},"layers":[{"id":"a","rect":"1x1","in":"fade-up","anim":{"opacity":"0 -> 1 @0-5f"}}]}"#;
    assert!(parse_document(doc).is_ok());
}

mod props {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn string_form_never_panics(s in ".{0,40}") {
            let _ = s.parse::<TrackLine>();
            let _ = s.parse::<Span>();
        }

        #[test]
        fn string_form_shaped_input_never_panics(
            a in "[-0-9.a-z]{0,5}", b in "[-0-9.a-z]{0,5}", r in "[-@0-9.fs]{0,10}", c in "[a-z(),0-9.-]{0,12}"
        ) {
            let _ = format!("{a} -> {b} @{r} {c}").parse::<TrackLine>();
            let _ = anim(json!({"opacity": format!("{a} -> {b} @{r} {c}")}));
        }

        #[test]
        fn anim_never_panics(v in arb_json()) {
            let _ = anim(v.clone());
            let _ = anim(json!({"opacity": v.clone(), "x": v}));
        }
    }

    fn arb_json() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            any::<f64>().prop_map(|f| json!(f)),
            ".{0,12}".prop_map(Value::from),
            "[0-9.]{1,4}[fs]".prop_map(Value::from),
        ];
        leaf.prop_recursive(3, 24, 4, |inner| {
            prop_oneof![
                proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
                proptest::collection::vec(("[a-z]{1,8}", inner), 0..3)
                    .prop_map(|kv| Value::Object(kv.into_iter().collect())),
            ]
        })
    }
}

/// The frames and values of the keys of the one track `track` of [`anim`].
fn keys(track: Value) -> Vec<(Time, KeyValue)> {
    anim(track).unwrap()[0]
        .keys
        .iter()
        .map(|k| (k.time, k.value.clone()))
        .collect()
}

fn set(n: f64) -> KeyValue {
    KeyValue::Set(crate::Value::Number(n))
}

#[test]
fn a_value_list_splits_the_span_evenly() {
    assert_eq!(
        keys(json!({"x": "0 -> 200 -> 150 @0-30f out-quad"})),
        [
            (Time::Frames(0.0), set(0.0)),
            (Time::Frames(15.0), set(200.0)),
            (Time::Frames(30.0), set(150.0))
        ]
    );
    let t = anim(json!({"x": "0 -> 200 -> 150 @0-30f out-quad"})).unwrap();
    let curves: Vec<Curve> = t[0].keys.iter().map(|k| k.easing.of(0)).collect();
    let out_quad: Curve = "out-quad".parse().unwrap();
    assert_eq!(curves, [out_quad, out_quad, Curve::Linear]);
}

#[test]
fn positions_place_values_and_the_rest_share_what_is_left() {
    let times: Vec<Time> = keys(json!({"x": "0 -> 300@25% -> 100 -> 200 @0-12f"}))
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(
        times,
        [
            Time::Frames(0.0),
            Time::Frames(3.0),
            Time::Frames(7.5),
            Time::Frames(12.0)
        ]
    );
    // Seconds stay seconds; mixed units fall back to frames.
    let times: Vec<Time> = keys(json!({"x": "0 -> 1@50% -> 2 @1-2s"}))
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(times[1], Time::Seconds(1.5));
}

#[test]
fn positions_run_forward_inside_the_span() {
    for text in [
        "0 -> 1@50% -> 2@40% -> 3 @0-10f",
        "0 -> 1@0% -> 2 @0-10f",
        "0 -> 1@100% -> 2 @0-10f",
        "0@10% -> 1 -> 2 @0-10f",
        "0 -> 1 -> 2@90% @0-10f",
        "0 -> 1@half -> 2 @0-10f",
    ] {
        let e = line_err(text);
        assert_eq!(e.kind, Kind::Syntax, "{text}");
        assert!(e.message.contains('`'), "{text}: {}", e.message);
    }
    assert!(
        line_err("0 -> 1@50% -> 2@40% -> 3 @0-10f")
            .message
            .contains("run forward")
    );
    assert!(
        line_err("0@10% -> 1 @0-10f")
            .message
            .contains("first value")
    );
}

#[test]
fn values_against_the_rest_read_on_numbers_and_points() {
    let k = keys(json!({"y": "rest+60 -> rest-5 -> rest*1.5 -> rest @0-12f"}));
    let values: Vec<KeyValue> = k.into_iter().map(|(_, v)| v).collect();
    assert_eq!(
        values,
        [
            KeyValue::Rest(Change::Plus(crate::Value::Number(60.0))),
            KeyValue::Rest(Change::Plus(crate::Value::Number(-5.0))),
            KeyValue::Rest(Change::Times(1.5)),
            KeyValue::Rest(Change::Same),
        ]
    );
    let k = keys(json!({"position": [{"t": 0, "v": "rest-0,40"}, {"t": 10, "v": "rest"}]}));
    assert_eq!(
        k[0].1,
        KeyValue::Rest(Change::Plus(crate::Value::Point([0.0, -40.0])))
    );
    // A broadcast number moves both components of a point.
    let k = keys(json!({"scale": "rest+0.5 -> rest @0-5f"}));
    assert_eq!(
        k[0].1,
        KeyValue::Rest(Change::Plus(crate::Value::Point([0.5, 0.5])))
    );
}

#[test]
fn a_rest_value_resolves_against_the_rest() {
    let rest = crate::Value::Point([100.0, 50.0]);
    let resolve = |v: KeyValue| v.resolve(&rest);
    assert_eq!(resolve(KeyValue::Rest(Change::Same)), rest);
    assert_eq!(
        resolve(KeyValue::Rest(Change::Plus(crate::Value::Point([
            0.0, -40.0
        ])))),
        crate::Value::Point([100.0, 10.0])
    );
    assert_eq!(
        resolve(KeyValue::Rest(Change::Times(1.5))),
        crate::Value::Point([150.0, 75.0])
    );
    assert_eq!(resolve(set(3.0)), crate::Value::Number(3.0));
}

#[test]
fn colours_paths_and_malformed_changes_have_no_rest_form() {
    let e = err(json!({"opacity": "rest*x -> rest @0-5f"}));
    assert_eq!(
        (e.kind, e.expected.as_deref()),
        (Kind::Syntax, Some(REST_EXPECTED))
    );
    let e = err(json!({"opacity": "rest/2 -> rest @0-5f"}));
    assert_eq!(e.kind, Kind::Syntax);
    let e = err(json!({"opacity": "rest+inf -> rest @0-5f"}));
    assert_eq!(e.kind, Kind::Syntax);
    // A colour lives on a fill item; its rest has no relative form.
    let scene = json!({"nakkash": 1, "dur": "1s", "layers": [{"id": "s", "shapes": [
        {"rect": [10, 10]}, {"fill": "#FF0000", "anim": {"color": "rest -> #00FF00 @0-5f"}}]}]});
    let e = scene_from_value(&scene).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid, "{e:?}");
    assert!(e.message.contains("only a number or a point"));
}

#[test]
fn a_line_may_end_in_how_it_repeats() {
    let tracks = anim(json!({"x": "0 -> 1 @0-10f ease-out repeat ping-pong"})).unwrap();
    let repeat = tracks[0].repeat.expect("a repeat");
    assert_eq!(repeat.after.name, "ping-pong");
    assert_eq!(repeat.before.name, "hold");
    assert_eq!(repeat.count, None);
    // The curve before it is still the curve, and without one it is linear.
    assert_eq!(
        tracks[0].keys[0].easing,
        Easing::All("ease-out".parse::<Curve>().unwrap())
    );
    let plain = anim(json!({"x": "0 -> 1 @0-10f repeat cycle"})).unwrap();
    assert_eq!(plain[0].keys[0].easing, Easing::All(Curve::Linear));
    assert_eq!(plain[0].repeat.unwrap().after.name, "cycle");
    assert_eq!(anim(json!({"x": "0 -> 1 @0-10f"})).unwrap()[0].repeat, None);
}

#[test]
fn a_key_list_repeats_in_the_object_form() {
    let tracks = anim(json!({"x": {"keys": [[0, 0], [10, 40]], "repeat": "continue"}})).unwrap();
    assert_eq!(tracks[0].keys.len(), 2);
    assert_eq!(tracks[0].repeat.unwrap().after.name, "continue");
    let both = anim(json!({"rotate": {
        "keys": [[0, 0], ["1s", 90]],
        "repeat": {"after": "cycle", "before": "ping-pong", "count": 3}
    }}))
    .unwrap();
    let repeat = both[0].repeat.unwrap();
    assert_eq!(
        (repeat.after.name, repeat.before.name, repeat.count),
        ("cycle", "ping-pong", Some(3))
    );
}

#[rstest::rstest]
#[case::no_name(json!({"x": "0 -> 1 @0-5f linear repeat"}), Kind::Syntax, "a.anim.x")]
#[case::unknown_in_a_line(json!({"x": "0 -> 1 @0-5f repeat spin"}), Kind::UnknownName, "a.anim.x")]
#[case::unknown(json!({"x": {"keys": [[0, 0], [5, 1]], "repeat": "spin"}}), Kind::UnknownName, "a.anim.x.repeat")]
#[case::unknown_side(json!({"x": {"keys": [[0, 0], [5, 1]], "repeat": {"before": "spin"}}}), Kind::UnknownName, "a.anim.x.repeat.before")]
#[case::no_span(json!({"x": {"keys": [[0, 0], [0, 1]], "repeat": "cycle"}}), Kind::Invalid, "a.anim.x.repeat")]
#[case::one_key(json!({"x": {"keys": [[0, 0]], "repeat": "cycle"}}), Kind::Invalid, "a.anim.x.repeat")]
fn a_repeat_that_cannot_be_is_reported(#[case] v: Value, #[case] kind: Kind, #[case] path: &str) {
    let e = err(v);
    assert_eq!(e.kind, kind, "{e}");
    assert_eq!(e.path_text().as_deref(), Some(path), "{e}");
    assert!(e.expected.is_some(), "{e}");
}

#[rstest::rstest]
#[case::after(json!("continue"))]
#[case::before(json!({"before": "continue"}))]
fn a_continue_needs_values_that_add(#[case] repeat: Value) {
    let scene = json!({
        "nakkash": 1,
        "dur": "1s",
        "layers": [{"id": "a", "rect": "1x1", "fx": [{"fill": "#000000", "anim": {
            "color": {"keys": [[0, "#000000"], [5, "#FFFFFF"]], "repeat": repeat}
        }}]}],
    });
    let e = scene_from_value(&scene).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid, "{e}");
    assert_eq!(
        e.path_text().as_deref(),
        Some("a.fx[0].anim.color.repeat"),
        "{e}"
    );
}
