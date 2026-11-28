//! Unit tests for `src/fan.rs`: the results come in the items' order, on
//! no more threads than the cap counting the caller's, whatever the cap.

use std::collections::HashSet;
use std::num::NonZero;
use std::sync::Mutex;
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::*;

/// The squares of `items` worked out by [`map_on`] on at most `threads`
/// threads, and the threads that worked them out. Each item waits a
/// little, so every run is still going when the others start.
fn squares(items: &[u32], threads: usize) -> (Vec<u32>, HashSet<ThreadId>) {
    let seen = Mutex::new(HashSet::new());
    let squares = map_on(items, threads, |&n| {
        seen.lock().unwrap().insert(thread::current().id());
        thread::sleep(Duration::from_millis(2));
        n * n
    });
    (squares, seen.into_inner().unwrap())
}

#[test]
fn the_results_come_in_the_items_order_under_every_cap() {
    let items: Vec<u32> = (0..23).collect();
    let want: Vec<u32> = items.iter().map(|n| n * n).collect();
    for threads in [1, 2, 3, 4, 7, 22, 23, 24, 100] {
        assert_eq!(squares(&items, threads).0, want, "{threads} threads");
    }
}

#[test]
fn no_more_threads_work_than_the_cap_counting_the_callers() {
    let items: Vec<u32> = (0..12).collect();
    for threads in [1, 2, 3, 5, 12, 40] {
        let (_, seen) = squares(&items, threads);
        assert!(
            seen.len() <= threads.min(items.len()),
            "{} threads worked at a cap of {threads}",
            seen.len()
        );
    }
}

#[test]
fn a_cap_of_one_works_on_the_callers_thread_alone() {
    let (_, seen) = squares(&[1, 2, 3, 4], 1);
    assert_eq!(seen, HashSet::from([thread::current().id()]));
}

#[test]
fn a_cap_of_zero_is_taken_as_one() {
    let (squares, seen) = squares(&[2, 3], 0);
    assert_eq!(squares, [4, 9]);
    assert_eq!(seen, HashSet::from([thread::current().id()]));
}

#[test]
fn no_items_give_no_results_and_start_no_thread() {
    let started = Mutex::new(0);
    let results: Vec<u32> = map_on(&[] as &[u32], 4, |&n| {
        *started.lock().unwrap() += 1;
        n
    });
    assert!(results.is_empty());
    assert_eq!(*started.lock().unwrap(), 0);
}

#[test]
fn a_panic_in_a_run_reaches_the_caller() {
    let caught = std::panic::catch_unwind(|| {
        map_on(&[1, 2, 3, 4], 4, |&n| {
            assert_ne!(n, 4, "the last item fails");
            n
        })
    });
    assert!(caught.is_err());
}

#[test]
fn map_keeps_to_the_process_thread_limit() {
    let _turn = crate::tests::machine_turn();
    let before = crate::thread_limit();
    crate::set_thread_limit(NonZero::new(2));
    let seen = Mutex::new(HashSet::new());
    let items: Vec<u32> = (0..9).collect();
    let doubled = map(&items, |&n| {
        seen.lock().unwrap().insert(thread::current().id());
        thread::sleep(Duration::from_millis(2));
        n * 2
    });
    crate::set_thread_limit(before);
    assert_eq!(doubled, items.iter().map(|n| n * 2).collect::<Vec<_>>());
    assert!(seen.into_inner().unwrap().len() <= 2);
}
