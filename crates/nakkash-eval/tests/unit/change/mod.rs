//! Unit tests for `src/change/mod.rs`: one case per rule, on pairs of
//! fixture trees made as git checkouts, judged by fixture rules; the
//! verdict never weakens when a finding is added; and each error text the
//! change model refuses a tree with, pinned once.

use std::fs;
use std::path::PathBuf;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::source::crates::{CrateKind, CrateRoot, PackageKey, Resolution, Resolved};
use crate::source::tests::{library, repo};
use crate::support::{git, scratch};

/// The rules the fixture trees are judged by: `src/identity.rs` and the
/// item `fx::stamp` are the reuse machinery; `src/diff.rs` is plain but for
/// its metric item `error` and its `impl Floor`.
pub(crate) const RULES: &str = r#"
[[plain]]
file = "src/identity.rs"

[[plain]]
file = "src/diff.rs"

[[plain]]
item = { crate = "fx", module = [], name = "stamp" }

[[global]]
file = "Cargo.lock"

[[global]]
kind = "build_script"

[[global]]
kind = "macro_rules"

[[global]]
kind = "proc_macro"

[[global]]
kind = "platform_cfg"

[[global]]
kind = "manifest"

[[metric]]
item = { crate = "fx", module = ["diff"], name = "error" }

[[metric]]
item = { crate = "fx", module = ["diff"], impl = "Floor" }

[[ignore]]
extension = "md"

[[ignore]]
under = "docs/"

[manifest]
harmless = ["description", "readme"]

[[condition]]
threads = "one"
mem_mib = "default"

[mutate]
crates = ["fx"]
operators = ["literal"]
"#;

/// The fixture rules.
pub(crate) fn rules() -> Rules {
    Rules::parse(RULES).unwrap()
}

/// The base tree every case starts from.
pub(crate) const BASE: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[package]\nname = \"fx\"\ndescription = \"a fixture\"\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n",
    ),
    ("Cargo.lock", "# lock 1\n"),
    ("README.md", "# fx\n"),
    ("data/table.bin", "1234"),
    ("data/notes.md", "included notes\n"),
    (
        "src/lib.rs",
        r#"//! The fixture crate.
mod diff;
mod identity;
mod shapes;

macro_rules! twice {
    ($x:expr) => {
        $x * 2
    };
}

pub const fn scale(x: u32) -> u32 {
    x * 3
}

pub const TABLE: [u32; 2] = [scale(1), scale(2)];

pub static BYTES: &[u8] = include_bytes!("../data/table.bin");

pub fn notes() -> &'static str {
    include_str!("../data/notes.md")
}

pub fn stamp() -> u32 {
    7
}

pub fn doubled(x: u32) -> u32 {
    twice!(x)
}

#[cfg(target_os = "linux")]
pub fn linux_only() -> u32 {
    1
}

#[cfg(target_feature = "avx2")]
pub fn wide() -> u32 {
    2
}

#[cfg(test)]
mod tests;
"#,
    ),
    ("src/tests.rs", "fn a_test() {}\n"),
    (
        "src/identity.rs",
        "pub fn identity(x: u32) -> u32 {\n    x\n}\n",
    ),
    (
        "src/diff.rs",
        "pub fn error(a: f32, b: f32) -> f32 {\n    a - b\n}\n\npub fn draw(x: u32) -> u32 {\n    x + 1\n}\n\npub struct Floor(f32);\n\nimpl Floor {\n    pub fn passes(&self, e: f32) -> bool {\n        e <= self.0\n    }\n}\n",
    ),
    (
        "src/shapes.rs",
        r#"use crate::TABLE;

#[derive(Debug, Clone)]
pub struct Shape {
    pub side: u32,
}

pub trait Measure {
    fn side(&self) -> u32;
}

impl Measure for Shape {
    fn side(&self) -> u32 {
        self.side
    }
}

impl Shape {
    pub fn area(&self) -> u32 {
        self.side * self.side
    }

    pub fn grown(&self) -> Shape {
        Shape { side: self.side + TABLE[0] }
    }
}

pub fn measured<M: Measure>(m: &M) -> u32 {
    m.side()
}
"#,
    ),
];

/// A git checkout for `name` holding `files`, with nothing committed.
pub(crate) fn checkout_of(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = scratch(name);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    git(&root, &["init", "-q"]);
    root
}

/// The files `base` with `edits` applied: each a path and its new text,
/// none to remove it.
fn edited(base: &[(&str, &str)], edits: &[(&str, Option<&str>)]) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = base
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect();
    for (path, text) in edits {
        files.retain(|(p, _)| p != path);
        if let Some(text) = text {
            files.push(((*path).to_owned(), (*text).to_owned()));
        }
    }
    files
}

/// The text of the base file `path` with `from` replaced by `to`.
pub(crate) fn replaced(path: &str, from: &str, to: &str) -> String {
    let text = BASE.iter().find(|(p, _)| *p == path).unwrap().1;
    assert!(text.contains(from), "{path} has no `{from}`");
    text.replacen(from, to, 1)
}

/// The crate roots of the fixture: its library, and a build script when
/// the tree has one.
fn roots(build_script: bool) -> Vec<CrateRoot> {
    let mut roots = vec![library()];
    if build_script {
        roots.push(CrateRoot {
            root: repo("build.rs"),
            krate: "build_script_build".to_owned(),
            package: "fx".to_owned(),
            kind: CrateKind::BuildScript,
            runtime: false,
            compile_time: true,
        });
    }
    roots
}

/// The change from the base tree to it with `edits`, on `target`.
pub(crate) fn judged_on(name: &str, edits: &[(&str, Option<&str>)], target: &str) -> Change {
    judged_with_base(name, edits, target).1
}

/// The base tree read, and the change from it to it with `edits`, on
/// `target`.
pub(crate) fn judged_with_base(
    name: &str,
    edits: &[(&str, Option<&str>)],
    target: &str,
) -> (Side, Change) {
    judged_from(name, BASE, edits, target)
}

/// The base tree `base` read, and the change from it to it with `edits`,
/// on `target`.
pub(crate) fn judged_from(
    name: &str,
    base_files: &[(&str, &str)],
    edits: &[(&str, Option<&str>)],
    target: &str,
) -> (Side, Change) {
    let base = checkout_of(&format!("{name}-b"), base_files);
    let files = edited(base_files, edits);
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let candidate = checkout_of(&format!("{name}-c"), &borrowed);
    let build = files.iter().any(|(p, _)| p == "build.rs");
    let b = Side::read(&base, roots(false)).unwrap();
    let c = Side::read(&candidate, roots(build)).unwrap();
    let change = Change::of(&b, &c, &rules(), Known::named(target)).unwrap();
    (b, change)
}

/// The change from the base tree to it with `edits`, on a Mac.
pub(crate) fn judged(name: &str, edits: &[(&str, Option<&str>)]) -> Change {
    judged_on(name, edits, "aarch64-macos")
}

/// What a verdict is, without its details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    Plain,
    Global,
    Code,
    MetricOnly,
    Nothing,
}

/// What `verdict` is.
fn is(verdict: &Verdict) -> Is {
    match verdict {
        Verdict::Plain(_) => Is::Plain,
        Verdict::Global(_) => Is::Global,
        Verdict::Code {
            metric_only: true, ..
        } => Is::MetricOnly,
        Verdict::Code { .. } => Is::Code,
        Verdict::Nothing => Is::Nothing,
    }
}

/// The function names and names of a code verdict.
fn code(verdict: &Verdict) -> (Vec<String>, Vec<String>) {
    match verdict {
        Verdict::Code { fns, names, .. } => (
            fns.iter()
                .map(|key| key.path.name.clone().unwrap())
                .collect(),
            names.iter().map(ToString::to_string).collect(),
        ),
        other => panic!("not code: {other:?}"),
    }
}

/// The causes of a plain or global verdict.
fn causes(verdict: &Verdict) -> &[Cause] {
    match verdict {
        Verdict::Plain(causes) | Verdict::Global(causes) => causes,
        other => panic!("neither plain nor global: {other:?}"),
    }
}

#[rstest]
#[case::identity_change_is_plain(
    "identity",
    vec![("src/identity.rs", Some("pub fn identity(x: u32) -> u32 {\n    x + 1\n}\n".to_owned()))],
    Is::Plain
)]
#[case::a_plain_item_is_plain(
    "plain-item",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "    7\n", "    8\n")))],
    Is::Plain
)]
#[case::cargo_lock_is_global("lock", vec![("Cargo.lock", Some("# lock 2\n".to_owned()))], Is::Global)]
#[case::a_new_dependency_feature_is_global(
    "feature",
    vec![("Cargo.toml", Some(replaced("Cargo.toml", "[\"derive\"]", "[\"derive\", \"rc\"]")))],
    Is::Global
)]
#[case::a_package_description_is_nothing(
    "description",
    vec![("Cargo.toml", Some(replaced("Cargo.toml", "a fixture", "the fixture")))],
    Is::Nothing
)]
#[case::macro_rules_is_global(
    "macro",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "$x * 2", "$x * 3")))],
    Is::Global
)]
#[case::a_platform_cfg_item_is_global(
    "platform",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "    2\n}\n\n#[cfg(test)]", "    3\n}\n\n#[cfg(test)]")))],
    Is::Global
)]
#[case::a_platform_cfg_item_not_compiled_here_is_nothing(
    "elsewhere",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "    1\n}\n\n#[cfg(target_feature", "    5\n}\n\n#[cfg(target_feature")))],
    Is::Nothing
)]
#[case::a_readme_in_a_crate_is_nothing("readme", vec![("README.md", Some("# fx, again\n".to_owned()))], Is::Nothing)]
#[case::an_unknown_data_file_is_global_and_named(
    "data",
    vec![("data/other.json", Some("{}".to_owned()))],
    Is::Global
)]
#[case::a_rust_file_outside_the_binary_is_global(
    "orphan",
    vec![("src/orphan.rs", Some("fn orphan() {}\n".to_owned()))],
    Is::Global
)]
#[case::a_test_file_is_nothing("tests", vec![("src/tests.rs", Some("fn b_test() {}\n".to_owned()))], Is::Nothing)]
#[case::a_fn_body_names_its_fn(
    "body",
    vec![("src/shapes.rs", Some(replaced("src/shapes.rs", "self.side * self.side", "self.side * 2")))],
    Is::Code
)]
#[case::metric_only_is_metric_only(
    "metric",
    vec![("src/diff.rs", Some(replaced("src/diff.rs", "a - b", "b - a")))],
    Is::MetricOnly
)]
#[case::a_metric_impl_is_metric_only(
    "metric-impl",
    vec![("src/diff.rs", Some(replaced("src/diff.rs", "e <= self.0", "e < self.0")))],
    Is::MetricOnly
)]
#[case::a_metric_file_outside_the_metric_items_is_plain(
    "metric-file",
    vec![("src/diff.rs", Some(replaced("src/diff.rs", "x + 1", "x + 2")))],
    Is::Plain
)]
#[case::a_comment_in_a_plain_file_is_nothing(
    "comment",
    vec![("src/diff.rs", Some(replaced("src/diff.rs", "pub fn draw", "// drawn\npub fn draw")))],
    Is::Nothing
)]
#[case::a_module_declaration_is_global(
    "module",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "mod shapes;", "#[allow(dead_code)]\nmod shapes;")))],
    Is::Global
)]
#[case::a_glob_import_is_global(
    "glob",
    vec![("src/shapes.rs", Some(replaced("src/shapes.rs", "use crate::TABLE;", "use crate::*;")))],
    Is::Global
)]
#[case::the_visibility_of_a_plain_item_is_code(
    "vis-plain-item",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "pub fn stamp", "pub(crate) fn stamp")))],
    Is::Code
)]
#[case::the_visibility_of_an_item_of_a_plain_file_is_code(
    "vis-plain-file",
    vec![("src/identity.rs", Some(replaced("src/identity.rs", "pub fn identity", "fn identity")))],
    Is::Code
)]
#[case::the_visibility_of_a_metric_item_is_code(
    "vis-metric",
    vec![("src/diff.rs", Some(replaced("src/diff.rs", "pub fn error", "pub(crate) fn error")))],
    Is::Code
)]
#[case::the_visibility_of_a_platform_cfg_item_is_code(
    "vis-platform",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "pub fn wide", "fn wide")))],
    Is::Code
)]
#[case::the_visibility_of_a_field_is_code(
    "vis-field",
    vec![("src/shapes.rs", Some(replaced("src/shapes.rs", "pub side: u32", "pub(crate) side: u32")))],
    Is::Code
)]
#[case::the_visibility_of_a_module_is_code(
    "vis-module",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "mod shapes;", "pub mod shapes;")))],
    Is::Code
)]
#[case::a_visibility_and_a_body_of_a_plain_item_is_plain(
    "vis-and-body",
    vec![("src/lib.rs", Some(replaced("src/lib.rs", "pub fn stamp() -> u32 {\n    7", "fn stamp() -> u32 {\n    8")))],
    Is::Plain
)]
#[case::a_build_script_is_global(
    "build",
    vec![("build.rs", Some("fn main() {}\n".to_owned()))],
    Is::Global
)]
fn each_rule_judges_its_change(
    #[case] name: &str,
    #[case] edits: Vec<(&str, Option<String>)>,
    #[case] expected: Is,
) {
    let edits: Vec<(&str, Option<&str>)> = edits.iter().map(|(p, t)| (*p, t.as_deref())).collect();
    let change = judged(&format!("change-{name}"), &edits);
    assert_eq!(is(&change.verdict), expected, "{:#?}", change.verdict);
}

#[rstest]
#[case::an_item("vis-names-item", "src/lib.rs", "pub fn stamp", "fn stamp", &["stamp"])]
#[case::a_struct_s_field("vis-names-field", "src/shapes.rs", "pub side: u32", "side: u32", &["Shape", "side"])]
#[case::a_module("vis-names-module", "src/lib.rs", "mod shapes;", "pub(crate) mod shapes;", &["shapes"])]
fn a_change_of_visibility_alone_reaches_the_code_naming_what_it_declares(
    #[case] name: &str,
    #[case] path: &str,
    #[case] from: &str,
    #[case] to: &str,
    #[case] names: &[&str],
) {
    let text = replaced(path, from, to);
    let change = judged(&format!("change-{name}"), &[(path, Some(text.as_str()))]);
    let kinds: Vec<ItemChangeKind> = (change.items.items.iter().map(|item| item.kind))
        .chain(change.items.modules.iter().map(|module| module.kind))
        .collect();
    assert_eq!(kinds, [ItemChangeKind::Visibility]);
    let (fns, found) = code(&change.verdict);
    assert!(fns.is_empty(), "{fns:?}");
    assert_eq!(found, names);
}

#[test]
fn an_unknown_data_file_is_named() {
    let change = judged("change-data-named", &[("data/other.json", Some("{}"))]);
    assert_eq!(
        causes(&change.verdict),
        [Cause::Unclassified {
            file: repo("data/other.json")
        }]
    );
}

#[test]
fn a_platform_cfg_item_is_judged_on_its_platform() {
    let edit = replaced(
        "src/lib.rs",
        "    1\n}\n\n#[cfg(target_feature",
        "    5\n}\n\n#[cfg(target_feature",
    );
    let on_linux = judged_on(
        "change-linux",
        &[("src/lib.rs", Some(edit.as_str()))],
        "x86_64-linux",
    );
    assert_eq!(
        code(&on_linux.verdict),
        (vec!["linux_only".to_owned()], vec![])
    );
    // A platform the evaluator does not list decides no option.
    let elsewhere = judged_on(
        "change-riscv",
        &[("src/lib.rs", Some(edit.as_str()))],
        "riscv64-linux",
    );
    assert_eq!(is(&elsewhere.verdict), Is::Global);
}

#[test]
fn a_fn_body_adds_its_base_key_only() {
    let edit = replaced("src/shapes.rs", "self.side * self.side", "self.side * 2");
    let change = judged("change-fn-key", &[("src/shapes.rs", Some(edit.as_str()))]);
    assert_eq!(code(&change.verdict), (vec!["area".to_owned()], vec![]));
}

#[test]
fn a_fn_signature_adds_its_name() {
    let edit = replaced(
        "src/shapes.rs",
        "pub fn area(&self)",
        "pub fn area(self: &Self)",
    );
    let change = judged(
        "change-signature",
        &[("src/shapes.rs", Some(edit.as_str()))],
    );
    assert_eq!(
        code(&change.verdict),
        (vec!["area".to_owned()], vec!["area".to_owned()])
    );
}

#[test]
fn a_const_fn_body_adds_its_name() {
    let edit = replaced("src/lib.rs", "x * 3", "x * 4");
    let change = judged("change-const-fn", &[("src/lib.rs", Some(edit.as_str()))]);
    assert_eq!(
        code(&change.verdict),
        (vec!["scale".to_owned()], vec!["scale".to_owned()])
    );
}

#[test]
fn a_removed_method_adds_its_name_and_its_impls() {
    let edit = replaced(
        "src/shapes.rs",
        "    pub fn area(&self) -> u32 {\n        self.side * self.side\n    }\n\n",
        "",
    );
    let change = judged("change-removed", &[("src/shapes.rs", Some(edit.as_str()))]);
    let (fns, names) = code(&change.verdict);
    assert_eq!(
        (fns, names),
        (
            vec!["area".to_owned()],
            vec!["Shape".to_owned(), "area".to_owned()]
        )
    );
}

#[test]
fn a_new_shadowing_method_adds_its_name_and_its_impls() {
    let edit = replaced(
        "src/shapes.rs",
        "impl Shape {\n",
        "impl Shape {\n    pub fn side(&self) -> u32 {\n        0\n    }\n\n",
    );
    let change = judged("change-shadow", &[("src/shapes.rs", Some(edit.as_str()))]);
    assert_eq!(
        code(&change.verdict),
        (vec![], vec!["Shape".to_owned(), "side".to_owned()])
    );
}

#[test]
fn a_struct_change_adds_its_name_and_fields() {
    let edit = replaced("src/shapes.rs", "pub side: u32,", "pub side: u64,");
    let change = judged("change-struct", &[("src/shapes.rs", Some(edit.as_str()))]);
    assert_eq!(
        code(&change.verdict),
        (vec![], vec!["Shape".to_owned(), "side".to_owned()])
    );
}

/// Derived impls have no coverage of their own (facts.md): a change to the
/// derive list is a change to the type, which reaches what the type does.
#[test]
fn a_derive_change_is_a_change_to_its_type() {
    let edit = replaced(
        "src/shapes.rs",
        "#[derive(Debug, Clone)]",
        "#[derive(Debug, Clone, Default)]",
    );
    let change = judged("change-derive", &[("src/shapes.rs", Some(edit.as_str()))]);
    assert_eq!(
        code(&change.verdict),
        (vec![], vec!["Shape".to_owned(), "side".to_owned()])
    );
}

#[rstest]
#[case::bytes_of_a_static("data/table.bin", "4321", vec![], vec!["BYTES"])]
#[case::text_of_a_fn("data/notes.md", "other notes\n", vec!["notes"], vec![])]
fn an_included_file_changes_its_item(
    #[case] file: &str,
    #[case] text: &str,
    #[case] fns: Vec<&str>,
    #[case] names: Vec<&str>,
) {
    let change = judged(
        &format!("change-include-{}", file.replace('/', "-")),
        &[(file, Some(text))],
    );
    let owned = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(code(&change.verdict), (owned(fns), owned(names)));
}

/// Rust read by `include!` is the including item's: a change to it is
/// judged by that item's file, plain when a plain rule names that file
/// (ruling G3), global otherwise.
#[rstest]
#[case::read_by_a_plain_file("src/identity.rs", Is::Plain)]
#[case::read_by_another_file("src/shapes.rs", Is::Global)]
fn included_rust_is_judged_by_the_including_file(#[case] reader: &str, #[case] verdict: Is) {
    let reads = format!(
        "{}\npub fn part() -> u32 {{\n    include!(\"../gen/part.rs\")\n}}\n",
        BASE.iter().find(|(p, _)| *p == reader).unwrap().1
    );
    let mut files: Vec<(&str, &str)> = BASE.iter().filter(|(p, _)| *p != reader).copied().collect();
    files.extend([(reader, reads.as_str()), ("gen/part.rs", "1\n")]);
    let (_, change) = judged_from(
        &format!("change-include-rust-{}", reader.replace('/', "-")),
        &files,
        &[("gen/part.rs", Some("2\n"))],
        "aarch64-macos",
    );
    assert_eq!(is(&change.verdict), verdict, "{:?}", change.verdict);
}

#[test]
fn uncommitted_candidate_edits_count() {
    let base = checkout_of("change-uncommitted-b", BASE);
    git(&base, &["add", "."]);
    git(&base, &["commit", "-q", "-m", "base"]);
    let candidate = checkout_of("change-uncommitted-c", BASE);
    git(&candidate, &["add", "."]);
    git(&candidate, &["commit", "-q", "-m", "base"]);
    // An edit to a tracked file and a new file, neither committed, and a
    // file in `target/`, which git ignores.
    let edit = replaced("src/shapes.rs", "self.side * self.side", "self.side * 2");
    fs::write(candidate.join("src/shapes.rs"), edit).unwrap();
    fs::write(candidate.join("new.txt"), "new").unwrap();
    fs::write(candidate.join(".gitignore"), "target/\n").unwrap();
    fs::create_dir_all(candidate.join("target")).unwrap();
    fs::write(candidate.join("target/out.bin"), "out").unwrap();
    let found = files::changed(&base, &candidate).unwrap();
    let paths: Vec<(&str, files::FileKind)> =
        found.iter().map(|f| (f.path.as_str(), f.kind)).collect();
    assert_eq!(
        paths,
        [
            (".gitignore", files::FileKind::Added),
            ("new.txt", files::FileKind::Added),
            ("src/shapes.rs", files::FileKind::Modified),
        ]
    );
}

#[test]
fn a_removed_file_is_removed() {
    let change = judged("change-removed-file", &[("README.md", None)]);
    assert_eq!(change.files.len(), 1);
    assert_eq!(change.files[0].kind, files::FileKind::Removed);
    assert_eq!(is(&change.verdict), Is::Nothing);
}

/// The stage names the docs and reports use are the stages, in order.
#[test]
fn stage_names_are_the_stage_tables() {
    let items: Vec<&str> = ITEM_STAGES.iter().map(|(name, _)| *name).collect();
    let files: Vec<&str> = FILE_STAGES.iter().map(|(name, _)| *name).collect();
    assert_eq!(items, ITEM_STAGE_NAMES);
    assert_eq!(files, FILE_STAGE_NAMES);
}

/// Each error text the change model refuses a tree with, pinned once.
#[test]
fn change_error_messages() {
    let plain = scratch("change-not-git").join("missing");
    let module = checkout_of("change-submodule", &[("a.txt", "a")]);
    let inner = module.join("inner");
    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("b.txt"), "b").unwrap();
    git(&inner, &["init", "-q"]);
    git(&inner, &["add", "."]);
    git(&inner, &["commit", "-q", "-m", "inner"]);
    git(&module, &["add", "."]);
    let errors = [
        files::changed(&plain, &plain).unwrap_err(),
        files::changed(&module, &module).unwrap_err(),
    ];
    let lines: Vec<String> = errors
        .iter()
        .map(|error| {
            [&plain, &module]
                .iter()
                .fold(error.to_string(), |text, root| {
                    text.replace(&root.display().to_string(), "<tree>")
                })
        })
        .map(
            |text| match (text.split_once(": fatal"), text.rsplit_once("; expected")) {
                (Some((before, _)), Some((_, expected))) => {
                    format!("{before}: <git>; expected{expected}")
                }
                _ => text,
            },
        )
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

/// The rank of a verdict: plain over global over code over metric alone
/// over nothing.
fn rank(verdict: &Verdict) -> u8 {
    match is(verdict) {
        Is::Plain => 4,
        Is::Global => 3,
        Is::Code => 2,
        Is::MetricOnly => 1,
        Is::Nothing => 0,
    }
}

/// A finding drawn from a small set.
fn finding() -> impl Strategy<Value = Finding> {
    let key = |name: &str| ItemKey {
        path: ItemPath {
            krate: "fx".to_owned(),
            module: vec![],
            impl_of: None,
            trait_of: None,
            name: Some(name.to_owned()),
        },
        header: None,
        nth: 0,
    };
    let names = ["a", "b", "c"];
    prop_oneof![
        Just(Finding::Nothing),
        Just(Finding::Metric { at: "m".to_owned() }),
        Just(Finding::Global(Cause::Module { at: "m".to_owned() })),
        Just(Finding::Plain(Cause::Module { at: "p".to_owned() })),
        (0..3usize, 0..3usize).prop_map(move |(f, n)| Finding::Code {
            fns: BTreeSet::from([key(names[f])]),
            names: BTreeSet::from([Ident::new(names[n])]),
            modules: BTreeSet::from([ModuleScope {
                krate: "fx".to_owned(),
                module: vec![names[f].to_owned()],
            }]),
            imports: BTreeSet::from([Ident::new(names[n])]),
        }),
    ]
}

proptest! {
    /// Adding a finding never weakens the verdict, and a code verdict only
    /// grows.
    #[test]
    fn the_verdict_never_weakens(
        some in prop::collection::vec(finding(), 0..6),
        more in prop::collection::vec(finding(), 0..6),
    ) {
        let before = verdict(some.clone());
        let after = verdict(some.into_iter().chain(more));
        prop_assert!(rank(&after) >= rank(&before));
        if let (
            Verdict::Code { fns: f0, names: n0, modules: m0, imports: i0, .. },
            Verdict::Code { fns: f1, names: n1, modules: m1, imports: i1, .. },
        ) = (&before, &after) {
            prop_assert!(f0.is_subset(f1) && n0.is_subset(n1));
            prop_assert!(m0.is_subset(m1) && i0.is_subset(i1));
        }
    }

    #[test]
    fn a_never_panicking_file_list_reader(bytes in any::<Vec<u8>>()) {
        let _ = files::parse(&bytes);
    }
}

/// The fixture's closure as the lock resolves it: `fx` on `serde` of
/// `serde_version` with `features`, and a tool's `object` that `fx` does
/// not depend on, which is so in no closure of the binary and is left out.
fn fixture_resolved(serde_version: &str, features: &[&str]) -> Resolved {
    let serde = PackageKey {
        name: "serde".to_owned(),
        version: serde_version.to_owned(),
        source: Some("registry+https://github.com/rust-lang/crates.io-index".to_owned()),
    };
    let fx = PackageKey {
        name: "fx".to_owned(),
        version: "0.0.0".to_owned(),
        source: None,
    };
    let serde_resolution = Resolution {
        features: features.iter().map(|f| (*f).to_owned()).collect(),
        deps: BTreeSet::new(),
    };
    let fx_resolution = Resolution {
        features: BTreeSet::new(),
        deps: BTreeSet::from([serde.clone()]),
    };
    Resolved {
        packages: BTreeMap::from([(serde, serde_resolution), (fx, fx_resolution)]),
    }
}

/// The change from the base tree to it with `edits`, on a Mac, each tree
/// read with the closure `resolved` gives it.
fn judged_resolved(
    name: &str,
    edits: &[(&str, Option<&str>)],
    resolved: (Resolved, Resolved),
) -> Change {
    let base = checkout_of(&format!("{name}-b"), BASE);
    let files = edited(BASE, edits);
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let candidate = checkout_of(&format!("{name}-c"), &borrowed);
    let b = Side {
        resolved: Some(resolved.0),
        ..Side::read(&base, roots(false)).unwrap()
    };
    let c = Side {
        resolved: Some(resolved.1),
        ..Side::read(&candidate, roots(false)).unwrap()
    };
    Change::of(&b, &c, &rules(), Known::named("aarch64-macos")).unwrap()
}

/// The crates a code verdict scopes whole.
fn whole_crates(verdict: &Verdict) -> Vec<String> {
    match verdict {
        Verdict::Code { modules, .. } => (modules.iter())
            .inspect(|scope| assert!(scope.module.is_empty(), "{scope:?}"))
            .map(|scope| scope.krate.clone())
            .collect(),
        other => panic!("not code: {other:?}"),
    }
}

#[test]
fn a_lock_change_reaches_the_crates_of_the_packages_it_resolves_otherwise() {
    let lock = [("Cargo.lock", Some("# lock 2\n"))];
    // `serde` moved: `fx` depends on it, so `fx` is reached, whole.
    let moved = (
        fixture_resolved("1.0.0", &[]),
        fixture_resolved("1.0.1", &[]),
    );
    let change = judged_resolved("resolved-version", &lock, moved);
    assert_eq!(whole_crates(&change.verdict), ["fx"]);
    // Another feature of it is another build of it.
    let featured = (
        fixture_resolved("1.0.0", &[]),
        fixture_resolved("1.0.0", &["rc"]),
    );
    let change = judged_resolved("resolved-feature", &lock, featured);
    assert_eq!(whole_crates(&change.verdict), ["fx"]);
    // The binary's closure resolved alike: the lock changed for another
    // build, and the binary's code did not.
    let alike = (
        fixture_resolved("1.0.0", &[]),
        fixture_resolved("1.0.0", &[]),
    );
    let change = judged_resolved("resolved-alike", &lock, alike);
    assert_eq!(change.verdict, Verdict::Nothing);
}

#[test]
fn a_package_manifest_reaches_its_package_and_its_dependants() {
    let alike = || {
        (
            fixture_resolved("1.0.0", &[]),
            fixture_resolved("1.0.0", &[]),
        )
    };
    // The fixture's manifest declares `fx`: a change that builds other
    // code reaches `fx`, though its closure resolves alike.
    let edition = replaced(
        "Cargo.toml",
        "description",
        "edition = \"2024\"\ndescription",
    );
    let change = judged_resolved(
        "resolved-manifest",
        &[("Cargo.toml", Some(edition.as_str()))],
        alike(),
    );
    assert_eq!(whole_crates(&change.verdict), ["fx"]);
    // A tool's package, in no closure of the binary, reaches nothing.
    let tool = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\n";
    let change = judged_resolved(
        "resolved-tool",
        &[("tools/x/Cargo.toml", Some(tool))],
        alike(),
    );
    assert_eq!(change.verdict, Verdict::Nothing);
    // A harmless change stays nothing; a plain rule still speaks first.
    let words = replaced("Cargo.toml", "a fixture", "the fixture");
    let change = judged_resolved(
        "resolved-words",
        &[("Cargo.toml", Some(words.as_str()))],
        alike(),
    );
    assert_eq!(change.verdict, Verdict::Nothing);
}

#[test]
fn a_workspace_root_and_a_tree_read_without_its_closure_stay_global() {
    let alike = (
        fixture_resolved("1.0.0", &[]),
        fixture_resolved("1.0.0", &[]),
    );
    let root = replaced(
        "Cargo.toml",
        "[dependencies]",
        "[workspace]\n\n[dependencies]",
    );
    let change = judged_resolved(
        "resolved-root",
        &[("Cargo.toml", Some(root.as_str()))],
        alike,
    );
    assert_eq!(is(&change.verdict), Is::Global);
    // Without the closures the lock is global, as the rules say.
    let change = judged("resolved-none", &[("Cargo.lock", Some("# lock 2\n"))]);
    assert_eq!(is(&change.verdict), Is::Global);
}
