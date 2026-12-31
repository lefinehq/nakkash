//! Unit tests for `src/map/text.rs`: style keys against the scene's defaults.

use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::json;

use super::*;
use crate::test_support::sample_document;

/// The character keys of the sample's style with `change` applied that a
/// scene must write: those not at the format's default.
fn written(change: impl FnOnce(&mut CharacterStyle)) -> Vec<(&'static str, Json)> {
    let mut style = sample_document().characters[0].style.clone();
    change(&mut style);
    character(&style, Platform::Mac)
        .into_iter()
        .filter(|(name, value)| !is_default(name, value))
        .collect()
}

/// The value written for `name`, if any.
fn value_of(keys: &[(&'static str, Json)], name: &str) -> Option<Json> {
    keys.iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.clone())
}

#[rstest]
#[case(Platform::Windows, Some(Outlines::TrueType), json!(10))]
#[case(Platform::Windows, Some(Outlines::Cff), json!(10.35))]
#[case(Platform::Mac, Some(Outlines::TrueType), json!(11))]
#[case(Platform::Mac, Some(Outlines::Cff), json!(11.15))]
#[case(Platform::Other(0), Some(Outlines::Cff), json!(true))]
#[case(Platform::Mac, None, json!(true))]
fn a_faux_italic_leans_as_its_platform_and_outlines_do(
    #[case] platform: Platform,
    #[case] outlines: Option<Outlines>,
    #[case] leans: Json,
) {
    let mut style = sample_document().characters[0].style.clone();
    style.outlines = outlines;
    let upright = character(&style, platform);
    assert_eq!(value_of(&upright, "faux-italic"), Some(json!(false)));
    style.faux_italic = true;
    let leaning = character(&style, platform);
    assert_eq!(value_of(&leaning, "faux-italic"), Some(leans));
}

#[test]
fn a_stroke_of_width_zero_keeps_its_width() {
    let keys = written(|style| style.stroke_width = 0.0);
    assert_eq!(value_of(&keys, "stroke-width"), Some(json!(0)));
}

#[test]
fn a_stroke_at_the_default_width_leaves_the_width_out() {
    let keys = written(|style| style.stroke_width = 1.0);
    assert_eq!(value_of(&keys, "stroke-width"), None);
    assert!(value_of(&keys, "stroke").is_some());
}

#[test]
fn no_stroke_writes_nothing_about_strokes() {
    let keys = written(|style| style.stroke = None);
    assert_eq!(value_of(&keys, "stroke"), None);
    assert_eq!(value_of(&keys, "stroke-width"), None);
}

#[rstest]
#[case::left("left", true)]
#[case::centre("center", false)]
fn only_paragraph_keys_off_their_default_are_written(#[case] align: &str, #[case] left_out: bool) {
    let mut style = sample_document().paragraphs[0].style;
    style.justification = match align {
        "left" => Justification::Left,
        _ => Justification::Center,
    };
    style.first_line_indent = 12.0;
    let keys = paragraph(&style);
    assert_eq!(keys.get("align").is_none(), left_out);
    assert_eq!(keys.get("indent-first"), Some(&json!(12)));
    assert_eq!(keys.get("space-after"), None);
    assert_eq!(keys.get("composer"), None);
}

#[rstest]
#[case::latin(Composer::Latin, None)]
#[case::unknown(Composer::Other(9), None)]
#[case::multi_script(Composer::MultiScript, Some(json!("multi-script")))]
fn only_the_multi_script_composer_is_written(
    #[case] composer: Composer,
    #[case] expected: Option<Json>,
) {
    let mut style = sample_document().paragraphs[0].style;
    style.composer = composer;
    let keys = paragraph(&style);
    assert_eq!(keys.get("composer").cloned(), expected);
}

/// The sample document with its one run split into `ranges`, the later
/// ones in a bigger size.
fn split_document(ranges: &[std::ops::Range<usize>]) -> TextDocument {
    let mut document = sample_document();
    let first = document.characters[0].clone();
    document.characters = ranges
        .iter()
        .enumerate()
        .map(|(i, range)| {
            let mut run = first.clone();
            run.range = range.clone();
            if i > 0 {
                run.style.size = 60.0;
            }
            run
        })
        .collect();
    document
}

/// The `runs` written for `document` and the fonts they use.
fn runs_of(document: &TextDocument) -> (Vec<Json>, Vec<String>) {
    let base = &document.characters[0].style;
    let (runs, uses) = runs(
        document,
        base,
        &character(base, Platform::Mac),
        Platform::Mac,
    );
    (runs, uses.into_iter().cloned().collect())
}

#[test]
fn a_later_run_that_differs_writes_what_differs_and_its_character_range() {
    let (runs, uses) = runs_of(&split_document(&[0..6, 6..11]));
    assert_eq!(runs, [json!({"font": "Inter-Bold 60", "range": [6, 11]})]);
    assert_eq!(uses, ["Inter-Bold"]);
}

#[test]
fn a_run_covering_no_character_is_left_out() {
    // The project keeps a run for the closing break the text drops: it
    // covers nothing, and a scene's run ranges must cover something.
    let (runs, uses) = runs_of(&split_document(&[0..11, 11..11]));
    assert_eq!(runs, Vec::<Json>::new());
    assert!(uses.is_empty());
}

#[test]
fn an_empty_run_between_two_others_does_not_hide_them() {
    let (runs, _) = runs_of(&split_document(&[0..3, 3..3, 3..11]));
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["range"], json!([3, 11]));
}

#[rstest]
#[case::normal(BaselineOption::Normal, None)]
#[case::superscript(BaselineOption::Superscript, Some("superscript"))]
#[case::subscript(BaselineOption::Subscript, Some("subscript"))]
fn baseline_option_maps_to_script_when_off_default(
    #[case] option: BaselineOption,
    #[case] expected: Option<&str>,
) {
    let keys = written(|style| style.baseline_option = option);
    assert_eq!(value_of(&keys, "script"), expected.map(|v| json!(v)));
    let mut doc = sample_document();
    doc.characters[0].style.baseline_option = option;
    assert!(unsupported_features(&doc).is_empty());
}
