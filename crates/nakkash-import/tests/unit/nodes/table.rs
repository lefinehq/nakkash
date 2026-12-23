//! Unit tests for `src/nodes/table.rs`: every form the text takes, what is
//! refused, and that no text at all makes the reader panic.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::nodes::tests::COMPOSITION;

/// The one value of `{ <text> }`.
fn value(text: &str) -> Datum {
    let table = parse(format!("{{ {text} }}").as_bytes()).expect("a table");
    assert_eq!(table.entries.len(), 1, "{text}");
    table.entries[0].1.clone()
}

#[rstest]
#[case::whole("12", 12.0)]
#[case::negative("-0.5", -0.5)]
#[case::exponent("9.76666666666672e-05", 9.766_666_666_666_72e-5)]
#[case::signed_exponent("1E+3", 1000.0)]
#[case::no_leading_digit(".25", 0.25)]
#[case::hexadecimal("0x1F", 31.0)]
fn numbers(#[case] text: &str, #[case] expected: f64) {
    assert_eq!(value(text), Datum::Number(expected));
}

#[rstest]
#[case::double(r#""a \"b\"""#, "a \"b\"")]
#[case::single("'it is'", "it is")]
#[case::escapes(r#""one\ntwo\tC:\\x\065""#, "one\ntwo\tC:\\xA")]
#[case::bytes_of_a_character(r#""\195\182""#, "ö")]
#[case::long("[[\nif a then]] ", "if a then")]
#[case::long_with_a_bracket_in_it("[==[ a ]] b ]=] c]==]", " a ]] b ]=] c")]
fn strings(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(value(text), Datum::Text(expected.into()));
}

#[test]
fn words_and_names() {
    assert_eq!(value("true"), Datum::Bool(true));
    assert_eq!(value("false"), Datum::Bool(false));
    assert_eq!(value("nil"), Datum::Nil);
    assert_eq!(value("inf"), Datum::Name("inf".into()));
    assert_eq!(value("-inf"), Datum::Name("-inf".into()));
}

#[test]
fn tables_keep_their_names_keys_and_order() {
    let table = parse(
        b"-- a comment\nreturn { Tools = ordered() { --[[ another ]] A = Fuse.X { 1; 2 }, \
          [\"Translate.X\"] = 3, [-1.5] = 4 } }\0\n",
    )
    .expect("a table");
    let tools = table.table("Tools").expect("its tools");
    assert_eq!(tools.name.as_deref(), Some("ordered"));
    let keys: Vec<&Key> = tools.entries.iter().map(|(key, _)| key).collect();
    assert_eq!(
        keys,
        [
            &Key::Name("A".into()),
            &Key::Name("Translate.X".into()),
            &Key::Number(-1.5)
        ]
    );
    let tool = tools.table("A").expect("the tool");
    assert_eq!(tool.name.as_deref(), Some("Fuse.X"));
    assert_eq!(tool.numbers(), [1.0, 2.0]);
}

#[test]
fn the_last_of_a_name_given_twice_counts() {
    let table = parse(b"{ A = 1, A = 2 }").expect("a table");
    assert_eq!(table.number("A"), Some(2.0));
}

#[rstest]
#[case::nothing("", "the text ends inside a table")]
#[case::cut_short("{ A = 1,", "the text ends inside a table")]
#[case::a_string_cut_short("{ \"abc", "a string that does not end")]
#[case::a_long_string_cut_short("{ [[abc ] }", "a long string that does not end")]
#[case::a_number("12", "a value that is no table where a table of values goes on")]
#[case::a_call("{ A = os.execute(\"ls\") }", "a call where a table of values goes on")]
#[case::a_sum(
    "{ 1 + 2 }",
    "two values without a comma between them where a table of values goes on"
)]
#[case::a_function(
    "{ A = function() return 1 end }",
    "two values without a comma between them where a table of values goes on"
)]
#[case::a_statement("{} x = 1", "text after the table where a table of values goes on")]
#[case::a_key_alone("{ [1] }", "a key without its value where a table of values goes on")]
#[case::no_number("{ 1.2.3 }", "a number that is none where a table of values goes on")]
fn what_is_no_table_of_literals_is_refused(#[case] text: &str, #[case] expected: &str) {
    let error = parse(text.as_bytes()).expect_err("refused");
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(error.message, expected);
}

#[test]
fn an_error_names_its_line() {
    let error = parse(b"{\n  A = 1,\n  B = %\n}").expect_err("refused");
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some("line 3")
    );
}

#[test]
fn tables_nest_as_deep_as_the_bound_and_no_deeper() {
    let nested = |depth: usize| format!("{}{}", "{".repeat(depth), "}".repeat(depth));
    assert!(parse(nested(MAX_DEPTH).as_bytes()).is_ok());
    let error = parse(nested(MAX_DEPTH + 1).as_bytes()).expect_err("too deep");
    assert_eq!(error.message, "tables nest more than 128 deep");
    let error = parse("{".repeat(1_000_000).as_bytes()).expect_err("far too deep");
    assert_eq!(error.message, "tables nest more than 128 deep");
}

#[test]
fn the_values_of_a_file_are_counted() {
    let mut reader = Reader {
        file: b"{1,2,3}",
        at: 0,
        left: 3,
    };
    let error = reader.value(0).expect_err("one too many");
    assert_eq!(error.message, format!("more than {MAX_VALUES} values"));
}

#[test]
fn first_words_pass_a_mark_and_comments() {
    let words = first_words(b"\xEF\xBB\xBF -- x\n Composition { Tools", 2);
    assert_eq!(words, ["Composition", "{"]);
    assert_eq!(first_words(b"--[[ never ends", 3), Vec::<String>::new());
}

proptest! {
    #[test]
    fn no_text_panics(text in any::<String>()) {
        let _ = parse(text.as_bytes());
        let _ = crate::nodes::read(text.as_bytes());
    }

    #[test]
    fn no_bytes_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = crate::nodes::read(&bytes);
        let _ = first_words(&bytes, 4);
    }

    /// Text made of the pieces the syntax has gets further in than noise.
    #[test]
    fn no_row_of_tokens_panics(
        tokens in proptest::collection::vec(
            prop::sample::select(vec![
                "{", "}", "[", "]", "=", ",", ";", "(", ")", "\"", "'", "\\", "[[", "]]", "[=[",
                "--", "\n", " ", "-", "+", ".", "1", "0x", "1e", "nil", "true", "inf", "Tools",
                "Composition", "ordered()", "Merge", "Inputs", "Input", "Value", "KeyFrames",
                "BezierSpline", "[0]", "FuID", "Polyline", "Points", "é", "\0",
            ]),
            0..120,
        )
    ) {
        let _ = crate::nodes::read(tokens.concat().as_bytes());
    }

    /// A real composition with a part cut out and another put in reads or
    /// is refused, and what reads prints and counts.
    #[test]
    fn no_damage_to_a_composition_panics(
        from in 0..COMPOSITION.len(),
        cut in 0_usize..80,
        put in proptest::collection::vec(any::<u8>(), 0..8),
    ) {
        let mut file = COMPOSITION.as_bytes().to_vec();
        let end = (from + cut).min(file.len());
        file.splice(from..end, put);
        if let Ok(composition) = crate::nodes::read(&file) {
            let _ = composition.to_string();
            let _ = composition.report();
        }
    }
}
