//! Unit tests for `src/run/time.rs`: which binary draws first, and that
//! the ratio sums frames, not jobs.

use super::*;

#[test]
fn a_and_c_alternate_by_job_and_round() {
    let order: Vec<Side> = [(0, 0), (1, 0), (0, 1), (1, 1)]
        .iter()
        .map(|&(job, round)| first(job, round))
        .collect();
    assert_eq!(
        order,
        [Side::Base, Side::Candidate, Side::Candidate, Side::Base]
    );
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
    let sums = sums(&pairs, 2, 1, 2);
    assert_eq!(sums.ratio, 700.0 / 1100.0);
    assert_eq!(sums.core_ratio, 3.0 / 5.0);
    assert_eq!(sums.frames, 4);
    assert_eq!((sums.job_ratio.p10, sums.job_ratio.p90), (0.5, 2.0));
    assert_eq!(sums.by_round.len(), 1);
}
