//! Unit tests for `src/compiled/digest.rs`: an atom's digest is its own
//! bytes and what it points at, by name or by what an unnamed atom holds,
//! wherever it lies; atoms that point at each other round about are this
//! build's own.

use pretty_assertions::assert_eq;

use super::*;

/// A code atom named `names` of the bytes `bytes`, pointing at `targets`.
fn raw(names: &[&str], bytes: u128, targets: Vec<Target>) -> RawAtom {
    RawAtom {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        class: Class::Code,
        size: 16,
        bytes,
        references: (targets.into_iter().enumerate())
            .map(|(at, target)| Reference {
                at: at as u64 * 8,
                how: "Absolute".to_owned(),
                target,
                offset: 0,
                minus: None,
            })
            .collect(),
    }
}

/// The digest of the atom named `name` in `atoms`.
fn digest_of(atoms: &[Atom], name: &str) -> Hex128 {
    atoms
        .iter()
        .find(|atom| atom.names == [name])
        .unwrap()
        .digest
}

#[test]
fn an_atom_is_digested_alike_wherever_it_lies() {
    // `f` points at an unnamed constant and at `g` by name.
    let one = vec![
        raw(&["f"], 1, vec![Target::Atom(1), Target::Named("g".into())]),
        raw(&[], 7, vec![]),
        raw(&["g"], 2, vec![]),
    ];
    let two = vec![
        raw(&["g"], 2, vec![]),
        raw(&[], 9, vec![]),
        raw(&[], 7, vec![]),
        raw(&["f"], 1, vec![Target::Atom(2), Target::Named("g".into())]),
    ];
    let (one, two) = (atoms(one), atoms(two));
    assert_eq!(digest_of(&one, "f"), digest_of(&two, "f"));
    assert_eq!(digest_of(&one, "g"), digest_of(&two, "g"));
    // What an atom points at is kept, by index.
    assert_eq!(one[0].refs, [1, 2]);
    assert_eq!(two[3].refs, [0, 2]);
}

#[test]
fn a_changed_constant_changes_its_readers_and_a_changed_callee_does_not() {
    let base = || {
        vec![
            raw(&["f"], 1, vec![Target::Atom(1), Target::Named("g".into())]),
            raw(&[], 7, vec![]),
            raw(&["g"], 2, vec![]),
        ]
    };
    let mut constant = base();
    constant[1].bytes = 8;
    let mut callee = base();
    callee[2].bytes = 3;
    let (base, constant, callee) = (atoms(base()), atoms(constant), atoms(callee));
    assert_ne!(digest_of(&base, "f"), digest_of(&constant, "f"));
    // `g` is compared under its own name: `f` holds the same code.
    assert_eq!(digest_of(&base, "f"), digest_of(&callee, "f"));
    assert_ne!(digest_of(&base, "g"), digest_of(&callee, "g"));
}

#[test]
fn a_span_is_digested_by_every_atom_it_covers() {
    let build = |second: u128| {
        atoms(vec![
            raw(&["f"], 1, vec![Target::Span { first: 1, count: 2 }]),
            raw(&[], 7, vec![]),
            raw(&[], second, vec![]),
        ])
    };
    assert_ne!(digest_of(&build(8), "f"), digest_of(&build(9), "f"));
    assert_eq!(build(8)[0].refs, [1, 2]);
}

#[test]
fn unnamed_atoms_round_about_are_this_build_s_own() {
    // `f` points at an unnamed atom that points back at itself through
    // another: no digest by content, so two builds of it differ.
    let build = || {
        atoms(vec![
            raw(&["f"], 1, vec![Target::Atom(1)]),
            raw(&[], 7, vec![Target::Atom(2)]),
            raw(&[], 8, vec![Target::Atom(1)]),
        ])
    };
    assert_ne!(digest_of(&build(), "f"), digest_of(&build(), "f"));
}

#[test]
fn components_come_after_every_component_they_point_at() {
    // 0 -> 1 <-> 2 -> 3; 4 alone.
    let edges = vec![vec![1], vec![2], vec![1, 3], vec![], vec![]];
    let mut found: Vec<Vec<usize>> = components(&edges)
        .into_iter()
        .map(|mut c| {
            c.sort_unstable();
            c
        })
        .collect();
    let at = |node: usize| found.iter().position(|c| c.contains(&node)).unwrap();
    assert!(at(3) < at(1) && at(1) < at(0), "{found:?}");
    assert_eq!(found[at(1)], [1, 2]);
    found.sort();
    assert_eq!(found, [vec![0], vec![1, 2], vec![3], vec![4]]);
}

#[test]
fn copies_pointing_at_their_own_object_s_helpers_digest_alike() {
    let copies = atoms(vec![
        raw(&["find"], 1, vec![Target::Named("helper in a.o".into())]),
        raw(&["helper in a.o"], 2, vec![]),
        raw(&["find"], 1, vec![Target::Named("helper in b.o".into())]),
        raw(&["helper in b.o"], 2, vec![]),
    ]);
    assert_eq!(copies[0].digest, copies[2].digest);
    // Each copy points at its own object's helper.
    assert_eq!(
        (copies[0].refs.clone(), copies[2].refs.clone()),
        (vec![1], vec![3])
    );
}
