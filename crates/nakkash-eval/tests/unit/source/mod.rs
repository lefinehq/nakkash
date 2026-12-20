//! Unit tests for `src/source/mod.rs`: what the source model's tests share,
//! and each error text the model refuses a tree with, pinned once.

use std::fs;
use std::path::{Path, PathBuf};

use super::crates::{CrateKind, CrateRoot, from_metadata};
use super::items::index;
use super::*;
use crate::support::scratch;

/// The fixture tree `name` under `tests/fixtures/source/`.
pub(crate) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/source")
        .join(name)
}

/// A library crate `fx` whose root is `src/lib.rs`.
pub(crate) fn library() -> CrateRoot {
    CrateRoot {
        root: RepoPath::try_from("src/lib.rs".to_owned()).unwrap(),
        krate: "fx".to_owned(),
        package: "fx".to_owned(),
        kind: CrateKind::Lib,
        runtime: true,
        compile_time: false,
    }
}

/// The index of the fixture tree `name`, a library crate `fx`.
pub(crate) fn indexed(name: &str) -> SourceIndex {
    index(&fixture(name), &[library()]).unwrap()
}

/// The path from a tree's top folder `text`.
pub(crate) fn repo(text: &str) -> RepoPath {
    RepoPath::try_from(text.to_owned()).unwrap()
}

/// A scratch tree for `name` whose files are `files` (path, text).
pub(crate) fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = scratch(name);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

/// Each error text the source model refuses a tree or metadata with,
/// pinned once.
#[test]
fn source_error_messages() {
    let broken = tree("source-broken", &[("src/lib.rs", "fn broken( {\n")]);
    let twice = tree(
        "source-twice",
        &[
            ("src/lib.rs", "mod twice;\n"),
            ("src/twice.rs", ""),
            ("src/twice/mod.rs", ""),
        ],
    );
    let cycle = tree(
        "source-cycle",
        &[("src/lib.rs", "#[path = \"lib.rs\"]\nmod again;\n")],
    );
    let empty = tree("source-empty", &[]);
    let roots = [library()];
    let metadata = |json: &str| from_metadata(json.as_bytes(), Path::new("/")).unwrap_err();
    let errors = [
        index(&broken, &roots).unwrap_err(),
        index(&twice, &roots).unwrap_err(),
        index(&cycle, &roots).unwrap_err(),
        index(&empty, &roots).unwrap_err(),
        metadata("{"),
        metadata(r#"{"packages": [], "resolve": null, "version": 1, "extra": 0}"#),
        metadata(r#"{"packages": [], "resolve": null, "version": 2}"#),
        metadata(r#"{"packages": [], "resolve": null, "version": 1}"#),
        metadata(r#"{"packages": [], "resolve": {"nodes": []}, "version": 1}"#),
    ];
    let lines: Vec<String> = errors
        .iter()
        .map(|error| {
            [&broken, &twice, &cycle, &empty]
                .iter()
                .fold(error.to_string(), |text, root| {
                    text.replace(&root.display().to_string(), "<tree>")
                })
        })
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}
