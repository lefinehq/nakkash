//! Unit tests for `src/coverage.rs`: a binary built without coverage
//! counters refuses to split them, and writes nothing.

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
