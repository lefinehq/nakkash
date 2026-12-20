//! Unit tests for `src/compiled/names.rs`: Rust symbols are named without
//! the hashes and disambiguators a build adds, made-up local names are
//! anonymous, and other names are kept.

use rstest::rstest;

use super::*;

/// The compiled table.
fn table() -> Table {
    Table::compiled().unwrap()
}

#[test]
fn two_builds_name_a_v0_symbol_alike() {
    // One function, mangled by two builds with other crate disambiguators
    // (and on macOS with the leading underscore).
    let one = "_RNvNtCs5cRQ9zZ0GG6_14nakkash_engine9admission4note";
    let two = "__RNvNtCsbf0PbXY7sn4_14nakkash_engine9admission4note";
    assert_eq!(function(one), function(two));
    assert_eq!(function(one), "nakkash_engine::admission::note");
    assert_eq!(
        name(two, false, &table()),
        Name::Stable("nakkash_engine::admission::note".into())
    );
}

#[test]
fn a_legacy_symbol_drops_its_hash() {
    let name = name("__ZN3foo3bar17h05af221e174051e9E", true, &table());
    assert_eq!(name, Name::Stable("foo::bar".into()));
}

#[rstest]
#[case::anon_constant("l_anon.0123.4")]
#[case::section_start("ltmp3")]
#[case::constant_pool("lCPI12_0")]
#[case::unwind_table("GCC_except_table42")]
#[case::elf_label(".Lanon.fad5.1")]
#[case::alloc("alloc_8f2a")]
fn made_up_local_names_are_anonymous(#[case] raw: &str) {
    assert_eq!(name(raw, true, &table()), Name::Anonymous);
    // The same name on a global symbol is the link's to resolve.
    assert_eq!(name(raw, false, &table()), Name::Stable(raw.into()));
}

#[test]
fn other_names_are_kept() {
    assert_eq!(name("_main", false, &table()), Name::Stable("_main".into()));
    assert_eq!(
        name("helper", true, &table()),
        Name::Stable("helper".into())
    );
    assert_eq!(name("", true, &table()), Name::Anonymous);
    assert_eq!(function("not_a_rust_symbol"), "not_a_rust_symbol");
}

#[rstest]
#[case::a_crate_s_object(
    "nakkash_raster-4b31fe0a18452de3.nakkash_raster.ae263c4765c31abe-cgu.0.rcgu.o",
    "nakkash_raster-#.nakkash_raster.#-cgu.0.rcgu.o"
)]
#[case::an_archive_member("serde_core-0123456789abcdef.o", "serde_core-#.o")]
#[case::short_hex_is_kept("libc-0.2.170.o", "libc-0.2.170.o")]
#[case::longer_hex_is_kept("x-0123456789abcdef0.o", "x-0123456789abcdef0.o")]
#[case::no_hash("main.o", "main.o")]
fn an_object_is_named_without_its_hashes(#[case] name: &str, #[case] expected: &str) {
    assert_eq!(unit(name), expected);
}

#[test]
fn a_local_key_names_its_object_and_its_function_alike() {
    let symbol = "__RNvNtCsbf0PbXY7sn4_14nakkash_engine9admission4note";
    let key = local(symbol, "nakkash_engine-#.nakkash_engine.#-cgu.0.rcgu.o");
    assert_ne!(key, symbol);
    assert!(key.ends_with(" in nakkash_engine-#.nakkash_engine.#-cgu.0.rcgu.o"));
    assert_eq!(function(&key), function(symbol));
    assert_eq!(function(&key), "nakkash_engine::admission::note");
}

#[test]
fn a_stem_is_a_key_without_its_object() {
    assert_eq!(stem(&local("_RNvCs1_1x1f", "x-#.o")), "_RNvCs1_1x1f");
    assert_eq!(stem("_main"), "_main");
}
