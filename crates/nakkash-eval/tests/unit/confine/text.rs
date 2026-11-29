//! Unit tests for `src/confine/text.rs`: a region's text on its own, one
//! case per check, every refusal's text pinned; the compiled table holds
//! the ruled names; and the checks never panic, on any text.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// The region text of the fixture's `box_pass`.
const BOX_PASS: &str = "#[inline]
pub fn box_pass(line: &mut [u32], whole: usize) {
    // The window's sum.
    let mut sum = 0u32;
    for p in line.iter_mut() {
        sum += *p;
        *p = sum / (whole as u32 + 1);
    }
}
";

/// The compiled table.
fn table() -> Table {
    Table::compiled().unwrap()
}

/// `BOX_PASS` checked as a module's items.
fn checked(text: &str) -> Result<Read, Refusal> {
    check(text, Within::Module, "box_pass", &table())
}

#[test]
fn the_base_text_reads_with_its_signature() {
    let read = checked(BOX_PASS).unwrap();
    assert_eq!(read.own.name, "box_pass");
    assert_eq!(read.own.kind, RegionKind::Fn);
    assert_eq!(read.own.line, 1);
    assert_eq!(
        read.own.signature,
        "pub fn box_pass (line : & mut [u32] , whole : usize)"
    );
    assert!(read.helpers.is_empty());
}

#[rstest]
#[case::helper_fn("fn window_of(whole: usize) -> u32 {\n    whole as u32 + 1\n}\n\n")]
#[case::helper_const("const ONE: u32 = 1;\n")]
#[case::allowed_macros(
    "fn checks(a: u32) {\n    debug_assert!(a < 3, \"{a}\");\n    assert!(matches!(a, 1 | 2));\n    let _v = vec![a; 2];\n}\n"
)]
#[case::allowed_attributes(
    "#[inline(always)]\n#[allow(clippy::needless_range_loop)]\n#[rustfmt::skip]\nfn tight() {}\n"
)]
#[case::a_static_lifetime("fn name() -> &'static str {\n    \"name\"\n}\n")]
#[case::non_ascii_comment("// i + 2·whole + 1\nfn spot() {}\n")]
fn a_text_the_table_allows_reads(#[case] helper: &str) {
    let read = checked(&format!("{helper}{BOX_PASS}")).unwrap();
    assert_eq!(read.helpers.len(), 1);
}

#[test]
fn an_impl_region_parses_as_impl_items() {
    let text = "    pub fn spread(&self, x: u32) -> u32 {\n        x * self.0\n    }\n";
    let read = check(text, Within::Impl, "spread", &table()).unwrap();
    assert_eq!(
        read.own.signature,
        "pub fn spread (& self , x : u32) -> u32"
    );
    let refused = check("    type Out = u32;\n", Within::Impl, "Out", &table()).unwrap_err();
    assert!(refused.reason.contains("a type alias"), "{refused:?}");
}

/// Each case: a text, and the snapshot its refusal is pinned under.
#[rstest]
#[case::bidi("bidi", "// sum\u{202e}\n")]
#[case::zero_width("zero_width", "fn a\u{200b}b() {}\n")]
#[case::does_not_lex("does_not_lex", "fn a() { (1; }\n")]
#[case::unterminated_comment("unterminated_comment", "/* fn a() {}\n")]
#[case::unterminated_string("unterminated_string", "fn a() { let _ = r#\"; }\n")]
#[case::non_ascii_ident("non_ascii_ident", "fn süm() {}\n")]
#[case::does_not_parse("does_not_parse", "fn a() -> {}\n")]
#[case::inner_attribute("inner_attribute", "#![allow(unused)]\n")]
#[case::struct_("struct", "struct Window;\n")]
#[case::static_item("static_item", "static ZERO: u32 = 0;\n")]
#[case::impl_item(
    "impl_item",
    "impl Clone for Window { fn clone(&self) -> Self { Window } }\n"
)]
#[case::use_item("use_item", "use std::fmt;\n")]
#[case::macro_item("macro_item", "twice! { fn x() {} }\n")]
#[case::const_fn("const_fn", "const fn three() -> u32 { 3 }\n")]
#[case::nested_fn("nested_fn", "fn outer() {\n    fn inner() {}\n}\n")]
#[case::nested_impl("nested_impl", "fn outer() {\n    impl Window {}\n}\n")]
#[case::nested_static(
    "nested_static",
    "fn outer() -> u32 {\n    static N: u32 = 1;\n    N\n}\n"
)]
#[case::nested_use("nested_use", "fn outer() {\n    use std::fs;\n}\n")]
#[case::pub_helper("pub_helper", "pub fn helper() {}\n")]
#[case::pub_crate_helper("pub_crate_helper", "pub(crate) fn helper() {}\n")]
#[case::unsafe_block("unsafe_block", "fn a(p: *const u32) -> u32 {\n    unsafe { *p }\n}\n")]
#[case::unsafe_fn("unsafe_fn", "unsafe fn a() {}\n")]
#[case::unsafe_attribute("unsafe_attribute", "#[unsafe(no_mangle)]\nfn a() {}\n")]
#[case::extern_abi("extern_abi", "extern \"C\" fn a() {}\n")]
#[case::raw_static("raw_static", "fn a() {\n    let r#static = 1;\n}\n")]
#[case::include_str(
    "include_str",
    "fn a() -> &'static str {\n    include_str!(\"lib.rs\")\n}\n"
)]
#[case::doc_include("doc_include", "#[doc = include_str!(\"x.md\")]\nfn a() {}\n")]
#[case::cfg_attribute("cfg_attribute", "#[cfg(unix)]\nfn a() {}\n")]
#[case::cfg_macro("cfg_macro", "fn a() -> bool {\n    cfg!(unix)\n}\n")]
#[case::cfg_statement("cfg_statement", "fn a() {\n    #[cfg(unix)]\n    let _x = 1;\n}\n")]
#[case::thread(
    "thread",
    "fn a() {\n    std::thread::sleep(std::time::Duration::ZERO);\n}\n"
)]
#[case::instant("instant", "fn a() {\n    let _t = Instant::now();\n}\n")]
#[case::arch(
    "arch",
    "fn a() {\n    let _ = core::arch::x86_64::_mm_setzero_ps;\n}\n"
)]
#[case::target_feature("target_feature", "#[target_feature(enable = \"avx2\")]\nfn a() {}\n")]
#[case::path_attribute("path_attribute", "#[path = \"x.rs\"]\nfn a() {}\n")]
#[case::println("println", "fn a() {\n    println!(\"hi\");\n}\n")]
#[case::other_crate_macro("other_crate_macro", "fn a() {\n    log::info!(\"hi\");\n}\n")]
#[case::local_macro("local_macro", "fn a() -> u32 {\n    twice!(1)\n}\n")]
#[case::leading_colon_macro("leading_colon_macro", "fn a() {\n    ::std::assert!(true);\n}\n")]
#[case::item_in_macro(
    "item_in_macro",
    "fn a() {\n    debug_assert!({ struct S; true });\n}\n"
)]
#[case::impl_in_macro(
    "impl_in_macro",
    "fn a() {\n    assert!({ impl Window {} true });\n}\n"
)]
#[case::proc_macro_attribute("proc_macro_attribute", "#[fx::trace]\nfn a() {}\n")]
#[case::derive_like_attribute("derive_like_attribute", "#[export]\nfn a() {}\n")]
#[case::expression_attribute(
    "expression_attribute",
    "fn a() -> u32 {\n    #[fx::rewrite]\n    1\n}\n"
)]
fn a_text_the_table_refuses_is_refused(#[case] name: &str, #[case] helper: &str) {
    let refused = checked(&format!("{helper}{BOX_PASS}")).unwrap_err();
    let line = refused.line.map_or("-".to_owned(), |line| line.to_string());
    insta::assert_snapshot!(
        format!("refused_{name}"),
        format!("{line}: {}", refused.reason)
    );
}

#[rstest]
#[case::renamed("renamed", &BOX_PASS.replace("fn box_pass(", "fn box_pass2("))]
#[case::twice("twice", &format!("{BOX_PASS}{}", BOX_PASS.replace("#[inline]\n", "")))]
#[case::struct_own("struct_own", "pub struct box_pass;\n")]
#[case::no_line_end("no_line_end", BOX_PASS.trim_end_matches('\n'))]
fn a_text_without_its_item_once_is_refused(#[case] name: &str, #[case] text: &str) {
    let refused = checked(text).unwrap_err();
    let line = refused.line.map_or("-".to_owned(), |line| line.to_string());
    insta::assert_snapshot!(
        format!("refused_{name}"),
        format!("{line}: {}", refused.reason)
    );
}

/// The ruled refused names (C-G3) are all in the compiled table, and the
/// table is pinned whole.
#[test]
fn the_compiled_table_holds_the_ruled_names() {
    let table = table();
    for name in [
        "unsafe",
        "extern",
        "asm",
        "global_asm",
        "static",
        "thread_local",
        "include",
        "include_str",
        "include_bytes",
        "mod",
        "path",
        "env",
        "option_env",
        "fs",
        "process",
        "net",
        "thread",
        "time",
        "Instant",
        "SystemTime",
        "arch",
        "target_feature",
        "is_x86_feature_detected",
        "is_aarch64_feature_detected",
        "cfg",
        "macro_rules",
        "no_mangle",
        "export_name",
        "link",
        "link_section",
    ] {
        assert!(table.refuses(name), "{name}");
    }
    assert_eq!(table.kinds, [RegionKind::Fn, RegionKind::Const]);
    insta::assert_snapshot!(serde_json::to_string_pretty(&table).unwrap());
}

/// Each text a table is refused with, pinned once.
#[test]
fn table_error_messages() {
    let texts = [
        "kinds = [\"fn\"]\nrefused = []\nmacros = []\nin_macros = []\nattributes = []\nmore = 1\n",
        "kinds = [\"lambda\"]\nrefused = []\nmacros = []\nin_macros = []\nattributes = []\n",
        "kinds = []\nrefused = [\"two words\"]\nmacros = []\nin_macros = []\nattributes = []\n",
        "kinds = []\nrefused = []\nmacros = [\"::std::vec\"]\nin_macros = []\nattributes = []\n",
        "kinds = []\nrefused = []\nmacros = [\"Vec<u8>\"]\nin_macros = []\nattributes = []\n",
    ];
    let lines: Vec<String> = (texts.iter())
        .map(|text| Table::parse(text).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// The checks never panic, on any text.
    #[test]
    fn the_checks_never_panic_on_any_text(text in any::<String>()) {
        let _ = check(&text, Within::Module, "box_pass", &table());
        let _ = check(&text, Within::Impl, "box_pass", &table());
    }

    /// Nor on the base text with any one character replaced, inserted or
    /// deleted, which reaches deeper checks than random text does.
    #[test]
    fn the_checks_never_panic_on_an_edited_base(at in 0..BOX_PASS.len(), c in any::<char>(), how in 0..3u8) {
        let mut text = BOX_PASS.to_owned();
        let at = (0..=at).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
        match how {
            0 => text.insert(at, c),
            1 => { text.remove(at); }
            _ => { text.remove(at); text.insert(at, c); }
        }
        let _ = check(&text, Within::Module, "box_pass", &table());
    }
}
