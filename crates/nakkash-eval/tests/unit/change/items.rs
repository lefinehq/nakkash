//! Unit tests for `src/change/items.rs`: items are matched by key and
//! compared by digest, each side's items compiled on the platform only,
//! and an item whose `cfg` the platform does not decide is unknown.

use rstest::rstest;

use super::*;
use crate::source::items::index;
use crate::source::tests::{library, tree};

/// The index of a scratch tree whose `src/lib.rs` is `text`.
fn indexed(name: &str, text: &str) -> SourceIndex {
    index(&tree(name, &[("src/lib.rs", text)]), &[library()]).unwrap()
}

#[rstest]
#[case::no_cfg("fn f() {}", "aarch64-macos", Presence::Compiled)]
#[case::here(
    "#[cfg(target_os = \"macos\")] fn f() {}",
    "aarch64-macos",
    Presence::Compiled
)]
#[case::elsewhere(
    "#[cfg(target_os = \"linux\")] fn f() {}",
    "aarch64-macos",
    Presence::Absent
)]
#[case::undecided(
    "#[cfg(target_feature = \"avx2\")] fn f() {}",
    "x86_64-linux",
    Presence::Unknown
)]
#[case::decided_by_its_arch(
    "#[cfg(all(target_arch = \"x86_64\", target_feature = \"avx2\"))] fn f() {}",
    "aarch64-macos",
    Presence::Absent
)]
#[case::an_undecided_attribute(
    "#[cfg_attr(target_feature = \"avx2\", inline)] fn f() {}",
    "x86_64-linux",
    Presence::Unknown
)]
#[case::a_decided_attribute(
    "#[cfg_attr(unix, inline)] fn f() {}",
    "x86_64-linux",
    Presence::Compiled
)]
#[case::a_feature(
    "#[cfg(feature = \"x\")] fn f() {}",
    "x86_64-linux",
    Presence::Compiled
)]
#[case::in_a_module_elsewhere(
    "#[cfg(windows)] mod m { fn f() {} }",
    "x86_64-linux",
    Presence::Absent
)]
fn an_item_is_present_as_its_platform_decides(
    #[case] text: &str,
    #[case] target: &str,
    #[case] expected: Presence,
) {
    let index = indexed(&format!("presence-{}", text.len()), text);
    let f = index
        .items
        .iter()
        .find(|item| item.key.path.name.as_deref() == Some("f"))
        .unwrap();
    assert_eq!(presence(f, Known::named(target)), expected);
}

#[test]
fn items_are_matched_by_key_and_compared_by_digest() {
    let base = indexed(
        "items-base",
        "fn a() {}\nfn b() {}\nfn c() { 1; }\nfn d() {}\n",
    );
    let candidate = indexed(
        "items-candidate",
        "fn a() {}\nfn c() { 2; }\nfn d(x: u8) {}\nfn e() {}\n",
    );
    let changes = diff(&base, &candidate, Known::named("aarch64-macos"));
    let found: Vec<(&str, ItemChangeKind)> = (changes.items.iter())
        .map(|change| (change.key.path.name.as_deref().unwrap(), change.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("b", ItemChangeKind::Removed),
            ("c", ItemChangeKind::Changed { signature: false }),
            ("d", ItemChangeKind::Changed { signature: true }),
            ("e", ItemChangeKind::Added),
        ]
    );
}

#[test]
fn a_change_of_visibility_alone_is_told_apart() {
    let base = indexed(
        "visibility-base",
        "pub fn a() {}\npub fn b() {}\nstruct S { x: u8 }\nmod m { fn f() {} }\n",
    );
    let candidate = indexed(
        "visibility-candidate",
        "fn a() {}\npub(crate) fn b() { 1; }\nstruct S { pub x: u8 }\npub mod m { fn f() {} }\n",
    );
    let changes = diff(&base, &candidate, Known::named("aarch64-macos"));
    let found: Vec<(&str, ItemChangeKind)> = (changes.items.iter())
        .map(|change| (change.key.path.name.as_deref().unwrap(), change.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("S", ItemChangeKind::Visibility),
            ("a", ItemChangeKind::Visibility),
            ("b", ItemChangeKind::Changed { signature: true }),
        ]
    );
    let modules: Vec<(Option<&str>, ItemChangeKind)> = (changes.modules.iter())
        .map(|m| (m.module.key.path.name.as_deref(), m.kind))
        .collect();
    assert_eq!(modules, [(Some("m"), ItemChangeKind::Visibility)]);
    assert!(!ItemChangeKind::Visibility.changes_code());
    assert!(ItemChangeKind::Changed { signature: false }.changes_code());
}

#[test]
fn an_item_compiled_elsewhere_changes_nothing_here() {
    let base = indexed("elsewhere-base", "#[cfg(windows)] fn f() { 1; }\n");
    let candidate = indexed("elsewhere-candidate", "#[cfg(windows)] fn f() { 2; }\n");
    assert_eq!(
        diff(&base, &candidate, Known::named("aarch64-macos")),
        ItemChanges::default()
    );
    assert_eq!(
        diff(&base, &candidate, Known::named("riscv64-linux"))
            .items
            .len(),
        1
    );
}

#[test]
fn unmodelled_code_and_modules_that_differ_are_listed() {
    let base = indexed(
        "opaque-base",
        "thread_local! { static A: u8 = 1; }\nmod m { fn f() {} }\n",
    );
    let candidate = indexed(
        "opaque-candidate",
        "thread_local! { static A: u8 = 2; }\n#[cfg(unix)]\nmod m { fn f() {} }\n",
    );
    let changes = diff(&base, &candidate, Known::named("aarch64-macos"));
    assert_eq!(changes.unmodelled.len(), 1);
    assert_eq!(
        changes.unmodelled[0].kind,
        ItemChangeKind::Changed { signature: false }
    );
    let modules: Vec<Option<&str>> = changes
        .modules
        .iter()
        .map(|m| m.module.key.path.name.as_deref())
        .collect();
    assert_eq!(modules, [Some("m")]);
    assert!(changes.items.is_empty(), "{:?}", changes.items);
}

/// On this repository, the items under a platform `cfg` that stay global
/// on each recording platform are those whose `cfg` it cannot decide;
/// printed for the ledger.
#[test]
fn platform_items_of_this_repository_are_decided_where_they_can_be() {
    let tree = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let roots = crate::source::crates::closure(&tree).unwrap();
    let index = index(&tree, &roots).unwrap();
    let platform: Vec<&Item> = (index.items.iter())
        .filter(|item| item.cfg == Some(CfgKind::Platform))
        .collect();
    for target in ["aarch64-macos", "x86_64-linux"] {
        let known = Known::named(target);
        let count = |presence: Presence| {
            (platform.iter())
                .filter(|item| super::presence(item, known) == presence)
                .count()
        };
        let (absent, compiled, unknown) = (
            count(Presence::Absent),
            count(Presence::Compiled),
            count(Presence::Unknown),
        );
        eprintln!(
            "{target}: {} platform items: {absent} absent, {compiled} compiled, {unknown} stay global",
            platform.len()
        );
        assert!(absent + compiled > 0 && unknown < platform.len());
    }
}

/// The repository's allocator is linked code; the vendored renderer's
/// impl-writing macros, called at a module's level, are item macros, and
/// those it defines inside function bodies nested code: a change to any
/// redraws every frame.
#[test]
fn the_repository_s_linked_and_macro_written_code_is_seen() {
    let tree = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let roots = crate::source::crates::closure(&tree).unwrap();
    let index = index(&tree, &roots).unwrap();
    let count = |reason: Reason| {
        (index.unmodelled.iter())
            .filter(|e| e.reason == reason)
            .count()
    };
    let at = |reason: Reason, file: &str| {
        (index.unmodelled.iter()).any(|e| e.reason == reason && e.file.as_str() == file)
    };
    eprintln!(
        "{} nested, {} linked entries",
        count(Reason::NestedItem),
        count(Reason::LinkedItem)
    );
    assert!(at(Reason::LinkedItem, "crates/nakkash-cli/src/main.rs"));
    for file in [
        "vendor/vello_cpu/src/fine/highp/blend.rs",
        "vendor/vello_cpu/src/fine/highp/compose.rs",
        "vendor/vello_cpu/src/fine/lowp/blend.rs",
        "vendor/vello_cpu/src/fine/lowp/compose.rs",
    ] {
        assert!(at(Reason::ItemMacro, file), "{file}");
    }
    assert!(at(Reason::NestedItem, "vendor/vello_cpu/src/fine/mod.rs"));
}
