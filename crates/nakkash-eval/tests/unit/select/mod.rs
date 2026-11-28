//! Unit tests for `src/select/mod.rs`: a verdict's names reach the
//! coverage functions of every item that names them, a derive change
//! reaches what its type reaches, and plans are refused when they are
//! another sample's or another tree's.

use std::collections::BTreeSet;

use nakkash_engine::record::{Build, Hex128, PlanSchema};
use pretty_assertions::assert_eq;

use super::*;
use crate::change::tests::{judged_with_base, replaced};
use crate::cover::tests::platform;
use crate::select::frames::Reason;
use crate::select::spans::tests::table;
use crate::support::{checkout, scratch};

/// A table with one coverage function per function item of `index`, named
/// after it, over its lines.
pub(crate) fn table_of(index: &SourceIndex) -> FunctionTable {
    let functions: Vec<(String, String, u32, u32)> = (index.items.iter())
        .filter(|item| matches!(item.kind, ItemKind::Fn | ItemKind::ConstFn))
        .map(|item| {
            let name = item.key.to_string();
            (name, item.file.to_string(), item.lines.0, item.lines.1)
        })
        .collect();
    let borrowed: Vec<(&str, &str, u32, u32)> = functions
        .iter()
        .map(|(n, f, a, b)| (n.as_str(), f.as_str(), *a, *b))
        .collect();
    table(&borrowed)
}

/// The names of the coverage functions `edits` affect.
fn affected(name: &str, edits: &[(&str, Option<&str>)]) -> Vec<String> {
    let (base, change) = judged_with_base(name, edits, "aarch64-macos");
    let table = table_of(&base.index);
    let Affected::Functions(ids) = Affected::of(&change.verdict, &base.index, &table) else {
        panic!("not code: {:?}", change.verdict);
    };
    let mut names: Vec<String> = (ids.iter())
        .map(|id| table.function(*id).unwrap().name.clone())
        .map(|name| {
            name.split(" in `")
                .next()
                .unwrap()
                .rsplit("::")
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_struct_field_reaches_fns_through_the_types_that_hold_it() {
    let edit = replaced("src/shapes.rs", "pub side: u32,", "pub side: u64,");
    assert_eq!(
        affected("select-field", &[("src/shapes.rs", Some(edit.as_str()))]),
        ["area", "grown", "measured", "side", "side"],
    );
}

/// Derived impls have no coverage counters: a change to a derive list
/// reaches what the type reaches, never nothing.
#[test]
fn a_derive_change_reaches_what_the_type_reaches() {
    let derive = replaced(
        "src/shapes.rs",
        "#[derive(Debug, Clone)]",
        "#[derive(Debug, Clone, Default)]",
    );
    let field = replaced("src/shapes.rs", "pub side: u32,", "pub side: u64,");
    let by_derive = affected("select-derive", &[("src/shapes.rs", Some(derive.as_str()))]);
    assert!(!by_derive.is_empty());
    assert_eq!(
        by_derive,
        affected(
            "select-derive-field",
            &[("src/shapes.rs", Some(field.as_str()))]
        )
    );
}

#[test]
fn a_const_table_reaches_the_fns_that_name_it() {
    let edit = replaced("src/lib.rs", "[scale(1), scale(2)]", "[scale(1), scale(3)]");
    assert_eq!(
        affected("select-table", &[("src/lib.rs", Some(edit.as_str()))]),
        ["grown"]
    );
}

#[test]
fn a_fn_body_reaches_only_its_own_function() {
    let edit = replaced("src/shapes.rs", "self.side * self.side", "self.side * 2");
    assert_eq!(
        affected("select-body", &[("src/shapes.rs", Some(edit.as_str()))]),
        ["area"]
    );
}

#[test]
fn metric_only_and_nothing_affect_no_function() {
    let edit = replaced("src/diff.rs", "a - b", "b - a");
    assert_eq!(
        affected("select-metric", &[("src/diff.rs", Some(edit.as_str()))]),
        Vec::<String>::new()
    );
    assert_eq!(
        affected("select-nothing", &[("README.md", Some("x"))]),
        Vec::<String>::new()
    );
}

#[test]
fn a_selection_counts_its_frames() {
    let frame = |index, reason: Reason, other: Reason| FrameSelection {
        index,
        reason,
        other,
    };
    let samples = BTreeMap::from([(
        "m001".to_owned(),
        vec![
            frame(0, Reason::Unaffected, Reason::Unaffected),
            frame(1, Reason::Code(vec![FnId(1)]), Reason::Unaffected),
            frame(2, Reason::Identity, Reason::Identity),
        ],
    )]);
    let selection = Selection::new(Verdict::Nothing, Policy::Whole, samples);
    assert_eq!(
        (
            selection.frames,
            selection.affected,
            selection.affected_other
        ),
        (3, 2, 1)
    );
}

/// A plan of `sample` by a build of `commit`, written into `folder`.
fn write_plan(folder: &Path, sample: &str, commit: &str) {
    fs::create_dir_all(folder).unwrap();
    let plan = FramePlan {
        schema: PlanSchema::V1,
        sample: sample.to_owned(),
        platform: platform(1),
        build: Build {
            commit: Some(commit.to_owned()),
            tree: None,
            profile: "release".to_owned(),
        },
        entry: Hex128(1),
        scene: Hex128(2),
        replay: Hex128(3),
        frames: vec![],
    };
    plan.write(folder).unwrap();
}

#[test]
fn plans_are_read_by_sample_and_checked_against_the_candidate() {
    let (root, commit) = checkout("select-plans-tree");
    let candidate = Tree::candidate(&root).unwrap();
    let dir = scratch("select-plans");
    write_plan(&dir.join("m001"), "m001", &commit);
    fs::create_dir_all(dir.join("m002")).unwrap();
    let read = plans(&dir, &candidate).unwrap();
    assert_eq!(
        read.keys().collect::<BTreeSet<_>>(),
        BTreeSet::from([&"m001".to_owned()])
    );
}

/// Each error text a selection is refused with, pinned once.
#[test]
fn select_error_messages() {
    let (root, commit) = checkout("select-messages-tree");
    let candidate = Tree::candidate(&root).unwrap();
    let other = scratch("select-messages-other");
    write_plan(&other.join("m002"), "m001", &commit);
    let built = scratch("select-messages-built");
    write_plan(
        &built.join("m001"),
        "m001",
        "0000000000000000000000000000000000000000",
    );
    let errors = [
        plans(&other, &candidate).unwrap_err(),
        plans(&built, &candidate).unwrap_err(),
    ];
    let lines: Vec<String> = errors
        .iter()
        .map(|error| {
            [&other, &built, &root]
                .iter()
                .fold(error.to_string(), |text, dir| {
                    text.replace(&dir.display().to_string(), "<dir>")
                })
        })
        .map(|text| text.replace(&commit, "<commit>"))
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}
