//! Unit tests for `src/rewrite/mod.rs`: an edited value written over its
//! text keeps every byte it does not change, in every layout.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;
use serde::Serialize;
use serde_json::{Value as Json, json};
use similar::{ChangeTag, TextDiff};

use super::*;

/// The lines of `before` that `after` removes and the lines it adds.
fn changed_lines(before: &str, after: &str) -> (usize, usize) {
    let diff = TextDiff::from_lines(before, after);
    let count = |tag| diff.iter_all_changes().filter(|c| c.tag() == tag).count();
    (count(ChangeTag::Delete), count(ChangeTag::Insert))
}

/// A text layout a scene file may be written in, as the tool or person
/// that wrote it would write any value.
#[derive(Debug, Clone, Copy)]
enum Layout {
    /// The canonical form: keys on the first line, one layer per line.
    Canonical,
    /// Two spaces a level, one key per line.
    Indent2,
    /// Four spaces a level.
    Indent4,
    /// A tab a level.
    Tabs,
    /// One line, no spaces.
    Minified,
    /// Two spaces a level, lines ended with CR LF.
    Crlf,
}

impl Layout {
    /// `value` written in this layout.
    fn write(self, value: &Json) -> String {
        let pretty = |indent: &[u8]| {
            let mut out = Vec::new();
            let formatter = serde_json::ser::PrettyFormatter::with_indent(indent);
            let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
            value.serialize(&mut serializer).unwrap();
            String::from_utf8(out).unwrap() + "\n"
        };
        match self {
            Layout::Canonical => crate::write_document(value),
            Layout::Indent2 => pretty(b"  "),
            Layout::Indent4 => pretty(b"    "),
            Layout::Tabs => pretty(b"\t"),
            Layout::Minified => value.to_string(),
            Layout::Crlf => pretty(b"  ").replace('\n', "\r\n"),
        }
    }
}

/// A scene with what edits reach: slots, roles, a composition and its
/// instance, text and a list of numbers.
fn scene() -> Json {
    json!({
        "nakkash": 1,
        "size": "1920x1080",
        "fps": 30,
        "dur": "30f",
        "bg": "$paper",
        "slots": {"paper": {"color": "#F1EEE7"}, "ink": {"color": "#15171C"}},
        "roles": {"headline": "title"},
        "comps": {"card": {"size": "600x300", "layers": [{"id": "label", "text": "New", "fill": "$ink"}]}},
        "layers": [
            {"id": "title", "text": "Every frame, checked.", "font": "Inter Variable 150 800",
             "fill": "$ink", "anchor": [0, 0], "position": [320, 600]},
            {"id": "card", "comp": "card", "position": [960, 300]}
        ]
    })
}

/// The scene at `path`, a JSON pointer, set to `value`.
fn set(mut raw: Json, path: &str, value: Json) -> Json {
    *raw.pointer_mut(path).unwrap() = value;
    raw
}

/// An edit of the scene, as the edit language makes it.
fn edit(kind: &str) -> Json {
    let raw = scene();
    match kind {
        "value" => set(raw, "/layers/0/fill", json!("#E2583E")),
        "number in a list" => set(raw, "/layers/0/position/1", json!(650)),
        "slot" => set(raw, "/slots/paper/color", json!("#101010")),
        "two slots" => set(
            set(raw, "/slots/paper/color", json!("#15171C")),
            "/slots/ink/color",
            json!("#F1EEE7"),
        ),
        "role's layer" => set(raw, "/layers/0/text", json!("Every cut, checked.")),
        "added key" => {
            let mut raw = raw;
            raw["layers"][0]["hidden"] = json!(true);
            raw
        }
        "removed key" => {
            let mut raw = raw;
            raw["layers"][0]
                .as_object_mut()
                .unwrap()
                .shift_remove("anchor");
            raw
        }
        "added layer" => {
            let mut raw = raw;
            let badge = json!({"id": "badge", "rect": "40x40", "fill": "#E2583E"});
            raw["layers"].as_array_mut().unwrap().push(badge);
            raw
        }
        "removed layer" => {
            let mut raw = raw;
            raw["layers"].as_array_mut().unwrap().remove(0);
            raw
        }
        "override" => {
            let mut raw = raw;
            raw["layers"][1]["overrides"] = json!({"label": {"text": "Sale"}});
            raw
        }
        "composition" => set(raw, "/comps/card/layers/0/text", json!("Sale")),
        other => panic!("no edit `{other}`"),
    }
}

/// Every edit, written over the scene in every layout, is the edited
/// scene in that layout: each byte the edit does not change is kept, and
/// what it adds is written as the layout's own neighbours are.
#[rstest]
fn an_edit_keeps_the_layout(
    #[values(
        Layout::Canonical,
        Layout::Indent2,
        Layout::Indent4,
        Layout::Tabs,
        Layout::Minified,
        Layout::Crlf
    )]
    layout: Layout,
    #[values(
        "value",
        "number in a list",
        "slot",
        "two slots",
        "role's layer",
        "added key",
        "removed key",
        "added layer",
        "removed layer",
        "override",
        "composition"
    )]
    kind: &str,
) {
    let before = layout.write(&scene());
    let edited = edit(kind);
    let after = write_over(&before, &edited).unwrap();
    assert_eq!(after, layout.write(&edited), "{kind} in {layout:?}");
}

/// A one-value edit changes one line, in every layout.
#[rstest]
fn a_value_edit_is_a_one_line_diff(
    #[values(
        Layout::Canonical,
        Layout::Indent2,
        Layout::Indent4,
        Layout::Tabs,
        Layout::Minified,
        Layout::Crlf
    )]
    layout: Layout,
    #[values("value", "number in a list", "slot", "role's layer", "composition")] kind: &str,
) {
    let before = layout.write(&scene());
    let after = write_over(&before, &edit(kind)).unwrap();
    assert_eq!(
        changed_lines(&before, &after),
        (1, 1),
        "{kind} in {layout:?}"
    );
}

/// The finding's repro: a file written with two spaces a level, one key
/// per line, edited `title fill=#E2583E`, was written back whole in the
/// canonical form; it changes the one line now.
#[test]
fn the_pretty_repro_keeps_its_layout() {
    let before = r##"{
  "nakkash": 1,
  "size": "1920x1080",
  "fps": 30,
  "dur": "30f",
  "bg": "#F1EEE7",
  "layers": [
    {
      "id": "title",
      "text": "Every frame, checked.",
      "font": "Inter Variable 150 800",
      "fill": "#15171C",
      "anchor": [
        0,
        0
      ],
      "position": [
        320,
        600
      ]
    }
  ]
}
"##;
    let mut edited: Json = serde_json::from_str(before).unwrap();
    edited["layers"][0]["fill"] = json!("#E2583E");
    let after = write_over(before, &edited).unwrap();
    assert_eq!(after, before.replace("#15171C", "#E2583E"));
    assert_eq!(changed_lines(before, &after), (1, 1));
}

/// What a person writes by hand stays as written: numbers as spelled,
/// short lists on one line, spaces inside the brackets.
#[test]
fn a_hand_written_file_keeps_its_spelling() {
    let before = "{\n    \"fps\": 30.0,\n    \"layers\": [\n        { \"id\": \"a\", \"opacity\": 1.50, \"position\": [0, 0] }\n    ]\n}";
    let mut edited: Json = serde_json::from_str(before).unwrap();
    edited["layers"][0]["position"] = json!([0, 40]);
    edited["layers"][0]["scale"] = json!([2, 2]);
    let after = write_over(before, &edited).unwrap();
    assert_eq!(
        after,
        "{\n    \"fps\": 30.0,\n    \"layers\": [\n        { \"id\": \"a\", \"opacity\": 1.50, \"position\": [0, 40], \"scale\": [2, 2] }\n    ]\n}"
    );
}

/// A key the edit moves is written where it went, and the keys around it
/// keep their bytes.
#[test]
fn a_moved_key_is_written_where_it_went() {
    let before = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3\n}\n";
    let after = write_over(before, &json!({"b": 2, "c": 3, "a": 1})).unwrap();
    assert_eq!(after, "{\n  \"b\": 2,\n  \"c\": 3,\n  \"a\": 1\n}\n");
}

/// A container emptied or filled from empty takes the layout's form.
#[rstest]
#[case::emptied_pretty("{\n  \"layers\": [\n    1\n  ]\n}", json!({"layers": []}), "{\n  \"layers\": [\n  ]\n}")]
#[case::filled_pretty("{\n  \"layers\": []\n}", json!({"layers": [{"id": "a"}]}), "{\n  \"layers\": [\n    {\n      \"id\": \"a\"\n    }\n  ]\n}")]
#[case::filled_canonical("{\"nakkash\":1,\n\"layers\":[\n]}\n", json!({"nakkash": 1, "layers": [{"id": "a"}]}), "{\"nakkash\":1,\n\"layers\":[\n{\"id\":\"a\"}\n]}\n")]
#[case::emptied_canonical("{\"nakkash\":1,\n\"layers\":[\n{\"id\":\"a\"}\n]}\n", json!({"nakkash": 1, "layers": []}), "{\"nakkash\":1,\n\"layers\":[\n]}\n")]
#[case::filled_minified("{\"a\":{}}", json!({"a": {"b": 1, "c": 2}}), "{\"a\":{\"b\":1,\"c\":2}}")]
#[case::replaced_keys("{ \"a\": 1 }", json!({"b": 2}), "{ \"b\": 2 }")]
fn an_empty_container_takes_the_layout(
    #[case] before: &str,
    #[case] edited: Json,
    #[case] want: &str,
) {
    assert_eq!(write_over(before, &edited).unwrap(), want);
}

/// A value that changes type is written in its place: a scalar that
/// becomes a container takes lines in an indented file, and a container
/// that becomes a scalar is one value.
#[rstest]
#[case::scalar_to_object(
    "{\n  \"fill\": \"#fff\"\n}",
    json!({"fill": {"linear": [0, 0]}}),
    "{\n  \"fill\": {\n    \"linear\": [\n      0,\n      0\n    ]\n  }\n}"
)]
#[case::object_to_scalar("{\n  \"fill\": {\n    \"a\": 1\n  }\n}", json!({"fill": 2}), "{\n  \"fill\": 2\n}")]
#[case::root("[1, 2]", json!("x"), "\"x\"")]
fn a_value_of_another_type_is_written_in_its_place(
    #[case] before: &str,
    #[case] edited: Json,
    #[case] want: &str,
) {
    assert_eq!(write_over(before, &edited).unwrap(), want);
}

/// Text that is not JSON has no layout to keep, and says so.
#[rstest]
#[case::empty("")]
#[case::comment("{\"a\":1} // note")]
#[case::trailing_comma("{\"a\":1,}")]
#[case::bare_word("{a:1}")]
fn text_that_is_not_json_is_a_syntax_error(#[case] before: &str) {
    let error = write_over(before, &json!({"a": 2})).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax);
    assert!(error.expected.is_some());
}

/// A key written twice reads as its last value; the edit is written
/// over the text so it reads as the edited value, each key once.
#[test]
fn a_key_written_twice_is_written_once() {
    let before = "{\"a\":1,\"a\":2}";
    let after = write_over(before, &json!({"a": 3, "b": 2})).unwrap();
    assert_eq!(after, "{\"a\":3,\"b\":2}");
}

/// The check that refuses a write: a text reads as a value only with the
/// same keys in the same order and the same numbers.
#[rstest]
#[case::same("{\"a\":1.50,\"b\":[1]}", json!({"a": 1.5, "b": [1]}), true)]
#[case::key_order("{\"b\":[1],\"a\":1.5}", json!({"a": 1.5, "b": [1]}), false)]
#[case::number("{\"a\":1.0}", json!({"a": 1}), false)]
#[case::not_json("{", json!({}), false)]
fn a_text_reads_as_a_value_in_its_canonical_form(
    #[case] text: &str,
    #[case] value: Json,
    #[case] reads: bool,
) {
    assert_eq!(reads_as(text, &value), reads);
}

/// An arbitrary JSON value: what any scene, instance or composition holds.
fn json_value() -> impl Strategy<Value = Json> {
    let leaf = prop_oneof![
        Just(Json::Null),
        any::<bool>().prop_map(Json::from),
        any::<i32>().prop_map(Json::from),
        (-1e6f64..1e6).prop_map(Json::from),
        "[a-z#é\"\\\\ ]{0,6}".prop_map(Json::from),
    ];
    leaf.prop_recursive(4, 48, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Json::Array),
            prop::collection::vec(("[a-e]{1,2}", inner), 0..6)
                .prop_map(|entries| Json::Object(entries.into_iter().collect())),
        ]
    })
}

/// A layout of the tests' set.
fn layout() -> impl Strategy<Value = Layout> {
    prop_oneof![
        Just(Layout::Canonical),
        Just(Layout::Indent2),
        Just(Layout::Indent4),
        Just(Layout::Tabs),
        Just(Layout::Minified),
        Just(Layout::Crlf),
    ]
}

proptest! {
    /// Whatever the text held and whatever the edit made of it, the text
    /// written over reads back as exactly the edited value.
    #[test]
    fn what_is_written_reads_back_as_the_edit(
        before in json_value(),
        edited in json_value(),
        layout in layout(),
    ) {
        let text = layout.write(&before);
        let written = write_over(&text, &edited).unwrap();
        let read: Json = serde_json::from_str(&written).unwrap();
        prop_assert_eq!(canon::canonical(&read), canon::canonical(&edited));
    }

    /// A value written over its own text leaves the text as it was.
    #[test]
    fn an_unchanged_value_leaves_the_text(value in json_value(), layout in layout()) {
        let text = layout.write(&value);
        prop_assert_eq!(write_over(&text, &value).unwrap(), text);
    }
}
