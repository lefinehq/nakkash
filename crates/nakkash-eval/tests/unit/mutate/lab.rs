//! Unit tests for `src/mutate/lab.rs`: a child run through the crate's
//! runner ends as it exits or at its wall limit, stops when the evaluator
//! stops, and runs in its folder without the flags of another build that
//! the evaluator's own environment holds.

use std::fs;
use std::process::Command;
use std::time::Instant;

use rstest::rstest;

use super::*;
use crate::support::scratch;

/// `sh -c script`.
fn shell(script: &str) -> Vec<OsString> {
    vec!["sh".into(), "-c".into(), script.into()]
}

/// The memory a test child may use.
const MIB: u64 = 512;

#[rstest]
#[case("exit 0", Ended::Succeeded)]
#[case("exit 3", Ended::Failed)]
#[case("kill -9 $$", Ended::Failed)]
#[case("sleep 30", Ended::RanPast)]
fn a_child_ends_as_it_exits_or_at_its_limit(#[case] script: &str, #[case] expected: Ended) {
    let dir = scratch("lab-ends");
    let limit = Some(Duration::from_millis(300));
    let child = job("child", shell(script), &dir.join("child.log"), limit);
    let started = Instant::now();
    let stop = AtomicBool::new(false);
    assert_eq!(run_one(child, MIB, &stop).unwrap(), expected);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_stopped_run_stops_its_child() {
    let dir = scratch("lab-stop");
    let child = job("child", shell("sleep 30"), &dir.join("child.log"), None);
    let stop = AtomicBool::new(true);
    let started = Instant::now();
    let error = run_one(child, MIB, &stop).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// What marks the process [`flags_the_evaluator_holds_are_taken_out`] runs
/// in.
const INNER: &str = "NAKKASH_EVAL_TEST_FLAGS_INHERITED";

/// The flags of another build are set in the evaluator's own environment,
/// so the test runs again in a process of this test binary that holds them
/// (and an empty variable, which a removed one must not look like).
#[test]
fn a_build_sees_none_of_the_flags_of_another_build() {
    let exe = std::env::current_exe().unwrap();
    let output = Command::new(exe)
        .args([
            "--exact",
            "mutate::lab::tests::flags_the_evaluator_holds_are_taken_out",
            "--include-ignored",
            "--test-threads",
            "1",
        ])
        .env(INNER, "1")
        .env("RUSTFLAGS", "-C instrument-coverage")
        .env("CARGO_ENCODED_RUSTFLAGS", "-Cinstrument-coverage")
        .env("CARGO_BUILD_RUSTFLAGS", "-C instrument-coverage")
        .env("KEPT_EMPTY", "")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{printed}");
    assert!(printed.contains("1 passed"), "{printed}");
}

#[test]
#[ignore = "run by a_build_sees_none_of_the_flags_of_another_build, in a process that holds the flags"]
fn flags_the_evaluator_holds_are_taken_out() {
    if std::env::var_os(INNER).is_none() {
        return;
    }
    let dir = scratch("lab-unset");
    let log = dir.join("child.log");
    let script = r#"echo "[${RUSTFLAGS+x}][${CARGO_ENCODED_RUSTFLAGS+x}][${CARGO_BUILD_RUSTFLAGS+x}][${KEPT_EMPTY+x}]"; pwd"#;
    let child = Job {
        dir: Some(dir.clone()),
        unset: UNSET.iter().map(OsString::from).collect(),
        ..job("child", shell(script), &log, None)
    };
    let stop = AtomicBool::new(false);
    assert_eq!(run_one(child, MIB, &stop).unwrap(), Ended::Succeeded);
    let printed = fs::read_to_string(&log).unwrap();
    assert_eq!(printed, format!("[][][][x]\n{}\n", dir.display()));
}
