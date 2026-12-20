//! Unit tests for `src/plan/history.rs`: a job's peak comes from its
//! sample's history at its thread count, and catches are counted in a
//! file of their own.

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
fn catches_are_counted_in_a_file_of_their_own() {
    let dir = scratch("plan-catch");
    let path = dir.join("catches.json");
    let frame = FrameRef {
        sample: "m002".to_owned(),
        index: 4,
    };
    // An absent file holds no catch.
    let mut catches = Catches::read(&path).unwrap();
    assert_eq!(catches.count(&frame), 0);
    catches.add(&frame);
    catches.add(&frame);
    catches.write(&path).unwrap();
    assert_eq!(Catches::read(&path).unwrap().count(&frame), 2);
    std::fs::write(
        &path,
        r#"{"schema":"nakkash.Catches.1","frames":{},"extra":1}"#,
    )
    .unwrap();
    let error = Catches::read(&path).unwrap_err();
    assert_eq!(error.kind, nakkash_format::Kind::Invalid);
}
