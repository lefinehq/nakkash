//! Unit tests for `src/profile/table.rs`: the table keeps the tree's
//! functions by their path from the build's top folder, wherever it was,
//! refuses a binary built in another folder, and reads a profile only when
//! it counts exactly what a run of the binary counts.

use std::path::PathBuf;

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::profile::export::{read, tests::fixture};
use crate::profile::text::{parse, tests::fixture as profile};

/// The roots of a build in `tree`, with cargo's home at `/opt/cargo`.
pub(crate) fn roots(tree: &str) -> Roots {
    Roots {
        tree: PathBuf::from(tree),
        given: PathBuf::from(tree),
        toolchain: vec![PathBuf::from("/rustc"), PathBuf::from("/opt/toolchain")],
        cargo_home: PathBuf::from("/opt/cargo"),
    }
}

/// The table of the toy's export from `platform`, built in `root`, pinned
/// to the toy's profile from the same platform.
fn table(platform: &str, root: &str) -> Result<FunctionTable> {
    let export = read(fixture(platform).as_bytes()).unwrap();
    FunctionTable::from_export(&export, &roots(root), &parse(&profile(platform)).unwrap())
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
    let mac = table("macos", "/build/toy").unwrap();
    let linux = table("linux", "/srv/checkout/toy").unwrap();
    assert_eq!(mac.functions().len(), 6);
    assert_eq!(places(&mac), places(&linux));
    assert!(
        places(&mac)
            .iter()
            .all(|(file, ..)| file == "src/main.rs" || file == "src/local.rs")
    );
    // A trailing slash is the same folder.
    assert_eq!(
        places(&table("macos", "/build/toy/").unwrap()),
        places(&mac)
    );
}

/// A coverage map naming files in none of the roots was built in another
/// folder: refused, never read as a tree without functions.
#[rstest]
#[case::another_folder("/srv/checkout/toy")]
#[case::a_sibling_folder("/build/toy2")]
fn a_binary_built_in_another_folder_is_refused(#[case] root: &str) {
    let error = table("macos", root).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.expected.as_deref(), Some(BUILT_IN_THE_TREE));
}

/// A tree given through a link is the same tree by either path: a build
/// that named it through the link is read, with paths from its top folder.
#[test]
fn a_tree_is_its_resolved_and_its_given_path() {
    let roots = Roots {
        tree: PathBuf::from("/real/toy"),
        given: PathBuf::from("/build/toy"),
        ..roots("/real/toy")
    };
    let export = read(fixture("macos").as_bytes()).unwrap();
    let counted = parse(&profile("macos")).unwrap();
    let table = FunctionTable::from_export(&export, &roots, &counted).unwrap();
    assert_eq!(
        places(&table),
        places(&self::table("macos", "/build/toy").unwrap())
    );
}

/// Two builds whose symbols agree but whose functions' control flow
/// differs count two sets.
#[test]
fn a_counted_set_includes_each_functions_hash() {
    let counted = parse(&profile("macos")).unwrap();
    let mut changed = counted.clone();
    changed[0].hash ^= 1;
    assert_ne!(
        CountedSet::of(&counted).unwrap(),
        CountedSet::of(&changed).unwrap()
    );
    assert_eq!(
        CountedSet::of(&counted).unwrap().count,
        CountedSet::of(&changed).unwrap().count
    );
}

#[rstest]
#[case::registry("/opt/cargo/registry/src/index/dep-1.0.0/src/local.rs")]
#[case::git("/opt/cargo/git/checkouts/dep-1a2b/0c0ffee/src/local.rs")]
#[case::toolchain("/rustc/ded5c06cf/library/core/src/local.rs")]
#[case::sysroot("/opt/toolchain/lib/rustlib/src/rust/library/core/src/local.rs")]
fn functions_outside_the_tree_are_left_out(#[case] elsewhere: &str) {
    let text = fixture("macos").replace("/build/toy/src/local.rs", elsewhere);
    let export = read(text.as_bytes()).unwrap();
    let table = FunctionTable::from_export(
        &export,
        &roots("/build/toy"),
        &parse(&profile("macos")).unwrap(),
    )
    .unwrap();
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
    let ran = table.executed(&parse(&profile("macos")).unwrap()).unwrap();
    assert_eq!(ran.0.len(), 3);
}

#[test]
fn the_functions_that_ran_are_bucketed() {
    let table = table("macos", "/build/toy").unwrap();
    let executed = table.executed(&parse(&profile("macos")).unwrap()).unwrap();
    assert_eq!(executed.0.len(), 5);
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
    assert_eq!(bucket_of("17file_local_helper"), Some(10));
    assert_eq!(bucket_of("4main"), Some(1));
    assert_eq!(bucket_of("12never_called"), None);
}

/// A profile that does not count exactly what a run of the binary counts
/// is refused: empty, of another build, with a symbol fewer or more.
#[rstest]
#[case::empty("")]
#[case::other_build("linux")]
#[case::one_fewer("fewer")]
#[case::one_more("more")]
fn a_profile_of_other_symbols_is_refused(#[case] which: &str) {
    let table = table("macos", "/build/toy").unwrap();
    let mut counted = parse(&profile("macos")).unwrap();
    let counted = match which {
        "" => Vec::new(),
        "linux" => parse(&profile("linux")).unwrap(),
        "fewer" => {
            counted.pop();
            counted
        }
        _ => {
            let mut extra = counted[0].clone();
            extra.name.push('x');
            counted.push(extra);
            counted
        }
    };
    let error = table.executed(&counted).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.expected.as_deref(),
        Some("a whole profile written by the binary the table was taken from")
    );
}

/// The table is pinned only by a profile of its own binary that counts
/// something.
#[rstest]
#[case::empty("")]
#[case::foreign("linux")]
fn a_table_is_pinned_only_by_its_own_binarys_profile(#[case] which: &str) {
    let export = read(fixture("macos").as_bytes()).unwrap();
    let counted = match which {
        "" => Vec::new(),
        other => parse(&profile(other)).unwrap(),
    };
    let error = FunctionTable::from_export(&export, &roots("/build/toy"), &counted).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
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

/// Executed lists read back only in strictly ascending order of id, with
/// buckets of 1 to 64, and are checked against their table's size.
#[rstest]
#[case::ordered("[[1,3],[4,1]]", true)]
#[case::empty("[]", true)]
#[case::out_of_order("[[4,1],[1,3]]", false)]
#[case::twice("[[1,3],[1,3]]", false)]
#[case::bucket_zero("[[1,0]]", false)]
#[case::bucket_past_64("[[1,65]]", false)]
fn an_executed_list_reads_only_in_order(#[case] text: &str, #[case] reads: bool) {
    let read = serde_json::from_str::<Executed>(text);
    assert_eq!(read.is_ok(), reads, "{read:?}");
    if let Ok(executed) = read {
        executed.check(5).unwrap();
        assert_eq!(executed.check(4).is_ok(), executed.0.is_empty());
    }
}

#[test]
fn a_table_reads_back_as_written_and_refuses_a_symbol_twice() {
    let table = table("macos", "/build/toy").unwrap();
    let text = serde_json::to_string(&table).unwrap();
    let read: FunctionTable = serde_json::from_str(&text).unwrap();
    assert_eq!(read, table);
    assert_eq!(read.id(&table.functions()[3].name), Some(FnId(3)));
    let doubled = serde_json::json!({ "functions": [table.functions()[0], table.functions()[0]], "counted": table.counted() });
    let error = serde_json::from_value::<FunctionTable>(doubled).unwrap_err();
    assert!(error.to_string().contains("is listed twice"), "{error}");
}

#[test]
fn one_symbol_in_two_places_is_refused() {
    let mut export = read(fixture("macos").as_bytes()).unwrap();
    let mut moved = export.functions[0].clone();
    moved.first_line += 1;
    export.functions.push(moved);
    let error = FunctionTable::from_export(
        &export,
        &roots("/build/toy"),
        &parse(&profile("macos")).unwrap(),
    )
    .unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(
        error.expected.as_deref(),
        Some("one function per symbol in a binary's coverage map")
    );
}

/// Each error text a table and its profiles are refused with, pinned once.
#[test]
fn table_error_messages() {
    let export = read(fixture("macos").as_bytes()).unwrap();
    let mut moved = export.clone();
    let mut function = moved.functions[0].clone();
    function.first_line += 1;
    moved.functions.push(function);
    let macos = parse(&profile("macos")).unwrap();
    let pinned = table("macos", "/build/toy").unwrap();
    let mut twice = macos.clone();
    twice.push(macos[0].clone());
    let errors = [
        FunctionTable::from_export(&moved, &roots("/build/toy"), &macos).unwrap_err(),
        FunctionTable::from_export(&export, &roots("/srv/checkout/toy"), &macos).unwrap_err(),
        FunctionTable::from_export(
            &export,
            &Roots {
                given: PathBuf::from("/srv/link/toy"),
                ..roots("/srv/checkout/toy")
            },
            &macos,
        )
        .unwrap_err(),
        FunctionTable::from_export(&export, &roots("/build/toy"), &[]).unwrap_err(),
        FunctionTable::from_export(
            &export,
            &roots("/build/toy"),
            &parse(&profile("linux")).unwrap(),
        )
        .unwrap_err(),
        pinned.executed(&[]).unwrap_err(),
        pinned.executed(&twice).unwrap_err(),
        Executed(vec![(FnId(9), 1)]).check(6).unwrap_err(),
    ];
    let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
    insta::assert_snapshot!(lines.join("\n"));
}

proptest! {
    #[test]
    fn a_never_panicking_table_reader(text in any::<String>()) {
        let _ = serde_json::from_str::<FunctionTable>(&text);
        let _ = serde_json::from_str::<Executed>(&text);
    }

    #[test]
    fn a_never_panicking_table_reader_near_the_form(
        names in prop::collection::vec("[a-z]{1,4}", 0..6),
        lines in prop::collection::vec(any::<u32>(), 0..6),
        files in prop::collection::vec("[a-z./]{0,8}", 0..6),
    ) {
        let functions: Vec<serde_json::Value> = (names.iter().zip(&lines).zip(&files))
            .map(|((name, line), file)| serde_json::json!({"name": name, "file": file, "first_line": line, "last_line": line}))
            .collect();
        let value = serde_json::json!({"functions": functions, "counted": {"count": 1, "hash": "00000000000000000000000000000001"}});
        let _ = serde_json::from_value::<FunctionTable>(value);
    }
}
