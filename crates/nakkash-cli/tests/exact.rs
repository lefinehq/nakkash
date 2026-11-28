//! The precise path gives the same bits however a render runs ([D90],
//! rule 7): on one thread or many, and with every big block the allocator
//! hands out or keeps filled with poison (`NAKKASH_CLOBBER`), under either
//! byte. The render machine runs the same comparison over the corpus.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

use std::process::Command;

const SCENES: &[(&str, &str)] = &[("launch.json", "0-5"), ("advanced/camera-depth.json", "12")];

/// The digests `render --digest` prints for `frames` of `scene` on
/// `threads` threads, with `NAKKASH_CLOBBER` set to `clobber` or unset.
fn digests(scene: &str, frames: &str, threads: usize, clobber: Option<&str>) -> String {
    let scene = format!("{}/../../examples/{scene}", env!("CARGO_MANIFEST_DIR"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_nakkash"));
    command
        .env_remove("NAKKASH_LOG")
        .env_remove("NAKKASH_CLOBBER");
    if let Some(byte) = clobber {
        command.env("NAKKASH_CLOBBER", byte);
    }
    let threads = threads.to_string();
    let run = command
        .args(["--threads", &threads, "render", &scene, "--frames", frames])
        .arg("--digest")
        .output()
        .expect("run nakkash");
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).expect("digests are text")
}

#[test]
fn a_render_gives_the_same_frames_on_every_thread_count_with_blocks_poisoned() {
    for &(scene, frames) in SCENES {
        let reference = digests(scene, frames, 1, None);
        assert!(!reference.is_empty());
        for (threads, clobber) in [
            (2, None),
            (3, Some("1")),
            (8, Some("1")),
            (1, Some("ff")),
            (3, Some("7f")),
            (8, Some("ff")),
            (8, Some("7f")),
        ] {
            assert_eq!(
                digests(scene, frames, threads, clobber),
                reference,
                "{scene} on {threads} threads, clobbered: {clobber:?}"
            );
        }
    }
}
