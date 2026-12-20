//! Unit tests for `src/compiled/diff.rs`: a base atom is changed when its
//! name has other digests in the candidate, never when the candidate lacks
//! it; whole builds that differ redraw every frame; and a change reaches
//! the nearest functions the coverage names through what points at it.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::compiled::{CompiledSchema, Source};
use nakkash_engine::record::Hex128;

/// An atom of `class` named `names`, of digest `digest`, pointing at
/// `refs`.
fn atom(names: &[&str], class: Class, digest: u128, refs: &[u32]) -> Atom {
    Atom {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        class,
        digest: Hex128(digest),
        refs: refs.to_vec(),
    }
}

/// A build of `atoms`, its other parts alike in every test.
fn build(atoms: Vec<Atom>) -> Compiled {
    Compiled {
        schema: CompiledSchema::V1,
        source: Source {
            commit: "c0".to_owned(),
            changes: None,
        },
        toolchain: "rustc 1.92.0".to_owned(),
        recipe: Hex128(1),
        link: vec!["-arch".to_owned(), "arm64".to_owned()],
        unreadable: Vec::new(),
        binary: None,
        atoms,
    }
}

/// The changed atoms between builds of `base` and `candidate`.
fn changed_between(base: Vec<Atom>, candidate: Vec<Atom>) -> Vec<u32> {
    let found = difference(&build(base), &build(candidate));
    assert_eq!(found.causes, Vec::<String>::new());
    found.changed.into_iter().collect()
}

#[test]
fn an_atom_is_changed_when_its_name_has_another_digest() {
    let base = vec![
        atom(&["a"], Class::Code, 1, &[]),
        atom(&["b"], Class::Code, 2, &[]),
        atom(&[], Class::Data, 3, &[]),
    ];
    assert_eq!(
        changed_between(base.clone(), base.clone()),
        Vec::<u32>::new()
    );
    // Elsewhere in the candidate, beside new atoms: the same.
    let moved = vec![
        atom(&["new"], Class::Code, 9, &[]),
        atom(&["b"], Class::Code, 2, &[]),
        atom(&["a"], Class::Code, 1, &[]),
    ];
    assert_eq!(changed_between(base.clone(), moved), Vec::<u32>::new());
    let other = vec![
        atom(&["a"], Class::Code, 7, &[]),
        atom(&["b"], Class::Code, 2, &[]),
    ];
    assert_eq!(changed_between(base, other), [0]);
}

#[test]
fn a_name_the_candidate_lacks_is_no_change_of_its_own() {
    let base = vec![
        atom(&["gone"], Class::Code, 1, &[]),
        atom(&["kept"], Class::Code, 2, &[]),
    ];
    let candidate = vec![atom(&["kept"], Class::Code, 2, &[])];
    assert_eq!(changed_between(base, candidate), Vec::<u32>::new());
}

#[rstest]
#[case::more_copies_of_one(&[1, 1], &[1, 1, 1], false)]
#[case::one_copy_changed(&[1], &[2], true)]
#[case::the_same_copies(&[1, 2], &[2, 1], false)]
#[case::a_copy_changed(&[1, 2], &[1, 3], true)]
#[case::a_copy_more(&[1, 2], &[1, 2, 2], true)]
fn copies_of_one_name_must_match_copy_for_copy(
    #[case] base: &[u128],
    #[case] candidate: &[u128],
    #[case] is_changed: bool,
) {
    let copies = |digests: &[u128]| {
        digests
            .iter()
            .map(|d| atom(&["copy"], Class::Code, *d, &[]))
            .collect()
    };
    let changed = changed_between(copies(base), copies(candidate));
    assert_eq!(!changed.is_empty(), is_changed, "{changed:?}");
}

#[rstest]
#[case::toolchain("toolchain", "the trees build with other toolchains")]
#[case::recipe("recipe", "the trees were compiled by other recipes")]
#[case::link("link", "the binary is linked with other flags")]
#[case::unreadable(
    "unreadable",
    "1 relocations of the candidate could not be read, such as x.o: a relocation"
)]
#[case::roots("roots", "a table the loader or the runtime reads changed")]
fn builds_that_differ_as_a_whole_redraw_every_frame(#[case] part: &str, #[case] cause: &str) {
    let base = build(vec![atom(&[], Class::Root, 1, &[])]);
    let mut candidate = base.clone();
    match part {
        "toolchain" => candidate.toolchain = "rustc 1.93.0".to_owned(),
        "recipe" => candidate.recipe = Hex128(2),
        "link" => candidate.link.push("-dead_strip".to_owned()),
        "unreadable" => candidate.unreadable.push("x.o: a relocation".to_owned()),
        "roots" => candidate.atoms[0].digest = Hex128(5),
        other => panic!("no part {other}"),
    }
    assert_eq!(difference(&base, &candidate).causes, [cause]);
}

/// A base whose atom 0 (`f`, a function of the coverage) points at atom 1,
/// unnamed, which points at atom 2 (`g`, a generic the coverage does not
/// name); `main` points at `f`; atom 4 is a root table pointing at atom 5;
/// atom 6 nothing points at.
fn graph() -> Compiled {
    build(vec![
        atom(&["f"], Class::Code, 1, &[1]),
        atom(&[], Class::Code, 2, &[2]),
        atom(&["g"], Class::Code, 3, &[]),
        atom(&["main"], Class::Code, 4, &[0]),
        atom(&[], Class::Root, 5, &[5]),
        atom(&["init"], Class::Code, 6, &[]),
        atom(&["lonely"], Class::Code, 7, &[]),
    ])
}

/// What changing `atoms` of [`graph`] reaches: functions by name, roots.
fn reached(atoms: &[u32]) -> (Vec<String>, Vec<String>) {
    let base = graph();
    let named = |atom: &Atom| (atom.names == ["f"]).then(|| vec!["f".to_owned()]);
    let entries = ["main".to_owned()];
    let reach = reach(&base, &atoms.iter().copied().collect(), named, &entries);
    (reach.functions.into_iter().collect(), reach.roots)
}

#[test]
fn a_change_reaches_the_nearest_named_functions_through_what_points_at_it() {
    // `f` itself.
    assert_eq!(reached(&[0]), (vec!["f".to_owned()], vec![]));
    // `g`, the coverage names not: through the unnamed atom to `f`, which
    // stops the walk before `main`.
    assert_eq!(reached(&[2]), (vec!["f".to_owned()], vec![]));
    // Nothing points at `lonely`, which no frame can run.
    assert_eq!(reached(&[6]), (vec![], vec![]));
}

#[test]
fn reaching_the_entry_or_a_root_table_is_every_frame() {
    assert_eq!(reached(&[3]), (vec![], vec!["main".to_owned()]));
    assert_eq!(reached(&[5]), (vec![], vec!["a root table".to_owned()]));
}
