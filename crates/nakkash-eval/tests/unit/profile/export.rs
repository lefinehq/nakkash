//! Unit tests for `src/profile/export.rs`: the toy's exports of both
//! platforms read, and an export of another version or form is refused.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// The toy's export from `platform` (`macos` or `linux`), as text.
pub(crate) fn fixture(platform: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/profile/{platform}.export.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

#[rstest]
#[case::macos("macos", "/build/toy/src/")]
#[case::linux("linux", "/srv/checkout/toy/src/")]
fn the_export_reads_each_function(#[case] platform: &str, #[case] folder: &str) {
    let export = read(fixture(platform).as_bytes()).unwrap();
    assert_eq!(export.files, 2);
    assert_eq!(export.functions.len(), 6);
    let helper = export
        .functions
        .iter()
        .find(|f| f.name.ends_with("17file_local_helper"))
        .unwrap();
    assert_eq!(helper.file, format!("{folder}local.rs"));
    assert_eq!(
        (helper.first_line, helper.last_line, helper.count),
        (3, 5, 1001)
    );
    let never = export
        .functions
        .iter()
        .find(|f| f.name.ends_with("12never_called"))
        .unwrap();
    assert_eq!((never.first_line, never.count), (4, 0));
}

#[test]
fn an_export_of_another_version_is_refused() {
    let text = fixture("macos").replace("\"version\":\"3.0.1\"", "\"version\":\"2.0.1\"");
    let error = read(text.as_bytes()).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path, None);
    assert_eq!(error.message, "a coverage export of version 2.0.1");
    assert_eq!(error.expected.as_deref(), Some(EXPECTED));
}

/// Keys the pinned version does not have, a record the stable compiler
/// never writes, or a value of another form are refused.
#[rstest]
#[case::top_level_key("\"type\":", "\"schema\":1,\"type\":")]
#[case::function_key("\"count\":1001,", "\"count\":1001,\"hash\":7,")]
#[case::summary_key("\"percent\":100}", "\"percent\":100,\"skipped\":0}")]
#[case::mcdc_record("\"mcdc_records\":[]", "\"mcdc_records\":[[1,1,1,1,0,0,0,0,0,[]]]")]
#[case::short_region("[3,1,3,36,1001,0,0,0]", "[3,1,3,36,1001,0,0]")]
#[case::long_segment("[3,1,1001,true,true,false]", "[3,1,1001,true,true,false,0]")]
#[case::other_type("llvm.coverage.json.export", "llvm.coverage.json.other")]
fn an_export_of_another_form_is_refused(#[case] from: &str, #[case] to: &str) {
    let text = fixture("macos");
    assert!(text.contains(from), "{from}");
    let error = read(text.replacen(from, to, 1).as_bytes()).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.expected.as_deref(), Some(EXPECTED));
}

/// Each error text an export is refused with, pinned once.
#[test]
fn export_error_messages() {
    let text = fixture("macos");
    let variants = [
        text.replace("\"version\":\"3.0.1\"", "\"version\":\"2.0.1\""),
        text.replacen("\"count\":1001,", "\"count\":1001,\"hash\":7,", 1),
        text.replacen("\"mcdc_records\":[]", "\"mcdc_records\":[[1]]", 1),
        text.replacen("[3,1,3,36,1001,0,0,0]", "[3,1,3,36,1001,0,0]", 1),
        "{\"data\":[{\"files\":[],\"functions\":[{\"branches\":[],\"count\":0,\"filenames\":[],\"mcdc_records\":[],\"name\":\"f\",\"regions\":[]}],\"totals\":{}}]}".to_owned(),
    ];
    let lines: Vec<String> = variants
        .iter()
        .map(|t| read(t.as_bytes()).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

proptest! {
    #[test]
    fn a_never_panicking_export_reader(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let _ = read(bytes.as_slice());
    }

    #[test]
    fn a_never_panicking_export_reader_on_cut_exports(cut in any::<prop::sample::Index>()) {
        let text = fixture("macos");
        let cut = cut.index(text.len() + 1);
        prop_assert!(read(&text.as_bytes()[..cut]).is_err() || cut == text.len());
    }
}
