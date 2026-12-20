//! Unit tests for `src/select/compiled.rs`: the source model still decides
//! a plain run and what lies outside the code; the compiled code decides
//! the rest, its changed functions less the measure's, and a build that
//! differs as a whole, or a change that reaches the entry, redraws every
//! frame.

use pretty_assertions::assert_eq;

use super::*;
use crate::change::tests::{judged_with_base, rules};
use crate::compiled::{Class, CompiledSchema, Source};
use crate::rules::{Match, RepoPath};
use crate::select::spans::tests::table as coverage_table;
use nakkash_engine::record::Hex128;

/// The symbols of the fixture's functions, as both builds and the
/// coverage name them: `fx::shapes::measured`, `fx::diff::error` (the
/// measure's), and `main`.
const MEASURED: &str = "_RNvNtCs1_2fx6shapes8measured";
const ERROR: &str = "_RNvNtCs1_2fx4diff5error";

/// A build whose `measured` and `error` have the digests given, `main`
/// pointing at both.
fn build(measured: u128, error: u128) -> Compiled {
    let atom = |name: &str, digest: u128, refs: &[u32]| Atom {
        names: vec![name.to_owned()],
        class: Class::Code,
        digest: Hex128(digest),
        refs: refs.to_vec(),
    };
    Compiled {
        schema: CompiledSchema::V1,
        source: Source {
            commit: "c0".to_owned(),
            changes: None,
        },
        toolchain: "rustc 1.92.0".to_owned(),
        recipe: Hex128(1),
        link: Vec::new(),
        unreadable: Vec::new(),
        binary: None,
        atoms: vec![
            atom(MEASURED, measured, &[]),
            atom(ERROR, error, &[]),
            atom("_main", 9, &[0, 1]),
        ],
    }
}

/// What `verdict` affects between builds `base` and `candidate` of the
/// fixture, whose coverage has `measured` (`FnId(0)`) and `error`
/// (`FnId(1)`) over their lines.
fn judged(verdict: &Verdict, base: &Compiled, candidate: &Compiled) -> (Affected, Explained) {
    let (side, _) = judged_with_base("select-compiled", &[], "aarch64-macos");
    let line = |name: &str| {
        let item = (side.index.items.iter())
            .find(|item| item.key.path.name.as_deref() == Some(name))
            .unwrap();
        (item.file.to_string(), item.lines)
    };
    let ((measured_file, measured), (error_file, error)) = (line("measured"), line("error"));
    let table = coverage_table(&[
        (MEASURED, &measured_file, measured.0, measured.1),
        (ERROR, &error_file, error.0, error.1),
    ]);
    let compiled = Table::compiled().unwrap();
    affected(
        verdict,
        base,
        candidate,
        &side.index,
        &table,
        CoverageSource::Counters,
        &rules(),
        &compiled,
    )
}

/// A global rule's cause naming `file`.
fn rule(file: &str) -> Cause {
    Cause::Rule {
        rule: Match::File(RepoPath::try_from(file.to_owned()).unwrap()),
        at: file.to_owned(),
    }
}

#[test]
fn a_plain_run_and_what_lies_outside_the_code_are_the_source_s() {
    let same = build(1, 2);
    let plain = Verdict::Plain(vec![rule("src/identity.rs")]);
    let (affected, explained) = judged(&plain, &same, &same);
    assert!(matches!(affected, Affected::Plain(_)));
    assert!(explained.decided_by_source);
    let file = RepoPath::try_from("data/other.json".to_owned()).unwrap();
    let outside = Verdict::Global(vec![rule("Cargo.lock"), Cause::Unclassified { file }]);
    let (affected, explained) = judged(&outside, &same, &same);
    let Affected::Global(causes) = affected else {
        panic!("{affected:?}");
    };
    // Only what the compiled code cannot see is left.
    assert!(
        matches!(causes[..], [Cause::Unclassified { .. }]),
        "{causes:?}"
    );
    assert!(explained.decided_by_source);
}

#[test]
fn what_the_compiled_code_sees_it_decides() {
    let (base, same) = (build(1, 2), build(1, 2));
    // A global rule the comparison sees: the builds are alike, so nothing.
    let lock = Verdict::Global(vec![rule("Cargo.lock")]);
    let (affected, explained) = judged(&lock, &base, &same);
    assert_eq!(affected, Affected::Functions(BTreeSet::new()));
    assert_eq!((explained.decided_by_source, explained.changed), (false, 0));
    // `measured` changed: its function, whatever the source model said.
    let (affected, explained) = judged(&Verdict::Nothing, &base, &build(3, 2));
    assert_eq!(affected, Affected::Functions(BTreeSet::from([FnId(0)])));
    assert_eq!(explained.changed_names, ["fx::shapes::measured"]);
    assert_eq!(explained.functions, 1);
}

#[test]
fn the_measure_s_functions_redraw_nothing() {
    let (affected, explained) = judged(&Verdict::Nothing, &build(1, 2), &build(1, 5));
    assert_eq!(affected, Affected::Functions(BTreeSet::new()));
    assert_eq!(explained.changed, 1);
    assert_eq!(explained.functions, 0);
}

#[test]
fn a_build_that_differs_whole_or_a_changed_entry_is_every_frame() {
    let base = build(1, 2);
    let mut other = build(1, 2);
    other.toolchain = "rustc 1.93.0".to_owned();
    let (affected, explained) = judged(&Verdict::Nothing, &base, &other);
    let Affected::Global(causes) = affected else {
        panic!("{affected:?}");
    };
    assert_eq!(
        causes,
        [Cause::Compiled {
            reason: "the trees build with other toolchains".to_owned()
        }]
    );
    assert_eq!(explained.causes.len(), 1);
    let mut entry = build(1, 2);
    entry.atoms[2].digest = Hex128(10);
    let (affected, explained) = judged(&Verdict::Nothing, &base, &entry);
    assert!(matches!(affected, Affected::Global(_)), "{affected:?}");
    assert_eq!(explained.roots, ["_main"]);
}

/// A flag coverage (D109) names the flag build's atoms by their bare keys:
/// a local copy's key in its object is matched without the object, a
/// changed atom the table names selects its own entry, and the measure's
/// spans take nothing away (no entry lies in a file of the tree).
#[test]
fn a_flag_coverage_names_atoms_by_their_bare_keys() {
    let local = format!("{MEASURED} in fx-#.fx.#-cgu.0.rcgu.o");
    let mut base = build(1, 2);
    base.atoms[0].names = vec![local.clone()];
    let mut candidate = build(3, 2);
    candidate.atoms[0].names = vec![local];
    let table = FunctionTable::of_flags(&[MEASURED.to_owned(), "_main".to_owned()]).unwrap();
    let (side, _) = judged_with_base("select-compiled-flags", &[], "aarch64-macos");
    let compiled = Table::compiled().unwrap();
    let (affected, explained) = affected(
        &Verdict::Nothing,
        &base,
        &candidate,
        &side.index,
        &table,
        CoverageSource::Flags,
        &rules(),
        &compiled,
    );
    let Affected::Functions(functions) = affected else {
        panic!("{affected:?}");
    };
    assert_eq!(functions.into_iter().collect::<Vec<_>>(), [FnId(0)]);
    assert_eq!(explained.changed, 1);
}
