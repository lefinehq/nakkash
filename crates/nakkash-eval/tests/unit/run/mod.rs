//! Unit tests for `src/run/mod.rs`: what the run sees differ in a frame
//! called unaffected, the job limits, and the selection's shape.

use rstest::rstest;

use super::*;
use crate::plan::order::Class;

/// A job of frames `frames` of `sample` on `threads`, admitted at 1000 MiB.
fn job(sample: &str, frames: Vec<usize>, threads: usize) -> PlannedJob {
    PlannedJob {
        id: format!("{sample}/00000"),
        sample: sample.to_owned(),
        frames,
        threads,
        mem_mib: None,
        recorded_s: None,
        peak_mib: 1000,
        class: Class::Code,
        priority: 0.0,
    }
}

/// The run's limit factors: 5 × + 30 s, 2 × memory.
const POLICY: LimitPolicy = LimitPolicy {
    time_factor: 5.0,
    time_floor_s: 30.0,
    memory_factor: 2.0,
};

/// A base record drawn on 2 threads: `m001`'s frames took 1 s and 3 s,
/// `m002`'s were measured by `cover` at 7 s on one thread.
fn base() -> Base {
    let platform = nakkash_engine::record::Platform {
        target: "t".to_owned(),
        simd: "s".to_owned(),
        system: Some("x".to_owned()),
        codegen: Some(Hex128(1)),
    };
    let build = Build {
        commit: Some("c".to_owned()),
        tree: None,
        profile: "release".to_owned(),
    };
    let frame = |index: usize, ms: f64| FrameRecord {
        ms: nakkash_engine::record::Times {
            draw: ms,
            coverage: 0.0,
            shown: 0.0,
        },
        index,
        ..recorded()
    };
    let record = SampleRecord {
        schema: nakkash_engine::record::Schema::V1,
        sample: "m001".to_owned(),
        platform: platform.clone(),
        build: build.clone(),
        entry: Hex128(1),
        scene: Hex128(2),
        replay: Hex128(3),
        frames: vec![frame(0, 1000.0), frame(1, 3000.0)],
    };
    let coverage: Coverage = serde_json::from_value(serde_json::json!({
        "schema": "nakkash.Coverage.1",
        "base": build,
        "platform": platform,
        "conditions": [],
        "production_threads": 2,
        "phases": false,
        "table": {"functions": [], "counted": {"count": 0, "hash": "00000000000000000000000000000000"}},
        "samples": {},
    }))
    .unwrap();
    let mut history = History::default();
    history.samples.insert(
        "m002".to_owned(),
        crate::history::SampleHistory {
            frame_core_s: BTreeMap::from([(1, vec![7.0])]),
            ..Default::default()
        },
    );
    Base {
        run: FidelityRun {
            schema: nakkash_engine::record::RunSchema::V1,
            platform,
            build,
            threads: 2,
            samples: BTreeMap::new(),
        },
        records: BTreeMap::from([("m001".to_owned(), record)]),
        pins: BTreeMap::new(),
        coverage,
        history,
        medians: (BTreeMap::from([("m001".to_owned(), 1.0)]), Some(1.0)),
    }
}

/// A job's limit is 5 × its frames' predicted seconds on its threads +
/// 30 s: cover's one-thread seconds when the history has them, else the
/// recorded seconds scaled from the record's 2 threads; a frame the record
/// lacks takes its sample's median.
#[rstest]
#[case::recorded_one_thread("m001", vec![0, 1], 1, 5.0 * 8.0 + 30.0)]
#[case::recorded_two_threads("m001", vec![0, 1], 2, 5.0 * 4.0 + 30.0)]
#[case::recorded_four_threads("m001", vec![0, 1], 4, 5.0 * 2.0 + 30.0)]
#[case::history_one_thread("m002", vec![0], 4, 5.0 * 7.0 + 30.0)]
#[case::unrecorded_frame("m001", vec![5], 2, 5.0 * 1.0 + 30.0)]
fn a_job_may_take_five_times_its_predicted_seconds_and_thirty(
    #[case] sample: &str,
    #[case] frames: Vec<usize>,
    #[case] threads: usize,
    #[case] wall_s: f64,
) {
    let limits = base().job_limits(&job(sample, frames, threads), &POLICY);
    assert_eq!(limits.wall_s, Some(wall_s));
    assert_eq!(limits.resident_mib, Some(2000));
    assert_eq!(super::limits(None, 10, &POLICY).wall_s, None);
}

#[test]
fn a_selection_of_another_shape_is_the_evaluators_fault() {
    let picked = Picked {
        plain: false,
        samples: BTreeMap::from([("m001".to_owned(), vec![Reason::Unaffected])]),
        ..Picked::default()
    };
    assert!(matches!(
        check_shape(&picked, &BTreeMap::new()),
        Err(Stop::Fault(_))
    ));
    let mixed = Picked {
        plain: false,
        samples: BTreeMap::new(),
        ..Picked::default()
    };
    assert!(check_shape(&mixed, &BTreeMap::new()).is_ok());
}

/// Arguments every run can use.
fn args() -> RunArgs {
    RunArgs {
        base: PathBuf::new(),
        base_tree: PathBuf::new(),
        candidate_tree: PathBuf::new(),
        candidate_bin: PathBuf::new(),
        manifest: PathBuf::new(),
        out: PathBuf::new(),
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
        all_threads: 4,
        check_threads: Vec::new(),
        limits: LimitPolicy {
            time_factor: 5.0,
            time_floor_s: 30.0,
            memory_factor: 2.0,
        },
        process_limit_s: None,
        catches: None,
        time: None,
    }
}

/// Each argument no run can use, as it changes the usable ones.
fn wrong(case: &str) -> RunArgs {
    let usable = args();
    let timed = Some(time::TimeArgs {
        against: PathBuf::new(),
        threads: 2,
        rounds: 1,
        slots: 1,
    });
    match case {
        "audit-off" => RunArgs {
            audit_rate: 0.0,
            audit_min: 0,
            ..usable
        },
        "audit-rate-low" => RunArgs {
            audit_rate: 0.005,
            ..usable
        },
        "audit-rate-high" => RunArgs {
            audit_rate: 1.5,
            ..usable
        },
        "audit-rate-nan" => RunArgs {
            audit_rate: f64::NAN,
            ..usable
        },
        "audit-min-low" => RunArgs {
            audit_min: 2,
            ..usable
        },
        "limit-zero" => RunArgs {
            limits: LimitPolicy {
                time_factor: 0.0,
                ..usable.limits
            },
            ..usable
        },
        "process-limit-negative" => RunArgs {
            process_limit_s: Some(-1.0),
            ..usable
        },
        "zero-threads" => RunArgs {
            threads_cap: None,
            all_threads: 0,
            ..usable
        },
        "ledger-check-threads" => RunArgs {
            check_threads: vec![1],
            ..usable
        },
        "ledger-timed" => RunArgs {
            time: timed,
            ..usable
        },
        other => panic!("no case {other}"),
    }
}

/// Every refused argument is an invalid input, with what is expected.
#[rstest]
#[case::audit_off("audit-off")]
#[case::audit_rate_low("audit-rate-low")]
#[case::audit_rate_high("audit-rate-high")]
#[case::audit_rate_nan("audit-rate-nan")]
#[case::audit_min_low("audit-min-low")]
#[case::limit_zero("limit-zero")]
#[case::process_limit_negative("process-limit-negative")]
#[case::zero_threads("zero-threads")]
#[case::ledger_check_threads("ledger-check-threads")]
#[case::ledger_timed("ledger-timed")]
fn arguments_no_run_can_use_are_refused(#[case] case: &str) {
    let error = check_args(&wrong(case)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(error.expected.is_some());
}

#[test]
fn the_audit_may_be_raised() {
    let raised = RunArgs {
        audit_rate: 0.5,
        audit_min: 10,
        ..args()
    };
    assert!(check_args(&raised).is_ok());
    assert!(check_args(&args()).is_ok());
}

#[test]
fn run_error_messages() {
    let cases = [
        "audit-off",
        "audit-min-low",
        "limit-zero",
        "zero-threads",
        "ledger-check-threads",
        "ledger-timed",
    ];
    let messages: Vec<String> = cases
        .iter()
        .map(|c| check_args(&wrong(c)).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(messages.join("\n"));
}

/// An evaluator that failed exits 1, whatever the kind of its diagnostic;
/// a verdict exits with its own code.
#[rstest]
#[case::io(Kind::Io)]
#[case::invalid(Kind::Invalid)]
#[case::conflict(Kind::Conflict)]
fn an_evaluator_failure_exits_1(#[case] kind: Kind) {
    assert_eq!(exit_code(&Err(Diagnostic::new(kind, "stopped"))), 1);
}

/// A base record's frame.
fn recorded() -> FrameRecord {
    FrameRecord {
        index: 0,
        file: "f0001.png".to_owned(),
        time: 0.0,
        ours: Hex128(1),
        bare: Hex128(2),
        shown: None,
        ours_pixels: Hex128(3),
        coverage: Hex128(4),
        shown_mask: None,
        diff: nakkash_engine::FrameDiff {
            file: "f0001.png".to_owned(),
            time: 0.0,
            content: error(),
            drawn: error(),
            union: error(),
        },
        ms: nakkash_engine::record::Times::default(),
    }
}

#[test]
fn an_affected_frame_is_judged_by_its_pixels_an_audit_frame_by_its_lists_too() {
    let recorded = recorded();
    let mut drawn = nakkash_engine::record::DrawnFrame {
        index: 0,
        time: 0.0,
        identities: recorded.identities(),
        ours_pixels: Hex128(3),
        coverage: Hex128(4),
        shown_mask: None,
        ms: nakkash_engine::record::Times::default(),
    };
    drawn.identities.ours = Hex128(9);
    assert!(same_pixels(pixels(&drawn), &recorded));
    assert!(!same_bits(&drawn, &recorded));
    drawn.coverage = Hex128(5);
    assert!(!same_pixels(pixels(&drawn), &recorded));
}

/// An error measure.
fn error() -> nakkash_engine::DiffError {
    nakkash_engine::DiffError {
        pixels: 1,
        mean: 0.5,
        psnr: None,
        failing: 0.0,
    }
}
