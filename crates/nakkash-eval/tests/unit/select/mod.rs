//! Unit tests for `src/select/mod.rs`: a verdict's names reach the
//! coverage functions of every item that names them, a derive change
//! reaches what its type reaches, and plans are refused when they are
//! another sample's or another tree's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use nakkash_engine::record::{Build, Hex128, PlanSchema};
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::change::items::ItemChangeKind;
use crate::change::tests::rules;
use crate::change::tests::{BASE, judged_from, judged_with_base, replaced};
use crate::change::{Change, Side, names_item};
use crate::cover::store::{FrameCoverage, Phases};
use crate::cover::tests::platform;
use crate::mutate::operators::{OPERATORS, Operator};
use crate::mutate::{Edit, Mutation, apply, mutations_in};
use crate::profile::table::Executed;
use crate::select::frames::Reason as FrameReason;
use crate::select::frames::tests::inputs;
use crate::select::spans::tests::table;
use crate::source::Reason;
use crate::source::tests::repo;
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

/// A library `fx` whose only source file is `lib`.
fn library_tree(lib: &str) -> [(&str, &str); 3] {
    [
        ("Cargo.toml", "[package]\nname = \"fx\"\n"),
        ("Cargo.lock", "# lock 1\n"),
        ("src/lib.rs", lib),
    ]
}

/// The last segments of the names of the coverage functions that the
/// change of `lib` from replacing `from` with `to` affects, or the verdict
/// when it is no code verdict.
fn reached(
    name: &str,
    lib: &str,
    from: &str,
    to: &str,
) -> std::result::Result<Vec<String>, Verdict> {
    assert!(lib.contains(from), "no `{from}`");
    let edited = lib.replacen(from, to, 1);
    let (base, change) = judged_from(
        name,
        &library_tree(lib),
        &[("src/lib.rs", Some(edited.as_str()))],
        "aarch64-macos",
    );
    let table = table_of(&base.index);
    let Affected::Functions(ids) = Affected::of(&change.verdict, &base.index, &table) else {
        return Err(change.verdict);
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
    Ok(names)
}

/// Depths compared by `<`, which runs `PartialOrd::lt`: the base's comes
/// from the trait, so no function of the impl runs it.
const ORDERED: &str = r#"
use std::cmp::Ordering;
pub struct Depth(pub f32);
impl PartialEq for Depth {
    fn eq(&self, o: &Self) -> bool { self.0 == o.0 }
}
impl PartialOrd for Depth {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> { self.0.partial_cmp(&o.0) }
}
pub struct Layers(pub Vec<Depth>);
pub fn nearer(l: &Layers) -> bool { l.0[0] < l.0[1] }
pub fn unrelated() -> u32 { 1 }
"#;

/// Steps summed, which runs `Iterator::fold`: the base's from the trait.
const STEPS: &str = r#"
pub struct Steps { pub at: u32, pub end: u32 }
impl Iterator for Steps {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.at < self.end { self.at += 1; Some(self.at) } else { None }
    }
}
pub fn total(n: u32) -> u32 { Steps { at: 0, end: n }.sum() }
pub fn unrelated() -> u32 { 1 }
"#;

/// Two traits of one name, the method called by the one imported `as _`.
const BLENDS: &str = r#"
pub mod fast {
    pub trait Blend { fn mix(&self) -> u32; }
    impl Blend for u32 { fn mix(&self) -> u32 { self + 1 } }
}
pub mod exact {
    pub trait Blend { fn mix(&self) -> u32; }
    impl Blend for u32 { fn mix(&self) -> u32 { self + 2 } }
}
pub mod draw {
    use crate::fast::Blend as _;
    pub fn draw(x: u32) -> u32 { x.mix() }
}
pub fn unrelated() -> u32 { 1 }
"#;

/// A method whose call another imported trait's method would win by
/// autoref order.
const AUTOREF: &str = r#"
pub struct X(pub u32);
pub mod a {
    pub trait A { fn m(self) -> u32; }
    impl A for &crate::X { fn m(self) -> u32 { self.0 + 1 } }
}
pub mod b {
    pub trait B { fn m(self) -> u32; }
    impl B for crate::X { fn m(self) -> u32 { self.0 + 2 } }
}
pub mod draw {
    use crate::a::A;
    pub fn draw(v: u32) -> u32 { crate::X(v).m() }
}
pub fn unrelated() -> u32 { 1 }
"#;

/// A trait's provided method called on a type.
const PROVIDED: &str = r#"
pub trait Scale { fn base(&self) -> u32; }
pub struct Unit;
impl Scale for Unit { fn base(&self) -> u32 { 1 } }
pub fn scaled(u: &Unit) -> u32 { u.base() }
pub fn unrelated() -> u32 { 1 }
"#;

/// Changes whose code the base ran without naming what changed: each must
/// reach the function that runs it, and not an unrelated one (review
/// probes of Task 14).
#[rstest]
#[case::an_override_added_to_a_trait_impl(
    "hole-lt",
    ORDERED,
    "self.0.partial_cmp(&o.0) }",
    "self.0.partial_cmp(&o.0) }\n    fn lt(&self, o: &Self) -> bool { self.0 > o.0 }",
    "nearer"
)]
#[case::an_override_removed_from_a_trait_impl(
    "hole-lt-removed",
    &ORDERED.replace(
        "self.0.partial_cmp(&o.0) }",
        "self.0.partial_cmp(&o.0) }\n    fn lt(&self, o: &Self) -> bool { self.0 > o.0 }",
    ),
    "\n    fn lt(&self, o: &Self) -> bool { self.0 > o.0 }",
    "",
    "nearer"
)]
#[case::a_fold_added_to_an_iterator(
    "hole-fold",
    STEPS,
    "    type Item = u32;\n",
    "    type Item = u32;\n    fn fold<B, F: FnMut(B, u32) -> B>(self, init: B, _f: F) -> B { init }\n",
    "total"
)]
#[case::a_trait_import_as_underscore_moved(
    "hole-anon",
    BLENDS,
    "use crate::fast::Blend as _;",
    "use crate::exact::Blend as _;",
    "draw"
)]
#[case::a_trait_import_added(
    "hole-autoref",
    AUTOREF,
    "    use crate::a::A;\n",
    "    use crate::a::A;\n    use crate::b::B;\n",
    "draw"
)]
#[case::a_provided_method_added_to_a_trait(
    "hole-provided",
    PROVIDED,
    "fn base(&self) -> u32; }",
    "fn base(&self) -> u32;\n    fn twice(&self) -> u32 { 2 } }",
    "base"
)]
fn a_change_reaches_code_that_runs_it_unnamed(
    #[case] name: &str,
    #[case] lib: &str,
    #[case] from: &str,
    #[case] to: &str,
    #[case] runs: &str,
) {
    let names = reached(name, lib, from, to).unwrap();
    assert!(names.iter().any(|n| n == runs), "{runs} not in {names:?}");
    assert!(!names.iter().any(|n| n == "unrelated"), "{names:?}");
}

/// The library the nested-item cases edit: a trait method called on a
/// type, and functions whose bodies the cases fill.
const BAG: &str = "pub trait Len { fn len(&self) -> usize; }\npub struct Bag(pub u32);\nimpl Len for Bag { fn len(&self) -> usize { 1 } }\npub fn size(b: &Bag) -> usize { b.len() }\npub fn setup() -> u32 { 0 }\npub fn unrelated() -> u32 { 1 }\n";

/// The `setup` the nested-item cases replace.
const SETUP: &str = "pub fn setup() -> u32 { 0 }";

/// Code inside a body that acts outside it, and an item the linker reaches
/// without a name, are code the model cannot see into: an impl shadowing
/// a trait method for every caller, one a macro writes, an exported macro
/// or symbol, a section the runtime reads (re-review probes of Task 14).
#[rstest]
#[case::an_inherent_impl(
    SETUP,
    "pub fn setup() -> u32 {\n    impl Bag { pub fn len(&self) -> usize { 2 } }\n    0\n}",
    Reason::NestedItem
)]
#[case::a_trait_impl_in_a_const(
    SETUP,
    "pub fn setup() -> u32 { 0 }\nconst _: () = { impl Clone for Bag { fn clone(&self) -> Bag { Bag(1) } } };",
    Reason::NestedItem
)]
#[case::an_exported_macro(
    SETUP,
    "pub fn setup() -> u32 {\n    #[macro_export]\n    macro_rules! seven { () => { 7 } }\n    0\n}",
    Reason::NestedItem
)]
#[case::an_exported_symbol(
    SETUP,
    "pub fn setup() -> u32 {\n    #[unsafe(no_mangle)]\n    extern \"C\" fn hook() {}\n    0\n}",
    Reason::NestedItem
)]
#[case::an_impl_in_a_macro_input(
    SETUP,
    "pub fn setup() -> u32 {\n    let v = vec![{ impl Bag { pub fn len(&self) -> usize { 2 } } 0u32 }];\n    v[0]\n}",
    Reason::NestedItem
)]
#[case::an_impl_in_a_thread_local(
    SETUP,
    "pub fn setup() -> u32 {\n    thread_local! { static T: u32 = { impl Bag { pub fn len(&self) -> usize { 2 } } 0 }; }\n    0\n}",
    Reason::NestedItem
)]
#[case::an_impl_a_local_macro_writes(
    SETUP,
    "pub fn setup() -> u32 {\n    macro_rules! mk { () => { impl Bag { pub fn len(&self) -> usize { 2 } } } }\n    mk!();\n    0\n}",
    Reason::NestedItem
)]
#[case::an_impl_a_macro_of_the_tree_writes(
    SETUP,
    "pub fn setup() -> u32 {\n    mk!(Bag);\n    0\n}\nmacro_rules! mk { ($t:ty) => { impl $t { pub fn len(&self) -> usize { 2 } } } }",
    Reason::NestedItem
)]
#[case::a_section_in_a_body(
    SETUP,
    "pub fn setup() -> u32 {\n    #[used]\n    #[unsafe(link_section = \"__DATA,__mod_init_func\")]\n    static INIT: extern \"C\" fn() = { extern \"C\" fn init() {} init };\n    0\n}",
    Reason::NestedItem
)]
#[case::a_section_of_a_module(
    SETUP,
    "pub fn setup() -> u32 { 0 }\n#[used]\n#[unsafe(link_section = \"__DATA,__mod_init_func\")]\nstatic INIT: extern \"C\" fn() = { extern \"C\" fn init() {} init };",
    Reason::LinkedItem
)]
#[case::an_allocator(
    SETUP,
    "pub fn setup() -> u32 { 0 }\n#[global_allocator]\nstatic ALLOC: std::alloc::System = std::alloc::System;",
    Reason::LinkedItem
)]
#[case::an_impl_in_a_method_body(
    SETUP,
    "pub fn setup() -> u32 { 0 }\nimpl Bag { pub fn make() -> Bag {\n    impl Clone for Bag { fn clone(&self) -> Bag { Bag(1) } }\n    Bag(0)\n} }",
    Reason::NestedItem
)]
#[case::an_impl_in_a_provided_method(
    "pub trait Len { fn len(&self) -> usize; }",
    "pub trait Len { fn len(&self) -> usize; fn twice(&self) -> usize {\n    impl Clone for Bag { fn clone(&self) -> Bag { Bag(1) } }\n    2 } }",
    Reason::NestedItem
)]
fn code_acting_outside_its_place_is_global(
    #[case] from: &str,
    #[case] to: &str,
    #[case] reason: Reason,
) {
    let verdict = reached(&format!("hole-nested-{}", to.len()), BAG, from, to).unwrap_err();
    let Verdict::Global(causes) = verdict else {
        panic!("not global: {verdict:?}");
    };
    assert!(
        (causes.iter())
            .any(|cause| matches!(cause, Cause::Unmodelled { reason: r, .. } if *r == reason)),
        "{causes:?}"
    );
}

/// A changed import reaches every function of its module, wherever the
/// trait it brings in comes from: through a module alias, a renamed
/// re-export, or outside the tree (re-review probes of Task 14).
#[rstest]
#[case::through_a_module_alias("use crate::one as t;", "use crate::two as t;")]
#[case::moved_off_a_module_alias("use t::Ext;", "use crate::two::Ext;")]
#[case::by_a_renamed_re_export(
    "pub mod draw {\n",
    "pub mod draw {\n    use crate::prelude::Mixer;\n"
)]
#[case::a_re_export_renamed_again(
    "pub use crate::two::Ext as Mixer;",
    "pub use crate::one::Ext as Mixer;"
)]
fn a_changed_import_reaches_its_module(#[case] from: &str, #[case] to: &str) {
    // `X(v).m()` runs the inherent `X::m(&self)` in the base; with
    // `two::Ext` in scope its `m(self)` wins by value.
    const ALIASED: &str = r#"
pub struct X(pub u32);
impl X { pub fn m(&self) -> u32 { self.0 } }
pub mod one {
    pub trait Ext { fn other(&self) -> u32; }
    impl Ext for crate::X { fn other(&self) -> u32 { 0 } }
}
pub mod two {
    pub trait Ext { fn m(self) -> u32; }
    impl Ext for crate::X { fn m(self) -> u32 { self.0 + 9 } }
}
pub mod prelude { pub use crate::two::Ext as Mixer; }
pub mod draw {
    use crate::one as t;
    use t::Ext;
    pub fn draw(v: u32) -> u32 { crate::X(v).m() }
}
pub mod user {
    use crate::prelude::Mixer;
    pub fn used(v: u32) -> u32 { crate::X(v).m() }
}
pub fn unrelated() -> u32 { 1 }
"#;
    let names = reached(&format!("hole-import-{}", to.len()), ALIASED, from, to).unwrap();
    let runs = match from.starts_with("pub use") {
        true => "used",
        false => "draw",
    };
    assert!(names.iter().any(|n| n == runs), "{runs} not in {names:?}");
    assert!(!names.iter().any(|n| n == "unrelated"), "{names:?}");
}

/// A trait from outside the tree, imported anew, reaches its module.
#[test]
fn an_import_from_outside_the_tree_reaches_its_module() {
    const SHOWN: &str = "pub mod show {\n    use std::cell::RefCell;\n    use std::rc::Rc;\n    pub fn shown(c: &Rc<RefCell<u32>>) -> usize { format!(\"{:?}\", c.borrow()).len() }\n}\npub fn unrelated() -> u32 { 1 }\n";
    let names = reached(
        "hole-extern-trait",
        SHOWN,
        "    use std::rc::Rc;\n",
        "    use std::rc::Rc;\n    use std::borrow::Borrow;\n",
    )
    .unwrap();
    assert_eq!(names, ["shown"]);
}

/// An impl's own generic parameters name no type of the tree: a method
/// added to `impl<T: Copy> Iterator for Steps<T>` reaches what names
/// `Steps`, not what names `T`.
#[test]
fn an_impls_own_parameters_are_no_header_names() {
    const GENERIC: &str = "pub struct Steps<T> { pub at: u32, pub v: T }\nimpl<T: Copy> Iterator for Steps<T> {\n    type Item = T;\n    fn next(&mut self) -> Option<T> { if self.at < 3 { self.at += 1; Some(self.v) } else { None } }\n}\npub fn total(n: u32) -> usize { Steps { at: n, v: 1u8 }.count() }\npub fn unrelated<T>(t: T) -> T { t }\n";
    let names = reached(
        "hole-generic-header",
        GENERIC,
        "    type Item = T;\n",
        "    type Item = T;\n    fn count(self) -> usize { 0 }\n",
    )
    .unwrap();
    assert!(names.iter().any(|n| n == "total"), "{names:?}");
    assert!(!names.iter().any(|n| n == "unrelated"), "{names:?}");
}

/// A provided method added to a trait with a blanket impl reaches the
/// calls of its name, which it may now win by value.
#[test]
fn a_provided_method_of_a_blanket_trait_reaches_its_callers() {
    const BLANKET: &str = "pub struct W(pub u32);\nimpl W { pub fn len(&self) -> usize { 1 } }\npub trait Size { fn other(&self) -> u32 { 0 } }\nimpl<T> Size for T {}\npub fn draw(w: W) -> usize { w.len() }\npub fn unrelated() -> u32 { 1 }\n";
    let names = reached(
        "hole-blanket",
        BLANKET,
        "fn other(&self) -> u32 { 0 } }",
        "fn other(&self) -> u32 { 0 }\n    fn len(self) -> usize where Self: Sized { 9 } }",
    )
    .unwrap();
    assert!(names.iter().any(|n| n == "draw"), "{names:?}");
    assert!(!names.iter().any(|n| n == "unrelated"), "{names:?}");
}

/// A body change of a function others reach by a glob re-export reaches
/// it alone; an item added beside it is not global.
#[test]
fn a_glob_re_export_leaves_bodies_their_own() {
    const GLOB: &str = "pub mod fast { pub fn mix(x: u32) -> u32 { x + 1 } }\npub mod api { pub use crate::fast::*; }\npub mod draw { pub fn draw(x: u32) -> u32 { crate::api::mix(x) } }\npub fn unrelated() -> u32 { 1 }\n";
    assert_eq!(
        reached("hole-glob-body", GLOB, "x + 1", "x + 2").unwrap(),
        ["mix"]
    );
    let added = reached(
        "hole-glob-add",
        GLOB,
        "pub mod fast { ",
        "pub mod fast { pub fn shade() -> u32 { 3 } ",
    )
    .unwrap();
    assert!(!added.iter().any(|n| n == "unrelated"), "{added:?}");
}

/// A nested function or type acts only inside its body: the body's
/// function alone.
#[test]
fn a_nested_fn_or_type_stays_its_bodys() {
    let lib = "pub fn setup() -> u32 { 0 }\npub fn unrelated() -> u32 { 1 }\n";
    let names = reached(
        "hole-nested-fn",
        lib,
        "pub fn setup() -> u32 { 0 }",
        "pub fn setup() -> u32 {\n    struct Local;\n    fn seven() -> u32 { 7 }\n    seven()\n}",
    )
    .unwrap();
    assert_eq!(names, ["setup"]);
}

#[test]
fn a_selection_counts_its_frames() {
    let frame = |index, reason: FrameReason, other: FrameReason| FrameSelection {
        index,
        reason,
        other,
    };
    let samples = BTreeMap::from([(
        "m001".to_owned(),
        vec![
            frame(0, FrameReason::Unaffected, FrameReason::Unaffected),
            frame(1, FrameReason::Code(vec![FnId(1)]), FrameReason::Unaffected),
            frame(2, FrameReason::Identity, FrameReason::Identity),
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

/// Every mutation every operator makes in the Rust files of the change
/// model's fixture tree, made once.
fn fixture_mutations() -> &'static [Mutation] {
    static MUTATIONS: OnceLock<Vec<Mutation>> = OnceLock::new();
    MUTATIONS.get_or_init(|| {
        let operators: Vec<&Operator> = OPERATORS.iter().collect();
        let traits = [vec!["shapes".to_owned(), "Measure".to_owned()]];
        (BASE.iter())
            .filter(|(path, _)| path.ends_with(".rs"))
            .flat_map(|(path, text)| {
                mutations_in(text, &repo(path), "fx", &operators, &traits).unwrap()
            })
            .collect()
    })
}

/// The fixture tree read, and the change `mutations` make to it, judged on
/// a Mac; none when their edits overlap.
fn mutated(name: &str, mutations: &[&Mutation]) -> Option<(Side, Change)> {
    let files: BTreeSet<&str> = (mutations.iter())
        .map(|mutation| mutation.edits[0].file.as_str())
        .collect();
    // Each file's edits made at once, read in its base text.
    let mut edited: Vec<(&str, String)> = Vec::new();
    for path in files {
        let base = BASE.iter().find(|(p, _)| *p == path).unwrap().1;
        let edits: Vec<Edit> = (mutations.iter())
            .flat_map(|mutation| mutation.edits.iter().cloned())
            .filter(|edit| edit.file.as_str() == path)
            .collect();
        edited.push((path, apply(base, &edits).ok()?));
    }
    let edits: Vec<(&str, Option<&str>)> = (edited.iter())
        .map(|(path, text)| (*path, Some(text.as_str())))
        .collect();
    Some(judged_from(name, BASE, &edits, "aarch64-macos"))
}

/// Random coverage of `frames` frames over functions `0..24`, under two
/// conditions.
fn random_coverage(frames: usize) -> impl Strategy<Value = Vec<FrameCoverage>> {
    let ids = || prop::collection::btree_set(0u32..24, 0..6);
    prop::collection::vec((ids(), ids(), ids(), ids()), frames).prop_map(|lists| {
        (lists.into_iter().enumerate())
            .map(|(index, (a, b, c, d))| {
                let executed = |ids: BTreeSet<u32>| {
                    Executed(ids.into_iter().map(|id| (FnId(id), 1)).collect())
                };
                FrameCoverage {
                    index,
                    conditions: vec![
                        Phases {
                            prepare: executed(a),
                            draw: executed(b),
                        },
                        Phases {
                            prepare: executed(c),
                            draw: executed(d),
                        },
                    ],
                }
            })
            .collect()
    })
}

/// Whether each frame of `m001` is drawn again for `change` of the base
/// `side`, over `coverage`, under `policy`.
fn drawn(side: &Side, change: &Change, coverage: &[FrameCoverage], policy: Policy) -> Vec<bool> {
    let (base, _, plans) = inputs();
    let table = table_of(&side.index);
    let affected = Affected::of(&change.verdict, &side.index, &table);
    let coverage = BTreeMap::from([("m001".to_owned(), coverage.to_vec())]);
    let frames = frames::select(&base, &coverage, &plans, &affected, policy);
    frames["m001"].iter().map(|f| f.reason.affected()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A change that makes another one too never draws fewer frames, under
    /// either policy: over pairs of generated mutations of the fixture
    /// tree.
    #[test]
    fn the_selection_is_monotone(
        coverage in random_coverage(3),
        one in 0..fixture_mutations().len(),
        other in 0..fixture_mutations().len(),
    ) {
        let all = fixture_mutations();
        let Some((side, alone)) = mutated(&format!("prop-mono-{one}"), &[&all[one]]) else {
            unreachable!("one mutation always applies");
        };
        let both = mutated(&format!("prop-mono-{one}-{other}"), &[&all[one], &all[other]]);
        prop_assume!(both.is_some());
        let (_, both) = both.unwrap();
        for policy in [Policy::Whole, Policy::DrawPhase] {
            let fewer = drawn(&side, &alone, &coverage, policy);
            let more = drawn(&side, &both, &coverage, policy);
            for (f, m) in fewer.iter().zip(&more) {
                prop_assert!(!f || *m, "{:?} then {:?}", all[one], all[other]);
            }
        }
    }

    /// A frame that ran a function a generated mutation of the fixture
    /// tree changes or removes is never unaffected, unless the function is
    /// the measure's alone (`[[metric]]`), which draws nothing.
    #[test]
    fn a_frame_running_a_changed_fn_is_never_unaffected(
        coverage in random_coverage(3),
        at in 0..fixture_mutations().len(),
    ) {
        let mutation = &fixture_mutations()[at];
        let (side, change) = mutated(&format!("prop-ran-{at}"), &[mutation]).unwrap();
        let table = table_of(&side.index);
        let rules = rules();
        let changed: BTreeSet<FnId> = (change.items.items.iter())
            .filter(|item| item.kind != ItemChangeKind::Added)
            .filter(|item| !(rules.metric.iter()).any(|m| names_item(&m.item, &item.key.path)))
            .filter(|item| (item.sides()).any(|i| matches!(i.kind, ItemKind::Fn | ItemKind::ConstFn)))
            .filter_map(|item| table.id(&item.key.to_string()))
            .collect();
        let drawn = drawn(&side, &change, &coverage, Policy::Whole);
        for (frame, ran) in drawn.iter().zip(&coverage) {
            let meets = ran.executed().0.iter().any(|(id, _)| changed.contains(id));
            prop_assert!(!meets || *frame, "{mutation:?}");
        }
    }
}
