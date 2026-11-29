//! Unit tests for `src/select/names.rs`: a name reaches the functions that
//! name any item holding it, through types, consts, `const fn`s, `use`s
//! and opaque code, but stops at functions and impl headers.

use rstest::rstest;

use super::*;
use crate::source::items::index;
use crate::source::tests::{library, tree};

/// A crate whose items hold one another.
const HOLDERS: &str = r#"
pub struct Inner { pub width: u32 }
pub struct Outer { pub inner: Inner }
pub type Alias = Outer;
pub enum Choice { Wide(Alias), Narrow }
impl Outer {
    pub fn area(&self) -> u32 { 1 }
}
impl Default for Inner {
    fn default() -> Inner { Inner { width: 1 } }
}
pub fn draw(choice: &Choice) -> u32 { 2 }
pub fn narrow() -> u32 { match pick() { Narrow => 1, _ => 0 } }
pub fn unrelated() -> u32 { 3 }
pub fn calls_draw() -> u32 { draw(&make()) }

pub const TABLE: [u32; 2] = [1, 2];
pub const fn first() -> u32 { TABLE[0] }
pub const DERIVED: u32 = first();
pub fn lookup(i: usize) -> u32 { TABLE[i] }
pub fn derived() -> u32 { DERIVED }
use self::Choice as Picked;
pub fn picked(p: Picked) {}
thread_local! { static CACHE: Vec<Alias> = Vec::new(); }
pub fn cached() -> usize { CACHE.with(|c| c.len()) }
"#;

/// The names of the items `names` reach in [`HOLDERS`].
fn reached(name: &str, names: &[&str]) -> Vec<String> {
    let index = index(&tree(name, &[("src/lib.rs", HOLDERS)]), &[library()]).unwrap();
    let names = names.iter().map(|name| Ident::new(*name)).collect();
    let reached = close(&names, &index);
    let mut found: Vec<String> = (reached.items.iter())
        .filter_map(|at| index.items[*at].key.path.name.clone())
        .collect();
    found.extend(
        reached
            .unmodelled
            .iter()
            .map(|at| format!("{}!", index.unmodelled[*at].key)),
    );
    found.sort();
    found.dedup();
    found
}

/// `names` as owned strings, sorted.
fn sorted(names: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_struct_field_reaches_fns_through_the_types_that_hold_it() {
    assert_eq!(
        reached("names-field", &["Inner", "width"]),
        sorted(&[
            "Inner",
            "Outer",
            "Alias",
            "Choice",
            "area",
            "default",
            "draw",
            "narrow",
            "picked",
            "fx::thread_local!",
            "cached"
        ]),
        "a function is a leaf: `calls_draw` names `draw`, not the types"
    );
}

#[test]
fn a_const_table_reaches_the_fns_that_name_it() {
    assert_eq!(
        reached("names-table", &["TABLE"]),
        sorted(&["TABLE", "first", "DERIVED", "lookup", "derived"])
    );
}

#[rstest]
#[case::a_variant_reaches_its_users_without_the_enum("names-variant", &["Narrow"], &["Choice", "draw", "narrow", "picked"])]
#[case::a_function_name_reaches_its_callers_only("names-leaf", &["draw"], &["draw", "calls_draw"])]
#[case::an_unknown_name_reaches_nothing("names-none", &["nowhere"], &[])]
fn a_name_reaches_what_names_it(
    #[case] name: &str,
    #[case] names: &[&str],
    #[case] expected: &[&str],
) {
    assert_eq!(reached(name, names), sorted(expected));
}
