//! Unit tests for `src/confine/text.rs`: a region's text on its own, one
//! case per check, every refusal's text pinned; the compiled table holds
//! the ruled names; and the checks never panic, on any text.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::confine::table::TABLE;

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
    check(text, Within::Module, "box_pass", &table(), None)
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
    let read = check(text, Within::Impl, "spread", &table(), None).unwrap();
    assert_eq!(
        read.own.signature,
        "pub fn spread (& self , x : u32) -> u32"
    );
    let refused = check("    type Out = u32;\n", Within::Impl, "Out", &table(), None).unwrap_err();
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

/// `helper` before `BOX_PASS`, held to what `BOX_PASS` reaches, in a
/// module that binds `bound`.
fn against_base(helper: &str, bound: &[&str]) -> Result<Read, Refusal> {
    let vocabulary = Vocabulary {
        base: checked(BOX_PASS).unwrap().reaches,
        bound: bound.iter().map(|b| (*b).to_owned()).collect(),
    };
    let text = format!("{helper}{BOX_PASS}");
    check(
        &text,
        Within::Module,
        "box_pass",
        &table(),
        Some(&vocabulary),
    )
}

#[rstest]
#[case::standard(
    "fn h(a: u32, b: u32) -> u32 {\n    core::cmp::max(a, b).min(std::cmp::min(a, 9))\n}\n"
)]
#[case::swap("fn h(mut a: u32, mut b: u32) {\n    std::mem::swap(&mut a, &mut b);\n}\n")]
#[case::prelude_heads(
    "fn h(a: u32) -> Vec<f64> {\n    let mut v = Vec::new();\n    v.push(f64::from(a));\n    v\n}\n"
)]
#[case::variants(
    "fn h(a: Option<u32>) -> u32 {\n    match a {\n        Some(v) if v > 1 => v,\n        Some(_) | None => 0,\n    }\n}\n"
)]
#[case::closures_and_loops(
    "fn h(xs: &[u32]) -> u32 {\n    let f = |x: u32| x + 1;\n    let mut t = 0;\n    for x in xs {\n        t += f(*x);\n    }\n    if let Some(y) = xs.first() {\n        t += y;\n    }\n    while let Some(z) = None::<u32> {\n        t += z;\n    }\n    t\n}\n"
)]
#[case::macro_arguments(
    "fn h(a: u32) {\n    debug_assert!(matches!(a, x if x > 1), \"{a}\");\n    let _v = vec![0u32; 4];\n}\n"
)]
#[case::clippy_lint("#[allow(clippy::needless_range_loop)]\nfn h() {}\n")]
#[case::small_lengths("const T: [u8; 4] = [0; 4];\n")]
#[case::casts_of_locals_and_constants(
    "fn h(whole: usize) -> f32 {\n    (whole as f32) + (u8::MAX as f32)\n}\n"
)]
#[case::tuple_index("fn h(p: (u32, u32)) -> u32 {\n    p.0 + p.1\n}\n")]
#[case::lifetime_parameter("fn h<'a>(a: &'a [u32]) -> &'a [u32] {\n    a\n}\n")]
#[case::pure_methods(
    "fn h(xs: &[f32], ys: &mut [f32], k: u32) -> u32 {\n    for (x, y) in xs.chunks_exact(4).zip(ys.chunks_exact_mut(4)) {\n        y[0] = x[0].mul_add(2.0, x[1]).clamp(0.0, 1.0);\n    }\n    k.saturating_sub(1).wrapping_add(2).checked_div(3).unwrap_or(0)\n}\n"
)]
#[case::arities(
    "fn h(xs: &mut [u32]) -> u32 {\n    xs.swap(0, 1);\n    xs.iter().take(2).sum()\n}\n"
)]
#[case::fn_item_in_a_caller("fn h(p: [f32; 4]) -> [u32; 4] {\n    p.map(f32::to_bits)\n}\n")]
#[case::closures_called(
    "fn h(xs: &[u32]) -> u32 {\n    let mut n = 0;\n    let mut bump = |x: u32| n += x;\n    bump(1);\n    let f = |x: u32| x + 1;\n    xs.iter().map(|x| f(*x)).fold(n, |a, b| a + b)\n}\n"
)]
#[case::closure_in_a_path_caller(
    "fn h() -> [u32; 4] {\n    std::array::from_fn(|i| i as u32)\n}\n"
)]
#[case::unit_values(
    "fn h(xs: &[u32]) -> Option<u32> {\n    let mut best = None;\n    for x in xs {\n        best = Some(*x);\n    }\n    best\n}\n"
)]
#[case::numeric_casts(
    "fn h(xs: &[u8], p: (u8, u8), x: i8) -> usize {\n    let n = xs[0] as usize + p.0 as usize + xs.len() as usize + (-x) as usize;\n    n + (1 + 2) as usize + 3u8 as usize + x as u8 as usize + u32::from(xs[1]) as f32 as usize\n}\n"
)]
fn a_text_naming_only_what_it_may_reads(#[case] helper: &str) {
    against_base(helper, &[]).unwrap();
}

/// Each case: a helper or statement held to what `BOX_PASS` reaches, and
/// the snapshot its refusal is pinned under.
#[rstest]
#[case::crate_state(
    "crate_state",
    "fn h() {\n    crate::memory::set_budget(u64::MAX);\n}\n"
)]
#[case::crate_identity("crate_identity", "fn h() {\n    crate::identity::verify_hit();\n}\n")]
#[case::rayon_pool(
    "rayon_pool",
    "fn h() {\n    let _ = rayon::ThreadPoolBuilder::new().num_threads(64).build_global();\n}\n"
)]
#[case::rayon_spawn("rayon_spawn", "fn h() {\n    rayon::spawn(|| loop {});\n}\n")]
#[case::rayon_threads(
    "rayon_threads",
    "fn h() -> usize {\n    rayon::current_num_threads()\n}\n"
)]
#[case::other_crate_file(
    "other_crate_file",
    "fn h() {\n    let _ = nakkash_format::Sha256::of_file(\"/etc/hosts\".as_ref());\n}\n"
)]
#[case::stdout("stdout", "fn h() {\n    let _ = std::io::stdout();\n}\n")]
#[case::stdin_in_assert(
    "stdin_in_assert",
    "fn h() {\n    assert!(true, \"{:?}\", std::io::stdin());\n}\n"
)]
#[case::panic_hook(
    "panic_hook",
    "fn h() {\n    std::panic::set_hook(Box::new(|_| {}));\n}\n"
)]
#[case::hash_map(
    "hash_map",
    "fn h() {\n    let _m = std::collections::HashMap::<u32, u32>::new();\n}\n"
)]
#[case::simd_level(
    "simd_level",
    "fn h() {\n    let _ = fearless_simd::Level::new();\n}\n"
)]
#[case::crate_simd_level("crate_simd_level", "fn h() {\n    let _ = crate::simd_level();\n}\n")]
#[case::unknown_name("unknown_name", "fn h() {\n    let _ = simd_level();\n}\n")]
#[case::leading_colon("leading_colon", "fn h() -> u32 {\n    ::std::cmp::max(1, 2)\n}\n")]
#[case::qualified("qualified", "fn h() -> u32 {\n    <u32 as Default>::default()\n}\n")]
#[case::out_of_scope(
    "out_of_scope",
    "fn h() {\n    {\n        let set_budget = 1;\n    }\n    set_budget(2);\n}\n"
)]
#[case::before_its_let("before_its_let", "fn h() {\n    let y = y;\n}\n")]
#[case::self_in_module("self_in_module", "fn h() {\n    Self::other();\n}\n")]
#[case::const_eval_lint(
    "const_eval_lint",
    "#[allow(long_running_const_eval)]\nconst X: u64 = 1;\n"
)]
#[case::expect_rustc_lint("expect_rustc_lint", "#[expect(unused)]\nfn h() {}\n")]
#[case::shifted_length("shifted_length", "const HUGE: [u8; 1 << 36] = [0; 1 << 36];\n")]
#[case::long_length("long_length", "fn h() {\n    let _a = [0u8; 65537];\n}\n")]
#[case::named_length("named_length", "fn h() {\n    let _a = [0u8; usize::MAX];\n}\n")]
#[case::generic_helper(
    "generic_helper",
    "fn grow<T: Clone>(t: T) {\n    grow::<(T, T)>((t.clone(), t));\n}\n"
)]
#[case::impl_trait_helper(
    "impl_trait_helper",
    "fn any(x: impl Clone) {\n    any((x.clone(), x));\n}\n"
)]
#[case::const_generic_helper("const_generic_helper", "fn c<const N: usize>() {}\n")]
#[case::as_ptr_cast(
    "as_ptr_cast",
    "fn h(line: &[u32]) -> usize {\n    line.as_ptr() as usize\n}\n"
)]
#[case::raw_borrow(
    "raw_borrow",
    "fn h(whole: usize) -> usize {\n    &raw const whole as usize\n}\n"
)]
#[case::pointer_cast(
    "pointer_cast",
    "fn h(whole: usize) -> usize {\n    &whole as *const usize as usize\n}\n"
)]
#[case::into_raw(
    "into_raw",
    "fn h() -> usize {\n    Box::into_raw(Box::new(0u8)) as usize\n}\n"
)]
#[case::fn_item_cast("fn_item_cast", "fn h() -> usize {\n    f32::to_bits as usize\n}\n")]
#[case::fn_pointer_cast(
    "fn_pointer_cast",
    "fn h() -> usize {\n    (|| 0u8) as fn() -> u8 as usize\n}\n"
)]
#[case::pointer_compare(
    "pointer_compare",
    "fn h(line: &[u32], padded: &[u32]) -> bool {\n    line.as_ptr() == padded.as_ptr()\n}\n"
)]
#[case::leak(
    "leak",
    "fn h() -> usize {\n    Box::leak(Box::new(0u8)) as *mut u8 as usize\n}\n"
)]
#[case::unparsed_macro("unparsed_macro", "fn h() {\n    assert!(fn);\n}\n")]
#[case::fn_item_local(
    "fn_item_local",
    "fn h() -> usize {\n    let f = f32::to_bits;\n    f as usize\n}\n"
)]
#[case::fn_item_tuple(
    "fn_item_tuple",
    "fn h() -> usize {\n    let t = (f32::to_bits, 0u8);\n    t.0 as usize\n}\n"
)]
#[case::fn_item_closure(
    "fn_item_closure",
    "fn h() -> usize {\n    let g = || f32::to_bits;\n    let f = g();\n    f as usize\n}\n"
)]
#[case::fn_item_some(
    "fn_item_some",
    "fn h() -> Option<usize> {\n    Some(f32::to_bits).map(|f| f as usize)\n}\n"
)]
#[case::constructor_value(
    "constructor_value",
    "fn h() -> usize {\n    let f = Some::<u8>;\n    f as usize\n}\n"
)]
#[case::closure_lub(
    "closure_lub",
    "fn h(c: bool) -> usize {\n    let a = || 1u8;\n    let b = || 2u8;\n    let f = if c { a } else { b };\n    f as usize\n}\n"
)]
#[case::closure_array(
    "closure_array",
    "fn h() -> usize {\n    let two = [|| 1u8, || 2u8];\n    two[0] as usize\n}\n"
)]
#[case::closure_identity(
    "closure_identity",
    "fn h() -> u8 {\n    let f = std::convert::identity(|| 1u8);\n    f()\n}\n"
)]
#[case::closure_fold_init(
    "closure_fold_init",
    "fn h() -> u8 {\n    (0..1).fold(|| 1u8, |a, _| a)()\n}\n"
)]
#[case::closure_clone(
    "closure_clone",
    "fn h() -> u8 {\n    let a = || 1u8;\n    let b = a.clone();\n    b()\n}\n"
)]
#[case::screaming_helper(
    "screaming_helper",
    "fn H() -> u8 {\n    1\n}\n\nfn h() -> usize {\n    H as usize\n}\n"
)]
#[case::call_cast("call_cast", "fn h(x: u8) -> usize {\n    u32::from(x) as usize\n}\n")]
#[case::if_cast(
    "if_cast",
    "fn h(c: bool) -> usize {\n    (if c { 1u8 } else { 2 }) as usize\n}\n"
)]
#[case::method_set("method_set", "fn h(x: &[u32]) {\n    x.set(1);\n}\n")]
#[case::method_get_or_init(
    "method_get_or_init",
    "fn h(x: &[u32]) -> u32 {\n    *x.get_or_init(|| 1)\n}\n"
)]
#[case::method_borrow_mut("method_borrow_mut", "fn h(x: &[u32]) {\n    x.borrow_mut();\n}\n")]
#[case::method_lock("method_lock", "fn h(x: &[u32]) {\n    let _g = x.lock();\n}\n")]
#[case::method_replace("method_replace", "fn h(x: &[u32]) {\n    x.replace(2);\n}\n")]
#[case::method_spawn("method_spawn", "fn h(x: &[u32]) {\n    x.spawn();\n}\n")]
#[case::method_take_cell("method_take_cell", "fn h(x: &[u32]) {\n    x.take();\n}\n")]
#[case::method_swap_cell(
    "method_swap_cell",
    "fn h(x: &[u32], y: &[u32]) {\n    x.swap(y);\n}\n"
)]
fn a_text_naming_what_it_may_not_is_refused(#[case] name: &str, #[case] helper: &str) {
    let refused = against_base(helper, &[]).unwrap_err();
    let line = refused.line.map_or("-".to_owned(), |line| line.to_string());
    insta::assert_snapshot!(
        format!("refused_{name}"),
        format!("{line}: {}", refused.reason)
    );
}

/// A base like `lay_tile`, which reads `chain.base.width`.
const LAY: &str = "fn lay(chain: &Chain, data: &mut [u32]) {\n    let w = chain.base.width;\n    data[0] = w as u32;\n}\n";

/// A field the base region does not use is refused.
#[rstest]
#[case::halves_first("halves_first", "    let _ = chain.halves.first();\n")]
#[case::halves_set("halves_set", "    chain.halves[0].set(1);\n")]
fn a_field_the_base_does_not_use_is_refused(#[case] name: &str, #[case] line: &str) {
    let base = check(LAY, Within::Module, "lay", &table(), None).unwrap();
    let vocabulary = Vocabulary {
        base: base.reaches,
        bound: BTreeSet::new(),
    };
    let text = LAY.replacen("    data[0]", &format!("{line}    data[0]"), 1);
    let refused = check(&text, Within::Module, "lay", &table(), Some(&vocabulary)).unwrap_err();
    let at = refused.line.map_or("-".to_owned(), |line| line.to_string());
    insta::assert_snapshot!(
        format!("refused_{name}"),
        format!("{at}: {}", refused.reason)
    );
    let same = LAY.replacen("w as u32", "(chain.base.width + w) as u32", 1);
    check(&same, Within::Module, "lay", &table(), Some(&vocabulary)).unwrap();
}

/// A base that calls a method of its own crate's type and matches on a
/// unit variant.
const FOOT: &str = "fn reach(f: &Foot, e: Edges) -> f64 {\n    match e {\n        Edges::Repeat => f.long(),\n        _ => 0.0,\n    }\n}\n";

/// `text`, an edit of `FOOT`, held to what `FOOT` reaches.
fn against_foot(text: &str) -> Result<Read, Refusal> {
    let base = check(FOOT, Within::Module, "reach", &table(), None).unwrap();
    let vocabulary = Vocabulary {
        base: base.reaches,
        bound: BTreeSet::new(),
    };
    check(text, Within::Module, "reach", &table(), Some(&vocabulary))
}

/// A method the base calls is allowed whatever the table says, and a unit
/// variant the base matches on may be a value; a method neither calls nor
/// lists is refused.
#[test]
fn the_base_regions_methods_and_units_are_allowed() {
    let more = FOOT.replacen("f.long(),", "f.long() + f.long(),", 1);
    against_foot(&more).unwrap();
    let unit = FOOT.replacen(
        "    match e {",
        "    let _d = Edges::Repeat;\n    match e {",
        1,
    );
    against_foot(&unit).unwrap();
    let wide = FOOT.replacen("f.long(),", "f.wide(),", 1);
    let refused = against_foot(&wide).unwrap_err();
    insta::assert_snapshot!(
        "refused_method_unknown",
        format!("{}: {}", refused.line.unwrap_or(0), refused.reason)
    );
}

#[test]
fn a_prelude_name_the_module_binds_is_not_the_prelude() {
    let helper = "fn h() -> Vec<u32> {\n    Vec::new()\n}\n";
    against_base(helper, &[]).unwrap();
    let refused = against_base(helper, &["Vec"]).unwrap_err();
    assert!(refused.reason.contains("`Vec<u32>`"), "{refused:?}");
}

#[test]
fn a_generic_own_item_may_not_call_itself_as_a_method() {
    let base = "    fn spread<T>(&self, x: T) -> T {\n        x\n    }\n";
    let read = check(base, Within::Impl, "spread", &table(), None).unwrap();
    let vocabulary = Vocabulary {
        base: read.reaches,
        bound: BTreeSet::new(),
    };
    let grown =
        "    fn spread<T>(&self, x: T) -> T {\n        self.spread::<(T, T)>((x, x)).0\n    }\n";
    let refused = check(grown, Within::Impl, "spread", &table(), Some(&vocabulary)).unwrap_err();
    assert!(refused.reason.contains("as a method"), "{refused:?}");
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
    let edits = [
        (
            "kinds = [\"fn\", \"const\"]",
            "kinds = [\"fn\", \"const\"]\nmore = 1",
        ),
        ("kinds = [\"fn\", \"const\"]", "kinds = [\"lambda\"]"),
        ("\"unsafe\", \"extern\"", "\"two words\", \"extern\""),
        ("vec = \"list\"", "\"::std::vec\" = \"list\""),
        ("vec = \"list\"", "\"Vec<u8>\" = \"list\""),
        ("vec = \"list\"", "vec = \"lambda\""),
        ("length_cap = 65536", "length_cap = -1"),
    ];
    let texts: Vec<String> = (edits.iter())
        .map(|(from, to)| {
            assert!(TABLE.contains(from), "{from}");
            TABLE.replacen(from, to, 1)
        })
        .collect();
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
        let _ = check(&text, Within::Module, "box_pass", &table(), None);
        let _ = check(&text, Within::Impl, "box_pass", &table(), None);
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
        let _ = check(&text, Within::Module, "box_pass", &table(), None);
    }
}
