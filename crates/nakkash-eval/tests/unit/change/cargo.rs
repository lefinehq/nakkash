//! Unit tests for `src/change/cargo.rs`: a manifest whose only changes are
//! to the harmless keys of its package tables builds the same code; any
//! other change, an unreadable version or a missing one may not.

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::change::tests::rules;

/// A manifest with `package` and `rest` as its tables' bodies.
fn manifest(package: &str, rest: &str) -> String {
    format!("[package]\nname = \"fx\"\n{package}\n{rest}")
}

#[rstest]
#[case::description(
    manifest("description = \"a\"", ""),
    manifest("description = \"b\"", ""),
    ManifestChange::Harmless
)]
#[case::readme_added(
    manifest("", ""),
    manifest("readme = \"R.md\"", ""),
    ManifestChange::Harmless
)]
#[case::workspace_package(
    manifest("", "[workspace.package]\ndescription = \"a\"\n"),
    manifest("", "[workspace.package]\ndescription = \"b\"\n"),
    ManifestChange::Harmless
)]
#[case::layout_only(
    manifest("", "[dependencies]\na = \"1\"\n"),
    manifest("", "[dependencies]\na = \"1\" # pinned\n"),
    ManifestChange::Harmless
)]
#[case::a_key_not_listed(
    manifest("version = \"1.0.0\"", ""),
    manifest("version = \"1.0.1\"", ""),
    ManifestChange::Built
)]
#[case::a_dependency(
    manifest("", "[dependencies]\na = \"1\"\n"),
    manifest("", "[dependencies]\na = \"2\"\n"),
    ManifestChange::Built
)]
#[case::a_harmless_name_elsewhere(
    manifest("", "[dependencies]\ndescription = \"1\"\n"),
    manifest("", "[dependencies]\ndescription = \"2\"\n"),
    ManifestChange::Built
)]
#[case::unreadable(manifest("", ""), "[package\n".to_owned(), ManifestChange::Built)]
fn only_words_about_the_package_are_harmless(
    #[case] base: String,
    #[case] candidate: String,
    #[case] expected: ManifestChange,
) {
    assert_eq!(
        diff(Some(&base), Some(&candidate), &rules().manifest),
        expected
    );
}

#[test]
fn a_manifest_only_one_tree_has_builds_other_code() {
    let text = manifest("", "");
    let rules = rules().manifest;
    assert_eq!(diff(None, Some(&text), &rules), ManifestChange::Built);
    assert_eq!(diff(Some(&text), None, &rules), ManifestChange::Built);
}

proptest! {
    #[test]
    fn a_never_panicking_manifest_diff(a in any::<String>(), b in "[a-z\\[\\]=\" \n.]{0,40}") {
        let _ = diff(Some(&a), Some(&b), &rules().manifest);
    }
}

#[rstest]
#[case::a_package("[package]\nname = \"fx\"\nversion = \"1.0.0\"\n", Some("fx"))]
#[case::a_package_and_its_tables(
    "[package]\nname = \"fx\"\n\n[dependencies]\nserde = \"1\"\n\n[features]\nrc = []\n",
    Some("fx")
)]
#[case::a_workspace_root_with_a_package(
    "[package]\nname = \"fx\"\n\n[workspace]\nmembers = []\n",
    None
)]
#[case::a_virtual_workspace("[workspace]\nmembers = [\"a\"]\n", None)]
#[case::not_toml("[package", None)]
#[case::a_package_without_a_name("[package]\nversion = \"1.0.0\"\n", None)]
fn a_manifest_names_its_package_when_it_is_no_workspace_s_root(
    #[case] text: &str,
    #[case] expected: Option<&str>,
) {
    assert_eq!(package(text).as_deref(), expected);
}
