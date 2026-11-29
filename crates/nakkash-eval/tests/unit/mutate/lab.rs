//! Unit tests for `src/mutate/lab.rs`: a child's exit, its time limit, the
//! evaluator's stop and the variables a plain build must not see.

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
    let argv = shell(script);
    let spawn = Spawn {
        argv: &argv,
        dir: None,
        env: &[],
        unset: &[],
        log: &dir.join("child.log"),
    };
    let started = Instant::now();
    let stop = AtomicBool::new(false);
    let ended = run_child(&spawn, Some(Duration::from_millis(300)), &stop).unwrap();
    assert_eq!(ended, expected);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_stopped_run_stops_its_child() {
    let dir = scratch("lab-stop");
    let argv = shell("sleep 30");
    let spawn = Spawn {
        argv: &argv,
        dir: None,
        env: &[],
        unset: &[],
        log: &dir.join("child.log"),
    };
    let stop = AtomicBool::new(true);
    let started = Instant::now();
    let error = run_child(&spawn, None, &stop).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_build_sees_none_of_the_flags_of_another_build() {
    let dir = scratch("lab-unset");
    let argv = shell(r#"echo "[$RUSTFLAGS][$KEPT]"; pwd"#);
    let env = [
        (
            OsString::from("RUSTFLAGS"),
            OsString::from("-C instrument-coverage"),
        ),
        (OsString::from("KEPT"), OsString::from("yes")),
    ];
    let log = dir.join("child.log");
    let spawn = Spawn {
        argv: &argv,
        dir: Some(&dir),
        env: &env,
        unset: UNSET,
        log: &log,
    };
    let stop = AtomicBool::new(false);
    assert_eq!(run_child(&spawn, None, &stop).unwrap(), Ended::Succeeded);
    let printed = fs::read_to_string(&log).unwrap();
    assert_eq!(printed, format!("[][yes]\n{}\n", dir.display()));
}
