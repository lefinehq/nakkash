//! Unit tests for `src/text.rs`.

use rstest::rstest;
use serde_json::json;

use super::*;

#[test]
fn scene_format_doc_lists_every_style_key() {
    let doc = include_str!("../../../../docs/design/scene-format.md");
    let documented: Vec<Vec<String>> = doc
        .lines()
        .skip_while(|l| !l.starts_with("| Style key |"))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| l.split('|').skip(1).map(|c| c.trim().to_owned()).collect())
        .collect();
    let expected: Vec<Vec<String>> = STYLE_KEYS
        .iter()
        .map(|k| {
            let level = match k.level() {
                Level::Character => "character",
                Level::Paragraph => "paragraph",
                Level::Text => "text",
            };
            vec![
                format!("`{}`", k.name),
                level.to_owned(),
                k.form.to_owned(),
                String::new(),
            ]
        })
        .collect();
    assert_eq!(documented, expected);
}

#[test]
fn key_names_are_unique_and_documented() {
    let mut names: Vec<&str> = STYLE_KEYS.iter().map(|k| k.name).collect();
    assert!(
        STYLE_KEYS
            .iter()
            .all(|k| !k.doc.is_empty() && !k.form.is_empty())
    );
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), STYLE_KEYS.len());
    assert!(style_key("tracking").is_some_and(|k| k.level() == Level::Character));
    assert!(style_key("align").is_some_and(|k| k.level() == Level::Paragraph));
    assert!(style_key("tsume").is_none());
    assert_eq!(
        format!("{:?}", style_key("caps").unwrap()),
        "StyleKey { name: \"caps\", level: Character, .. }"
    );
    assert!(style_key("script").is_some_and(|k| k.level() == Level::Character));
}

#[rstest]
#[case::default_width("stroke-width", json!(1), true)]
#[case::zero_width("stroke-width", json!(0), false)]
#[case::clear_stroke("stroke", json!([0, 0, 0, 0]), true)]
#[case::auto_leading("leading", json!("auto"), true)]
#[case::left("align", json!("left"), true)]
#[case::rejected("tracking", json!("wide"), false)]
#[case::unscaled("horizontal-scale", json!(1), true)]
#[case::narrow("horizontal-scale", json!(0.93), false)]
#[case::flat("vertical-scale", json!(0), false)]
#[case::own_anchor("anchor-by", json!("char"), true)]
#[case::word_anchor("anchor-by", json!("word"), false)]
#[case::unmoved_anchor("anchor-align", json!([0, 0]), true)]
#[case::each_paints("paint-across", json!("each"), true)]
#[case::fills_over("paint-across", json!("fills-over"), false)]
#[case::font_kerning("kerning", json!("font"), true)]
#[case::no_kerning("kerning", json!("none"), false)]
#[case::no_pairs("optical-pairs", json!({}), true)]
#[case::a_pair("optical-pairs", json!({"AT": -80}), false)]
#[case::normal_script("script", json!("normal"), true)]
#[case::superscript("script", json!("superscript"), false)]
#[case::subscript("script", json!("subscript"), false)]
#[case::latin_composer("composer", json!("latin"), true)]
#[case::multi_script_composer("composer", json!("multi-script"), false)]
#[case::layer_font("font", json!("Inter 40"), false)]
#[case::layer_fill("fill", json!([0, 0, 0, 0]), false)]
fn a_key_is_at_its_default_only_when_setting_it_changes_nothing(
    #[case] name: &str,
    #[case] value: Json,
    #[case] default: bool,
) {
    assert_eq!(style_key(name).unwrap().is_default(&value), default);
}

#[test]
fn only_font_and_fill_are_set_on_the_layer() {
    let on_layer: Vec<&str> = STYLE_KEYS
        .iter()
        .filter(|k| k.on_layer)
        .map(|k| k.name)
        .collect();
    assert_eq!(on_layer, ["font", "fill"]);
}

#[rstest]
#[case::a_language("tr", true)]
#[case::with_a_region("pt-BR", true)]
#[case::with_a_script("zh-Hant-TW", true)]
#[case::a_word("turkish", false)]
#[case::empty("", false)]
#[case::underscores("tr_TR", false)]
fn a_language_is_a_tag(#[case] tag: &str, #[case] valid: bool) {
    let mut style = CharacterStyle::new("Inter 40".parse().unwrap(), [1.0; 4]);
    let set = match &style_key("lang").unwrap().set {
        Setter::Character(set) => set(&mut style, &json!(tag)),
        Setter::Paragraph(_) | Setter::Text(_) => unreachable!("a character key"),
    };
    assert_eq!(set.is_ok(), valid, "{set:?}");
    assert_eq!(style.lang.as_deref(), valid.then_some(tag));
}

/// What the style of a text that has `written` for `name` is, or why not.
fn whole(name: &str, written: Json) -> std::result::Result<WholeStyle, String> {
    let mut whole = WholeStyle::default();
    let Setter::Text(set) = &style_key(name).unwrap().set else {
        panic!("a key of the whole text");
    };
    set(&mut whole, &written)
        .map(|()| whole)
        .map_err(|e| e.to_string())
}

#[test]
fn a_box_is_read_with_what_it_does_not_state() {
    let boxed = whole(
        "box",
        json!({"around": "word", "fill": "#FF0000", "round": 4}),
    )
    .unwrap()
    .boxed
    .unwrap();
    assert_eq!(boxed.around, BoxAround::Word);
    assert_eq!((boxed.pad, boxed.round), ([0.0; 2], 4.0));
    assert_eq!(boxed.fill, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(boxed.stroke[3], 0.0);
    assert_eq!(boxed.matrix, [1.0, 0.0, 0.0, 1.0]);
    let turned = whole("box", json!({"matrix": [0, 1, -1, 0]})).unwrap();
    assert_eq!(turned.boxed.unwrap().matrix, [0.0, 1.0, -1.0, 0.0]);
}

#[test]
fn the_stops_of_a_gradient_lie_evenly_or_where_they_say() {
    let of = |stops: Json| {
        let gradient = whole("gradient", json!({ "stops": stops }))
            .unwrap()
            .gradient;
        let stops = gradient.unwrap().stops;
        stops.iter().map(|(offset, _)| *offset).collect::<Vec<_>>()
    };
    assert_eq!(of(json!(["#000", "#FFF", "#000"])), [0.0, 0.5, 1.0]);
    assert_eq!(of(json!([[0.75, "#000"], [0.25, "#FFF"]])), [0.25, 0.75]);
}

#[rstest]
#[case::no_box("box", json!("red"))]
#[case::no_such_key("box", json!({"radius": 3}))]
#[case::a_pad_of_one("box", json!({"pad": 3}))]
#[case::less_than_no_round("box", json!({"round": -1}))]
#[case::a_matrix_of_three("box", json!({"matrix": [1, 0, 0]}))]
#[case::a_matrix_of_words("box", json!({"matrix": [1, 0, 0, "one"]}))]
#[case::no_gradient("gradient", json!(["#000", "#FFF"]))]
#[case::one_stop("gradient", json!({"stops": ["#000"]}))]
#[case::of_nothing("gradient", json!({"stops": ["#000", "#FFF"], "of": "shadow"}))]
fn what_is_no_box_or_gradient_is_refused(#[case] name: &str, #[case] written: Json) {
    assert!(whole(name, written).is_err());
}
