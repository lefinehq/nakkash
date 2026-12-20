//! Unit tests for `src/plan/mod.rs`: heavy frames are jobs alone on more
//! threads, light frames group by sample in index order, a sample that hit
//! its budget is drawn and admitted with more memory, and a first
//! difference runs by class, then evidence per second.

use std::collections::BTreeMap;

use pretty_assertions::assert_eq;

use super::*;
use crate::history::SampleHistory;

/// The box's profile: 7 slots of 2 threads, heavy frames on 7.
const BOX: Policy = Policy {
    slots: 7,
    threads: 2,
    heavy_threads: 7,
    heavy_cost_s: 60.0,
    quantum_s: 10.0,
    mem_cap_mib: 30 * 1024,
    big_mem_mib: 8192,
    fixed_threads: None,
    order: Order::Longest,
};

/// Frame `index` of `sample`, of `class`, costing `cost_s`.
fn frame(sample: &str, index: usize, class: Class, cost_s: f64) -> Frame {
    Frame {
        frame: FrameRef {
            sample: sample.to_owned(),
            index,
        },
        class,
        cost_s: Some(cost_s),
        priority: 0.0,
    }
}

/// Each job's id, frames and threads.
fn shapes(jobs: &[PlannedJob]) -> Vec<(String, Vec<usize>, usize)> {
    jobs.iter()
        .map(|j| (j.id.clone(), j.frames.clone(), j.threads))
        .collect()
}

#[test]
fn a_heavy_frame_is_a_job_alone_with_more_threads() {
    let frames = [
        frame("m001", 0, Class::Code, 4.0),
        frame("m001", 1, Class::Code, 181.0),
        frame("m001", 2, Class::Code, 4.0),
    ];
    let jobs = jobs(&frames, &History::default(), &BOX);
    assert_eq!(
        shapes(&jobs),
        [
            ("m001/00001".to_owned(), vec![1], 7),
            ("m001/00000".to_owned(), vec![0, 2], 2),
        ]
    );
    assert_eq!(jobs[0].recorded_s, Some(181.0));
    // A check pass draws the heavy frame on its own count too.
    let pass = Policy {
        fixed_threads: Some(1),
        ..BOX
    };
    let threads: Vec<usize> = super::jobs(&frames, &History::default(), &pass)
        .iter()
        .map(|j| j.threads)
        .collect();
    assert_eq!(threads, [1, 1]);
}

#[test]
fn light_frames_group_by_sample_in_index_order() {
    let frames = [
        frame("m002", 3, Class::Code, 6.0),
        frame("m001", 2, Class::Code, 3.0),
        frame("m001", 0, Class::Code, 4.0),
        frame("m002", 1, Class::Code, 6.0),
        frame("m001", 5, Class::Code, 4.0),
        frame("m001", 7, Class::Code, 1.0),
        frame("m001", 9, Class::Audit, 1.0),
    ];
    let mut jobs = jobs(&frames, &History::default(), &BOX);
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(
        shapes(&jobs),
        [
            ("m001/00000".to_owned(), vec![0, 2, 5], 2),
            ("m001/00007".to_owned(), vec![7], 2),
            ("m001/00009".to_owned(), vec![9], 2),
            ("m002/00001".to_owned(), vec![1, 3], 2),
        ]
    );
    assert_eq!(jobs[0].recorded_s, Some(11.0));
    assert_eq!(jobs[2].class, Class::Audit);
    // A frame the record does not hold leaves its job's cost unknown.
    let unknown = Frame {
        cost_s: None,
        ..frame("m003", 0, Class::Sample, 0.0)
    };
    let jobs = super::jobs(&[unknown], &History::default(), &BOX);
    assert_eq!(jobs[0].recorded_s, None);
}

#[test]
fn a_budget_bound_sample_gets_more_memory_and_is_admitted_for_it() {
    let history = History {
        samples: BTreeMap::from([
            (
                "m001".to_owned(),
                SampleHistory {
                    peak_rss_mib: BTreeMap::from([(2, 900)]),
                    budget_hit: true,
                    ..SampleHistory::default()
                },
            ),
            (
                "m002".to_owned(),
                SampleHistory {
                    peak_rss_mib: BTreeMap::from([(2, 700)]),
                    ..SampleHistory::default()
                },
            ),
        ]),
        ..History::default()
    };
    let frames = [
        frame("m001", 0, Class::Code, 1.0),
        frame("m002", 0, Class::Code, 2.0),
    ];
    let jobs = jobs(&frames, &history, &BOX);
    let memory: Vec<(&str, Option<u64>, u64)> = jobs
        .iter()
        .map(|j| (j.sample.as_str(), j.mem_mib, j.peak_mib))
        .collect();
    assert_eq!(memory, [("m002", None, 700), ("m001", Some(8192), 8192)]);
}

#[test]
fn first_difference_orders_by_exposure_per_second() {
    let evidence = Policy {
        order: Order::Evidence,
        quantum_s: 0.0,
        ..BOX
    };
    let with = |mut frame: Frame, priority: f64| {
        frame.priority = priority;
        frame
    };
    let frames = [
        // Much exposure, but slow.
        with(frame("m001", 0, Class::Code, 50.0), 0.2),
        // Little exposure, but fast: more evidence per second.
        with(frame("m001", 1, Class::Code, 1.0), 2.0),
        with(frame("m002", 0, Class::Code, 4.0), 1.0),
        // The audit comes last, whatever its cost.
        with(frame("m003", 0, Class::Audit, 0.1), 0.0),
        // A frame whose lists differ comes first.
        with(frame("m004", 0, Class::Identity, 30.0), 0.0),
        with(frame("m005", 0, Class::Global, 0.5), 0.0),
    ];
    let order: Vec<String> = jobs(&frames, &History::default(), &evidence)
        .into_iter()
        .map(|j| j.id)
        .collect();
    assert_eq!(
        order,
        [
            "m004/00000",
            "m001/00001",
            "m002/00000",
            "m001/00000",
            "m005/00000",
            "m003/00000"
        ]
    );
    // A ledger run takes the same jobs longest first.
    let longest: Vec<String> = jobs(
        &frames,
        &History::default(),
        &Policy {
            quantum_s: 0.0,
            ..BOX
        },
    )
    .into_iter()
    .map(|j| j.id)
    .collect();
    assert_eq!(
        longest,
        [
            "m001/00000",
            "m004/00000",
            "m002/00000",
            "m001/00001",
            "m005/00000",
            "m003/00000"
        ]
    );
}
