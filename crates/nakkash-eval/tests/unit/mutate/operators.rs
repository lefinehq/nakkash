//! Unit tests for `src/mutate/operators.rs`: one case per operator, the
//! text each mutation leaves; nothing inside `unsafe` or test code.

use rstest::rstest;

use super::*;
use crate::mutate::{apply, mutations_in};
use crate::source::tests::repo;

/// The texts the mutations of operator `id` leave of `text`.
fn mutated(id: Id, text: &str) -> Vec<String> {
    let operator = operator(id).unwrap();
    let file = repo("src/lib.rs");
    let mutations = mutations_in(text, &file, "fx", &[operator]).unwrap();
    mutations
        .iter()
        .map(|m| apply(text, &m.edits).unwrap())
        .collect()
}

/// `1.5` nudged, as the literal operator writes it.
fn nudged_float() -> String {
    format!("{:?}", 1.5f64 * (1.0 + 2f64.powi(-20)))
}

#[rstest]
#[case::literal(Id::Literal, "fn f() -> u32 { 3 }", vec!["fn f() -> u32 { 2 }".to_owned()])]
#[case::literal_zero(Id::Literal, "fn f() -> u8 { 0u8 }", vec!["fn f() -> u8 { 1u8 }".to_owned()])]
#[case::literal_float(Id::Literal, "fn f() -> f32 { 1.5f32 }", vec![format!("fn f() -> f32 {{ {}f32 }}", nudged_float())])]
#[case::compare(Id::Compare, "fn f(a: u8) -> bool { a < 3 }", vec!["fn f(a: u8) -> bool { a <= 3 }".to_owned()])]
#[case::compare_equal(Id::Compare, "fn f(a: u8) -> bool { a == 3 }", vec!["fn f(a: u8) -> bool { a != 3 }".to_owned()])]
#[case::arith(Id::Arith, "fn f(a: u8) -> u8 { a * 3 }", vec!["fn f(a: u8) -> u8 { a / 3 }".to_owned()])]
#[case::swap_args(Id::SwapArgs, "fn f() { g(a, b); }", vec!["fn f() { g(b, a); }".to_owned()])]
#[case::swap_equal_args(Id::SwapArgs, "fn f() { g(a, a); }", vec![])]
#[case::delete_stmt(
    Id::DeleteStmt,
    "fn f(x: &mut u8) { *x += 1; g(); let y = 2; }",
    vec!["fn f(x: &mut u8) {  g(); let y = 2; }".to_owned(), "fn f(x: &mut u8) { *x += 1;  let y = 2; }".to_owned()]
)]
#[case::const_eval(Id::ConstEval, "const N: u32 = 4 * 2;", vec!["const N: u32 = 3 * 2;".to_owned(), "const N: u32 = 4 * 1;".to_owned()])]
#[case::const_fn(Id::ConstEval, "const fn f() -> u8 { 9 }", vec!["const fn f() -> u8 { 8 }".to_owned()])]
#[case::not_literal_in_const(Id::Literal, "const fn f() -> u8 { 9 }", vec![])]
#[case::table(Id::Table, "static T: [u8; 2] = [5, 6];", vec!["static T: [u8; 2] = [4, 6];".to_owned(), "static T: [u8; 2] = [5, 5];".to_owned()])]
#[case::not_const_eval_in_a_table(Id::ConstEval, "static T: [u8; 2] = [5, 6];", vec![])]
#[case::never_inside_unsafe(Id::Literal, "fn f(p: *const u8) -> u8 { unsafe { *p + 1 } }", vec![])]
#[case::never_arith_inside_unsafe(Id::Arith, "fn f(p: *const u8) -> u8 { unsafe { *p + 1 } }", vec![])]
#[case::never_in_an_unsafe_fn(Id::Literal, "unsafe fn f() -> u8 { 1 }", vec![])]
#[case::never_in_tests(Id::SwapArgs, "#[cfg(test)]\nmod t { fn f() { g(1, 2); } }\n#[test]\nfn h() { g(1, 2); }", vec![])]
#[case::never_an_array_length(Id::Literal, "fn f() -> [u8; 4] { [0; 4] }", vec!["fn f() -> [u8; 4] { [1; 4] }".to_owned()])]
fn each_operator_makes_its_edit(#[case] id: Id, #[case] text: &str, #[case] expected: Vec<String>) {
    assert_eq!(mutated(id, text), expected);
}

#[test]
fn a_shadowing_method_is_a_new_inherent_method_of_the_type() {
    let text = "struct S<T>(T);\ntrait Tr { fn m(&self) -> u8; }\nimpl<T: Copy> Tr for S<T> { fn m(&self) -> u8 { 1 } }\n";
    let mutated = mutated(Id::Shadow, text);
    assert_eq!(mutated.len(), 1);
    let file = syn::parse_file(&mutated[0]).unwrap();
    let inherent: Vec<String> = (file.items.iter())
        .filter_map(|item| match item {
            syn::Item::Impl(i) if i.trait_.is_none() => Some(i.to_token_stream().to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(inherent.len(), 1);
    assert!(
        inherent[0].contains("impl < T : Copy > S < T >"),
        "{}",
        inherent[0]
    );
    assert!(
        inherent[0].contains("pub fn m (& self) -> u8"),
        "{}",
        inherent[0]
    );
}

#[test]
fn every_operator_of_the_rules_is_in_the_table() {
    let rules = crate::rules::Rules::compiled().unwrap();
    for id in &rules.mutate.operators {
        assert!(operator(*id).is_some(), "{id:?}");
    }
    assert_eq!(OPERATORS.len(), rules.mutate.operators.len());
}
