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
    eval_js(source)
        .as_string()
        .expect("a string value")
        .to_std_string_escaped()
}

fn eval_js(source: &str) -> boa_engine::JsValue {
    let helpers = "function $add(a, b) { return a + b; }\n\
                   function $sub(a, b) { return a - b; }\n\
                   function $mul(a, b) { return a * b; }\n\
                   function $div(a, b) { return a / b; }\n\
                   function $mod(a, b) { return a % b; }\n\
                   function $neg(a) { return -a; }\n";
    let mut context = boa_engine::Context::default();
    context
        .eval(boa_engine::Source::from_bytes(&format!(
            "{helpers}{source}"
        )))
        .unwrap_or_else(|e| panic!("{e}: {source}"))
}

#[test]
fn empty_and_comment_only_scripts_are_marked_empty() {
    for source in [
        "",
        "   \r\n\t ",
        "//mainRule:MC,duplicate:false",
        "/* a */\n// b",
    ] {
        let out = rewrite(source, Dialect::Legacy).unwrap();
        assert!(out.empty, "{source:?}");
        assert!(
            rewrite(source, Dialect::Modern).unwrap().empty,
            "{source:?}"
        );
    }
    assert!(!rewrite("undefined", Dialect::Legacy).unwrap().empty);
    assert!(!rewrite("1;", Dialect::Modern).unwrap().empty);
}

#[test]
fn legacy_completion_values_survive_unentered_control_flow() {
    let cases = [
        (
            "var option = 0; if (option == 0) { 100 } if (option == 1) { -100 }",
            Some(100.0),
        ),
        (
            "var list = 2; var rgb; if (list == 1) { rgb = 10 } if (list == 2 || list == 3) { rgb = 20 } if (list == 7) { 30 }",
            Some(20.0),
        ),
        ("10; for (var i = 0; i < 0; i++) { 20 }", Some(10.0)),
        ("10; while (false) { 20 }", Some(10.0)),
        ("10; switch (9) { case 1: 20; break; }", Some(10.0)),
        ("10; var x = 20;", Some(10.0)),
        (
            "5; try { 10; throw new Error('x'); } catch (e) {}",
            Some(5.0),
        ),
        (
            "5; try { 10; throw new Error('x'); } catch (e) { 99 }",
            Some(99.0),
        ),
        ("try { 10 } finally { 20 }", Some(10.0)),
        (
            "var $last = 7; if (true) { (1, 2 + $last) } if (false) { 0 }",
            Some(9.0),
        ),
        (
            "function f() { if (true) { return 42; } } 10; if (false) { f() }",
            Some(10.0),
        ),
        ("if (false) { 10 }", None),
    ];
    for (source, expected) in cases {
        let out = rewrite(source, Dialect::Legacy).unwrap();
        let val = eval_js(&out.source);
        match expected {
            Some(want) => assert_eq!(val.as_number(), Some(want), "{source} ->\n{}", out.source),
            None => assert!(val.is_undefined(), "{source} ->\n{}", out.source),
        }
    }
    // Modern dialect keeps standard ECMAScript completion rules.
    let modern_out = rewrite(
        "var x = 0; if (x == 0) { 100 } if (x == 1) { -100 }",
        Dialect::Modern,
    )
    .unwrap();
    let modern_val = eval_js(&modern_out.source);
    assert!(
        modern_val.is_undefined(),
        "got {modern_val:?} from:\n{}",
        modern_out.source
    );
}
