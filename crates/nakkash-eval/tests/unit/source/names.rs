//! Unit tests for `src/source/names.rs`: the digest ignores doc attributes
//! and positions, names are identifiers without keywords, format strings
//! name their placeholders, and no token text makes the walk panic.

use proptest::prelude::*;
use quote::ToTokens;
use rstest::rstest;

use super::*;

/// `text` lexed.
fn lexed(text: &str) -> TokenStream {
    text.parse().unwrap()
}

#[rstest]
#[case::outer_doc("/// One.\nfn f() {}", "/// Two.\nfn f() {}")]
#[case::inner_doc("//! One.\nfn f() {}", "fn f() {}")]
#[case::doc_attribute("#[doc = \"one\"] fn f() {}", "fn f() {}")]
#[case::doc_in_a_body("fn f() { /** One. */ fn g() {} }", "fn f() { fn g() {} }")]
#[case::layout("fn f() { 1 }", "fn f()\n{\n    1\n}")]
fn equal_tokens_have_equal_digests(#[case] one: &str, #[case] other: &str) {
    assert_eq!(walk(lexed(one)).digest, walk(lexed(other)).digest);
}

#[rstest]
#[case::literal("fn f() { 1 }", "fn f() { 2 }")]
#[case::spacing("a = -1", "a =- 1")]
#[case::delimiter("f(a)", "f[a]")]
#[case::attribute("#[inline] fn f() {}", "fn f() {}")]
fn other_tokens_have_other_digests(#[case] one: &str, #[case] other: &str) {
    assert_ne!(walk(lexed(one)).digest, walk(lexed(other)).digest);
}

#[test]
fn names_are_identifiers_without_keywords() {
    let names = named(lexed(
        "pub fn r#type(self, x: Self) -> u32 { let y = x; y }",
    ));
    let names: Vec<&str> = names.iter().map(Ident::as_str).collect();
    assert_eq!(names, ["type", "u32", "x", "y"]);
}

#[rstest]
#[case::inline("{width}", &["width"])]
#[case::format_spec("{0:>width$.prec$}", &["width", "prec"])]
#[case::escaped("{{not}} {x:?}", &["x"])]
#[case::unclosed("{open", &[])]
fn placeholders_name_their_words(#[case] text: &str, #[case] words: &[&str]) {
    assert_eq!(placeholder_words(text), words);
}

#[test]
fn only_a_macros_strings_are_read_for_names() {
    let names = named(lexed(r#"let a = "{outside}"; format!("{inside}");"#));
    assert!(names.contains(&Ident::new("inside")));
    assert!(!names.contains(&Ident::new("outside")));
}

#[test]
fn spelling_is_one_per_token_sequence() {
    // Lexed tokens keep their spacing: a mark joined to the next is spelled
    // without a space.
    assert_eq!(
        spell(lexed("impl<'a, T:Clone> X<T>  for &'a  Y")),
        "impl <'a , T : Clone > X < T > for &'a Y"
    );
    // Parsed and printed again, as impl headers are, layout is gone.
    let header = |text: &str| {
        spell(
            syn::parse_str::<syn::Type>(text)
                .unwrap()
                .into_token_stream(),
        )
    };
    assert_eq!(header("X<&'a  T>"), header("X < & 'a T >"));
}

#[test]
fn an_include_call_names_its_file_and_lines() {
    let walked = walk(lexed(
        "const A: &str =\n    include_str!(\n\"a.txt\"\n);\nvec![include!(concat!(\"b\"))]",
    ));
    assert_eq!(
        walked.calls,
        [
            Call {
                kind: IncludeKind::Str,
                file: Some("a.txt".to_owned()),
                lines: (2, 4),
            },
            Call {
                kind: IncludeKind::Rust,
                file: None,
                lines: (5, 5),
            },
        ]
    );
}

proptest! {
    #[test]
    fn a_never_panicking_walk(text in r#"[a-z_#!\[\](){}<>:;,'"=\\ \n{}0-9r]{0,64}"#) {
        if let Ok(tokens) = text.parse::<TokenStream>() {
            let _ = walk(tokens.clone());
            let _ = spell(tokens);
        }
    }

    #[test]
    fn a_never_panicking_placeholder_reader(text in proptest::prelude::any::<String>()) {
        let _ = placeholder_words(&text);
    }
}
