//! Unit tests for `src/target.rs`: Cargo filename and fingerprint parsers,
//! size formatting, dry-run planning, and safe pruning of superseded `.rcgu.o`
//! files, stale incremental copies, dead sessions, and obsolete hashes.

use std::fs::{self, FileTimes};
use std::path::{Path, PathBuf};

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-xtask-target-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_timed(path: &Path, bytes: &[u8], mtime_secs: u64) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, bytes).expect("write fixture file");
    let file = fs::File::options()
        .write(true)
        .open(path)
        .expect("open file for mtime");
    file.set_times(FileTimes::new().set_modified(system_time_from_secs(mtime_secs)))
        .expect("set mtime");
}

#[rstest]
#[case("libnakkash_format-21da7b312f79d421.rlib", Some("21da7b312f79d421"))]
#[case("libnakkash_format-21da7b312f79d421.rmeta", Some("21da7b312f79d421"))]
#[case("nakkash_raster-57911068ddfa0114", Some("57911068ddfa0114"))]
#[case("nakkash_raster-57911068ddfa0114.d", Some("57911068ddfa0114"))]
#[case("nakkash_raster-57911068ddfa0114.dSYM", Some("57911068ddfa0114"))]
#[case(
    "nakkash_raster-57911068ddfa0114.00fm1whibpz3v1vy9v653k6dg.01irpre.rcgu.o",
    Some("57911068ddfa0114")
)]
#[case("nakkash-eval-7d75a1509ce55658", Some("7d75a1509ce55658"))]
#[case("nakkash", None)]
#[case("libnakkash_format.rlib", None)]
#[case("-21da7b312f79d421.rlib", None)]
#[case("foo-21da7b312f79d42g.rlib", None)]
#[case("foo-21da7b312f79d42.rlib", None)]
fn deps_hash_parsing(#[case] name: &str, #[case] expected: Option<&str>) {
    assert_eq!(parse_deps_hash(name), expected);
}

#[rstest]
#[case(
    "nakkash_raster-57911068ddfa0114.00fm1whibpz3v1vy9v653k6dg.01irpre.rcgu.o",
    Some(("nakkash_raster-57911068ddfa0114", "00fm1whibpz3v1vy9v653k6dg"))
)]
#[case(
    "nakkash_vector-4600aed399bdb502.78ucdc78lmwf4hvbicqkqa4pr.0wibcca.rcgu.o",
    Some(("nakkash_vector-4600aed399bdb502", "78ucdc78lmwf4hvbicqkqa4pr"))
)]
#[case(
    "icu_properties-30c5401687f9725e.icu_properties.1b7e2f0bd712e15-cgu.0.rcgu.o",
    None
)]
#[case(
    "nakkash_postscript-952c08b05e4a07e5.nakkash_postscript.b5e9539eee92e293-cgu.04.rcgu.o",
    None
)]
#[case("libnakkash_raster-57911068ddfa0114.rlib", None)]
fn incremental_rcgu_parsing(#[case] name: &str, #[case] expected: Option<(&str, &str)>) {
    assert_eq!(parse_incremental_rcgu(name), expected);
}

#[rstest]
#[case("nakkash_format-0pvmpjjlsaoh3", Some("nakkash_format"))]
#[case(
    "nakkash_cli-build_script_build-1nz2k0k8xhsq2",
    Some("nakkash_cli-build_script_build")
)]
#[case("nakkash_format-short", None)]
#[case("nakkash_format-UPPERCASE1234", None)]
#[case("-0pvmpjjlsaoh3", None)]
fn incremental_unit_parsing(#[case] name: &str, #[case] expected: Option<&str>) {
    assert_eq!(parse_incremental_unit(name), expected);
}

#[rstest]
#[case("nakkash-format-21da7b312f79d421", Some(("nakkash-format", "21da7b312f79d421")))]
#[case("serde-076cbcc73fc476aa", Some(("serde", "076cbcc73fc476aa")))]
#[case("serde-nothex", None)]
#[case("-076cbcc73fc476aa", None)]
fn fingerprint_dir_parsing(#[case] name: &str, #[case] expected: Option<(&str, &str)>) {
    assert_eq!(parse_fingerprint_dir(name), expected);
}

#[rstest]
#[case(
    r#"{"rustc":1,"profile":8257381508431471196,"deps":[]}"#,
    "profile",
    Some(8_257_381_508_431_471_196)
)]
#[case(
    r#"{"profile": 0, "path": 42, "target": 99, "compile_kind": 1}"#,
    "path",
    Some(42)
)]
#[case(
    r#"{"profile": 0, "path": 42, "target": 99, "compile_kind": 1}"#,
    "target",
    Some(99)
)]
#[case(
    r#"{"profile": 0, "path": 42, "target": 99, "compile_kind": 1}"#,
    "compile_kind",
    Some(1)
)]
#[case(r#"{"rustc":1}"#, "profile", None)]
#[case(r#"{"profile":"not-a-number"}"#, "profile", None)]
fn json_u64_parsing(#[case] json: &str, #[case] key: &str, #[case] expected: Option<u64>) {
    assert_eq!(parse_json_u64(json, key), expected);
}

#[rstest]
#[case(0, "0 B")]
#[case(512, "512 B")]
#[case(1536, "1.5 KiB")]
#[case(5 * 1024 * 1024, "5.0 MiB")]
#[case(3 * 1024 * 1024 * 1024, "3.00 GiB")]
fn byte_formatting(#[case] bytes: u64, #[case] expected: &str) {
    assert_eq!(format_bytes(bytes), expected);
}

#[test]
fn keep_zero_is_rejected() {
    let base = temp_dir("keep-zero");
    assert!(inspect(&base, 0).is_err());
    assert!(plan_prune(&base, 0).is_err());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn missing_target_dir_reports_empty_without_error() {
    let missing = std::env::temp_dir().join(format!(
        "nakkash-xtask-target-missing-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&missing);
    let report = inspect(&missing, DEFAULT_KEEP).expect("missing target ok");
    assert_eq!(report.total_bytes, 0);
    assert!(report.profiles.is_empty());
    assert!(report.plan.entries.is_empty());
}

#[test]
fn prune_removes_superseded_rcgu_stale_incremental_sessions_and_old_hashes() {
    let base = temp_dir("full-prune");
    let debug = base.join("debug");

    // --- 1. Fingerprint + deps + build: 3 hashes for (nakkash-raster, lib, prof 111)
    // and 1 hash for (nakkash-raster, lib, prof 222 — e.g. clippy).
    // With keep=1, oldest 2 of prof 111 are pruned; newest of prof 111 AND prof 222 stay.
    let h_old1 = "1111111111111111";
    let h_old2 = "2222222222222222";
    let h_new = "3333333333333333";
    let h_clippy = "4444444444444444";

    for (hash, prof, ts) in [
        (h_old1, 111u64, 1000),
        (h_old2, 111u64, 2000),
        (h_new, 111u64, 3000),
        (h_clippy, 222u64, 1500),
    ] {
        write_timed(
            &debug.join(format!(
                ".fingerprint/nakkash-raster-{hash}/lib-nakkash_raster.json"
            )),
            format!(r#"{{"profile":{prof}}}"#).as_bytes(),
            ts,
        );
        write_timed(
            &debug.join(format!(
                ".fingerprint/nakkash-raster-{hash}/invoked.timestamp"
            )),
            b"ts",
            ts,
        );
        write_timed(
            &debug.join(format!("deps/libnakkash_raster-{hash}.rlib")),
            &[b'r'; 1000],
            ts,
        );
        write_timed(
            &debug.join(format!("build/nakkash-raster-{hash}/out.txt")),
            &[b'b'; 200],
            ts,
        );
    }

    // --- 2. Superseded .rcgu.o inside the KEPT hash h_new (3 generations of the same CGU,
    // plus 1 non-incremental .rcgu.o that must stay untouched).
    let rcgu_old1 = debug.join(format!(
        "deps/nakkash_raster-{h_new}.cgu00001abc.gen001.rcgu.o"
    ));
    let rcgu_old2 = debug.join(format!(
        "deps/nakkash_raster-{h_new}.cgu00001abc.gen002.rcgu.o"
    ));
    let rcgu_cur = debug.join(format!(
        "deps/nakkash_raster-{h_new}.cgu00001abc.gen003.rcgu.o"
    ));
    let rcgu_noninc = debug.join(format!(
        "deps/nakkash_raster-{h_new}.nakkash_raster.abcdef012345678-cgu.0.rcgu.o"
    ));
    write_timed(&rcgu_old1, &[b'o'; 500], 1000);
    write_timed(&rcgu_old2, &[b'o'; 500], 2000);
    write_timed(&rcgu_cur, &[b'o'; 500], 3000);
    write_timed(&rcgu_noninc, &[b'n'; 400], 1000);

    // --- 3. Incremental folders: 3 copies of nakkash_raster, and the newest copy has
    // 2 session dirs (one crashed older session + its lock, one live newest session + lock).
    let inc_old1 = debug.join("incremental/nakkash_raster-aaaaaaaaaaaa");
    let inc_old2 = debug.join("incremental/nakkash_raster-bbbbbbbbbbbb");
    let inc_new = debug.join("incremental/nakkash_raster-cccccccccccc");
    write_timed(
        &inc_old1.join("s-1000-old1-work/dep-graph.bin"),
        &[b'i'; 800],
        1000,
    );
    write_timed(
        &inc_old2.join("s-2000-old2-work/dep-graph.bin"),
        &[b'i'; 800],
        2000,
    );
    write_timed(
        &inc_new.join("s-2500-dead-work/dep-graph.bin"),
        &[b'd'; 600],
        2500,
    );
    write_timed(&inc_new.join("s-2500-dead.lock"), b"", 2500);
    write_timed(
        &inc_new.join("s-3000-live-work/dep-graph.bin"),
        &[b'l'; 600],
        3000,
    );
    write_timed(&inc_new.join("s-3000-live.lock"), b"", 3000);

    // Dry run with keep=1 deletes nothing.
    let report = inspect(&base, 1).expect("inspect dry-run");
    assert_eq!(report.profiles.len(), 1);
    assert_eq!(report.profiles[0].incremental_dirs, 3);
    assert_eq!(report.profiles[0].incremental_units, 1);
    assert!(rcgu_old1.exists(), "dry-run must not delete files");
    assert!(inc_old1.exists(), "dry-run must not delete folders");

    // Check categorized counts.
    assert_eq!(report.plan.entries_of(PruneKind::SupersededObject), 2);
    assert_eq!(report.plan.entries_of(PruneKind::StaleIncrementalDir), 2);
    assert_eq!(
        report.plan.entries_of(PruneKind::StaleIncrementalSession),
        2
    );
    // 2 stale hashes * (fingerprint dir + rlib + build dir) = 6 entries.
    assert_eq!(report.plan.entries_of(PruneKind::StaleUnitArtifact), 6);

    let outcome = apply_prune(&base, &report.plan).expect("apply prune");
    assert_eq!(outcome.removed_entries, 12);
    assert_eq!(outcome.freed_bytes, report.plan.total_bytes());

    // Pruned paths are gone.
    assert!(!rcgu_old1.exists());
    assert!(!rcgu_old2.exists());
    assert!(!inc_old1.exists());
    assert!(!inc_old2.exists());
    assert!(!inc_new.join("s-2500-dead-work").exists());
    assert!(!inc_new.join("s-2500-dead.lock").exists());
    assert!(
        !debug
            .join(format!("deps/libnakkash_raster-{h_old1}.rlib"))
            .exists()
    );
    assert!(
        !debug
            .join(format!("deps/libnakkash_raster-{h_old2}.rlib"))
            .exists()
    );
    assert!(
        !debug
            .join(format!("build/nakkash-raster-{h_old1}"))
            .exists()
    );
    assert!(
        !debug
            .join(format!(".fingerprint/nakkash-raster-{h_old1}"))
            .exists()
    );

    // Active paths survive intact.
    assert!(rcgu_cur.exists());
    assert!(rcgu_noninc.exists());
    assert!(inc_new.join("s-3000-live-work/dep-graph.bin").exists());
    assert!(inc_new.join("s-3000-live.lock").exists());
    assert!(
        debug
            .join(format!("deps/libnakkash_raster-{h_new}.rlib"))
            .exists()
    );
    assert!(
        debug
            .join(format!("build/nakkash-raster-{h_new}/out.txt"))
            .exists()
    );
    assert!(
        debug
            .join(format!("deps/libnakkash_raster-{h_clippy}.rlib"))
            .exists()
    );

    // Second pass is a clean no-op.
    let second = plan_prune(&base, 1).expect("second plan");
    assert!(second.entries.is_empty());

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn apply_prune_refuses_paths_outside_target_dir() {
    let base = temp_dir("boundary");
    let outside = base.join("outside.txt");
    let target = base.join("target");
    fs::create_dir_all(&target).expect("create target");
    fs::write(&outside, b"keep me").expect("write outside");

    let plan = PrunePlan {
        keep: 1,
        entries: vec![PruneEntry {
            path: outside.clone(),
            kind: PruneKind::SupersededObject,
            is_dir: false,
            bytes: 7,
            files: 1,
        }],
    };
    assert!(apply_prune(&target, &plan).is_err());
    assert!(outside.exists(), "outside file must not be removed");

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn discovers_cross_target_profile_directories() {
    let base = temp_dir("cross-target");
    let release = base.join("aarch64-apple-darwin/release");
    write_timed(
        &release.join("deps/libfoo-0123456789abcdef.rlib"),
        &[b'x'; 256],
        1000,
    );
    let report = inspect(&base, DEFAULT_KEEP).expect("inspect cross target");
    assert_eq!(report.profiles.len(), 1);
    assert_eq!(report.profiles[0].name, "aarch64-apple-darwin/release");
    assert_eq!(report.profiles[0].rlib_bytes, 256);

    let status_text = format_status(&report);
    assert!(status_text.contains("profile `aarch64-apple-darwin/release`"));
    assert!(status_text.contains("256 B"));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn format_reports_dry_run_and_applied_summaries_and_prunes_stale_examples() {
    let base = temp_dir("format-examples");
    let debug = base.join("debug");
    let h_old = "aaaaaaaaaaaaaaaa";
    let h_new = "bbbbbbbbbbbbbbbb";

    for (hash, ts) in [(h_old, 1000), (h_new, 2000)] {
        write_timed(
            &debug.join(format!(".fingerprint/demo-{hash}/example-demo.json")),
            br#"{"profile":10,"path":20,"target":30,"compile_kind":0}"#,
            ts,
        );
        write_timed(
            &debug.join(format!("examples/demo-{hash}")),
            &[b'e'; 2048],
            ts,
        );
    }

    let report = inspect(&base, 1).expect("inspect");
    let status = format_status(&report);
    assert!(status.contains("profile `debug`"));
    assert!(status.contains("reclaimable"));
    assert!(status.contains("dry run: nothing removed"));

    let outcome = apply_prune(&base, &report.plan).expect("apply");
    assert_eq!(outcome.removed_entries, 2); // old fingerprint + old example binary
    assert!(!debug.join(format!("examples/demo-{h_old}")).exists());
    assert!(debug.join(format!("examples/demo-{h_new}")).exists());

    let applied = format_prune_summary(&report.plan, true);
    assert!(applied.contains("freed"));
    assert!(!applied.contains("dry run:"));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn prune_preserves_distinct_crate_versions_under_same_profile() {
    let base = temp_dir("dual-version");
    let debug = base.join("debug");

    // Two distinct versions of `itertools` (different `path` hashes) compiled
    // under the exact same profile, plus one superseded copy of version A.
    let h_v1_old = "aaaaaaaaaaaaaaaa";
    let h_v1_new = "bbbbbbbbbbbbbbbb";
    let h_v2 = "cccccccccccccccc";

    for (hash, path_id, ts) in [
        (h_v1_old, 1001u64, 1000),
        (h_v1_new, 1001u64, 2000),
        (h_v2, 2002u64, 1500),
    ] {
        write_timed(
            &debug.join(format!(".fingerprint/itertools-{hash}/lib-itertools.json")),
            format!(r#"{{"profile":111,"path":{path_id},"target":7,"compile_kind":0}}"#).as_bytes(),
            ts,
        );
        write_timed(
            &debug.join(format!("deps/libitertools-{hash}.rlib")),
            &[b'i'; 512],
            ts,
        );
    }

    let plan = plan_prune(&base, 1).expect("plan");
    let outcome = apply_prune(&base, &plan).expect("apply");
    assert_eq!(outcome.removed_entries, 2); // old v1 fingerprint + old v1 rlib

    assert!(
        !debug
            .join(format!("deps/libitertools-{h_v1_old}.rlib"))
            .exists()
    );
    assert!(
        debug
            .join(format!("deps/libitertools-{h_v1_new}.rlib"))
            .exists()
    );
    assert!(
        debug
            .join(format!("deps/libitertools-{h_v2}.rlib"))
            .exists()
    );

    let _ = fs::remove_dir_all(&base);
}
