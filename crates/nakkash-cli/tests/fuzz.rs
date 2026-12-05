//! `nakkash fuzz run` ([D103]): the fuzz loop through probes in children
//! of this binary, its findings and stats printed and its report written;
//! a coverage build without the profile tool, and a relation that is not
//! one, refused.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn nakkash(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .env_remove("NAKKASH_LOG")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run nakkash")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fuzz")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch");
    dir
}

#[test]
fn a_run_prints_its_cases_and_stats_and_writes_its_report() {
    let dir = scratch("run");
    let out = nakkash(
        &dir,
        &[
            "fuzz",
            "run",
            "--out",
            "run",
            "--cases",
            "3",
            "--jobs",
            "1",
            "--production-threads",
            "1",
            "--relation",
            "rest-explicit",
            "--frames",
            "3",
            // The machine's swap is the host's, not the run's: a shared CI
            // runner grows it by hundreds of MiB while one generated case
            // is stopped by its own memory limit, which ends the run there
            // instead of after its three cases.
            "--swap-mib",
            "1000000",
            "--stats",
        ],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.starts_with("3 cases, "), "{stdout}");
    assert!(stdout.contains("stopped: Cases"), "{stdout}");
    assert!(
        stdout.contains("mode          unguided, not counted"),
        "{stdout}"
    );
    assert!(stdout.contains("swap added"), "{stdout}");
    let report: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("run/run.json")).unwrap()).unwrap();
    assert_eq!(report["schema"], "nakkash.FuzzRun.1");
    assert_eq!(report["stats"]["cases"], 3);
    assert_eq!(report["relations"], serde_json::json!(["rest-explicit"]));
    assert!(dir.join("run/corpus").is_dir());
    assert!(!dir.join("run/work").exists());
}

#[test]
fn a_coverage_build_needs_the_profile_tool() {
    let dir = scratch("coverage");
    let out = nakkash(&dir, &["fuzz", "run", "--coverage-bin", "nakkash-cov"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--profile-tools"));
}

#[test]
fn a_relation_that_is_not_one_is_refused_before_anything_runs() {
    let dir = scratch("relation");
    let out = nakkash(&dir, &["fuzz", "run", "--relation", "nope", "--out", "run"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no relation `nope`"));
    assert!(!dir.join("run").exists());
}
