//! Unit tests for `src/source/items/uses.rs`: a `use` line is keyed by
//! what it imports, so lines keep their keys when another line comes or
//! goes, and a doc comment is no part of the key.

use pretty_assertions::assert_eq;

use super::*;
use crate::change::items::ItemChangeKind;
use crate::change::tests::judged_from;
use crate::source::ItemKind;

/// The header of the `use` line `text`.
fn of(text: &str) -> String {
    header(&syn::parse_str::<syn::ItemUse>(text).unwrap())
}

#[test]
fn the_key_is_the_line_without_its_doc_comments() {
    assert_eq!(of("use crate::memory;"), "use crate :: memory ;");
    assert_eq!(of("/// Why.\nuse crate::memory;"), of("use crate::memory;"));
    // Visibility, attributes and the tree are part of it: each changes
    // what the line binds, or where.
    assert_ne!(of("pub use crate::memory;"), of("use crate::memory;"));
    assert_ne!(
        of("#[cfg(unix)] use crate::memory;"),
        of("use crate::memory;")
    );
    assert_ne!(of("use crate::memory as m;"), of("use crate::memory;"));
}

/// A crate whose `src/a.rs` starts with `uses`, and a function after them.
fn crate_with(uses: &str) -> Vec<(&'static str, String)> {
    vec![
        ("Cargo.toml", "[package]\nname = \"fx\"\n".to_owned()),
        ("Cargo.lock", "# lock\n".to_owned()),
        ("src/lib.rs", "//! The fixture crate.\nmod a;\n".to_owned()),
        ("src/a.rs", format!("{uses}\npub fn f() -> u32 {{ 1 }}\n")),
    ]
}

/// The item changes between two versions of the crate's `use` lines.
fn use_changes(before: &str, after: &str, name: &str) -> Vec<(String, ItemChangeKind)> {
    let base = crate_with(before);
    let borrowed: Vec<(&str, &str)> = base.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let candidate = crate_with(after);
    let edit = candidate
        .iter()
        .find(|(p, _)| *p == "src/a.rs")
        .unwrap()
        .1
        .clone();
    let (_, change) = judged_from(
        name,
        &borrowed,
        &[("src/a.rs", Some(edit.as_str()))],
        "aarch64-macos",
    );
    let mut found: Vec<(String, ItemChangeKind)> = (change.items.items.iter())
        .filter(|item| item.sides().any(|side| side.kind == ItemKind::Use))
        .map(|item| (item.key.header.clone().unwrap(), item.kind))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[test]
fn removing_one_line_changes_no_other() {
    let before = "use std::fmt;\nuse std::io;\nuse std::mem;\nuse std::ops;";
    let after = "use std::io;\nuse std::mem;\nuse std::ops;";
    let changes = use_changes(before, after, "uses-remove-first");
    assert_eq!(
        changes,
        [("use std :: fmt ;".to_owned(), ItemChangeKind::Removed)]
    );
}

#[test]
fn moving_a_line_is_no_change_and_changing_one_is_one_out_and_one_in() {
    let before = "use std::fmt;\nuse std::io;";
    let moved = "use std::io;\nuse std::fmt;";
    assert_eq!(use_changes(before, moved, "uses-moved"), []);
    let changed = "use std::fmt;\nuse std::io::Read;";
    assert_eq!(
        use_changes(before, changed, "uses-changed"),
        [
            ("use std :: io :: Read ;".to_owned(), ItemChangeKind::Added),
            ("use std :: io ;".to_owned(), ItemChangeKind::Removed),
        ]
    );
}

#[test]
fn equal_lines_are_told_apart_by_their_place_among_themselves() {
    let before = "#[cfg(unix)]\nuse std::fmt;\n#[cfg(unix)]\nuse std::fmt;";
    let after = "#[cfg(unix)]\nuse std::fmt;";
    let changes = use_changes(before, after, "uses-twins");
    assert_eq!(
        changes,
        [(
            "# [cfg (unix)] use std :: fmt ;".to_owned(),
            ItemChangeKind::Removed
        )]
    );
}
