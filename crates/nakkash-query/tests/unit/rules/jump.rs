//! Unit tests for `src/rules/jump.rs`, through `check`.

use pretty_assertions::assert_eq;
use rstest::rstest;

/// The `jump` lines of a one-second scene at 30 fps, 1080 px tall, of a
/// card with `anim` on its `x` and `keys` of its own.
fn jumps(anim: &str, keys: &str) -> Vec<String> {
    let json = format!(
        r##"{{"nakkash":1,"size":"1920x1080","fps":30,"dur":"1s","layers":[
            {{"id":"card","rect":"100x100","fill":"#FFF","position":[300,540],"anim":{{"x":{anim}}}{keys}}}]}}"##
    );
    let document = nakkash_format::parse_document(&json).expect("a scene");
    let mut typesetter = nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin());
    let graph = nakkash_scene::compile(document.scene(), &mut typesetter).expect("a graph");
    crate::check(document.scene(), &graph)
        .violations
        .iter()
        .filter(|v| v.code == crate::Code::Jump)
        .map(ToString::to_string)
        .collect()
}

#[rstest]
#[case::two_keys_that_do_not_meet(
    "[[0,300],[14,328],[15,388],[29,416]]",
    "",
    Some("15-15f 30x >6")
)]
#[case::blur_does_not_hide_it(
    "[[0,300],[14,328],[15,388],[29,416]]",
    r#","mblur":true"#,
    Some("15-15f 30x >6")
)]
#[case::six_times_its_neighbours("[[0,300],[14,328],[15,340],[29,368]]", "", None)]
#[case::too_short_to_see("[[0,300],[14,302.8],[15,310],[29,312.8]]", "", None)]
#[case::an_ease("\"300 -> 1200 @0-20f in-out-cubic\"", "", None)]
#[case::a_sharp_arrival("\"300 -> 900 @5-8f out-expo\"", "", None)]
#[case::an_overshoot("\"300 -> 900 @5-20f out-back\"", "", None)]
#[case::a_hold_at_rest(r#"[[0,300,"hold"],[15,900,"hold"]]"#, "", None)]
#[case::a_move_that_starts_with_a_cut(r#"[[0,300,"hold"],[15,900],[29,928]]"#, "", None)]
#[case::said_to_be_meant(
    "[[0,300],[14,328],[15,388],[29,416]]",
    r#","check":{"jump":"intended"}"#,
    None
)]
fn a_step_far_longer_than_its_neighbours_is_told(
    #[case] anim: &str,
    #[case] keys: &str,
    #[case] found: Option<&str>,
) {
    let expected: Vec<String> = found.iter().map(|f| format!("W jump card {f}")).collect();
    assert_eq!(jumps(anim, keys), expected);
}
