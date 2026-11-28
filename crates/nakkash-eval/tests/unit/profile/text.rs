//! Unit tests for `src/profile/text.rs`: the toy's text profiles of both
//! platforms read, records of another form are refused at their line, and
//! no text makes the parser panic.

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use nakkash_format::Kind;

/// The toy's text profile from `platform` (`macos` or `linux`).
pub(crate) fn fixture(platform: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/profile/{platform}.proftext",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

#[rstest]
#[case::macos(
    "macos",
    "_RNvNtCs2ekxOozOPXJ_3toy5local17file_local_helper",
    1_936_558_180_627_149_882
)]
#[case::linux(
    "linux",
    "_RNvNtCsaEcqkpvqFbc_3toy5local17file_local_helper",
    17_869_902_084_094_234_786
)]
fn the_text_profile_parses_the_fixture(
    #[case] platform: &str,
    #[case] helper: &str,
    #[case] hash: u64,
) {
    let counted = parse(&fixture(platform)).unwrap();
    assert_eq!(counted.len(), 6);
    let found = counted.iter().find(|c| c.name == helper).unwrap();
    assert_eq!(
        (found.hash, found.counters.as_slice()),
        (hash, [1001, 264].as_slice())
    );
    let never: Vec<&str> = counted
        .iter()
        .filter(|c| !c.ran())
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(never.len(), 1);
    assert!(never[0].ends_with("12never_called"), "{never:?}");
    assert_eq!(parse("").unwrap(), []);
}

/// One record of the form `merge --text` writes.
const ONE: &str = "_RNvC1a1f\n# Func Hash:\n7\n# Num Counters:\n2\n# Counter Values:\n1\n0\n\n";

/// Records of another form are refused, with the line and what was
/// expected there.
#[rstest]
#[case::no_blank_line(ONE.trim_end_matches('\n').to_owned() + "\n", 9, "a blank line after each function's counters")]
#[case::fewer_counters(ONE.replace("\n1\n0\n", "\n1\n"), 8, "`# Counter Values:` and as many decimal counters as counted, one a line")]
#[case::count_past_the_text(ONE.replace("Counters:\n2", "Counters:\n99"), 4, "`# Num Counters:` and a decimal count on the next line")]
#[case::header(format!(":ir\n{ONE}"), 2, "`# Func Hash:` and a decimal hash on the next line")]
#[case::bitmap(ONE.replace("# Counter Values:", "# Num Bitmap Bytes:\n0\n# Counter Values:"), 6, "`# Counter Values:` and as many decimal counters as counted, one a line")]
#[case::comment_name(format!("# IR level Instrumentation Flag\n{ONE}"), 1, "a function's symbol on a line of its own")]
#[case::hash_not_a_number(ONE.replace("\n7\n", "\nseven\n"), 3, "`# Func Hash:` and a decimal hash on the next line")]
#[case::hash_past_64_bits(ONE.replace("\n7\n", "\n18446744073709551616\n"), 3, "`# Func Hash:` and a decimal hash on the next line")]
fn a_record_of_another_form_is_refused(
    #[case] text: String,
    #[case] line: usize,
    #[case] expected: &str,
) {
    let error = parse(&text).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax, "{error}");
    assert_eq!(error.path, None);
    assert_eq!(
        error.message,
        format!("the text profile does not read at line {line}")
    );
    assert_eq!(error.expected.as_deref(), Some(expected));
}

/// Each error text a text profile is refused with, pinned once.
#[test]
fn text_error_messages() {
    let texts = [
        format!("# IR\n{ONE}"),
        format!(":ir\n{ONE}"),
        ONE.replace("Counters:\n2", "Counters:\n99"),
        ONE.replace(
            "# Counter Values:",
            "# Num Bitmap Bytes:\n0\n# Counter Values:",
        ),
        ONE.replace("\n1\n0\n", "\n1\n"),
    ];
    let lines: Vec<String> = texts
        .iter()
        .map(|t| parse(t).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

/// A record as `merge --text` writes it.
fn written(name: &str, hash: u64, counters: &[u64]) -> String {
    let values: String = counters.iter().map(|c| format!("{c}\n")).collect();
    format!(
        "{name}\n# Func Hash:\n{hash}\n# Num Counters:\n{}\n# Counter Values:\n{values}\n",
        counters.len()
    )
}

proptest! {
    #[test]
    fn a_never_panicking_text_parser(text in any::<String>()) {
        let _ = parse(&text);
    }

    #[test]
    fn a_never_panicking_text_parser_near_the_form(
        records in prop::collection::vec(("_R[A-Za-z0-9_]{1,12}", any::<u64>(), prop::collection::vec(any::<u64>(), 0..6)), 0..6),
        cut in any::<prop::sample::Index>(),
    ) {
        let text: String = records.iter().map(|(n, h, c)| written(n, *h, c)).collect();
        let read = parse(&text).unwrap();
        let expected: Vec<Counted> = records.into_iter().map(|(name, hash, counters)| Counted { name, hash, counters }).collect();
        prop_assert_eq!(read, expected);
        let cut = cut.index(text.len() + 1);
        let _ = parse(text.get(..cut).unwrap_or(""));
    }
}
