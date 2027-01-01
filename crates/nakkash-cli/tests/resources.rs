//! The resource gates of D90, on the real binary: a render under a memory
//! budget stays within it in resident memory and draws the same frames as
//! one without, and a render to `--digest` writes nothing to storage.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::str::FromStr;

/// Effects on 3D planes on a 1920x1080 canvas, with motion blur: about a
/// hundred MiB a frame, slow to draw.
const HEAVY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/advanced/camera-depth.json"
);
const LAUNCH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/launch.json");

/// An empty folder of the test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Runs `nakkash` in `dir`, with `dir` as its temporary folder too.
fn nakkash_in(dir: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .env_remove("NAKKASH_LOG")
        .env("TMPDIR", dir)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run nakkash")
}

/// The number `--stats` printed after `label` on the line `stats: kind:`,
/// read as a `T`: a count as an integer, a size as a float.
fn figure<T: FromStr>(stderr: &str, kind: &str, label: &str) -> T {
    let line = stderr
        .lines()
        .find(|line| line.starts_with(&format!("stats: {kind}:")))
        .unwrap_or_else(|| panic!("no `{kind}` line in:\n{stderr}"));
    let rest = &line[line
        .find(label)
        .unwrap_or_else(|| panic!("no `{label}` in {line}"))
        + label.len()..];
    rest.split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no number after `{label}` in {line}"))
}

/// A render of the heavy scene: its frames' digests, the peak resident
/// memory in MiB, how many times it reached its budget, how many readings
/// found the machine under memory pressure, and the `--stats` lines on memory and the budget, for
/// the messages of a failed assertion.
struct Heavy {
    digests: String,
    peak: f64,
    reached: u64,
    pressed: u64,
    stats: String,
}

/// Renders the heavy scene's `frames` on four threads with a budget of
/// `mib`.
fn heavy(dir: &PathBuf, frames: &str, mib: u64) -> Heavy {
    let mib = mib.to_string();
    let run = nakkash_in(
        dir,
        &[
            "--threads",
            "4",
            "--mem-mib",
            &mib,
            "--stats",
            "render",
            HEAVY,
            "--frames",
            frames,
            "--digest",
        ],
    );
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(run.status.code(), Some(0), "{stderr}");
    Heavy {
        digests: String::from_utf8_lossy(&run.stdout).into_owned(),
        peak: figure(&stderr, "memory", "peak resident"),
        reached: figure(&stderr, "budget", "reached"),
        pressed: figure(&stderr, "budget", "memory pressure"),
        stats: stderr
            .lines()
            .filter(|line| line.starts_with("stats: memory:") || line.starts_with("stats: budget:"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The budget sits halfway between the least one frame needs and what the
/// unbounded render held, both measured here, so it binds by half that gap
/// and leaves the frames the other half. A fixed 320 MiB failed on CI: the
/// unbounded render draws frame 10 alone, then 11 to 13 side by side, and
/// its peak moves with how far those overlap and with memory pressure,
/// which lowers the budget in force. Peak resident, debug build, in MiB:
///
/// | run                     | macOS         | arm64 Linux, idle | CI, loaded |
/// |-------------------------|---------------|-------------------|------------|
/// | one frame, 1 MiB budget | 115.7 - 116.5 | 117.2             |            |
/// | 10-13, unbounded        | 418.9 - 519.7 | 445.8 - 482.3     | 256, 279.6 |
/// | 10-13, 320 MiB budget   | 285.1 - 309.0 | 273.0 - 286.0     |            |
///
/// The unbounded render must clear a frame's need by half of it; one that
/// falls short and felt memory pressure (126.3 MiB on macOS beside a 6 GiB
/// virtual machine) was bounded by the machine, and is drawn again, at
/// most twice.
#[test]
fn a_render_under_a_budget_stays_within_it_and_draws_the_same_frames() {
    let dir = scratch("resources-budget");
    let least = heavy(&dir, "10-10", 1).peak;
    let wide = |free: &Heavy| free.peak - least >= least / 2.0;
    let mut free = heavy(&dir, "10-13", 1 << 20);
    for _ in 0..2 {
        if wide(&free) || free.pressed == 0 {
            break;
        }
        free = heavy(&dir, "10-13", 1 << 20);
    }
    assert!(
        wide(&free),
        "the unbounded render held {} MiB, too near the {least} MiB a frame needs for a budget between them to bind\n{}",
        free.peak,
        free.stats
    );
    // Halfway: below the unbounded peak by as much as above a frame's need.
    let budget = ((least + free.peak) / 2.0) as u64;
    let held = heavy(&dir, "10-13", budget);
    assert_eq!(held.digests, free.digests, "a budget changed the frames");
    assert!(
        held.reached > 0,
        "a budget of {budget} MiB was never reached\n{}",
        held.stats
    );
    assert!(
        held.peak <= budget as f64,
        "peak resident {} MiB under a budget of {budget} MiB\n{}",
        held.peak,
        held.stats
    );
}

#[test]
fn a_render_to_digest_writes_nothing_to_storage() {
    let dir = scratch("resources-no-write");
    let run = nakkash_in(
        &dir,
        &["--stats", "render", LAUNCH, "--frames", "0-2", "--digest"],
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&run.stdout).lines().count(), 3);
    // Windows does not count them apart.
    let written = if cfg!(windows) { "unknown" } else { "0 B" };
    assert!(
        stderr.contains(&format!("stats: storage: written {written}")),
        "bytes were written:\n{stderr}"
    );
    // A render compares no frames, so it counts none.
    assert!(
        !stderr.contains("stats: compared frames"),
        "a render counted compared frames:\n{stderr}"
    );
    // No file in the working folder or the temporary one.
    assert_eq!(fs::read_dir(&dir).expect("read the folder").count(), 0);
}

#[test]
fn held_frames_are_copied_and_verify_mode_finds_them_equal() {
    let dir = scratch("resources-held");
    // A card that fades in over three frames, then holds still.
    fs::write(
        dir.join("held.json"),
        r##"{"nakkash":1,"size":"320x180","fps":10,"dur":"1s","bg":"#10131A","layers":[
        {"id":"card","rect":"120x60","fill":"#E9C46A","at":"center center","in":"fade 3f",
         "fx":[{"glow":20,"threshold":0.4,"intensity":0.8}]}]}"##,
    )
    .expect("write the scene");
    let run = |verify: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_nakkash"))
            .env_remove("NAKKASH_LOG")
            .env("NAKKASH_VERIFY_HITS", verify)
            .current_dir(&dir)
            .args(["--stats", "render", "held.json", "--digest"])
            .output()
            .expect("run nakkash");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        (String::from_utf8_lossy(&out.stdout).into_owned(), stderr)
    };
    let (digests, stderr) = run("0");
    let copied: u64 = figure(&stderr, "plan", "frames copied");
    let lines: Vec<&str> = digests.lines().collect();
    assert_eq!(lines.len(), 10);
    // The still frames are one image, and all but one of them were copied.
    let still = lines[3..]
        .iter()
        .map(|l| l.rsplit(' ').next())
        .collect::<Vec<_>>();
    assert!(still.windows(2).all(|w| w[0] == w[1]), "{digests}");
    assert!(copied >= 6, "{stderr}");
    // Every copy drawn again and compared: the same frames, no error.
    let (verified, _) = run("1");
    assert_eq!(verified, digests);
}
