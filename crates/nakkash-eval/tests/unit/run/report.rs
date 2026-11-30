//! Unit tests for `src/run/report.rs`: `nakkash.EvalReport.1` and every
//! verdict's exit code are pinned, a report reads back as written, and a
//! report of another form is refused.

use proptest::prelude::*;

use super::*;
use crate::support::scratch;

/// A clean build of `commit`.
fn build(commit: &str) -> Build {
    Build {
        commit: Some(commit.to_owned()),
        tree: None,
        profile: "release".to_owned(),
    }
}

/// One verdict of each kind.
pub(crate) fn verdicts() -> Vec<Verdict> {
    vec![
        Verdict::LedgerWritten,
        Verdict::AffectsNoFrame,
        Verdict::PixelsIdentical,
        Verdict::PixelsDiffer {
            sample: "m001".to_owned(),
            index: Some(3),
            threads: Some(1),
        },
        Verdict::PixelsDiffer {
            sample: "m002".to_owned(),
            index: None,
            threads: None,
        },
        Verdict::Escape {
            sample: "m001".to_owned(),
            index: 7,
            functions: vec!["_RNvCs0_3toy5steps (crates/toy/src/lib.rs)".to_owned()],
            cause: Cause::AuditBits,
            reason: "P4: the selection called the frame unaffected, and its hashes differ from the base record's".to_owned(),
        },
        Verdict::Refused {
            problem: nakkash_format::Kind::Invalid,
            path: Some("/work/TB".to_owned()),
            expected: Some("a clean checkout at the record's commit b0".to_owned()),
            reason: "/work/TB: the base tree is at commit c0ffee; expected a clean checkout at the record's commit b0".to_owned(),
        },
        Verdict::CandidateFailed {
            sample: Some("m001".to_owned()),
            index: Some(0),
            reason: Failure::TimedOut,
        },
        Verdict::CandidateFailed {
            sample: Some("m001".to_owned()),
            index: Some(0),
            reason: Failure::OverMemory,
        },
        Verdict::CandidateFailed {
            sample: None,
            index: None,
            reason: Failure::Exited { code: Some(101) },
        },
        Verdict::CandidateFailed {
            sample: Some("m003".to_owned()),
            index: None,
            reason: Failure::Output {
                message: "no draws.json".to_owned(),
            },
        },
    ]
}

/// A report of a first-difference run, every part filled.
fn report() -> EvalReport {
    EvalReport {
        schema: EvalSchema::V1,
        evaluator: build("e0"),
        mode: Mode::FirstDifference,
        base: Some(BaseSide {
            build: build("b0"),
            platform: Platform {
                target: "x86_64-linux".to_owned(),
                simd: "avx2".to_owned(),
                system: Some("glibc 2.36".to_owned()),
                codegen: Some(Hex128(6)),
            },
            record: Hex128(9),
        }),
        candidate: Some(CandidateSide {
            build: Build {
                tree: Some(Hex128(12)),
                ..build("b0")
            },
        }),
        verdict: Verdict::PixelsIdentical,
        frames: Frames {
            total: 40,
            by_reason: [("code".to_owned(), 4), ("unaffected".to_owned(), 36)].into(),
            draw_phase_by_reason: [("code".to_owned(), 2), ("unaffected".to_owned(), 38)].into(),
            drawn: 7,
            audited: 3,
            audit_picked: 3,
            audit_seed: 42,
            differing: 0,
            drawn_whole: false,
        },
        checked_threads: vec![1, 2, 2],
        limits: LimitPolicy {
            time_factor: 5.0,
            time_floor_s: 30.0,
            memory_factor: 2.0,
        },
        time: Time {
            phases: vec![Phase {
                phase: "prepare".to_owned(),
                wall_s: 20.5,
                core_s: 80.25,
            }],
            passes: vec![Pass {
                threads: Some(1),
                jobs: 2,
                frames: 4,
                candidate_ms: 900.0,
                base_ms: 1000.0,
                ratio: Some(0.9),
            }],
            against: Some(Against::Interleaved(Interleaved {
                threads: 2,
                rounds: 1,
                jobs: 2,
                frames: 4,
                by_round: vec![Round {
                    base_ms: 1000.0,
                    candidate_ms: 800.0,
                    ratio: Some(0.8),
                    base_core_s: 2.0,
                    candidate_core_s: 1.5,
                    core_ratio: Some(0.75),
                }],
                by_job: vec![JobTiming {
                    job: "m001/00003".to_owned(),
                    sample: "m001".to_owned(),
                    frames: vec![3, 4],
                    base_ms: 1000.0,
                    candidate_ms: 800.0,
                    ratio: Some(0.8),
                }],
                job_ratio: Some(Percentiles {
                    p10: 0.7,
                    p50: 0.8,
                    p90: 0.9,
                }),
                ratio: Some(0.8),
                core_ratio: Some(0.75),
            })),
        },
        ledger: None,
        caught: None,
    }
}

#[test]
fn every_verdict_has_its_exit_code() {
    let table: Vec<String> = verdicts()
        .iter()
        .map(|v| format!("{} {}", v.exit_code(), serde_json::to_string(v).unwrap()))
        .collect();
    insta::assert_snapshot!(table.join("\n"));
}

#[test]
fn the_report_form_is_pinned_and_reads_back() {
    let report = report();
    insta::assert_snapshot!(serde_json::to_string_pretty(&report).unwrap());
    let dir = scratch("run-report");
    report.write(&dir).unwrap();
    assert_eq!(EvalReport::read(&dir).unwrap(), report);
    for verdict in verdicts() {
        let text = serde_json::to_string(&verdict).unwrap();
        assert_eq!(serde_json::from_str::<Verdict>(&text).unwrap(), verdict);
    }
}

#[test]
fn a_report_of_another_form_is_refused() {
    let dir = scratch("run-report-other");
    let mut value = serde_json::to_value(report()).unwrap();
    value["extra"] = serde_json::json!(1);
    std::fs::write(dir.join(REPORT), value.to_string()).unwrap();
    let error = EvalReport::read(&dir).unwrap_err();
    assert_eq!(error.kind, nakkash_format::Kind::Invalid);
    let mut value = serde_json::to_value(report()).unwrap();
    value["schema"] = serde_json::json!("nakkash.EvalReport.2");
    std::fs::write(dir.join(REPORT), value.to_string()).unwrap();
    assert!(EvalReport::read(&dir).is_err());
}

#[test]
fn percentiles_are_by_nearest_rank() {
    let values: Vec<f64> = (1..=10).map(f64::from).collect();
    assert_eq!(
        Percentiles::of(&values),
        Some(Percentiles {
            p10: 1.0,
            p50: 5.0,
            p90: 9.0
        })
    );
    assert_eq!(Percentiles::of(&[]), None);
}

proptest! {
    /// Reading any bytes as a report never panics.
    #[test]
    fn reading_any_report_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let _ = serde_json::from_slice::<EvalReport>(&bytes);
    }
}
