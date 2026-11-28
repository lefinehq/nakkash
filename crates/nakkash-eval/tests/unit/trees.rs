//! Unit tests for `src/trees.rs`: a base tree must be a clean checkout at
//! its record's commit, a binary must be its tree's, and the evaluator
//! must lie outside the trees it judges.

use std::fs;

use rstest::rstest;

use super::*;
use crate::support::{checkout, git};

/// A build of `commit` with the changes `tree`.
fn build(commit: Option<&str>, tree: Option<u128>) -> Build {
    Build {
        commit: commit.map(str::to_owned),
        tree: tree.map(Hex128),
        profile: "release".to_owned(),
    }
}

/// `error`'s text with `root` written as `<tree>`.
fn redacted(error: &Diagnostic, root: &Path) -> String {
    error
        .to_string()
        .replace(&root.display().to_string(), "<tree>")
}

#[test]
fn a_clean_checkout_at_the_records_commit_is_the_base() {
    let (root, commit) = checkout("base-clean");
    let tree = Tree::base(&root, &build(Some(&commit), None)).unwrap();
    assert_eq!(
        (tree.root(), tree.commit(), tree.changes()),
        (root.as_path(), commit.as_str(), None)
    );
}

#[test]
fn a_dirty_base_tree_is_refused() {
    let (root, commit) = checkout("base-dirty");
    fs::write(root.join("a.txt"), "two").unwrap();
    let error = Tree::base(&root, &build(Some(&commit), None)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(root.display().to_string()));
    assert_eq!(
        error.expected.as_deref(),
        Some(format!("a clean checkout at the record's commit {commit}").as_str())
    );
}

#[test]
fn a_base_tree_at_another_commit_is_refused() {
    let (root, commit) = checkout("base-other");
    fs::write(root.join("b.txt"), "new").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "second"]);
    let error = Tree::base(&root, &build(Some(&commit), None)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(root.display().to_string()));
    assert!(
        error.message.starts_with("the base tree is at commit "),
        "{error}"
    );
}

/// A record no clean checkout made cannot have a base tree.
#[rstest]
#[case::unidentified(None, None)]
#[case::dirty(Some("c0ffee"), Some(7))]
fn a_record_of_no_clean_checkout_has_no_base(
    #[case] commit: Option<&str>,
    #[case] changes: Option<u128>,
) {
    let (root, _) = checkout("base-unnamed");
    let error = Tree::base(&root, &build(commit, changes)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(root.display().to_string()));
    assert_eq!(
        error.expected.as_deref(),
        Some("a record made by a build of a clean checkout")
    );
}

#[test]
fn a_folder_inside_a_checkout_is_no_tree() {
    let (root, _) = checkout("inner");
    let inner = root.join("inner");
    fs::create_dir(&inner).unwrap();
    let error = Tree::candidate(&inner).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(inner.display().to_string()));
}

/// A binary is the tree's only with the same commit and the same changes.
#[rstest]
#[case::other_commit(Some("0000000000000000000000000000000000000000"), false, false)]
#[case::no_commit(None, false, false)]
#[case::changes_it_lacks(Some(""), false, true)]
#[case::changes_the_tree_lacks(Some(""), true, false)]
#[case::the_trees(Some(""), true, true)]
fn a_binary_from_another_tree_is_refused(
    #[case] commit: Option<&str>,
    #[case] dirty_tree: bool,
    #[case] dirty_binary: bool,
) {
    let (root, head) = checkout(&format!(
        "binary-{dirty_tree}-{dirty_binary}-{}",
        commit.map_or(0, str::len)
    ));
    if dirty_tree {
        fs::write(root.join("a.txt"), "two").unwrap();
    }
    let tree = Tree::candidate(&root).unwrap();
    assert_eq!(tree.changes().is_some(), dirty_tree);
    let commit = commit.map(|c| match c {
        "" => head.as_str(),
        other => other,
    });
    let changes = match (dirty_binary, tree.changes()) {
        (false, _) => None,
        (true, Some(hash)) => Some(hash.0),
        (true, None) => Some(1),
    };
    let result = tree.binary_matches(&build(commit, changes));
    match commit == Some(head.as_str()) && dirty_tree == dirty_binary {
        true => result.unwrap(),
        false => {
            let error = result.unwrap_err();
            assert_eq!(error.kind, Kind::Invalid, "{error}");
            assert_eq!(error.path_text(), Some(root.display().to_string()));
            assert!(
                error
                    .expected
                    .unwrap()
                    .starts_with("a binary built from this tree, commit ")
            );
        }
    }
}

#[test]
fn the_evaluator_refuses_to_run_from_inside_a_tree() {
    let (root, _) = checkout("exe-inside");
    let (other, _) = checkout("exe-outside");
    let exe = root.join("target/release/nakkash-eval");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "").unwrap();
    let (base, candidate) = (
        Tree::candidate(&other).unwrap(),
        Tree::candidate(&root).unwrap(),
    );
    let error = outside(&exe, &[&base, &candidate]).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(exe.display().to_string()));
    assert_eq!(
        error.expected.as_deref(),
        Some("an evaluator binary installed outside the trees it judges")
    );
    // Outside both, it judges them.
    outside(&exe, &[&base]).unwrap();
}

/// Each error text the trees are refused with, pinned once.
#[test]
fn trees_error_messages() {
    let (root, commit) = checkout("messages");
    let clean = Tree::candidate(&root).unwrap();
    fs::write(root.join("a.txt"), "two").unwrap();
    let errors = [
        Tree::base(&root, &build(Some(&commit), None)).unwrap_err(),
        Tree::base(&root, &build(Some("c0ffee"), None)).unwrap_err(),
        Tree::base(&root, &build(None, None)).unwrap_err(),
        Tree::base(&root, &build(Some("c0ffee"), Some(0xd1f7))).unwrap_err(),
        Tree::candidate(&root.join("missing")).unwrap_err(),
        clean
            .binary_matches(&build(Some("c0ffee"), Some(0xd1f7)))
            .unwrap_err(),
        clean.binary_matches(&build(None, None)).unwrap_err(),
        outside(&root.join("a.txt"), &[&clean]).unwrap_err(),
    ];
    let lines: Vec<String> = errors.iter().map(|e| redacted(e, &root)).collect();
    let lines = lines.join("\n").replace(&commit, "<commit>");
    insta::assert_snapshot!(lines);
}
