//! Unit tests for `src/rules/unseen.rs`.

use pretty_assertions::assert_eq;
use rstest::rstest;

/// The `unseen` lines of a one-second scene of 30 frames with `layers`, and
/// with the compositions `comps`.
fn unseen(comps: &str, layers: &str) -> Vec<String> {
    let json = format!(
        r#"{{"nakkash":1,"size":"1920x1080","fps":30,"dur":"1s","comps":{{{comps}}},"layers":[{layers}]}}"#
    );
    let document = nakkash_format::parse_document(&json).expect("a scene");
    let scene = document.scene();
    let mut typesetter = nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin());
    let graph = nakkash_scene::compile(scene, &mut typesetter).expect("a graph");
    crate::check(scene, &graph)
        .violations
        .iter()
        .filter(|v| v.code == crate::Code::Unseen)
        .map(ToString::to_string)
        .collect()
}

/// A card in the middle with `keys`.
fn card(keys: &str) -> String {
    format!(r##"{{"id":"card","rect":"100x100","fill":"#FFF","position":[960,540]{keys}}}"##)
}

#[rstest]
#[case::it_shows("", None)]
#[case::after_the_end(r#","span":"2s-3s""#, Some("starts at 60f, the end is at 30f"))]
#[case::from_the_last_frame_on(r#","span":"29f-90f""#, None)]
#[case::see_through(r#","opacity":0"#, Some("opacity 0 at every frame"))]
#[case::see_through_at_first(r#","anim":{"opacity":[[0,0],[29,1]]}"#, None)]
#[case::it_fades_in_after_its_span(
    r#","span":"0f-10f","anim":{"opacity":[[0,0,"hold"],[20,1]]}"#,
    Some("opacity 0 at every frame")
)]
#[case::it_never_comes_on(
    r#","anim":{"position":[[0,[-200,540]],[29,[-60,540]]]}"#,
    Some("off the canvas at every frame")
)]
#[case::it_comes_on(r#","anim":{"position":[[0,[-200,540]],[29,[200,540]]]}"#, None)]
#[case::an_effect_may_bring_it_on(
    r#","anim":{"position":[[0,[-200,540]],[29,[-60,540]]]},"fx":[{"gaussian-blur":40}]"#,
    None
)]
#[case::hidden_on_purpose(r#","hidden":true,"opacity":0"#, None)]
#[case::said_to_be_meant(r#","opacity":0,"check":{"unseen":"intended"}"#, None)]
fn a_layer_no_frame_shows_is_told(#[case] keys: &str, #[case] why: Option<&str>) {
    let found = unseen("", &card(keys));
    let why: Vec<&str> = why.into_iter().collect();
    assert_eq!(found.len(), why.len(), "{found:?}");
    for (line, why) in found.iter().zip(why) {
        assert!(line.starts_with("W unseen card "), "{line}");
        assert!(line.ends_with(why), "{line}");
    }
}

#[rstest]
#[case::a_parent(
    r##"{"id":"kid","rect":"10x10","fill":"#FFF","position":[960,540],"parent":"card"}"##
)]
#[case::a_matte(
    r##"{"id":"kid","rect":"10x10","fill":"#FFF","position":[960,540],"matte":"card alpha"}"##
)]
fn a_layer_others_use_is_not(#[case] other: &str) {
    let found = unseen("", &format!(r#"{},{other}"#, card(r#","opacity":0"#)));
    assert!(found.is_empty(), "{found:?}");
}

/// A composition 20 frames long, shown for 10 of them: what the instance
/// leaves out is its own choice, and what the composition never shows is
/// told.
#[rstest]
#[case::cut_by_the_instance(r#","span":"15f-20f""#, false)]
#[case::past_its_own_end(r#","span":"20f-30f""#, true)]
#[case::faded_in_after_the_cut(r#","anim":{"opacity":[[10,0],[19,1]]}"#, false)]
#[case::see_through_throughout(r#","opacity":0"#, true)]
fn a_layer_in_a_composition_is_judged_by_itself(#[case] keys: &str, #[case] told: bool) {
    let comps = format!(
        r#""c":{{"size":"1920x1080","dur":"20f","layers":[{}]}}"#,
        card(keys)
    );
    let found = unseen(&comps, r#"{"id":"c","comp":"c","span":"0f-10f"}"#);
    assert_eq!(found.len(), usize::from(told), "{found:?}");
}
