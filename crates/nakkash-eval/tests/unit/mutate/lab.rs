//! Unit tests for `src/mutate/lab.rs`: a child run through the crate's
//! runner ends as it exits or at its wall limit, stops when the evaluator
//! stops, and runs in its folder without the flags of another build.

use std::fs;
use std::time::Instant;

use rstest::rstest;

use super::*;
use crate::support::scratch;

/// `sh -c script`.
fn shell(script: &str) -> Vec<OsString> {
    vec!["sh".into(), "-c".into(), script.into()]
}

#[rstest]
#[case("exit 0", Ended::Succeeded)]
#[case("exit 3", Ended::Failed)]
#[case("kill -9 $$", Ended::Failed)]
#[case("sleep 30", Ended::RanPast)]
fn a_child_ends_as_it_exits_or_at_its_limit(#[case] script: &str, #[case] expected: Ended) {
    let dir = scratch("lab-ends");
    let child = job(
        "child",
        shell(script),
        &dir.join("child.log"),
        Some(Duration::from_millis(300)),
    );
    let started = Instant::now();
    let stop = AtomicBool::new(false);
    assert_eq!(run_one(child, &stop).unwrap(), expected);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_stopped_run_stops_its_child() {
    let dir = scratch("lab-stop");
    let child = job("child", shell("sleep 30"), &dir.join("child.log"), None);
    let stop = AtomicBool::new(true);
    let started = Instant::now();
    let error = run_one(child, &stop).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_build_sees_none_of_the_flags_of_another_build() {
    let dir = scratch("lab-unset");
    let log = dir.join("child.log");
    let child = Job {
        env: vec![
            (
                OsString::from("RUSTFLAGS"),
                OsString::from("-C instrument-coverage"),
            ),
            (OsString::from("KEPT"), OsString::from("yes")),
        ],
        dir: Some(dir.clone()),
        unset: UNSET.iter().map(OsString::from).collect(),
        ..job(
            "child",
            shell(r#"echo "[$RUSTFLAGS][$KEPT]"; pwd"#),
            &log,
            None,
        )
    };
    let stop = AtomicBool::new(false);
    assert_eq!(run_one(child, &stop).unwrap(), Ended::Succeeded);
    let printed = fs::read_to_string(&log).unwrap();
    assert_eq!(printed, format!("[][yes]\n{}\n", dir.display()));
}
