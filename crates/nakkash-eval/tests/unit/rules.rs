//! Unit tests for `src/rules.rs`: the compiled rules read, every file,
//! folder and item they name exists in this repository, and a rules file
//! of another form is refused.

use std::fs;
use std::path::{Path, PathBuf};

use rstest::rstest;
use syn::{ImplItem, Item, Type};

use super::*;

/// The repository's top folder.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// A module of a crate: its items, and the folder its child modules'
/// files are in.
struct Module {
    items: Vec<Item>,
    children: PathBuf,
}

/// The module in the file at `file`; its children are in `children`.
fn read_module(file: &Path, children: PathBuf) -> Option<Module> {
    let text = fs::read_to_string(file).ok()?;
    let items = syn::parse_file(&text).ok()?.items;
    Some(Module { items, children })
}

/// The root module of the workspace crate `krate`.
fn crate_root(root: &Path, krate: &str) -> Option<Module> {
    let src = root
        .join("crates")
        .join(krate.replace('_', "-"))
        .join("src");
    let file = ["lib.rs", "main.rs"]
        .map(|name| src.join(name))
        .into_iter()
        .find(|f| f.is_file())?;
    read_module(&file, src)
}

/// The value of a `#[path = "…"]` attribute among `attrs`.
fn path_attribute(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        syn::Meta::NameValue(pair) if pair.path.is_ident("path") => match &pair.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(text),
                ..
            }) => Some(text.value()),
            _ => None,
        },
        _ => None,
    })
}

/// The child module `name` of `module`: inline, at its `#[path]`, or at
/// `name.rs` or `name/mod.rs` among its children.
fn child(module: &Module, name: &str) -> Option<Module> {
    let declared = module.items.iter().find_map(|item| match item {
        Item::Mod(m) if m.ident == name => Some(m),
        _ => None,
    })?;
    let children = module.children.join(name);
    if let Some((_, items)) = &declared.content {
        return Some(Module {
            items: items.clone(),
            children,
        });
    }
    if let Some(path) = path_attribute(&declared.attrs) {
        let file = module.children.join(path);
        let parent = file.parent()?.to_path_buf();
        return read_module(&file, parent);
    }
    let flat = module.children.join(format!("{name}.rs"));
    match flat.is_file() {
        true => read_module(&flat, children),
        false => read_module(&children.join("mod.rs"), children),
    }
}

/// The last segment of a path type's name, such as `Floors`.
fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => path.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

/// Whether `item`, an item of a module, is named `name`.
fn is_named(item: &Item, name: &str) -> bool {
    let ident = match item {
        Item::Fn(f) => Some(&f.sig.ident),
        Item::Const(c) => Some(&c.ident),
        Item::Static(s) => Some(&s.ident),
        Item::Struct(s) => Some(&s.ident),
        Item::Enum(e) => Some(&e.ident),
        Item::Union(u) => Some(&u.ident),
        Item::Type(t) => Some(&t.ident),
        Item::Trait(t) => Some(&t.ident),
        Item::Mod(m) => Some(&m.ident),
        Item::Macro(m) => m.ident.as_ref(),
        _ => None,
    };
    ident.is_some_and(|ident| ident == name)
}

/// Whether an impl item is named `name`.
fn impl_item_named(item: &ImplItem, name: &str) -> bool {
    match item {
        ImplItem::Fn(f) => f.sig.ident == name,
        ImplItem::Const(c) => c.ident == name,
        ImplItem::Type(t) => t.ident == name,
        _ => false,
    }
}

/// Whether `item` is declared in the repository at `root`.
fn resolves(root: &Path, item: &ItemPath) -> bool {
    let mut module = crate_root(root, &item.krate);
    for name in &item.module {
        module = module.and_then(|m| child(&m, name));
    }
    let Some(module) = module else {
        return false;
    };
    let Some(of) = &item.impl_of else {
        return item
            .name
            .as_ref()
            .is_some_and(|name| module.items.iter().any(|i| is_named(i, name)));
    };
    let impls = module.items.iter().filter_map(|i| match i {
        Item::Impl(imp) => Some(imp),
        _ => None,
    });
    let mut matching = impls.filter(|imp| {
        let trait_name = imp
            .trait_
            .as_ref()
            .and_then(|(_, path, _)| path.segments.last())
            .map(|s| s.ident.to_string());
        type_name(&imp.self_ty).as_ref() == Some(of) && trait_name == item.trait_of
    });
    match &item.name {
        None => matching.next().is_some(),
        Some(name) => matching.any(|imp| imp.items.iter().any(|i| impl_item_named(i, name))),
    }
}

/// What a matcher names that does not exist at `root`, if anything.
fn missing(root: &Path, rule: &Match) -> Option<String> {
    let found = match rule {
        Match::File(path) => path.under(root).is_file(),
        Match::Under(folder) => folder.path().under(root).is_dir(),
        Match::Item(item) => resolves(root, item),
        Match::Extension(_) | Match::Kind(_) => true,
    };
    (!found).then(|| format!("{rule:?}"))
}

/// Every file, folder and item a rule names exists, and every crate
/// mutations are made in: a rename cannot drop a rule silently.
#[test]
fn every_rule_names_something_that_exists() {
    let root = repository();
    let rules = Rules::compiled().unwrap();
    let matchers = (rules.plain.iter().chain(&rules.global).chain(&rules.ignore)).cloned();
    let items = rules.metric.iter().map(|m| Match::Item(m.item.clone()));
    let mut gone: Vec<String> = matchers
        .chain(items)
        .filter_map(|rule| missing(&root, &rule))
        .collect();
    let crates = rules.mutate.crates.iter();
    gone.extend(
        crates
            .filter(|c| !root.join("crates").join(c).join("Cargo.toml").is_file())
            .cloned(),
    );
    assert!(gone.is_empty(), "rules naming nothing: {gone:#?}");
    // The resolver itself finds nothing that is not there.
    let nowhere = ItemPath {
        name: Some("no_such_fn".to_owned()),
        ..rules.metric[0].item.clone()
    };
    assert!(!resolves(&root, &nowhere));
}

/// The Rust files under `dir`, the evaluator's own left out.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        match (path.is_dir(), path.extension()) {
            (true, _) if !path.ends_with("nakkash-eval") && !path.ends_with("target") => {
                sources(&path, found)
            }
            (false, Some(ext)) if ext == "rs" => found.push(path),
            _ => {}
        }
    }
}

/// Every crate's `tests/` folder is ignored, and no build script reads
/// under one: a new crate's tests are listed when it is added.
#[test]
fn every_crates_tests_are_ignored_and_no_build_script_reads_them() {
    let rules = Rules::compiled().unwrap();
    let crates = repository().join("crates");
    let mut unlisted = Vec::new();
    for entry in fs::read_dir(&crates).unwrap() {
        let dir = entry.unwrap().path();
        let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
        let folder = Folder::try_from(format!("crates/{name}/tests/")).unwrap();
        if dir.join("tests").is_dir() && !rules.ignore.contains(&Match::Under(folder)) {
            unlisted.push(name.clone());
        }
        let script = dir.join("build.rs");
        if script.is_file() {
            let text = fs::read_to_string(&script).unwrap();
            assert!(!text.contains("tests"), "{} names tests", script.display());
        }
    }
    assert!(unlisted.is_empty(), "{unlisted:?}");
}

/// The documentation site is ignored, and no source of the binary's
/// crates, build scripts included, names its folder: what is built from
/// the repository never reads it.
#[test]
fn the_site_is_ignored_and_no_build_reads_it() {
    let rules = Rules::compiled().unwrap();
    let site = Folder::try_from("site/".to_owned()).unwrap();
    assert!(rules.ignore.contains(&Match::Under(site)));
    let mut files = Vec::new();
    sources(&repository().join("crates"), &mut files);
    sources(&repository().join("vendor"), &mut files);
    assert!(files.len() > 100, "{}", files.len());
    let readers: Vec<String> = (files.iter())
        .filter(|file| {
            let text = fs::read_to_string(file).unwrap();
            ["\"site/", "/site/", "../site"]
                .iter()
                .any(|named| text.contains(named))
        })
        .map(|file| file.display().to_string())
        .collect();
    assert!(readers.is_empty(), "{readers:#?}");
}

/// A harmless package key is one no code of the tree is built from: no
/// source names the variable cargo hands its value to the compiler in.
#[test]
fn no_code_reads_a_harmless_package_key() {
    let rules = Rules::compiled().unwrap();
    let variables: Vec<&str> = (rules.manifest.harmless.iter())
        .filter_map(|key| key.compiler_variable())
        .collect();
    assert!(!variables.is_empty());
    let mut files = Vec::new();
    sources(&repository().join("crates"), &mut files);
    assert!(files.len() > 100, "{}", files.len());
    let readers: Vec<String> = (files.iter())
        .filter(|file| {
            let text = fs::read_to_string(file).unwrap();
            variables.iter().any(|v| text.contains(v))
        })
        .map(|file| file.display().to_string())
        .collect();
    assert!(readers.is_empty(), "{readers:#?}");
}

#[test]
fn the_compiled_rules_hold_the_three_conditions() {
    let rules = Rules::compiled().unwrap();
    let names: Vec<String> = rules.condition.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        ["one/default", "production/default", "production/512"]
    );
    assert!(!rules.plain.is_empty() && !rules.global.is_empty() && !rules.metric.is_empty());
}

/// Small rules, one entry of each table, so the places of errors in
/// what is added to them do not move with the compiled rules.
const SMALL: &str = r#"[[plain]]
file = "a.rs"
[[global]]
file = "Cargo.lock"
[[metric]]
item = { crate = "a", module = [], name = "f" }
[[ignore]]
extension = "md"
[[condition]]
threads = "one"
mem_mib = "default"
[manifest]
harmless = ["readme"]
[mutate]
crates = ["a"]
operators = ["literal"]
"#;

/// Small rules holding `extra` after their text.
fn with(extra: &str) -> String {
    format!("{SMALL}{extra}\n")
}

/// Small rules holding `extra` before their text, at the top level.
fn before(extra: &str) -> String {
    format!("{extra}\n{SMALL}")
}

#[test]
fn small_rules_read() {
    let rules = Rules::parse(SMALL).unwrap();
    assert_eq!(rules.mutate.operators, [Operator::Literal]);
}

/// A rules file with a key it does not know, a matcher of another form or
/// with two keys, or an item, condition or folder of another form, is
/// refused at its line.
#[rstest]
#[case::top_level_key(before("speed = 1"), "rules.toml:")]
#[case::table_key(with("speed = 1"), "rules.toml:")]
#[case::matcher_form(with("[[plain]]\nglob = \"crates/**\""), "rules.toml:")]
#[case::two_keys(with("[[global]]\nfile = \"a\"\nunder = \"b/\""), "rules.toml:")]
#[case::item_key(
    with("[[metric]]\nitem = { crate = \"a\", module = [], name = \"b\", kind = \"fn\" }"),
    "rules.toml:"
)]
#[case::item_names_nothing(
    with("[[metric]]\nitem = { crate = \"a\", module = [] }"),
    "rules.toml:"
)]
#[case::not_an_ident(
    with("[[metric]]\nitem = { crate = \"a-b\", module = [], name = \"c\" }"),
    "rules.toml:"
)]
#[case::condition_key(
    with("[[condition]]\nthreads = \"one\"\nmem_mib = 64\ncores = 2"),
    "rules.toml:"
)]
#[case::condition_mem(with("[[condition]]\nthreads = \"one\"\nmem_mib = 0"), "rules.toml:")]
#[case::folder_slash(with("[[ignore]]\nunder = \"docs\""), "rules.toml:")]
#[case::path_up(with("[[ignore]]\nfile = \"../x\""), "rules.toml:")]
#[case::twice(
    with("[[condition]]\nthreads = \"one\"\nmem_mib = \"default\""),
    "rules.toml"
)]
#[case::operator(RULES.replace("\"macro-impl\"", "\"macro-impl\", \"flip\""), "rules.toml:")]
fn rules_refuse_unknown_keys(#[case] text: String, #[case] place: &str) {
    let error = Rules::parse(&text).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(error.path_text().unwrap().starts_with(place), "{error}");
    assert!(
        error.expected.is_some(),
        "every refusal says what it expects: {error}"
    );
}

#[test]
fn no_condition_is_refused() {
    let text = "plain = []\nglobal = []\nmetric = []\nignore = []\ncondition = []\n[manifest]\nharmless = []\n[mutate]\ncrates = []\noperators = []\n";
    let error = Rules::parse(text).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(error.path_text().as_deref(), Some("rules.toml"));
    assert_eq!(
        error.expected.as_deref(),
        Some("at least one `[[condition]]`")
    );
}

/// Each error text a rules file is refused with, pinned once.
#[test]
fn rules_error_messages() {
    let texts = [
        before("speed = 1"),
        with("speed = 1"),
        with("[[plain]]\nglob = \"crates/**\""),
        with("[[global]]\nfile = \"a\"\nunder = \"b/\""),
        with("[[metric]]\nitem = { crate = \"a\", module = [], name = \"b\", kind = \"fn\" }"),
        with("[[metric]]\nitem = { crate = \"a\", module = [] }"),
        with("[[metric]]\nitem = { crate = \"a\", module = [], trait = \"T\", name = \"b\" }"),
        with("[[metric]]\nitem = { crate = \"a-b\", module = [], name = \"c\" }"),
        with("[[condition]]\nthreads = \"one\"\nmem_mib = 0"),
        with("[[condition]]\nthreads = \"some\"\nmem_mib = 64"),
        with("[[ignore]]\nunder = \"docs\""),
        with("[[ignore]]\nfile = \"../x\""),
        with("[[ignore]]\nextension = \".md\""),
        with("[[condition]]\nthreads = \"one\"\nmem_mib = \"default\""),
    ];
    let lines: Vec<String> = texts
        .iter()
        .map(|t| Rules::parse(t).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

/// An item prints as Rust would name it.
#[rstest]
#[case::function(r#"{ crate = "a", module = ["b", "c"], name = "f" }"#, "a::b::c::f")]
#[case::impl_whole(r#"{ crate = "a", module = [], impl = "T" }"#, "a::impl T")]
#[case::trait_method(
    r#"{ crate = "a", module = ["m"], impl = "T", trait = "Display", name = "fmt" }"#,
    "a::m::impl T for Display::fmt"
)]
fn an_item_prints_its_path(#[case] text: &str, #[case] printed: &str) {
    #[derive(serde::Deserialize)]
    struct One {
        item: ItemPath,
    }
    let one: One = toml::from_str(&format!("item = {text}")).unwrap();
    assert_eq!(one.item.to_string(), printed);
}

proptest::proptest! {
    /// Any text reads as rules or is refused; the reader never panics.
    #[test]
    fn a_never_panicking_rules_reader(text in "\\PC{0,200}") {
        let _ = Rules::parse(&text);
    }

    /// Small rules with a span of their text replaced: near the form,
    /// where the reader goes deepest.
    #[test]
    fn a_never_panicking_rules_reader_near_the_form(
        at in 0..SMALL.len(),
        cut in 0usize..40,
        put in "[a-z0-9=\\[\\]{}\",. \n-]{0,20}",
    ) {
        let start = (0..=at).rev().find(|i| SMALL.is_char_boundary(*i)).unwrap_or(0);
        let end = (start + cut).min(SMALL.len());
        let end = (end..=SMALL.len()).find(|i| SMALL.is_char_boundary(*i)).unwrap_or(SMALL.len());
        let text = format!("{}{put}{}", &SMALL[..start], &SMALL[end..]);
        let _ = Rules::parse(&text);
    }
}

/// Every tracked file outside the crates' and the vendored crates' code
/// is classified by a rule, so none is global only for lack of one: a
/// manifest by what changed in it, any other by its path.
#[test]
fn every_file_beside_the_code_is_classified() {
    let rules = Rules::compiled().unwrap();
    let listed = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repository())
        .output()
        .unwrap();
    assert!(listed.status.success());
    let classified = |path: &RepoPath| {
        (rules.ignore.iter())
            .chain(&rules.plain)
            .chain(&rules.global)
            .any(|rule| crate::change::names_file(rule, path))
    };
    let unclassified: Vec<String> = (listed.stdout.split(|byte| *byte == 0))
        .filter_map(|path| std::str::from_utf8(path).ok())
        .filter(|path| !path.is_empty())
        .filter(|path| !path.starts_with("crates/") && !path.starts_with("vendor/vello_cpu/src/"))
        .filter(|path| !(path.starts_with("vendor/nihav-vp6/") && path.ends_with(".rs")))
        .filter(|path| Path::new(path).file_name() != Some(std::ffi::OsStr::new("Cargo.toml")))
        .filter(|path| !classified(&RepoPath::try_from((*path).to_owned()).unwrap()))
        .map(str::to_owned)
        .collect();
    assert!(unclassified.is_empty(), "{unclassified:?}");
}
