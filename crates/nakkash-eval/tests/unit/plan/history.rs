//! Unit tests for `src/plan/history.rs`: a job's peak comes from its
//! sample's history at its thread count, and a catch is counted in the
//! record's history.

use std::collections::BTreeMap;

use super::*;
use crate::history::SampleHistory;
use crate::support::scratch;

/// A history of `m001`, peaking at 300 MiB on 1 thread and 500 on 4.
fn history() -> History {
    let sample = SampleHistory {
        peak_rss_mib: BTreeMap::from([(1, 300), (4, 500)]),
        budget_hit: true,
        ..SampleHistory::default()
    };
    History {
        samples: BTreeMap::from([("m001".to_owned(), sample)]),
        ..History::default()
    }
}

#[test]
fn a_peak_is_the_samples_at_its_threads_else_its_highest() {
    let history = history();
    assert_eq!(history.peak_mib("m001", 1), 300);
    assert_eq!(history.peak_mib("m001", 2), 500);
    assert_eq!(
        history.peak_mib("m009", 2),
        nakkash_machine::default_budget(2) / nakkash_machine::MIB
    );
    assert!(history.budget_hit("m001") && !history.budget_hit("m009"));
}

#[test]
fn a_catch_is_counted_in_the_records_history() {
    let dir = scratch("plan-catch");
    let frame = FrameRef {
        sample: "m002".to_owned(),
        index: 4,
    };
    record_catch(&dir, &frame).unwrap();
    record_catch(&dir, &frame).unwrap();
    let read = History::read(&dir).unwrap();
    assert_eq!(read.catches(&frame), 2);
    history().write(&dir).unwrap();
    record_catch(&dir, &frame).unwrap();
    let read = History::read(&dir).unwrap();
    assert_eq!(read.catches(&frame), 1);
    assert_eq!(read.peak_mib("m001", 1), 300);
}
