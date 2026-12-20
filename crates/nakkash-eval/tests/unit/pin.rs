//! Unit tests for `src/pin.rs`: the build script's names read back, and a
//! dirty or unidentified evaluator build is refused, alone and in a run.

use rstest::rstest;

use super::*;
use crate::plan::{self, Order};
use crate::run::report::{LimitPolicy, Mode, Verdict};
use crate::run::selection::ByCoverage;
use crate::run::{RunArgs, evaluate};
use crate::support::scratch;
use nakkash_format::Kind;

#[rstest]
#[case::clean("c0ffee", "", true)]
#[case::dirty("c0ffee", "0000000000000000000000000000000a", false)]
#[case::no_commit("", "", false)]
#[case::unreadable_tree("c0ffee", "not hex", false)]
fn only_a_clean_named_build_judges(
    #[case] commit: &str,
    #[case] tree: &str,
    #[case] judges_: bool,
) {
    let build = from_script(commit, tree, "release");
    assert_eq!(judges(&build).is_ok(), judges_, "{build:?}");
}

#[test]
fn a_dirty_evaluator_build_is_refused() {
    let dir = scratch("pin-dirty");
    let args = RunArgs {
        base: dir.join("R"),
        base_tree: dir.join("TB"),
        candidate_tree: dir.join("TC"),
        candidate_bin: dir.join("nakkash"),
        manifest: dir.join("manifest.json"),
        out: dir.join("RUN"),
        mode: Mode::Ledger,
        audit_rate: 0.01,
        audit_min: 3,
        plain_above: 1.0,
        policy: plan::Policy {
            slots: 1,
            threads: 2,
            heavy_threads: 2,
            heavy_cost_s: 60.0,
            quantum_s: 10.0,
            mem_cap_mib: 1024,
            big_mem_mib: 8192,
            fixed_threads: None,
            order: Order::Longest,
        },
        threads_cap: None,
        all_threads: 2,
        check_threads: Vec::new(),
        limits: LimitPolicy {
            time_factor: 5.0,
            time_floor_s: 30.0,
            memory_factor: 2.0,
        },
        process_limit_s: None,
        catches: None,
        time: None,
    };
    let dirty = from_script("c0ffee", "0000000000000000000000000000000a", "release");
    let report = evaluate(&args, &ByCoverage::default(), &dirty, 1).unwrap();
    assert!(
        matches!(&report.verdict, Verdict::Refused { problem: Kind::Invalid, expected: Some(e), .. } if e.contains("pinned build")),
        "{:?}",
        report.verdict
    );
    assert_eq!(report.verdict.exit_code(), 30);
    assert_eq!(report.evaluator, dirty);
    // Refused before anything else: no base read, no candidate run.
    assert!(report.base.is_none() && report.candidate.is_none());
}

#[test]
fn pin_error_messages() {
    let messages: Vec<String> = [
        from_script("", "", "release"),
        from_script("c0ffee", "0000000000000000000000000000000a", "release"),
    ]
    .iter()
    .map(|b| judges(b).unwrap_err().to_string())
    .collect();
    insta::assert_snapshot!(messages.join("\n"));
}
