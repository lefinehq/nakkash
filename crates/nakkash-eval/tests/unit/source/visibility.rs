//! Unit tests for `src/source/items/visibility.rs`: every visibility in an
//! item, at any depth, is made private in its bare tokens, and nothing
//! else of it changes.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

/// The bare tokens of the item `text`, as they print.
fn item(text: &str) -> String {
    bare(&syn::parse_str::<syn::Item>(text).unwrap()).to_string()
}

#[rstest]
#[case::a_function("pub fn f() -> u8 { 1 }", "fn f() -> u8 { 1 }")]
#[case::in_the_crate("pub(crate) fn f() {}", "fn f() {}")]
#[case::in_a_path("pub(in crate::a) struct S;", "struct S;")]
#[case::fields(
    "pub struct S { pub x: u8, pub(super) y: u8, z: u8 }",
    "struct S { x: u8, y: u8, z: u8 }"
)]
#[case::a_tuple_struct("pub struct S(pub u8, u16);", "struct S(u8, u16);")]
#[case::an_enum("pub enum E { A { x: u8 }, B }", "enum E { A { x: u8 }, B }")]
#[case::a_re_export("pub use crate::a::b;", "use crate::a::b;")]
#[case::a_nested_item(
    "fn f() { pub struct Inner { pub x: u8 } }",
    "fn f() { struct Inner { x: u8 } }"
)]
#[case::an_inline_module("pub mod m { pub fn g() {} }", "mod m { fn g() {} }")]
fn every_visibility_is_made_private(#[case] text: &str, #[case] private: &str) {
    assert_eq!(item(text), item(private));
}

#[rstest]
#[case::a_body("pub fn f() -> u8 { 1 }", "pub fn f() -> u8 { 2 }")]
#[case::a_name("pub fn f() {}", "pub fn g() {}")]
#[case::a_field_type("pub struct S { pub x: u8 }", "pub struct S { pub x: u16 }")]
#[case::an_attribute("pub fn f() {}", "#[inline] pub fn f() {}")]
fn what_the_code_is_stays(#[case] one: &str, #[case] other: &str) {
    assert_ne!(item(one), item(other));
}

#[test]
fn items_of_impls_and_traits_and_headers_are_made_private_too() {
    let member = |text: &str| bare(&syn::parse_str::<syn::ImplItem>(text).unwrap()).to_string();
    assert_eq!(member("pub fn f(&self) {}"), member("fn f(&self) {}"));
    assert_eq!(
        member("pub(crate) const N: u8 = 1;"),
        member("const N: u8 = 1;")
    );
    let declared = |text: &str| bare(&syn::parse_str::<syn::ItemTrait>(text).unwrap()).to_string();
    assert_eq!(declared("pub trait T {}"), declared("trait T {}"));
    let module = |text: &str| bare(&syn::parse_str::<syn::ItemMod>(text).unwrap()).to_string();
    assert_eq!(module("pub(crate) mod m;"), module("mod m;"));
    // A trait's own items have no visibility; theirs print as they are.
    let trait_item =
        |text: &str| bare(&syn::parse_str::<syn::TraitItem>(text).unwrap()).to_string();
    assert_eq!(trait_item("fn f(&self);"), "fn f (& self) ;");
}
