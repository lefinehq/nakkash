//! Unit tests for `src/rewrite.rs`.

use pretty_assertions::assert_eq;

use super::*;

fn modern(source: &str) -> String {
    rewrite(source, Dialect::Modern)
        .unwrap()
        .source
        .replace(['\n', ' '], "")
}

#[test]
fn arithmetic_becomes_helper_calls() {
    assert_eq!(modern("value + [10, 0]"), "$add(value,[10,0]);");
    assert_eq!(
        modern("a - b * c / d % e"),
        "$sub(a,$mod($div($mul(b,c),d),e));"
    );
    assert_eq!(modern("-x"), "$neg(x);");
    assert_eq!(modern("2 ** 3"), "2**3;");
}

#[test]
fn compound_assignments_too() {
    assert_eq!(modern("x += [1, 2]"), "x=$add(x,[1,2]);");
    assert_eq!(modern("o.p *= 2"), "o.p=$mul(o.p,2);");
}

#[test]
fn comparisons_and_logic_stay() {
    let out = rewrite("if (a == 1 && b < 2) c; else d", Dialect::Modern)
        .unwrap()
        .source;
    assert!(!out.contains('$'), "{out}");
}

#[test]
fn legacy_else_on_one_line_is_repaired() {
    let source = "x = effect(\"S\")(1);\nif (x == 1) 100 else 0";
    let out = rewrite(source, Dialect::Legacy).unwrap();
    assert_eq!(out.repairs, ["a semicolon before `else` on line 2"]);
    assert!(rewrite(source, Dialect::Modern).is_err());
}

#[test]
fn legacy_this_call_is_this_layer() {
    let out = rewrite("this(\"ADBE Transform Group\")", Dialect::Legacy).unwrap();
    assert!(
        out.source.contains("thisLayer(\"ADBE Transform Group\")"),
        "{}",
        out.source
    );
}

#[test]
fn a_source_that_does_not_parse_is_a_syntax_error() {
    let error = rewrite("value +", Dialect::Legacy).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax);
}

#[rstest::rstest]
#[case::newline(r#"var s = "a\n"; s"#, "a\n")]
#[case::carriage_return(r#"var s = "a\r\nb"; s"#, "a\r\nb")]
#[case::double_quote(r#"var s = 'say "hi"'; s"#, "say \"hi\"")]
#[case::backslash(r#"var s = "a\\b"; s"#, "a\\b")]
#[case::line_separator("var s = \"a\\u2028b\"; s", "a\u{2028}b")]
#[case::single_quote(r#"var s = 'it\'s'; s"#, "it's")]
fn strings_keep_their_values_through_the_rewrite(#[case] source: &str, #[case] value: &str) {
    let out = rewrite(source, Dialect::Modern).unwrap();
    assert_eq!(string_value(&out.source), value, "{}", out.source);
}

#[rstest::rstest]
#[case::backquote(r"var s = `a\`b`; s", "a`b")]
#[case::dollar_brace(r"var s = `a\${b}`; s", "a${b}")]
#[case::backslash(r"var s = `a\\b`; s", "a\\b")]
#[case::with_a_value("var b = 2; var s = `a${b + 1}`; s", "a3")]
fn templates_keep_their_text_through_the_rewrite(#[case] source: &str, #[case] value: &str) {
    let out = rewrite(source, Dialect::Modern).unwrap();
    assert_eq!(string_value(&out.source), value, "{}", out.source);
}

#[test]
fn a_line_ending_in_a_string_no_longer_cuts_the_rewritten_source() {
    // A text generator that ends each row with "\n", and a comment that
    // holds a quote, on lines ending in a carriage return.
    let source =
        "var out = \"\";\r// j'yi\rfor (var i = 0; i < 2; i++) { out += \"ab\" + \"\\n\"; }\rout;";
    let out = rewrite(source, Dialect::Legacy).unwrap();
    assert_eq!(string_value(&out.source), "ab\nab\n", "{}", out.source);
}

/// The string a rewritten source gives when run, with plain arithmetic
/// standing in for the library's helpers.
fn string_value(source: &str) -> String {
    let helpers = "function $add(a, b) { return a + b; }\n";
    let mut context = boa_engine::Context::default();
    let value = context
        .eval(boa_engine::Source::from_bytes(&format!(
            "{helpers}{source}"
        )))
        .unwrap_or_else(|e| panic!("{e}: {source}"));
    value
        .as_string()
        .expect("a string value")
        .to_std_string_escaped()
}
