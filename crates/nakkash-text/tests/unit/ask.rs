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
