//! Unit tests for `src/source/items.rs`: test code is left out, module
//! files are found as the compiler finds them, nested code belongs to its
//! function, impl items are named by their impl, includes name their files,
//! doc comments leave digests alone, and what cannot be modelled is listed.

use std::collections::BTreeMap;

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::source::TokenDigest;
use crate::source::tests::{indexed, library, repo, tree};

/// The names of the items of `kind` in `index`.
fn named(index: &SourceIndex, kind: ItemKind) -> Vec<String> {
    (index.items.iter())
        .filter(|item| item.kind == kind)
        .filter_map(|item| item.key.path.name.clone())
        .collect()
}

/// The item of `index` named `name`.
fn item<'a>(index: &'a SourceIndex, name: &str) -> &'a Item {
    (index.items.iter())
        .find(|item| item.key.path.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no item `{name}`"))
}

/// `names` as identifiers.
fn idents(names: &[&str]) -> BTreeSet<Ident> {
    names.iter().map(|name| Ident::new(*name)).collect()
}

#[test]
fn cfg_test_items_are_not_in_the_binary() {
    let index = indexed("cfg");
    assert_eq!(
        named(&index, ItemKind::Fn),
        [
            "in_tests_or_with_a_feature",
            "outside_tests",
            "on_one_platform",
            "inlined_on_some_platforms",
            "checked",
            "always",
            "side",
        ]
    );
    // `tests.rs` does not read as Rust: it is never read, only listed.
    assert_eq!(
        index.files,
        BTreeSet::from([repo("src/lib.rs"), repo("src/quiet.rs")])
    );
    assert_eq!(index.test_files, BTreeSet::from([repo("src/tests.rs")]));
}

#[rstest]
#[case::no_cfg("always", None)]
#[case::feature("in_tests_or_with_a_feature", Some(CfgKind::Feature))]
#[case::not_test("outside_tests", Some(CfgKind::Other))]
#[case::platform("on_one_platform", Some(CfgKind::Platform))]
#[case::cfg_attr("inlined_on_some_platforms", Some(CfgKind::Platform))]
#[case::build_option("checked", Some(CfgKind::Other))]
fn an_items_cfg_is_its_strongest(#[case] name: &str, #[case] cfg: Option<CfgKind>) {
    assert_eq!(item(&indexed("cfg"), name).cfg, cfg);
}

/// The `cfg` predicate of an option, as written.
fn option(name: &str, value: Option<&str>) -> Cfg {
    Cfg::Option {
        name: name.to_owned(),
        value: value.map(str::to_owned),
    }
}

#[test]
fn an_items_predicates_are_kept() {
    let index = indexed("cfg");
    assert_eq!(
        item(&index, "on_one_platform").conditions,
        [option("target_os", Some("macos"))]
    );
    let inlined = item(&index, "inlined_on_some_platforms");
    assert_eq!(inlined.conditions, []);
    assert_eq!(
        inlined.attr_conditions,
        [Cfg::All(vec![option("unix", None)])]
    );
}

#[test]
fn a_modules_declaration_and_predicates_are_its_items() {
    let root = tree(
        "source-modules",
        &[
            (
                "src/lib.rs",
                "#[cfg(unix)]\nmod a;\nmod b {\n    fn g() {}\n}\n",
            ),
            (
                "src/a.rs",
                "#![cfg_attr(feature = \"x\", cfg(windows))]\nfn f() {}\n",
            ),
        ],
    );
    let first = index(&root, &[library()]).unwrap();
    let modules: Vec<(Vec<String>, Option<&str>, &str)> = (first.modules.iter())
        .map(|m| {
            (
                m.key.path.module.clone(),
                m.key.path.name.as_deref(),
                m.file.as_str(),
            )
        })
        .collect();
    assert_eq!(
        modules,
        [
            (vec![], None, "src/lib.rs"),
            (vec![], Some("b"), "src/lib.rs"),
            (vec![], Some("a"), "src/lib.rs"),
        ]
    );
    let f = item(&first, "f");
    assert_eq!(f.conditions.first(), Some(&option("unix", None)));
    assert_eq!(f.conditions.len(), 2, "the file's own cfg_attr(…, cfg) too");
    assert_eq!(f.cfg, Some(CfgKind::Platform));
    // A change to the declaration or to the file's inner attributes shows
    // in the module, not in its items.
    let other = tree(
        "source-modules-other",
        &[
            (
                "src/lib.rs",
                "#[cfg(windows)]\nmod a;\nmod b {\n    fn g() {}\n}\n",
            ),
            ("src/a.rs", "fn f() {}\n"),
        ],
    );
    let changed = index(&other, &[library()]).unwrap();
    let a = |index: &SourceIndex| {
        let module = index
            .modules
            .iter()
            .find(|m| m.key.path.name.as_deref() == Some("a"));
        module.map(|m| (m.declared, m.inner)).unwrap()
    };
    let (before, after) = (a(&first), a(&changed));
    assert!(before.0 != after.0 && before.1 != after.1);
    assert_eq!(item(&first, "f").tokens, item(&changed, "f").tokens);
}

#[test]
fn an_item_declares_its_names_and_fields() {
    let root = tree(
        "source-declares",
        &[(
            "src/lib.rs",
            "use a::{b, c as d, e::{self}, g as _};\nuse f::*;\nenum Shape { Round { radius: f32 }, Square(u8) }\nstruct Point { x: f32, y: f32 }\nimpl Draw for Point {}\nimpl<T> Draw for &crate::Wrap<[T; 2]> {}\n",
        )],
    );
    let index = index(&root, &[library()]).unwrap();
    let declares: Vec<(Vec<String>, Vec<String>, bool)> = (index.items.iter())
        .map(|item| {
            let words = |set: &BTreeSet<Ident>| set.iter().map(ToString::to_string).collect();
            (
                words(&item.declares.names),
                words(&item.declares.fields),
                !item.declares.globs.is_empty(),
            )
        })
        .collect();
    let strings = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        declares,
        [
            (strings(&["b", "c", "d", "e", "g"]), vec![], false),
            (vec![], vec![], true),
            (
                strings(&["Round", "Shape", "Square"]),
                strings(&["radius"]),
                false
            ),
            (strings(&["Point"]), strings(&["x", "y"]), false),
            (strings(&["Draw", "Point"]), vec![], false),
            (strings(&["Draw", "Wrap"]), vec![], false),
        ]
    );
}

#[test]
fn a_path_attribute_is_followed() {
    let index = indexed("paths");
    let found: Vec<(Vec<String>, String, String, Option<CfgKind>)> = (index.items.iter())
        .map(|item| {
            (
                item.key.path.module.clone(),
                item.key.path.name.clone().unwrap(),
                item.file.to_string(),
                item.cfg,
            )
        })
        .collect();
    let at = |module: &[&str], name: &str, file: &str, cfg| {
        let module = module.iter().map(|m| (*m).to_owned()).collect();
        (module, name.to_owned(), file.to_owned(), cfg)
    };
    let unix = Some(CfgKind::Platform);
    assert_eq!(
        found,
        [
            at(&["plain"], "in_plain", "src/plain.rs", None),
            at(&["plain", "child"], "in_child", "src/plain/child.rs", None),
            at(&["folder", "leaf"], "in_leaf", "src/folder/leaf.rs", None),
            at(&["moved"], "in_moved", "src/elsewhere/moved.rs", None),
            at(
                &["moved", "sibling"],
                "in_sibling",
                "src/elsewhere/sibling.rs",
                None
            ),
            at(&["outer", "deep"], "in_deep", "src/outer/deep.rs", None),
            at(&["outer", "inner"], "in_inner", "src/outer/inner.rs", None),
            at(&["unix"], "in_unix", "shared/unix.rs", unix),
            at(&["sys"], "in_windows", "src/sys/windows.rs", unix),
            at(&["sys"], "in_sys", "src/sys.rs", unix),
        ]
    );
    assert!(index.unmodelled.is_empty(), "{:?}", index.unmodelled);
}

#[test]
fn closures_and_nested_fns_belong_to_their_fn() {
    let index = indexed("nested");
    assert_eq!(named(&index, ItemKind::Fn), ["outer"]);
    assert_eq!(named(&index, ItemKind::Const), ["LIMIT", "OFFSET"]);
    assert_eq!(index.items.len(), 3);
    let outer = item(&index, "outer");
    assert_eq!(outer.lines, (1, 12));
    let used = idents(&[
        "nested",
        "LIMIT",
        "OFFSET",
        "add",
        "Local",
        "local_method",
        "z",
        "u32",
    ]);
    assert!(outer.names.is_superset(&used), "{:?}", outer.names);
    assert!(
        !outer.names.contains(&Ident::new("fn")),
        "keywords are no names"
    );
}

/// Code inside a body that acts outside it is listed as code the model
/// cannot see into, under the item whose body holds it, with its own
/// lines: an impl, a `macro_rules!`, an item with a linker attribute, a
/// macro call whose input writes one, and a call of a macro of the tree
/// that writes an impl. What acts only inside (a nested fn or type, a
/// macro call writing nothing) stays the body's alone. At a module's
/// level, a `#[used]`, `#[link_section]` or `#[global_allocator]` item is
/// listed as linked.
#[test]
fn nested_items_acting_outside_are_listed() {
    let lib = [
        "pub fn setup() -> u32 {",                // 1
        "    impl Bag {",                         // 2
        "        fn len(&self) -> usize { 2 }",   // 3
        "    }",                                  // 4
        "    #[macro_export]",                    // 5
        "    macro_rules! seven { () => { 7 } }", // 6
        "    macro_rules! local { () => { 1 } }", // 7
        "    #[unsafe(no_mangle)]",               // 8
        "    extern \"C\" fn hook() {}",          // 9
        "    #[used]",                            // 10
        "    static KEPT: u8 = 0;",               // 11
        "    let v = vec![{ impl Clone for Bag { fn clone(&self) -> Bag { Bag } } 0 }];", // 12
        "    thread_local! { static T: u8 = { #[unsafe(no_mangle)] static S: u8 = 0; 0 }; }", // 13
        "    writes!(Bag);",                      // 14
        "    let text = format!(\"{}\", v[0]);",  // 15
        "    struct Local;",                      // 16
        "    fn inner() {}",                      // 17
        "    0",                                  // 18
        "}",                                      // 19
        "pub struct Bag;",                        // 20
        "macro_rules! writes { ($t:ty) => { impl Default for $t { fn default() -> $t { Bag } } } }", // 21
        "const _: () = {",          // 22
        "    impl Copy for Bag {}", // 23
        "};",                       // 24
        "impl Bag {",               // 25
        "    fn grow(&self) {",     // 26
        "        impl PartialEq for Bag { fn eq(&self, _: &Bag) -> bool { true } }", // 27
        "    }",                    // 28
        "}",                        // 29
        "#[global_allocator]",      // 30
        "static ALLOC: std::alloc::System = std::alloc::System;", // 31
        "#[unsafe(link_section = \"__DATA,__mod_init_func\")]", // 32
        "static INIT: u8 = 0;",     // 33
    ]
    .join("\n");
    let root = tree("source-outward", &[("src/lib.rs", lib.as_str())]);
    let index = index(&root, &[library()]).unwrap();
    let listed: Vec<(Option<&str>, Reason, (u32, u32))> = (index.unmodelled.iter())
        .map(|code| (code.key.path.name.as_deref(), code.reason, code.lines))
        .collect();
    assert_eq!(
        listed,
        [
            (Some("setup"), Reason::NestedItem, (2, 4)),
            (Some("setup"), Reason::NestedItem, (5, 6)),
            (Some("setup"), Reason::NestedItem, (7, 7)),
            (Some("setup"), Reason::NestedItem, (8, 9)),
            (Some("setup"), Reason::NestedItem, (10, 11)),
            (Some("setup"), Reason::NestedItem, (12, 12)),
            (Some("setup"), Reason::NestedItem, (13, 13)),
            (Some("_"), Reason::NestedItem, (23, 23)),
            (Some("grow"), Reason::NestedItem, (27, 27)),
            (Some("ALLOC"), Reason::LinkedItem, (30, 31)),
            (Some("INIT"), Reason::LinkedItem, (32, 33)),
            // Kept once the tree's `writes!` is known to write an impl.
            (Some("setup"), Reason::NestedItem, (14, 14)),
        ]
    );
}

/// An item's sort, self type, trait, name, impl header and count.
type Named<'a> = (
    ItemKind,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    u32,
);

#[test]
fn impl_items_are_named_by_self_type_and_trait() {
    let index = indexed("impls");
    let found: Vec<Named<'_>> = (index.items.iter())
        .filter(|item| item.key.path.impl_of.is_some() || item.key.path.trait_of.is_some())
        .map(|item| {
            let path = &item.key.path;
            (
                item.kind,
                path.impl_of.as_deref(),
                path.trait_of.as_deref(),
                path.name.as_deref(),
                item.key.header.as_deref(),
                item.key.nth,
            )
        })
        .collect();
    let shape_t = Some("impl < T > Shape < T >");
    let shape_u8 = Some("impl Shape < u8 >");
    let display = Some("impl < T : fmt :: Debug > fmt :: Display for Shape < T >");
    let from = Some("impl < 'a > From < & 'a str > for Shape < & 'a str >");
    let area = Some("impl Area for & Shape < u8 >");
    let dyn_area = Some("impl dyn Area");
    let shape = Some("Shape");
    assert_eq!(
        found,
        [
            (ItemKind::Impl, shape, None, None, shape_t, 0),
            (ItemKind::Fn, shape, None, Some("new"), shape_t, 0),
            (ItemKind::Impl, shape, None, None, shape_u8, 0),
            (ItemKind::Fn, shape, None, Some("new_byte"), shape_u8, 0),
            (ItemKind::Impl, shape, Some("Display"), None, display, 0),
            (
                ItemKind::Fn,
                shape,
                Some("Display"),
                Some("fmt"),
                display,
                0
            ),
            (ItemKind::Impl, shape, Some("From"), None, from, 0),
            (ItemKind::Fn, shape, Some("From"), Some("from"), from, 0),
            (ItemKind::Const, None, Some("Area"), Some("SIDES"), None, 0),
            (ItemKind::Fn, None, Some("Area"), Some("area"), None, 0),
            (ItemKind::Fn, None, Some("Area"), Some("doubled"), None, 0),
            (
                ItemKind::Impl,
                Some("& Shape < u8 >"),
                Some("Area"),
                None,
                area,
                0
            ),
            (
                ItemKind::Const,
                Some("& Shape < u8 >"),
                Some("Area"),
                Some("SIDES"),
                area,
                0
            ),
            (
                ItemKind::Fn,
                Some("& Shape < u8 >"),
                Some("Area"),
                Some("area"),
                area,
                0
            ),
            (ItemKind::Impl, Some("dyn Area"), None, None, dyn_area, 0),
            (
                ItemKind::Fn,
                Some("dyn Area"),
                None,
                Some("erased"),
                dyn_area,
                0
            ),
        ]
    );
    // A method names what its impl's header names: its `Self` is that type.
    let fmt = (index.items.iter())
        .find(|item| item.key.path.name.as_deref() == Some("fmt"))
        .unwrap();
    assert!(
        fmt.names
            .is_superset(&idents(&["Shape", "Display", "Debug"]))
    );
}

#[test]
fn include_macros_name_their_files() {
    let index = indexed("includes");
    let includes: Vec<(String, String, IncludeKind)> = (index.includes.iter())
        .map(|include| {
            let name = include.item.path.name.clone().unwrap();
            (name, include.file.to_string(), include.kind)
        })
        .collect();
    let at = |name: &str, file: &str, kind| (name.to_owned(), file.to_owned(), kind);
    assert_eq!(
        includes,
        [
            at("TABLE", "src/data/table.txt", IncludeKind::Str),
            at("BLOB", "assets/blob.bin", IncludeKind::Bytes),
            at("include", "src/generated.rs", IncludeKind::Rust),
            at("nested", "src/data/table.txt", IncludeKind::Bytes),
        ]
    );
    let unmodelled: Vec<(String, Reason)> = (index.unmodelled.iter())
        .map(|code| (code.key.path.name.clone().unwrap(), code.reason))
        .collect();
    let at = |name: &str, reason| (name.to_owned(), reason);
    assert_eq!(
        unmodelled,
        [
            at("include", Reason::IncludeRust),
            at("include", Reason::ItemMacro),
            at("computed", Reason::ComputedInclude),
            at("outside", Reason::OutsideTree),
        ]
    );
    // The Rust `include!` reads names the item that reads it.
    let included = &index.unmodelled[0].names;
    assert!(included.is_superset(&idents(&["generated", "GENERATED_LIMIT"])));
    // A format string's placeholders are names.
    assert!(
        item(&index, "formatted")
            .names
            .is_superset(&idents(&["WIDTH", "width"]))
    );
}

#[test]
fn what_cannot_be_modelled_is_reported() {
    let index = indexed("opaque");
    let unmodelled: Vec<(Option<&str>, Reason)> = (index.unmodelled.iter())
        .map(|code| (code.key.path.name.as_deref(), code.reason))
        .collect();
    assert_eq!(
        unmodelled,
        [
            (Some("thread_local"), Reason::ItemMacro),
            (None, Reason::ForeignItems),
            (Some("generated"), Reason::MissingModule),
            (Some("away"), Reason::OutsideTree),
            (Some("some_macro"), Reason::ItemMacro),
        ]
    );
    let in_impl = &index.unmodelled[4].key;
    assert_eq!(
        (in_impl.path.impl_of.as_deref(), in_impl.header.as_deref()),
        (Some("Shape"), Some("impl Shape"))
    );
}

/// Each item's key with its token and signature digests.
fn digests(name: &str) -> BTreeMap<ItemKey, (TokenDigest, Option<TokenDigest>)> {
    let index = indexed(name);
    (index.items.into_iter())
        .map(|item| (item.key, (item.tokens, item.signature)))
        .collect()
}

#[test]
fn doc_comment_changes_leave_the_digest_unchanged() {
    let before = digests("docs/before");
    assert_eq!(before.len(), 4);
    assert_eq!(digests("docs/after"), before);
    // A change to code does change the digest, and only its own.
    let changed = digests("docs/changed");
    let differ: Vec<(&str, bool)> = (before.iter())
        .filter(|(key, digests)| changed.get(key) != Some(digests))
        .map(|(key, (_, signature))| {
            let same = changed.get(key).map(|(_, s)| s) == Some(signature);
            (key.path.name.as_deref().unwrap(), same)
        })
        .collect();
    assert_eq!(
        differ,
        [("area", true)],
        "the body changed, not the signature"
    );
}

#[test]
fn items_with_one_path_are_told_apart_by_their_count() {
    let root = tree(
        "source-count",
        &[(
            "src/lib.rs",
            "#[cfg(unix)]\nfn twice() {}\n#[cfg(windows)]\nfn twice() {}\nuse a::b;\nuse c::d;\n",
        )],
    );
    let index = index(&root, &[library()]).unwrap();
    let keys: Vec<(Option<&str>, Option<&str>, u32)> = (index.items.iter())
        .map(|item| {
            (
                item.key.path.name.as_deref(),
                item.key.header.as_deref(),
                item.key.nth,
            )
        })
        .collect();
    // Two `use` lines are told apart by what they import, each first of
    // its own.
    assert_eq!(
        keys,
        [
            (Some("twice"), None, 0),
            (Some("twice"), None, 1),
            (None, Some("use a :: b ;"), 0),
            (None, Some("use c :: d ;"), 0)
        ]
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_never_panicking_indexer(
        text in r#"(#!?\[(cfg|cfg_attr|path|doc|test)(\(|=| )[a-z_"(), =!]{0,12}\]?|mod [a-z]{1,3}[;{]|fn [a-z]\(\) \{|impl [A-Z<>&' ]{0,6}\{|include(_str|_bytes)?!\("[a-z./]{0,8}"\)|[a-z_!:;{}()<>"'#\[\] \n]{0,8}){0,12}"#
    ) {
        let root = tree("source-proptest", &[("src/lib.rs", &text)]);
        let _ = index(&root, &[library()]);
    }
}
