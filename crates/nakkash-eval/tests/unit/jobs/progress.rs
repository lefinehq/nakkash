//! Unit tests for `src/jobs/progress.rs`: the time left falls as jobs
//! finish at a steady rate, and the line says what is done.

use std::time::Duration;

use super::*;

#[test]
fn the_eta_falls_as_jobs_finish() {
    let mut progress = Progress::new(5, 1, 40.0);
    assert_eq!(progress.eta(Duration::from_secs(3)), None);
    let mut last = Duration::MAX;
    for second in 1..=4u64 {
        progress.finish(10.0);
        let eta = progress.eta(Duration::from_secs(second * 10)).unwrap();
        assert!(eta < last, "{eta:?} after {last:?}");
        last = eta;
    }
    assert_eq!(last, Duration::ZERO);
}

#[test]
fn the_line_says_jobs_core_seconds_and_time_left() {
    let mut progress = Progress::new(340, 5, 4567.0);
    for _ in 0..7 {
        progress.finish(17.6);
    }
    assert_eq!(
        progress.line(Duration::from_secs(63)),
        "jobs 12/340 (5 resumed), core-s 123/4567, 1m 03s, eta 37m 52s"
    );
    assert_eq!(
        Progress::new(2, 0, 4.0).line(Duration::from_secs(3)),
        "jobs 0/2, core-s 0/4, 3s, eta unknown"
    );
}
