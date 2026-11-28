//! Unit tests for `src/mutate/mod.rs`: for every operator, every mutation
//! of a fixture crate is judged a change that reaches the function it
//! edits, or every function naming the item it edits; a random mutation is
//! never judged nothing; edits apply in place, and draws are stratified.

use std::collections::BTreeSet;

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::change::tests::{RULES, checkout_of, judged_from};
use crate::change::{Side, Verdict};
use crate::mutate::operators::OPERATORS;
use crate::profile::table::FnId;
use crate::select::Affected;
use crate::select::tests::table_of;
use crate::source::tests::{library, repo};
use crate::source::{ItemKey, ItemKind};

/// A crate with a site for every operator, and code no operator touches.
const MUTANT: &str = r#"pub const TABLE: [u32; 3] = [1, 2, 3];
pub const LIMIT: u32 = 4 * 2;

pub const fn scaled(x: u32) -> u32 {
    x * 5
}

pub struct Point {
    pub x: u32,
    pub y: u32,
}

pub trait Area {
    fn area(&self) -> u32;
}

impl Area for Point {
    fn area(&self) -> u32 {
        self.x * self.y
    }
}

pub fn clamp(v: u32, hi: u32) -> u32 {
    if v > hi { hi } else { v }
}

pub fn step(p: &mut Point) {
    p.x += 1;
    record(p.x, p.y);
}

pub fn record(a: u32, b: u32) -> u32 {
    a - b
}

pub fn lookup(i: usize) -> u32 {
    TABLE[i] + LIMIT + scaled(2)
}

pub fn measure(p: &Point) -> u32 {
    p.area()
}

pub fn risky(p: *const u32) -> u32 {
    unsafe { *p + 1 }
}
"#;

/// The fixture tree.
const FILES: &[(&str, &str)] = &[("src/lib.rs", MUTANT)];

/// The fixture rules, with every operator.
fn rules() -> Rules {
    let all = r#"operators = ["literal", "compare", "arith", "swap-args", "delete-stmt", "shadow", "const-eval", "table"]"#;
    Rules::parse(&RULES.replace(r#"operators = ["literal"]"#, all)).unwrap()
}

/// The fixture's base read, and every mutation of it.
fn all_mutations(name: &str) -> (Side, Vec<Mutation>) {
    let root = checkout_of(name, FILES);
    let base = Side::read(&root, vec![library()]).unwrap();
    let mutations = generate(
        &base.root,
        &base.roots,
        &base.index,
        &rules(),
        1,
        usize::MAX,
    )
    .unwrap();
    (base, mutations)
}

/// The base keys of the function items whose names hold any of `names`.
fn naming(base: &Side, names: &BTreeSet<crate::source::Ident>) -> BTreeSet<ItemKey> {
    (base.index.items.iter())
        .filter(|item| matches!(item.kind, ItemKind::Fn | ItemKind::ConstFn))
        .filter(|item| !item.names.is_disjoint(names))
        .map(|item| item.key.clone())
        .collect()
}

/// The function items a mutation must reach: the function it edits, or
/// every function naming the item it edits; for a shadowing method, every
/// function naming the method.
fn must_reach(base: &Side, mutation: &Mutation) -> BTreeSet<ItemKey> {
    let line = mutation.line;
    if mutation.operator == Id::Shadow {
        let names = BTreeSet::from([crate::source::Ident::new("area")]);
        return naming(base, &names);
    }
    let enclosing = (base.index.items.iter())
        .filter(|item| !matches!(item.kind, ItemKind::Impl | ItemKind::Trait))
        .filter(|item| item.lines.0 <= line && line <= item.lines.1)
        .min_by_key(|item| item.lines.1 - item.lines.0)
        .unwrap_or_else(|| panic!("no item at line {line}"));
    match enclosing.kind {
        ItemKind::Fn => BTreeSet::from([enclosing.key.clone()]),
        _ => naming(base, &enclosing.declares.names),
    }
}

/// The function items whose coverage functions `affected` holds.
fn reached(base: &Side, affected: &Affected) -> BTreeSet<ItemKey> {
    let Affected::Functions(ids) = affected else {
        return (base.index.items.iter())
            .map(|item| item.key.clone())
            .collect();
    };
    let table = table_of(&base.index);
    let names: BTreeSet<&str> = ids
        .iter()
        .filter_map(|id: &FnId| table.function(*id))
        .map(|f| f.name.as_str())
        .collect();
    (base.index.items.iter())
        .filter(|item| names.contains(item.key.to_string().as_str()))
        .map(|item| item.key.clone())
        .collect()
}

/// Judges `mutation` of the fixture: its verdict and what it reaches.
fn judge(name: &str, mutation: &Mutation) -> (Side, Verdict, BTreeSet<ItemKey>) {
    let text = apply(MUTANT, &mutation.edits).unwrap();
    let (base, change) = judged_from(
        name,
        FILES,
        &[("src/lib.rs", Some(text.as_str()))],
        "aarch64-macos",
    );
    let affected = Affected::of(&change.verdict, &base.index, &table_of(&base.index));
    let reached = reached(&base, &affected);
    (base, change.verdict, reached)
}

#[rstest]
#[case::literal(Id::Literal)]
#[case::compare(Id::Compare)]
#[case::arith(Id::Arith)]
#[case::swap_args(Id::SwapArgs)]
#[case::delete_stmt(Id::DeleteStmt)]
#[case::shadow(Id::Shadow)]
#[case::const_eval(Id::ConstEval)]
#[case::table(Id::Table)]
fn every_mutation_reaches_what_it_edits(#[case] id: Id) {
    let name = format!("mutate-{id:?}");
    let (base, mutations) = all_mutations(&name);
    let ours: Vec<&Mutation> = mutations.iter().filter(|m| m.operator == id).collect();
    assert!(!ours.is_empty(), "the fixture has no site for {id:?}");
    for (at, mutation) in ours.iter().enumerate() {
        let (_, verdict, reached) = judge(&format!("{name}-{at}"), mutation);
        assert!(!matches!(verdict, Verdict::Nothing), "{mutation:?}");
        let missing: Vec<String> = (must_reach(&base, mutation).difference(&reached))
            .map(ToString::to_string)
            .collect();
        assert!(missing.is_empty(), "{mutation:?} misses {missing:?}");
    }
}

#[test]
fn no_mutation_edits_unsafe_code() {
    let (_, mutations) = all_mutations("mutate-unsafe");
    let risky = MUTANT.find("unsafe {").unwrap();
    assert!(
        mutations
            .iter()
            .all(|m| m.edits.iter().all(|e| e.byte_range.start < risky))
    );
}

#[test]
fn draws_are_stratified_over_operators() {
    let root = checkout_of("mutate-strata", FILES);
    let base = Side::read(&root, vec![library()]).unwrap();
    let drawn = generate(&base.root, &base.roots, &base.index, &rules(), 7, 8).unwrap();
    let operators: BTreeSet<Id> = drawn.iter().map(|m| m.operator).collect();
    assert_eq!(operators.len(), 8, "{drawn:?}");
    let again = generate(&base.root, &base.roots, &base.index, &rules(), 7, 8).unwrap();
    assert_eq!(drawn, again, "the same seed draws the same mutations");
}

/// Each error text a mutation is refused with, pinned once.
#[test]
fn mutate_error_messages() {
    let file = repo("src/lib.rs");
    let edit = |range: std::ops::Range<usize>| Edit {
        file: file.clone(),
        byte_range: range,
        text: String::new(),
    };
    let errors = [
        apply("abc", &[edit(0..2), edit(1..3)]).unwrap_err(),
        apply("abc", &[edit(2..9)]).unwrap_err(),
        mutations_in("fn (", &file, "fx", &[], &[]).unwrap_err(),
    ];
    let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
    insta::assert_snapshot!(lines.join("\n"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// A random applicable mutation is judged code or global, never
    /// nothing.
    #[test]
    fn a_random_mutation_is_never_nothing(seed in any::<u64>()) {
        let root = checkout_of("mutate-random-draw", FILES);
        let base = Side::read(&root, vec![library()]).unwrap();
        let drawn = generate(&base.root, &base.roots, &base.index, &rules(), seed, usize::MAX).unwrap();
        prop_assert!(!drawn.is_empty());
        let pick = &drawn[usize::try_from(seed % drawn.len() as u64).unwrap()];
        let (_, verdict, _) = judge("mutate-random-judge", pick);
        prop_assert!(
            matches!(verdict, Verdict::Code { metric_only: false, .. } | Verdict::Global(_) | Verdict::Plain(_)),
            "{pick:?}: {verdict:?}"
        );
    }

    #[test]
    fn a_never_panicking_mutation_walker(text in "[a-z0-9 +*<>=;(){}\\[\\]:,&!]{0,60}") {
        let operators: Vec<&Operator> = OPERATORS.iter().collect();
        if let Ok(mutations) = mutations_in(&text, &repo("src/lib.rs"), "fx", &operators, &[]) {
            for mutation in mutations {
                let _ = apply(&text, &mutation.edits);
            }
        }
    }
}
