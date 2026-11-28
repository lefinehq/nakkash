//! Unit tests for `src/source/crates.rs`: the closure of the binary is its
//! crates in the tree, run-time and compile-time, and metadata of another
//! form is refused.

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::source::tests::{fixture, repo};

/// A crate root of the fixture workspace.
fn root(path: &str, krate: &str, package: &str, kind: CrateKind, uses: (bool, bool)) -> CrateRoot {
    CrateRoot {
        root: repo(path),
        krate: krate.to_owned(),
        package: package.to_owned(),
        kind,
        runtime: uses.0,
        compile_time: uses.1,
    }
}

#[test]
fn the_closure_is_the_binarys_crates_in_the_tree() {
    let closure = closure(&fixture("workspace")).unwrap();
    let run = (true, false);
    let compile = (false, true);
    assert_eq!(
        closure,
        [
            root("app/src/lib.rs", "fx_app", "fx-app", CrateKind::Lib, run),
            root("app/src/main.rs", "nakkash", "fx-app", CrateKind::Bin, run),
            root(
                "base/build.rs",
                "build_script_build",
                "fx-base",
                CrateKind::BuildScript,
                compile
            ),
            root("base/src/lib.rs", "fx_base", "fx-base", CrateKind::Lib, run),
            root(
                "derive/src/lib.rs",
                "fx_derive",
                "fx-derive",
                CrateKind::ProcMacro,
                compile
            ),
            root(
                "gen/src/lib.rs",
                "fx_gen",
                "fx-gen",
                CrateKind::Lib,
                compile
            ),
            root(
                "vendor/vend/src/lib.rs",
                "fx_vend",
                "fx-vend",
                CrateKind::Lib,
                run
            ),
        ]
    );
}

#[test]
fn the_closure_and_sources_of_this_repository_read() {
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let closure = closure(&tree).unwrap();
    let named = |krate: &str| closure.iter().any(|root| root.krate == krate);
    assert!(named("nakkash") && named("nakkash_engine") && named("vello_cpu"));
    assert!(!named("nakkash_eval"), "the evaluator is not in the binary");
    let index = crate::source::items::index(&tree, &closure).unwrap();
    assert!(index.items.len() > 1000, "{} items", index.items.len());
}

#[rstest]
#[case::not_json("[")]
#[case::unknown_key(r#"{"packages": [], "resolve": null, "version": 1, "other": 1}"#)]
#[case::unknown_package_key(
    r#"{"packages": [{"id": "a", "name": "a", "targets": [], "other": 1}], "resolve": {"nodes": []}, "version": 1}"#
)]
#[case::unknown_target_kind(
    r#"{"packages": [{"id": "a", "name": "a", "targets": [{"name": "a", "kind": ["plugin"], "src_path": "/a.rs"}]}], "resolve": {"nodes": []}, "version": 1}"#
)]
#[case::another_version(r#"{"packages": [], "resolve": {"nodes": []}, "version": 2}"#)]
#[case::no_graph(r#"{"packages": [], "resolve": null, "version": 1}"#)]
#[case::no_binary(r#"{"packages": [], "resolve": {"nodes": []}, "version": 1}"#)]
fn metadata_of_another_form_is_refused(#[case] json: &str) {
    let error = from_metadata(json.as_bytes(), Path::new("/")).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text().as_deref(), Some("cargo metadata"));
    assert_eq!(
        error.expected.as_deref(),
        Some(
            "the output of `cargo metadata --format-version 1 --locked` of the pinned toolchain, with the binary `nakkash`"
        )
    );
}

proptest! {
    #[test]
    fn a_never_panicking_metadata_reader(bytes in any::<Vec<u8>>()) {
        let _ = from_metadata(&bytes, Path::new("/"));
    }

    #[test]
    fn a_never_panicking_metadata_reader_on_json(text in r#"\{("[a-z_]{1,9}": (\[\]|null|1|"[a-z/]{0,5}"|\{\}),? ?){0,6}\}"#) {
        let _ = from_metadata(text.as_bytes(), Path::new("/"));
    }
}
