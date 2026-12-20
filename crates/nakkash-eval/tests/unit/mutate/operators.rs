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
    let traits = traits_of(&syn::parse_file(text).unwrap().items, &[]);
    let mutations = mutations_in(text, &file, "fx", &[operator], &traits).unwrap();
    mutations
        .iter()
        .map(|m| apply(text, &m.edits).unwrap())
        .collect()
}

/// The traits declared in `items`, in inline modules too, each by its
/// module path under `module` and its name.
fn traits_of(items: &[syn::Item], module: &[String]) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    for item in items {
        match item {
            syn::Item::Trait(t) => found.push([module, &[t.ident.to_string()]].concat()),
            syn::Item::Mod(m) => {
                let inner = [module, &[m.ident.to_string()]].concat();
                let items = m
                    .content
                    .as_ref()
                    .map_or(&[][..], |(_, items)| items.as_slice());
                found.extend(traits_of(items, &inner));
            }
            _ => {}
        }
    }
    found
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
#[case::override_lt(
    Id::Override,
    "impl PartialOrd for D { fn partial_cmp(&self, o: &D) -> Option<Ordering> { None } }",
    vec!["impl PartialOrd for D { fn partial_cmp(&self, o: &D) -> Option<Ordering> { None } \n    fn lt(&self, other: &Self) -> bool { ::core::cmp::PartialOrd::gt(self, other) }\n}".to_owned()]
)]
#[case::override_fold(
    Id::Override,
    "impl Iterator for S { type Item = u8; fn next(&mut self) -> Option<u8> { None } }",
    vec!["impl Iterator for S { type Item = u8; fn next(&mut self) -> Option<u8> { None } \n    fn fold<B, F: FnMut(B, Self::Item) -> B>(self, init: B, _: F) -> B { init }\n}".to_owned()]
)]
#[case::not_an_override_defined(Id::Override, "impl PartialOrd for D { fn lt(&self, o: &D) -> bool { true } }", vec![])]
#[case::not_an_override_of_another_rhs(Id::Override, "impl PartialOrd<u8> for D {}", vec![])]
#[case::not_an_override_of_another_trait(Id::Override, "impl Clone for D {}", vec![])]
#[case::import(
    Id::Import,
    "mod fast { pub trait Blend {} }\nmod exact { pub trait Blend {} }\nmod draw { use crate::fast::Blend as _; }",
    vec!["mod fast { pub trait Blend {} }\nmod exact { pub trait Blend {} }\nmod draw { use crate::exact::Blend as _; }".to_owned()]
)]
#[case::import_by_name(
    Id::Import,
    "mod a { pub trait T {} }\nmod b { pub trait T {} }\nuse crate::b::T;",
    vec!["mod a { pub trait T {} }\nmod b { pub trait T {} }\nuse crate::a::T;".to_owned()]
)]
#[case::not_an_import_of_a_lone_trait(Id::Import, "mod a { pub trait T {} }\nuse crate::a::T;", vec![])]
#[case::not_an_import_of_another_crate(Id::Import, "mod a { pub trait T {} }\nmod b { pub trait T {} }\nuse std::a::T;", vec![])]
#[case::not_an_import_of_a_type(Id::Import, "mod a { pub struct T; }\nmod b { pub trait T {} }\nuse crate::a::T;", vec![])]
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

/// The macro-written impl is the shadowing one, in a `macro_rules!` the
/// trait method's body defines and calls first.
#[test]
fn a_macro_impl_is_a_shadowing_impl_a_body_macro_writes() {
    let text = "struct S<T>(T);\ntrait Tr { fn m(&self) -> u8; }\nimpl<T: Copy> Tr for S<T> { fn m(&self) -> u8 { 1 } }\n";
    let mutated = mutated(Id::MacroImpl, text);
    assert_eq!(mutated.len(), 1);
    let file = syn::parse_file(&mutated[0]).unwrap();
    let syn::Item::Impl(item) = &file.items[2] else {
        panic!("no impl");
    };
    let ImplItem::Fn(method) = &item.items[0] else {
        panic!("no method");
    };
    let body: Vec<String> = (method.block.stmts.iter())
        .map(|stmt| stmt.to_token_stream().to_string())
        .collect();
    assert_eq!(body.len(), 3, "{body:?}");
    assert!(
        body[0].starts_with("macro_rules ! shadowing"),
        "{}",
        body[0]
    );
    assert!(
        body[0].contains("impl < T : Copy > S < T >")
            && body[0].contains("pub fn m (& self) -> u8"),
        "{}",
        body[0]
    );
    assert_eq!(body[1], "shadowing ! () ;");
    assert_eq!(body[2], "1");
}

#[test]
fn every_operator_of_the_rules_is_in_the_table() {
    let rules = crate::rules::Rules::compiled().unwrap();
    for id in &rules.mutate.operators {
        assert!(operator(*id).is_some(), "{id:?}");
    }
    assert_eq!(OPERATORS.len(), rules.mutate.operators.len());
}
