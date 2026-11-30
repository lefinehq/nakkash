//! Unit tests for `src/compiled/wrapper.rs`: a crate of the tree is named
//! by its package and crate alone, other crates keep cargo's names, and
//! every compilation names the tree's and target's folders alike.

use std::ffi::OsString;
use std::path::Path;

use super::*;

/// Arguments as cargo gives them for one crate.
fn cargo(metadata: &str) -> Vec<OsString> {
    [
        "--crate-name",
        "nakkash_engine",
        "--crate-type",
        "lib",
        "-C",
        metadata,
        "src/lib.rs",
    ]
    .map(OsString::from)
    .to_vec()
}

/// The argument after `-C metadata` in `args`.
fn metadata(args: &[OsString]) -> String {
    let at = args
        .iter()
        .position(|a| a.to_str().is_some_and(|a| a.starts_with("metadata=")))
        .unwrap();
    args[at].to_string_lossy().into_owned()
}

#[test]
fn a_tree_crate_is_named_alike_wherever_the_tree_lies() {
    let (tree, target) = (Path::new("/w/tree"), Path::new("/w/target"));
    let one = arguments(
        &cargo("metadata=aaaa"),
        Some(Path::new("/w/tree/crates/e")),
        "nakkash-engine",
        tree,
        target,
    );
    let two = arguments(
        &cargo("metadata=bbbb"),
        Some(Path::new("/w/tree/crates/e")),
        "nakkash-engine",
        tree,
        target,
    );
    assert_eq!(metadata(&one), metadata(&two));
    assert_ne!(metadata(&one), "metadata=aaaa");
    // Another package or crate is named apart.
    let other = arguments(
        &cargo("metadata=aaaa"),
        Some(Path::new("/w/tree/crates/e")),
        "nakkash-raster",
        tree,
        target,
    );
    assert_ne!(metadata(&other), metadata(&one));
    // A crate of the registry keeps cargo's.
    let registry = arguments(
        &cargo("metadata=aaaa"),
        Some(Path::new("/home/.cargo/registry/x")),
        "x",
        tree,
        target,
    );
    assert_eq!(metadata(&registry), "metadata=aaaa");
}

#[test]
fn the_joined_form_of_the_flag_is_named_alike_too() {
    let args = ["--crate-name", "c", "-Cmetadata=1234"]
        .map(OsString::from)
        .to_vec();
    let out = arguments(
        &args,
        Some(Path::new("/t/c")),
        "c",
        Path::new("/t"),
        Path::new("/x"),
    );
    assert!(out[2].to_str().unwrap().starts_with("-Cmetadata="));
    assert_ne!(out[2], "-Cmetadata=1234");
}

#[test]
fn every_crate_names_the_folders_alike_and_probes_are_left_alone() {
    let (tree, target) = (Path::new("/w/tree"), Path::new("/w/target"));
    let tree_remap = OsString::from("--remap-path-prefix=/w/tree=/nakkash-eval/tree");
    let target_remap = OsString::from("--remap-path-prefix=/w/target=/nakkash-eval/target");
    let ours = arguments(
        &cargo("metadata=aaaa"),
        Some(Path::new("/w/tree/c")),
        "c",
        tree,
        target,
    );
    assert!(ours.contains(&tree_remap) && ours.contains(&target_remap));
    // Another crate's arguments do not name the tree, so a cache keyed by
    // them serves every tree alike.
    let out = arguments(
        &cargo("metadata=aaaa"),
        Some(Path::new("/r/x")),
        "x",
        tree,
        target,
    );
    assert!(!out.contains(&tree_remap) && out.contains(&target_remap));
    // Cargo's probes of the compiler compile no crate.
    let probe = ["-vV"].map(OsString::from).to_vec();
    assert_eq!(arguments(&probe, None, "", tree, target), probe);
}
