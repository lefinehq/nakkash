//! Unit tests for `src/jobs/admission.rs`: the longest job that fits
//! starts, within the slots, the threads cap, the memory cap and the
//! floor; when nothing runs, the longest starts whatever it predicts.

use std::num::NonZero;
use std::path::PathBuf;

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// A job `id` of `cost` core-seconds peaking at `peak_mib`, on one
/// thread.
fn job(id: &str, cost: f64, peak_mib: u64) -> Job {
    wide(id, cost, peak_mib, 1)
}

/// A job `id` of `cost` core-seconds peaking at `peak_mib`, on `threads`.
fn wide(id: &str, cost: f64, peak_mib: u64, threads: usize) -> Job {
    Job {
        id: id.to_owned(),
        argv: Vec::new(),
        env: Vec::new(),
        cost,
        threads,
        peak_mib,
        output: PathBuf::new(),
        log: PathBuf::new(),
        limits: super::super::Limits::default(),
        dir: None,
        unset: Vec::new(),
    }
}

/// Two slots, a 10 GiB cap and a 1 GiB floor.
const POLICY: Policy = Policy {
    slots: 2,
    threads_cap: None,
    mem_cap_mib: 10_240,
    floor_mib: 1024,
    fail_fast: false,
    halt: false,
    start: super::super::Start::LongestFirst,
};

#[test]
fn jobs_are_ordered_longest_first_then_by_id() {
    let mut jobs = vec![job("b", 1.0, 0), job("c", 3.0, 0), job("a", 1.0, 0)];
    longest_first(&mut jobs);
    let ids: Vec<&str> = jobs.iter().map(|j| j.id.as_str()).collect();
    assert_eq!(ids, ["c", "a", "b"]);
}

#[rstest]
#[case::nothing_runs_the_longest_starts(Running::default(), Reading { available_mib: Some(0), pressed: true }, Some(0))]
#[case::the_longest_that_fits(Running { jobs: 1, threads: 1, peak_mib: 6144, settling_mib: 0 }, Reading::default(), Some(1))]
#[case::none_fits_the_cap(Running { jobs: 1, threads: 1, peak_mib: 9216, settling_mib: 0 }, Reading::default(), None)]
#[case::slots_full(Running { jobs: 2, threads: 2, peak_mib: 0, settling_mib: 0 }, Reading::default(), None)]
#[case::under_pressure(Running { jobs: 1, threads: 1, peak_mib: 0, settling_mib: 0 }, Reading { available_mib: None, pressed: true }, None)]
#[case::above_the_floor(Running { jobs: 1, threads: 1, peak_mib: 0, settling_mib: 0 }, Reading { available_mib: Some(1024 + 2048), pressed: false }, Some(1))]
#[case::settling_below_the_floor(Running { jobs: 1, threads: 1, peak_mib: 1, settling_mib: 1 }, Reading { available_mib: Some(1024 + 2048), pressed: false }, None)]
#[case::settled_above_the_floor(Running { jobs: 1, threads: 1, peak_mib: 1, settling_mib: 0 }, Reading { available_mib: Some(1024 + 2048), pressed: false }, Some(1))]
#[case::below_the_floor(Running { jobs: 1, threads: 1, peak_mib: 0, settling_mib: 0 }, Reading { available_mib: Some(1024 + 2047), pressed: false }, None)]
fn the_longest_job_that_fits_starts(
    #[case] running: Running,
    #[case] reading: Reading,
    #[case] start: Option<usize>,
) {
    let pending = [job("big", 9.0, 8192), job("small", 2.0, 2048)];
    assert_eq!(next(&pending, running, &POLICY, reading), start);
}

/// Ten threads among four slots: jobs of 10, 4 and 1 threads.
const TEN: Policy = Policy {
    slots: 4,
    threads_cap: NonZero::new(10),
    mem_cap_mib: u64::MAX,
    floor_mib: 0,
    ..POLICY
};

/// A job's threads count against the cap beside the running jobs'; one
/// wider than the cap starts only when nothing runs, alone.
#[rstest]
#[case::nothing_runs_the_widest_starts(0, 0, Some(0))]
#[case::a_one_thread_job_beside_nine(1, 9, Some(2))]
#[case::the_four_thread_job_beside_six(1, 6, Some(1))]
#[case::nothing_beside_ten(1, 10, None)]
#[case::past_the_cap_after_a_wide_job(1, 14, None)]
fn threads_count_against_the_cap(
    #[case] jobs: usize,
    #[case] threads: usize,
    #[case] start: Option<usize>,
) {
    let pending = [
        wide("production", 9.0, 0, 14),
        wide("four", 5.0, 0, 4),
        wide("one", 2.0, 0, 1),
    ];
    let running = Running {
        jobs,
        threads,
        peak_mib: 0,
        settling_mib: 0,
    };
    assert_eq!(next(&pending, running, &TEN, Reading::default()), start);
}

/// With no cap, threads are not counted.
#[test]
fn no_threads_cap_counts_no_threads() {
    let pending = [wide("production", 9.0, 0, 14)];
    let running = Running {
        jobs: 1,
        threads: 1000,
        peak_mib: 0,
        settling_mib: 0,
    };
    assert_eq!(
        next(&pending, running, &POLICY, Reading::default()),
        Some(0)
    );
}

/// The cap a run takes when none is given: the slots times the widest
/// job's threads, so the threads never hold a job back.
#[rstest]
#[case::given(Some(10), 10)]
#[case::the_slots_times_the_widest(None, 4 * 14)]
fn the_default_cap_is_the_slots_times_the_widest_job(
    #[case] given: Option<usize>,
    #[case] cap: usize,
) {
    let jobs = [
        wide("a", 1.0, 0, 1),
        wide("b", 1.0, 0, 14),
        wide("c", 1.0, 0, 4),
    ];
    let policy = Policy {
        threads_cap: given.and_then(NonZero::new),
        ..TEN
    };
    assert_eq!(threads_cap(&policy, &jobs), cap);
    assert_eq!(threads_cap(&policy, &[]), given.unwrap_or(4));
}

proptest! {
    /// For any widths, the running jobs' threads stay within the cap,
    /// unless one job wider than it runs alone, and each job started is
    /// the longest of those that fit.
    #[test]
    fn the_running_threads_stay_within_the_cap(
        jobs in prop::collection::vec((0.0f64..100.0, 1usize..16), 1..24),
        cap in 1usize..16,
        finishes in prop::collection::vec(any::<bool>(), 0..64),
    ) {
        let policy = Policy { threads_cap: NonZero::new(cap), ..TEN };
        let mut pending: Vec<Job> = jobs.iter().enumerate().map(|(i, &(cost, threads))| wide(&format!("{i:02}"), cost, 0, threads)).collect();
        longest_first(&mut pending);
        let mut running: Vec<Job> = Vec::new();
        let mut finishes = finishes.into_iter();
        while !pending.is_empty() {
            let threads: usize = running.iter().map(|j| j.threads).sum();
            let now = Running { jobs: running.len(), threads, peak_mib: 0, settling_mib: 0 };
            match next(&pending, now, &policy, Reading::default()) {
                Some(index) => {
                    let fitting = pending.iter().filter(|j| now.jobs == 0 || threads + j.threads <= cap);
                    let best = fitting.map(|j| j.cost).fold(f64::MIN, f64::max);
                    prop_assert!(pending[index].cost >= best);
                    running.push(pending.remove(index));
                    let threads: usize = running.iter().map(|j| j.threads).sum();
                    prop_assert!(threads <= cap || running.len() == 1);
                    prop_assert!(running.len() <= policy.slots);
                }
                None => {
                    prop_assert!(!running.is_empty());
                    match finishes.next().unwrap_or(false) {
                        true => running.remove(0),
                        false => running.pop().unwrap(),
                    };
                }
            }
        }
    }

    /// For any costs and peaks, each job started has the highest cost
    /// among the pending jobs that fit when it starts.
    #[test]
    fn the_start_order_is_longest_first_among_jobs_that_fit(
        jobs in prop::collection::vec((0.0f64..100.0, 0u64..12_288), 1..24),
        finishes in prop::collection::vec(any::<bool>(), 0..64),
    ) {
        let mut pending: Vec<Job> = jobs.iter().enumerate().map(|(i, &(cost, peak))| job(&format!("{i:02}"), cost, peak)).collect();
        longest_first(&mut pending);
        let mut running: Vec<Job> = Vec::new();
        let mut finishes = finishes.into_iter();
        while !pending.is_empty() {
            let now = Running { jobs: running.len(), threads: running.len(), peak_mib: running.iter().map(|j| j.peak_mib).sum(), settling_mib: 0 };
            match next(&pending, now, &POLICY, Reading::default()) {
                Some(index) => {
                    let fitting = pending.iter().filter(|j| now.jobs == 0 || now.peak_mib + j.peak_mib <= POLICY.mem_cap_mib);
                    let best = fitting.map(|j| j.cost).fold(f64::MIN, f64::max);
                    prop_assert!(pending[index].cost >= best);
                    running.push(pending.remove(index));
                }
                // Something runs, so a job ends: the first or the last.
                None => {
                    prop_assert!(!running.is_empty());
                    match finishes.next().unwrap_or(false) {
                        true => running.remove(0),
                        false => running.pop().unwrap(),
                    };
                }
            }
        }
    }
}
