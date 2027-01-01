#[cfg(unix)]
use std::ffi::OsString;

use pretty_assertions::assert_eq;

use super::{Child, Run};
#[cfg(unix)]
use super::{Limit, Limits};
use crate::probe::{Request, RequestSchema};

#[cfg(unix)]
fn sh(limits: Limits) -> Child {
    Child {
        limits,
        ..Child::of("/bin/sh")
    }
}

#[cfg(unix)]
fn args(script: &str) -> Vec<OsString> {
    vec!["-c".into(), script.into()]
}

#[cfg(unix)]
#[test]
fn a_child_reads_its_input_and_its_output_is_kept() {
    let exit = sh(Limits::default())
        .run(&args("cat; echo err >&2"), b"hello")
        .unwrap();
    assert!(exit.status.unwrap().success());
    assert_eq!(
        (exit.stdout, exit.stderr),
        (b"hello".to_vec(), b"err\n".to_vec())
    );
}

#[cfg(unix)]
#[test]
fn a_child_past_its_time_is_stopped() {
    let limits = Limits {
        wall_ms: 100,
        resident_mib: 4096,
    };
    let exit = sh(limits).run(&args("sleep 5"), b"").unwrap();
    assert_eq!(exit.status, Err(Limit::Time));
    assert!(exit.elapsed.as_millis() < 3000, "{:?}", exit.elapsed);
}

#[cfg(unix)]
#[test]
fn what_a_child_started_is_stopped_with_it() {
    // `sleep` runs in a process of its own, as a command followed by
    // another is not the shell's last; it holds the child's pipes, so the
    // run would wait the 5 s for it were only the shell killed (as on
    // Linux before the child's group was).
    let limits = Limits {
        wall_ms: 100,
        resident_mib: 4096,
    };
    let exit = sh(limits).run(&args("sleep 5; true"), b"").unwrap();
    assert_eq!(exit.status, Err(Limit::Time));
    assert!(exit.elapsed.as_millis() < 3000, "{:?}", exit.elapsed);
}

#[cfg(unix)]
#[test]
fn a_child_ended_by_a_signal_crashed() {
    let exit = sh(Limits::default())
        .run(&args("kill -SEGV $$"), b"")
        .unwrap();
    let status = exit.status.unwrap();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(11)
    );
}

#[test]
fn a_binary_that_is_not_there_fails() {
    let request = Request {
        schema: RequestSchema::V1,
        scene: serde_json::json!({}),
        path: "scene.json".into(),
        asks: vec![],
    };
    let run = Child::of("/no/such/nakkash").probe(&request);
    assert!(matches!(run, Run::Failed(why) if why.contains("/no/such/nakkash")));
}

#[cfg(unix)]
#[test]
fn an_answer_that_does_not_read_fails_and_a_bad_exit_crashed() {
    // A "binary" that prints what is not an answer: `/bin/echo probe`.
    let request = Request {
        schema: RequestSchema::V1,
        scene: serde_json::json!({}),
        path: "scene.json".into(),
        asks: vec![],
    };
    let run = Child::of("/bin/echo").probe(&request);
    assert!(
        matches!(run, Run::Failed(ref why) if why.contains("does not read")),
        "{run:?}"
    );
    let run = Child::of("/usr/bin/false").probe(&request);
    assert!(
        matches!(
            run,
            Run::Crashed {
                code: Some(1),
                signal: None,
                ..
            }
        ),
        "{run:?}"
    );
}

#[test]
fn globals_come_before_the_command() {
    let child = Child {
        threads: Some(2),
        mem_mib: Some(512),
        ..Child::of("nakkash")
    };
    let globals: Vec<String> = child
        .globals()
        .into_iter()
        .map(|s| s.into_string().unwrap())
        .collect();
    assert_eq!(globals, ["--threads", "2", "--mem-mib", "512"]);
}
