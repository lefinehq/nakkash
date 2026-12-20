//! Unit tests for `src/coverage.rs`: a binary built without coverage
//! counters refuses to split them, and writes nothing; the file names a
//! split hands the runtime hold no pattern, and an empty start-up file is
//! the runtime's default.

use std::ffi::OsStr;

use rstest::rstest;

use super::*;

#[cfg(not(nakkash_coverage))]
#[test]
fn without_counters_a_phase_dump_is_refused() {
    const { assert!(!COUNTED) };
    let path = Path::new("phases-never-written/prepare.profraw");
    let error = dump_phase(path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path, None);
    assert_eq!(
        error.expected.as_deref(),
        Some("a binary built with coverage counters")
    );
    assert!(!path.exists() && !Path::new("phases-never-written").exists());
    assert_eq!(require_counters().unwrap_err(), error);
    insta::assert_snapshot!(error.to_string());
}

#[test]
fn the_phase_files_are_plain_names() {
    let (phase, rest) = phase_files(
        Path::new("phases/prepare.profraw"),
        Some(OsStr::new("phases/draw.profraw")),
    )
    .unwrap();
    assert_eq!(phase.as_bytes(), b"phases/prepare.profraw");
    assert_eq!(rest.unwrap().as_bytes(), b"phases/draw.profraw");
    // No start-up file, or an empty one, is the runtime's default.
    for start_up in [None, Some(OsStr::new(""))] {
        let (_, rest) = phase_files(Path::new("prepare.profraw"), start_up).unwrap();
        assert_eq!(rest, None);
    }
}

/// A name holding `%`, which the runtime reads as a pattern, or a nul
/// byte is refused, the phase's or the start-up file's.
#[rstest]
#[case::phase_pattern("p%p.profraw", None)]
#[case::phase_continuous("p%c.profraw", None)]
#[case::start_up_pattern("prepare.profraw", Some("draw-%m.profraw"))]
#[case::phase_nul("p\0.profraw", None)]
fn a_phase_file_with_a_pattern_is_refused(#[case] path: &str, #[case] start_up: Option<&str>) {
    let error = phase_files(Path::new(path), start_up.map(OsStr::new)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.expected.as_deref(),
        Some("a coverage file name without `%` or nul bytes")
    );
}

#[test]
fn every_coverage_error_message() {
    let errors = [
        phase_files(Path::new("p%c.profraw"), None).unwrap_err(),
        phase_files(Path::new("p\0.profraw"), None).unwrap_err(),
    ];
    let text: Vec<String> = errors.iter().map(ToString::to_string).collect();
    insta::assert_snapshot!(text.join("\n"));
}
