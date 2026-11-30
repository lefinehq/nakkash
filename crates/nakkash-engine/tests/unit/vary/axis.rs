use rstest::rstest;

use super::*;

/// A spec with `axes` added, or the error.
fn added(axes: &[&str]) -> Result<Spec> {
    let mut spec = Spec::default();
    let axes: Vec<String> = axes.iter().map(|a| (*a).to_owned()).collect();
    spec.add_axes(&axes).map(|()| spec)
}

#[rstest]
#[case::palette(Axis::Palette, SCHEMES.to_vec())]
#[case::type_pairs(Axis::Type, vec!["contrast", "same"])]
#[case::pace(Axis::Pace, vec!["snappy", "calm"])]
#[case::format(Axis::Format, ASPECTS.map(|(name, ..)| name).to_vec())]
#[case::look(Axis::Look, LOOKS.to_vec())]
#[case::copy(Axis::Copy, vec![LONG])]
fn an_axis_takes_the_names_of_the_engines_own_table(#[case] axis: Axis, #[case] names: Vec<&str>) {
    assert_eq!(axis.takes().names, names);
}

#[rstest]
#[case::look(Axis::Look, "look[=aurora|riso|ember]")]
#[case::palette(Axis::Palette, "palette[=rotate|analogous|complementary|invert]")]
#[case::pace(Axis::Pace, "pace=snappy|calm")]
#[case::format(Axis::Format, "format[=9:16|16:9|1:1|4:5|5:4|<w>x<h>]")]
#[case::copy(Axis::Copy, "copy=long|<text>")]
#[case::rows(Axis::Rows, "rows=<file>")]
#[case::look_fonts(Axis::LookFonts, "look-fonts=<dir>")]
fn the_usage_is_written_from_the_table(#[case] axis: Axis, #[case] usage: &str) {
    assert_eq!(axis.usage(), usage);
}

#[test]
fn the_help_names_every_axis_with_its_usage() {
    let help = Axis::help();
    for axis in Axis::VARIANTS {
        assert!(
            help.contains(&format!("`{}`", axis.usage())),
            "{axis:?}: {help}"
        );
        assert_eq!(Axis::from_str(axis.name()).ok(), Some(*axis));
    }
}

#[test]
fn a_repeated_axis_offers_each_value_as_a_choice() {
    let spec = added(&[
        "format=9:16",
        "format=1:1",
        "look=riso,ember",
        "look=aurora",
    ])
    .expect("a spec");
    assert_eq!(spec.format.expect("format").sizes, ["9:16", "1:1"]);
    assert_eq!(spec.look.expect("look").looks, ["riso", "ember", "aurora"]);
}

#[test]
fn pairings_and_paces_are_choices_too() {
    let spec = added(&["type=contrast", "type=same", "pace=calm,snappy"]).expect("a spec");
    assert_eq!(
        spec.typeface.expect("type").pairs,
        [Pairs::Contrast, Pairs::Same]
    );
    assert_eq!(
        spec.timing.expect("timing").pace,
        [Pace::Calm, Pace::Snappy]
    );
}

#[test]
fn folders_and_brand_colours_add_up() {
    let spec = added(&[
        "brand=#0F62FE,#E63946",
        "brand=#101820",
        "fonts=a",
        "fonts=b",
    ])
    .expect("a spec");
    let palette = spec.palette.expect("palette");
    assert_eq!(palette.brand, ["#0F62FE", "#E63946", "#101820"]);
    // The brand scheme is offered once, however many colours.
    assert_eq!(palette.schemes, [BRAND]);
    assert_eq!(
        spec.typeface.expect("type").fonts,
        [PathBuf::from("a"), PathBuf::from("b")]
    );
}

#[test]
fn a_bare_axis_offers_every_name() {
    let spec = added(&["palette", "format", "look"]).expect("a spec");
    assert!(spec.palette.expect("palette").schemes.is_empty());
    assert!(spec.format.expect("format").sizes.is_empty());
    assert!(spec.look.expect("look").looks.is_empty());
}

#[test]
fn an_axis_that_takes_one_value_replaces_the_spec_files() {
    let mut spec = Spec {
        typeface: Some(TypeSpec {
            copy: Some("Old".into()),
            ..TypeSpec::default()
        }),
        ..Spec::default()
    };
    spec.add_axes(&["copy=New, and longer".into()])
        .expect("added");
    // Free text is one value, commas and all.
    assert_eq!(
        spec.typeface.expect("type").copy.as_deref(),
        Some("New, and longer")
    );
}

#[rstest]
#[case::no_axis(&["colour=red"], Kind::Invalid)]
#[case::not_a_look(&["look=chrome"], Kind::Invalid)]
#[case::not_a_look_in_a_list(&["look=riso,acid"], Kind::Invalid)]
#[case::not_a_scheme(&["palette=duotone"], Kind::Invalid)]
#[case::not_a_pace(&["pace=fast"], Kind::Invalid)]
#[case::not_a_tempo(&["bpm=fast"], Kind::Invalid)]
#[case::pace_needs_a_value(&["pace"], Kind::Missing)]
#[case::copy_given_twice(&["copy=long", "copy=Hello"], Kind::Invalid)]
#[case::rows_given_twice(&["rows=a.csv", "rows=b.csv"], Kind::Invalid)]
fn an_axis_the_engine_does_not_take_is_refused(#[case] axes: &[&str], #[case] kind: Kind) {
    let error = added(axes).expect_err("refused");
    assert_eq!(error.kind, kind, "{error}");
}

#[test]
fn the_errors_name_what_the_axis_takes() {
    let errors: Vec<String> = [
        &["colour=red"][..],
        &["look=chrome"],
        &["pace"],
        &["copy=long", "copy=Hello"],
    ]
    .iter()
    .map(|axes| added(axes).expect_err("refused").to_string())
    .collect();
    insta::assert_snapshot!("axis_errors", errors.join("\n"));
}

#[test]
fn a_spec_files_scheme_or_look_is_checked_as_the_axis_is() {
    let spec: Spec =
        serde_json::from_str(r#"{"palette":{"schemes":["duotone"]}}"#).expect("a spec");
    assert_eq!(spec.check_names().expect_err("refused").kind, Kind::Invalid);
    let spec: Spec = serde_json::from_str(r#"{"look":{"looks":["acid"]}}"#).expect("a spec");
    assert_eq!(spec.check_names().expect_err("refused").kind, Kind::Invalid);
    let spec: Spec =
        serde_json::from_str(r##"{"palette":{"schemes":["brand","invert"],"brand":["#0F62FE"]}}"##)
            .expect("a spec");
    spec.check_names().expect("brand and invert are schemes");
}

#[rstest]
#[case::one(r#"{"type":{"pairs":"contrast"},"timing":{"pace":"calm"}}"#)]
#[case::many(r#"{"type":{"pairs":["contrast"]},"timing":{"pace":["calm"]}}"#)]
fn a_spec_file_writes_a_choice_once_or_as_a_list(#[case] json: &str) {
    let spec: Spec = serde_json::from_str(json).expect("a spec");
    assert_eq!(spec.typeface.expect("type").pairs, [Pairs::Contrast]);
    assert_eq!(spec.timing.expect("timing").pace, [Pace::Calm]);
}

#[test]
fn a_spec_file_refuses_a_pairing_the_engine_does_not_have() {
    assert!(serde_json::from_str::<Spec>(r#"{"type":{"pairs":"loud"}}"#).is_err());
}

#[rstest]
#[case(0, Some(&'a'))]
#[case(1, Some(&'b'))]
#[case(2, Some(&'c'))]
#[case(3, Some(&'a'))]
#[case(7, Some(&'b'))]
fn choices_are_taken_in_turn(#[case] turn: usize, #[case] taken: Option<&char>) {
    assert_eq!(in_turn(&['a', 'b', 'c'], turn), taken);
}

#[test]
fn no_choices_take_nothing() {
    assert_eq!(in_turn::<char>(&[], 3), None);
}
