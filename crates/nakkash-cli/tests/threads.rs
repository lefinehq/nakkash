//! `--threads` and `NAKKASH_THREADS` cap every command's threads, not only
//! the drawing of a render's frames: `check`, `diff`, `slots --verify` and
//! a render's video encoder keep to one thread when told one ([D90]).
//!
//! What the process spent on processors, as `--stats` reads it, cannot pass
//! its wall time on one thread but by the moments a waiting thread wakes;
//! on more, it would take the machine's cores.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use rstest::rstest;

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");

/// An empty folder of the test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Runs `nakkash --stats` with `args` in the examples folder, with the
/// environment's caps taken away and `env` set, and returns its wall time
/// and its time on processors, user and system, in seconds.
fn cost(env: &[(&str, &str)], args: &[&str]) -> (f64, f64) {
    let out = Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .env_remove("NAKKASH_LOG")
        .env_remove("NAKKASH_THREADS")
        .env_remove("RAYON_NUM_THREADS")
        .envs(env.iter().copied())
        .current_dir(EXAMPLES)
        .arg("--stats")
        .args(args)
        .output()
        .expect("run nakkash");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}:\n{stderr}");
    let line = stderr
        .lines()
        .find(|l| l.starts_with("stats: time:"))
        .unwrap_or_else(|| panic!("no time line in:\n{stderr}"));
    let after = |label: &str| -> f64 {
        let at = line.find(label).expect("a label of the time line") + label.len();
        line[at..]
            .split_whitespace()
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no number after `{label}` in {line}"))
    };
    (after("wall "), after("user ") + after("system "))
}

/// Asserts that a run took no more than one thread's time: its time on
/// processors within a quarter more than its wall time, and a fifth of a
/// second for the process starting and waking threads.
fn on_one_thread(what: &str, (wall, processors): (f64, f64)) {
    assert!(
        processors <= 1.25 * wall + 0.2,
        "{what}: {processors:.2} s on processors in {wall:.2} s, more than one thread's"
    );
}

/// The frames a render to video encodes here. Half a second holds the
/// encoder to its threads as the whole film would, at a fraction of the
/// time: AV1 on one thread in a debug build takes minutes over five seconds.
const VIDEO_FRAMES: &str = "0-14";

/// Each command is a case of its own, so the cases run side by side; one
/// test running them in turn took 14 minutes of a CI run.
#[rstest]
#[case::check("check")]
#[case::diff("diff")]
#[case::slots_verify("slots --verify")]
#[case::render_to_video("render to video")]
#[case::render_to_video_under_the_environment("render to video under NAKKASH_THREADS=1")]
fn every_command_keeps_to_the_threads_it_is_given(#[case] what: &str) {
    let dir = scratch(&format!("threads-{}", what.replace([' ', '=', '-'], "_")));
    let film = dir.join("launch.mp4");
    let film = film.to_str().expect("a UTF-8 path");
    let one = ["--threads", "1"];
    let with = |args: &[&str]| -> Vec<String> {
        one.iter()
            .chain(args)
            .map(|arg| (*arg).to_owned())
            .collect()
    };
    let run = |env: &[(&str, &str)], args: Vec<String>| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        cost(env, &args)
    };
    let spent = match what {
        "check" => run(&[], with(&["check", "launch.json"])),
        "diff" => {
            // The reference frames `diff` compares with.
            let reference = dir.join("reference");
            let reference = format!("{}/", reference.to_str().expect("a UTF-8 path"));
            cost(
                &[],
                &[
                    "--threads",
                    "2",
                    "render",
                    "launch.json",
                    "--frames",
                    "0-5",
                    "--out",
                    &reference,
                ],
            );
            run(
                &[],
                with(&[
                    "diff",
                    "launch.json",
                    "--fps",
                    "30",
                    "--reference",
                    &reference,
                ]),
            )
        }
        "slots --verify" => run(&[], with(&["slots", "social-916.json", "--verify"])),
        // The encoder's own threads too: AV1 on every core before.
        "render to video" => run(
            &[],
            with(&[
                "render",
                "launch.json",
                "--frames",
                VIDEO_FRAMES,
                "--out",
                film,
            ]),
        ),
        // The environment's cap holds where no `--threads` is given.
        "render to video under NAKKASH_THREADS=1" => run(
            &[("NAKKASH_THREADS", "1")],
            [
                "render",
                "launch.json",
                "--frames",
                VIDEO_FRAMES,
                "--out",
                film,
            ]
            .iter()
            .map(|arg| (*arg).to_owned())
            .collect(),
        ),
        other => unreachable!("no case {other}"),
    };
    on_one_thread(what, spent);
    let _ = fs::remove_dir_all(&dir);
}
