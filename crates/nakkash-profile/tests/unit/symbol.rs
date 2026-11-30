//! Unit tests for `src/symbol.rs`: a v0 symbol's defining crate
//! is read through nested paths, generic arguments, impls and back
//! references, the crate that instantiated it is not taken for it, and a
//! symbol of another form is refused, never guessed at.

use std::collections::BTreeMap;

use proptest::prelude::any;
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// The crate's name `symbol` defines its function in.
fn name(symbol: &str) -> String {
    crate_of(symbol).unwrap().name
}

#[rstest]
#[case::crate_function("_RNvCs2ekxOozOPXJ_3toy4main", "toy")]
#[case::module_function("_RNvNtCs2ekxOozOPXJ_3toy5local5steps", "toy")]
#[case::generic_with_its_crate_back("_RINvCs2ekxOozOPXJ_3toy7generichEB2_", "toy")]
#[case::generic_with_a_const_argument(
    "_RINvNtNtCshA3P9zpakaO_4pxfm10hyperbolic5acosh16lpoly_xd_genericKj3_EB6_",
    "pxfm"
)]
#[case::instantiated_in_another_crate(
    "_RINvNtNtNtCs7hxskJK7TCc_5objc27runtime16message_receiver18msg_send_primitive4sendTjEjECskz7GrPKk2wh_16objc2_foundation",
    "objc2"
)]
#[case::inherent_impl(
    "_RNvMNtNtCs17wwClJvcIB_15icu_collections16codepointinvlist9cpinvlistNtB2_22CodePointInversionList4size",
    "icu_collections"
)]
#[case::inherent_impl_of_a_generic(
    "_RNvMNtNtCs1oxcIFcSIMx_7zerovec10varzerovec5sliceINtB2_12VarZeroSliceINtNtNtB6_7zerovec5slice9ZeroSliceNtNtCs8zIXNTrXvzk_14icu_properties5props6ScriptEE20from_bytes_uncheckedB1G_",
    "zerovec"
)]
#[case::trait_impl_of_another_crates_trait(
    "_RNvXs0_Cs3pCpd0s7tvn_7boa_astNtNtNtB5_10expression10identifier10IdentifierNtB5_10ToJsString12to_js_string",
    "boa_ast"
)]
#[case::trait_impl_for_core(
    "_RNvXs0_Cs6X3irS8046f_13async_channelINtB5_6SenderuENtNtNtCskzPJi2J8k3N_4core3ops4drop4Drop4dropCs10fQDAm3XeQ_10boa_engine",
    "async_channel"
)]
#[case::closures_in_a_generic(
    "_RINCNCINvNtNtNtCs10fQDAm3XeQ_10boa_engine8builtins7atomics5futex10wait_asynclEs_00lEBd_",
    "boa_engine"
)]
#[case::trait_item_for_a_type("_RNvYNtCs1_3app4TypeNtCs2_4core5Trait6method", "core")]
#[case::vendor_suffix("_RNvCs2ekxOozOPXJ_3toy4main.llvm.12345", "toy")]
#[case::separated_identifier("_RNvCs2ekxOozOPXJ_3toy4_0abc", "toy")]
#[case::two_empty_identifiers("_RNCNCNvC3toy4main00", "toy")]
#[case::no_disambiguator("_RNvC3toy4main", "toy")]
fn the_defining_crate_is_read(#[case] symbol: &str, #[case] expected: &str) {
    assert_eq!(name(symbol), expected);
}

/// Two crates of one name are told apart by their disambiguators.
#[test]
fn the_disambiguator_is_kept() {
    let one = crate_of("_RNvCs2ekxOozOPXJ_3toy4main").unwrap();
    let other = crate_of("_RNvCsaEcqkpvqFbc_3toy4main").unwrap();
    assert_eq!(one.name, other.name);
    assert_ne!(one.disambiguator, other.disambiguator);
    assert_eq!(crate_of("_RNvC3toy4main").unwrap().disambiguator, 0);
}

/// The 72 symbols a real macOS build's profile counts that its coverage
/// map does not name (Task 22 step 4), by their crates.
#[test]
fn the_unmapped_symbols_of_a_macos_build_name_their_crates() {
    let path = format!(
        "{}/tests/fixtures/macos.unmapped.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut crates: BTreeMap<String, u32> = BTreeMap::new();
    for symbol in text.lines() {
        *crates.entry(name(symbol)).or_default() += 1;
    }
    let expected = [
        ("icu_collections", 2),
        ("libm", 2),
        ("objc2", 32),
        ("pxfm", 7),
        ("smallvec", 14),
        ("zerovec", 15),
    ];
    assert_eq!(
        crates,
        expected
            .map(|(n, c)| (n.to_owned(), c))
            .into_iter()
            .collect()
    );
}

/// What is not a v0 symbol, or not a whole one, is refused.
#[rstest]
#[case::legacy("_ZN3toy4main17h0123456789abcdefE")]
#[case::plain("main")]
#[case::empty("")]
#[case::another_version("_R0NvC3toy4main")]
#[case::truncated("_RNvC3toy4ma")]
#[case::no_path("_R")]
#[case::unknown_tag("_RZ3toy")]
#[case::forward_backref("_RNvB9_4main")]
#[case::self_backref("_RB_")]
#[case::trailing_bytes("_RNvC3toy4mainC3toyZ")]
#[case::a_length_after_a_zero_length("_RNvC03toy4main")]
#[case::overflowing_length("_RNvC99999999999999999999999toy4main")]
#[case::overflowing_disambiguator("_RNvCszzzzzzzzzzzzzzzzzzzzzz_3toy4main")]
#[case::punycode_crate("_RNvCu6xn_abc4main")]
#[case::not_an_identifier("_RNvC3t-y4main")]
#[case::non_ascii("_RNvC3t\u{e9}4main")]
fn a_symbol_of_another_form_is_refused(#[case] symbol: &str) {
    let error = crate_of(symbol).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax, "{error}");
}

/// A symbol nested past the reader's depth is refused, not followed.
#[test]
fn a_symbol_nested_too_deep_is_refused() {
    let symbol = format!("_RINvC3toy4mainS{}hE", "S".repeat(600));
    let error = crate_of(&symbol).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax, "{error}");
}

/// Back references that fan out are read within the budget, then refused.
#[test]
fn back_references_that_fan_out_are_refused() {
    // Each tuple refers twice to the one before it: 2^40 reads unbounded.
    let mut body = String::from("INvC3toy4main");
    let mut last = body.len();
    body.push_str("ThE");
    for _ in 0..40 {
        let at = body.len();
        body.push_str(&format!("T{}{}E", backref(last), backref(last)));
        last = at;
    }
    body.push('E');
    let symbol = format!("_R{body}");
    let error = crate_of(&symbol).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax, "{error}");
}

/// Each refusal's text, pinned once.
#[test]
fn symbol_error_messages() {
    let symbols = [
        "_ZN3toy4main17h0123456789abcdefE",
        "_R0NvC3toy4main",
        "_RNvC3toy4ma",
        "_RZ3toy",
        "_RNvB9_4main",
        "_RNvC3toy4mainC3toyZ",
        "_RNvCu6xn_abc4main",
        "_RNvC3t-y4main",
    ];
    let lines: Vec<String> = symbols
        .iter()
        .map(|s| crate_of(s).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

/// A path to encode, with the crate that defines it.
#[derive(Debug, Clone)]
enum Path {
    /// A crate root: its name and disambiguator.
    Crate(String, u64),
    /// A nested path: its namespace, parent and name.
    Nested(char, Box<Path>, String),
    /// A path with generic arguments.
    Generic(Box<Path>, Vec<Type>),
    /// An inherent impl: its path and self type.
    Inherent(Box<Path>, Type),
    /// A trait impl: its path, self type and trait.
    TraitImpl(Box<Path>, Type, Box<Path>),
    /// A trait's item for a type.
    Qualified(Type, Box<Path>),
}

/// A type to encode.
#[derive(Debug, Clone)]
enum Type {
    /// A basic type, by its letter.
    Basic(char),
    /// A named type.
    Named(Box<Path>),
    /// A slice.
    Slice(Box<Type>),
    /// A tuple.
    Tuple(Vec<Type>),
    /// A shared reference, with an erased lifetime or none.
    Ref(Box<Type>, bool),
    /// An array of a length.
    Array(Box<Type>, u16),
    /// A function pointer: its arguments and return.
    Fn(Vec<Type>, Box<Type>),
    /// A trait object of one trait.
    Dyn(Box<Path>),
}

/// The base-62 number `value` (`_` for 0).
fn base62(value: u64) -> String {
    if value == 0 {
        return "_".to_owned();
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut left = value - 1;
    let mut text = Vec::new();
    loop {
        text.push(digits[(left % 62) as usize]);
        left /= 62;
        if left == 0 {
            break;
        }
    }
    text.reverse();
    format!("{}_", String::from_utf8(text).unwrap())
}

/// A back reference to the position `at` after `_R`.
fn backref(at: usize) -> String {
    format!("B{}", base62(at as u64))
}

/// `name` as an identifier, with the separator a leading digit or `_`
/// needs.
fn identifier(name: &str) -> String {
    let separator = match name.starts_with(|c: char| c.is_ascii_digit() || c == '_') {
        true => "_",
        false => "",
    };
    format!("{}{separator}{name}", name.len())
}

impl Path {
    /// Its v0 encoding.
    fn encode(&self) -> String {
        match self {
            Path::Crate(name, 0) => format!("C{}", identifier(name)),
            Path::Crate(name, d) => format!("Cs{}{}", base62(*d - 1), identifier(name)),
            Path::Nested(ns, parent, name) => {
                format!("N{ns}{}{}", parent.encode(), identifier(name))
            }
            Path::Generic(path, args) => {
                let args: String = args.iter().map(Type::encode).collect();
                format!("I{}{args}E", path.encode())
            }
            Path::Inherent(path, ty) => format!("M{}{}", path.encode(), ty.encode()),
            Path::TraitImpl(path, ty, tr) => {
                format!("Xs0_{}{}{}", path.encode(), ty.encode(), tr.encode())
            }
            Path::Qualified(ty, tr) => format!("Y{}{}", ty.encode(), tr.encode()),
        }
    }

    /// The crate that defines it.
    fn defining(&self) -> (&str, u64) {
        match self {
            Path::Crate(name, d) => (name, *d),
            Path::Nested(_, path, _) | Path::Generic(path, _) | Path::Inherent(path, _) => {
                path.defining()
            }
            Path::TraitImpl(path, ..) => path.defining(),
            Path::Qualified(_, tr) => tr.defining(),
        }
    }
}

impl Type {
    /// Its v0 encoding.
    fn encode(&self) -> String {
        match self {
            Type::Basic(letter) => letter.to_string(),
            Type::Named(path) => path.encode(),
            Type::Slice(ty) => format!("S{}", ty.encode()),
            Type::Tuple(tys) => format!("T{}E", tys.iter().map(Type::encode).collect::<String>()),
            Type::Ref(ty, false) => format!("R{}", ty.encode()),
            Type::Ref(ty, true) => format!("RL_{}", ty.encode()),
            Type::Array(ty, len) => format!("A{}j{len:x}_", ty.encode()),
            Type::Fn(args, ret) => format!(
                "FU{}E{}",
                args.iter().map(Type::encode).collect::<String>(),
                ret.encode()
            ),
            Type::Dyn(tr) => format!("DG_{}EL_", tr.encode()),
        }
    }
}

/// Crate and item names.
fn names() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,8}"
}

/// Paths of up to a few levels, types inside them included.
fn paths() -> impl Strategy<Value = Path> {
    let root = (
        names(),
        prop_oneof![Just(0u64), any::<u64>().prop_map(|d| d.max(1))],
    )
        .prop_map(|(name, d)| Path::Crate(name, d));
    root.prop_recursive(4, 24, 3, |inner| {
        let ty = types(inner.clone());
        prop_oneof![
            (
                prop::sample::select(vec!['v', 't', 'C', 'S']),
                inner.clone(),
                "[a-z_0-9][a-z0-9_]{0,6}"
            )
                .prop_map(|(ns, p, n)| Path::Nested(ns, Box::new(p), n)),
            (inner.clone(), prop::collection::vec(ty.clone(), 0..3))
                .prop_map(|(p, args)| Path::Generic(Box::new(p), args)),
            (inner.clone(), ty.clone()).prop_map(|(p, t)| Path::Inherent(Box::new(p), t)),
            (inner.clone(), ty.clone(), inner.clone()).prop_map(|(p, t, tr)| Path::TraitImpl(
                Box::new(p),
                t,
                Box::new(tr)
            )),
            (ty, inner).prop_map(|(t, tr)| Path::Qualified(t, Box::new(tr))),
        ]
    })
}

/// Types over `paths`.
fn types(paths: BoxedStrategy<Path>) -> BoxedStrategy<Type> {
    let basic = prop::sample::select("abcdefhijlmnopstuvxyz".chars().collect::<Vec<_>>());
    let leaf = prop_oneof![
        basic.prop_map(Type::Basic),
        paths.clone().prop_map(|p| Type::Named(Box::new(p))),
    ];
    leaf.prop_recursive(2, 8, 3, move |inner| {
        prop_oneof![
            inner.clone().prop_map(|t| Type::Slice(Box::new(t))),
            prop::collection::vec(inner.clone(), 0..3).prop_map(Type::Tuple),
            (inner.clone(), any::<bool>()).prop_map(|(t, l)| Type::Ref(Box::new(t), l)),
            (inner.clone(), any::<u16>()).prop_map(|(t, n)| Type::Array(Box::new(t), n)),
            (prop::collection::vec(inner.clone(), 0..2), inner.clone())
                .prop_map(|(args, ret)| Type::Fn(args, Box::new(ret))),
            paths.clone().prop_map(|p| Type::Dyn(Box::new(p))),
        ]
    })
    .boxed()
}

proptest! {
    #[test]
    fn a_never_panicking_symbol_reader(text in any::<String>()) {
        let _ = crate_of(&text);
    }

    #[test]
    fn a_never_panicking_symbol_reader_near_the_form(
        body in "[A-Za-z0-9_]{0,48}",
    ) {
        let _ = crate_of(&format!("_R{body}"));
    }

    /// An encoded path reads back the crate that defines it, whatever
    /// instantiating crate or vendor suffix follows.
    #[test]
    fn an_encoded_path_names_its_defining_crate(
        path in paths(),
        after in prop_oneof![Just(String::new()), Just("B_".to_owned()), Just("C3dep".to_owned())],
        suffix in prop_oneof![Just(String::new()), Just(".llvm.42".to_owned())],
    ) {
        let symbol = format!("_R{}{after}{suffix}", path.encode());
        let read = crate_of(&symbol).unwrap();
        let (name, disambiguator) = path.defining();
        prop_assert_eq!((read.name.as_str(), read.disambiguator), (name, disambiguator), "{}", symbol);
    }
}

#[rstest::rstest]
#[case::instantiated_elsewhere(
    "__RNvNtNtNtCsiThrkg7suPy_3std3sys3pal4unix17decode_error_kindCseWZyRYy7ZFO_14nakkash_raster",
    "__RNvNtNtNtCsiThrkg7suPy_3std3sys3pal4unix17decode_error_kind"
)]
#[case::without_an_instantiating_crate(
    "_RNvNtCs5cRQ9zZ0GG6_14nakkash_engine9admission4note",
    "_RNvNtCs5cRQ9zZ0GG6_14nakkash_engine9admission4note"
)]
#[case::a_vendor_suffix_stays("_RNvCs1_1x1fCs2_1y.llvm.123", "_RNvCs1_1x1f.llvm.123")]
fn a_symbol_is_named_without_the_crate_that_instantiated_it(
    #[case] symbol: &str,
    #[case] expected: &str,
) {
    assert_eq!(without_instantiating(symbol).unwrap(), expected);
}

#[test]
fn two_crates_instantiating_one_generic_name_it_alike() {
    let one = "_RINvCs1_1x3getmECs2_1a";
    let two = "_RINvCs1_1x3getmECs3_1b";
    assert_ne!(one, two);
    assert_eq!(
        without_instantiating(one).unwrap(),
        without_instantiating(two).unwrap()
    );
    assert!(without_instantiating("not a symbol").is_err());
}
