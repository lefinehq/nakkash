//! Unit tests for `src/profile/table.rs`: the table keeps the tree's
//! functions by their path from the build's top folder, wherever it was,
//! and says which ran, matched within one build only.

use std::path::Path;

use rstest::rstest;

use super::*;
use crate::profile::export::{read, tests::fixture};
use crate::profile::text::{parse, tests::fixture as profile};

/// The table of the toy's export from `platform`, built in `root`.
fn table(platform: &str, root: &str) -> FunctionTable {
    FunctionTable::from_export(
        &read(fixture(platform).as_bytes()).unwrap(),
        Path::new(root),
    )
    .unwrap()
}

/// The files and lines of a table's functions, sorted.
fn places(table: &FunctionTable) -> Vec<(String, u32, u32)> {
    let mut places: Vec<_> = (table.functions().iter())
        .map(|f| (f.file.to_string(), f.first_line, f.last_line))
        .collect();
    places.sort();
    places
}

#[test]
fn paths_are_repo_relative_under_any_build_root() {
    let mac = table("macos", "/build/toy");
    let linux = table("linux", "/srv/checkout/toy");
    assert_eq!(mac.functions().len(), 6);
    assert_eq!(places(&mac), places(&linux));
    assert!(
        places(&mac)
            .iter()
            .all(|(file, ..)| file == "src/main.rs" || file == "src/local.rs")
    );
    // A trailing slash is the same folder; a folder holding none is empty.
    assert_eq!(places(&table("macos", "/build/toy/")), places(&mac));
    assert_eq!(table("macos", "/build/other").functions(), []);
}

#[test]
fn functions_outside_the_tree_are_left_out() {
    let text = fixture("macos").replace(
        "/build/toy/src/local.rs",
        "/opt/registry/dep-1.0.0/src/local.rs",
    );
    let export = read(text.as_bytes()).unwrap();
    let table = FunctionTable::from_export(&export, Path::new("/build/toy")).unwrap();
    assert_eq!(table.functions().len(), 4);
    assert!(
        table
            .functions()
            .iter()
            .all(|f| f.file.as_str() == "src/main.rs")
    );
    assert_eq!(
        table.id("_RNvNtCs2ekxOozOPXJ_3toy5local17file_local_helper"),
        None
    );
    // What ran outside the tree is not counted.
    let ran = table.executed(&parse(&profile("macos")).unwrap());
    assert_eq!(ran.0.len(), 3);
}

/// What ran is each function with a non-zero counter, by id, with the
/// log2 bucket of its highest counter; a profile of another build matches
/// nothing.
#[rstest]
#[case::same_build("macos", 5)]
#[case::other_build("linux", 0)]
fn the_functions_that_ran_are_bucketed(#[case] platform: &str, #[case] ran: usize) {
    let table = table("macos", "/build/toy");
    let executed = table.executed(&parse(&profile(platform)).unwrap());
    assert_eq!(executed.0.len(), ran);
    assert!(executed.0.windows(2).all(|pair| pair[0].0 < pair[1].0));
    let bucket_of = |suffix: &str| {
        let id = table
            .functions()
            .iter()
            .position(|f| f.name.ends_with(suffix))
            .unwrap();
        executed
            .0
            .iter()
            .find(|(i, _)| i.0 as usize == id)
            .map(|(_, b)| *b)
    };
    if ran > 0 {
        assert_eq!(bucket_of("17file_local_helper"), Some(10));
        assert_eq!(bucket_of("4main"), Some(1));
        assert_eq!(bucket_of("12never_called"), None);
    }
}

#[rstest]
#[case(0, 0)]
#[case(1, 1)]
#[case(2, 2)]
#[case(3, 2)]
#[case(1001, 10)]
#[case(u64::MAX, 64)]
fn a_count_falls_in_its_log2_bucket(#[case] count: u64, #[case] expected: u8) {
    assert_eq!(bucket(count), expected);
}

#[test]
fn a_union_keeps_each_function_once_at_its_higher_bucket() {
    let one = Executed(vec![(FnId(1), 3), (FnId(4), 1)]);
    let other = Executed(vec![(FnId(1), 5), (FnId(2), 2)]);
    assert_eq!(
        one.union(&other),
        Executed(vec![(FnId(1), 5), (FnId(2), 2), (FnId(4), 1)])
    );
}

#[test]
fn a_table_reads_back_as_written_and_refuses_a_symbol_twice() {
    let table = table("macos", "/build/toy");
    let text = serde_json::to_string(&table).unwrap();
    let read: FunctionTable = serde_json::from_str(&text).unwrap();
    assert_eq!(read, table);
    assert_eq!(read.id(&table.functions()[3].name), Some(FnId(3)));
    let doubled = serde_json::json!({ "functions": [table.functions()[0], table.functions()[0]] });
    let error = serde_json::from_value::<FunctionTable>(doubled).unwrap_err();
    assert!(error.to_string().contains("is listed twice"), "{error}");
}

#[test]
fn one_symbol_in_two_places_is_refused() {
    let text = fixture("macos");
    let mut export = read(text.as_bytes()).unwrap();
    let mut moved = export.functions[0].clone();
    moved.first_line += 1;
    export.functions.push(moved);
    let error = FunctionTable::from_export(&export, Path::new("/build/toy")).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(
        error.expected.as_deref(),
        Some("one function per symbol in a binary's coverage map")
    );
    insta::assert_snapshot!(error.to_string());
}
