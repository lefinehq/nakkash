//! Unit tests for `src/ask.rs`: how an ask becomes a query, and how it
//! prints.

use rstest::rstest;

use super::*;

fn ask(name: &str, weight: f32, slant: Slant) -> FontAsk {
    FontAsk {
        name: name.into(),
        weight,
        slant,
    }
}

#[rstest]
#[case::a_postscript_name_the_set_has(
    ask("InterVariable-Bold", 400.0, Slant::Normal),
    FontQuery::PostScript("InterVariable-Bold".into())
)]
#[case::a_family(
    ask("Inter Variable", 500.0, Slant::Italic),
    FontQuery::Family { family: "Inter Variable".into(), weight: 500.0, slant: Slant::Italic }
)]
#[case::its_style_in_another_case(
    ask("InterVariable-Semibold", 400.0, Slant::Normal),
    FontQuery::PostScript("InterVariable-SemiBold".into())
)]
#[case::its_style_in_two_words(
    ask("Inter Variable Semi Bold", 400.0, Slant::Normal),
    FontQuery::PostScript("InterVariable-SemiBold".into())
)]
#[case::its_style_in_two_words_and_slanted(
    ask("InterVariableItalic-extra_bold", 400.0, Slant::Normal),
    FontQuery::PostScript("InterVariableItalic-ExtraBold".into())
)]
#[case::a_family_that_is_a_face_spelt_otherwise_keeps_its_weight(
    ask("intervariable", 500.0, Slant::Normal),
    FontQuery::Family { family: "intervariable".into(), weight: 500.0, slant: Slant::Normal }
)]
#[case::a_postscript_name_the_set_lacks(
    ask("IBMPlexMono-Medium", 400.0, Slant::Normal),
    FontQuery::Family { family: "IBMPlexMono-Medium".into(), weight: 400.0, slant: Slant::Normal }
)]
fn an_ask_is_a_postscript_name_when_the_set_has_it_else_a_family(
    #[case] ask: FontAsk,
    #[case] query: FontQuery,
) {
    assert_eq!(ask.query(&FontSet::builtin()), query);
}

#[rstest]
#[case::upright(ask("IBM Plex Mono", 500.0, Slant::Normal), "IBM Plex Mono 500")]
#[case::italic(ask("Inter", 700.0, Slant::Italic), "Inter 700 italic")]
#[case::oblique(ask("Inter", 400.0, Slant::Oblique), "Inter 400 oblique")]
fn an_ask_prints_as_its_name_weight_and_slant(#[case] ask: FontAsk, #[case] text: &str) {
    assert_eq!(ask.to_string(), text);
}

#[test]
fn a_face_named_letter_for_letter_wins_over_one_spelt_otherwise() {
    let builtin = FontSet::builtin();
    let semibold = builtin.named("InterVariable-SemiBold").unwrap();
    let mut spelt = semibold.clone();
    spelt.postscript_name = "InterVariable-Semibold".into();
    let mut fonts = FontSet::new();
    fonts.extend([semibold.clone(), spelt]);
    for name in ["InterVariable-SemiBold", "InterVariable-Semibold"] {
        let found = fonts.lookup(&ask(name, 400.0, Slant::Normal)).unwrap();
        assert_eq!(fonts.faces()[found].postscript_name, name);
    }
    // Of faces that are both spelt otherwise, the first.
    let found = fonts.lookup(&ask("InterVariable-SEMIBOLD", 400.0, Slant::Normal));
    assert_eq!(found.unwrap(), 0);
}
