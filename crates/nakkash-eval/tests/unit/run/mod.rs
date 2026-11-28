//! Unit tests for `src/run/mod.rs`: what the run sees differ in a frame
//! called unaffected, the job limits, and the selection's shape.

use rstest::rstest;

use super::*;
use crate::plan::order::Class;

/// A job of `recorded_s` admitted at `peak_mib`.
fn job(recorded_s: Option<f64>, peak_mib: u64) -> PlannedJob {
    PlannedJob {
        id: "m001/00000".to_owned(),
        sample: "m001".to_owned(),
        frames: vec![0],
        threads: 2,
        mem_mib: None,
        recorded_s,
        peak_mib,
        class: Class::Code,
        priority: 0.0,
    }
}

#[rstest]
#[case::recorded(Some(10.0), Some(80.0))]
#[case::unrecorded(None, None)]
fn a_job_may_take_five_times_its_record_and_thirty_seconds(
    #[case] recorded_s: Option<f64>,
    #[case] wall_s: Option<f64>,
) {
    let policy = LimitPolicy {
        time_factor: 5.0,
        time_floor_s: 30.0,
        memory_factor: 2.0,
    };
    let limits = limits(&job(recorded_s, 1000), &policy);
    assert_eq!(limits.wall_s, wall_s);
    assert_eq!(limits.resident_mib, Some(2000));
}

#[test]
fn a_selection_of_another_shape_is_the_evaluators_fault() {
    let picked = Picked {
        plain: false,
        samples: BTreeMap::from([("m001".to_owned(), vec![Reason::Unaffected])]),
    };
    assert!(matches!(
        check_shape(&picked, &BTreeMap::new()),
        Err(Stop::Fault(_))
    ));
    let mixed = Picked {
        plain: false,
        samples: BTreeMap::new(),
    };
    assert!(check_shape(&mixed, &BTreeMap::new()).is_ok());
}

#[test]
fn arguments_no_run_can_use_are_refused() {
    let args = RunArgs {
        base: PathBuf::new(),
        base_tree: PathBuf::new(),
        candidate_tree: PathBuf::new(),
        candidate_bin: PathBuf::new(),
        manifest: PathBuf::new(),
        out: PathBuf::new(),
        mode: Mode::Ledger,
        audit_rate: 0.01,
        audit_min: 3,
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
        all_threads: 4,
        check_threads: Vec::new(),
        limits: LimitPolicy {
            time_factor: 5.0,
            time_floor_s: 30.0,
            memory_factor: 2.0,
        },
        time: None,
    };
    assert!(check_args(&args).is_ok());
    let wrong = [
        RunArgs {
            audit_rate: 1.5,
            ..args.clone()
        },
        RunArgs {
            check_threads: vec![1],
            ..args.clone()
        },
        RunArgs {
            limits: LimitPolicy {
                time_factor: 0.0,
                ..args.limits
            },
            ..args.clone()
        },
    ];
    let messages: Vec<String> = wrong
        .iter()
        .map(|a| check_args(a).unwrap_err().to_string())
        .collect();
    insta::assert_snapshot!(messages.join("\n"));
}
