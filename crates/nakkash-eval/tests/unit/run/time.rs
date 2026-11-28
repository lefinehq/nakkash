//! Unit tests for `src/run/time.rs`: which binary draws first and the
//! A C C A order, that the ratio sums frames, not jobs, and that a ratio
//! over a base of no time is none.

use super::*;

#[test]
fn a_and_c_alternate_by_job_and_round() {
    let opens: Vec<Side> = [(0, 0), (1, 0), (0, 1), (1, 1)]
        .iter()
        .map(|&(job, round)| first(job, round))
        .collect();
    assert_eq!(
        opens,
        [Side::Base, Side::Candidate, Side::Candidate, Side::Base]
    );
    use Side::{Base as A, Candidate as C};
    assert_eq!(order(0, 0), [A, C, C, A]);
    assert_eq!(order(1, 0), [C, A, A, C]);
}

/// A job of `frames` frames.
fn job(id: &str, frames: usize) -> PlannedJob {
    PlannedJob {
        id: id.to_owned(),
        sample: "m001".to_owned(),
        frames: (0..frames).collect(),
        threads: 2,
        mem_mib: None,
        recorded_s: None,
        peak_mib: 0,
        class: crate::plan::order::Class::Code,
        priority: 0.0,
    }
}

#[test]
fn the_ratio_sums_frames_not_jobs() {
    let took = |ms: f64, core_s: f64, frames: usize| Took { ms, core_s, frames };
    // A long job twice as fast and a short one twice as slow: the mean of
    // job ratios would be 1.25, the frames' sum says 0.6.
    let pairs = [
        PairTook {
            round: 0,
            job: 0,
            base: took(1000.0, 4.0, 3),
            candidate: took(500.0, 2.0, 3),
        },
        PairTook {
            round: 0,
            job: 1,
            base: took(100.0, 1.0, 1),
            candidate: took(200.0, 1.0, 1),
        },
    ];
    let jobs = [job("m001/00000", 3), job("m001/00003", 1)];
    let sums = sums(&pairs, 2, 1, &jobs);
    assert_eq!(sums.ratio, Some(700.0 / 1100.0));
    assert_eq!(sums.core_ratio, Some(3.0 / 5.0));
    assert_eq!(sums.frames, 4);
    let percentiles = sums.job_ratio.unwrap();
    assert_eq!((percentiles.p10, percentiles.p90), (0.5, 2.0));
    assert_eq!(sums.by_round.len(), 1);
    let by_job: Vec<(&str, Option<f64>)> = sums
        .by_job
        .iter()
        .map(|j| (j.job.as_str(), j.ratio))
        .collect();
    assert_eq!(
        by_job,
        [("m001/00000", Some(0.5)), ("m001/00003", Some(2.0))]
    );
}

#[test]
fn a_ratio_over_a_base_of_no_time_is_none() {
    let none = Took::default();
    let pairs = [PairTook {
        round: 0,
        job: 0,
        base: none,
        candidate: Took {
            ms: 5.0,
            core_s: 1.0,
            frames: 1,
        },
    }];
    let sums = sums(&pairs, 2, 1, &[job("m001/00000", 1)]);
    assert_eq!(
        (sums.ratio, sums.core_ratio, sums.job_ratio),
        (None, None, None)
    );
    assert_eq!(sums.by_round[0].ratio, None);
    assert_eq!(sums.by_job[0].ratio, None);
}
