use std::collections::HashSet;
use std::num::NonZero;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::*;

/// Held while a test sets the process's thread cap, which every fan-out in
/// the process reads.
static MACHINE: Mutex<()> = Mutex::new(());

/// Takes this test's turn at the process's thread cap.
fn machine_turn() -> MutexGuard<'static, ()> {
    MACHINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The process's thread limit as a test set it, put back as it was when
/// dropped, even when the test panics.
struct Limited(Option<NonZero<usize>>);

impl Drop for Limited {
    fn drop(&mut self) {
        nakkash_machine::set_thread_limit(self.0);
    }
}

/// Runs `work` with the process's threads capped at `cap`, then puts the
/// cap back as it was, whether or not `work` panics.
fn capped<R>(cap: usize, work: impl FnOnce() -> R) -> R {
    let _limited = Limited(nakkash_machine::thread_limit());
    nakkash_machine::set_thread_limit(NonZero::new(cap));
    work()
}

/// What `per_pixel` gives on a grid `width` by `height` with each pixel's
/// own coordinates, and the threads that worked it out. Each pixel waits a
/// little, so every thread free to take a run takes one.
fn worked(width: u16, height: u16) -> (Vec<f32>, HashSet<ThreadId>) {
    let seen = Mutex::new(HashSet::new());
    let values = per_pixel(width, height, |x, y| {
        if x == 0 {
            seen.lock().unwrap().insert(thread::current().id());
            thread::sleep(Duration::from_micros(200));
        }
        [f32::from(x), f32::from(y)]
    });
    (values, seen.into_inner().unwrap())
}

/// A pool of `threads` threads of the test's own, as a render's.
fn pool(threads: usize) -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("a thread pool")
}

#[test]
fn per_pixel_gives_every_pixel_its_own_value_row_by_row() {
    let values = per_pixel(3, 2, |x, y| [f32::from(x), f32::from(y)]);
    let want: Vec<f32> = [0, 0, 1, 0, 2, 0, 0, 1, 1, 1, 2, 1]
        .into_iter()
        .map(|v: u8| f32::from(v))
        .collect();
    assert_eq!(values, want);
}

#[test]
fn per_pixel_of_one_row_gives_it_whole_under_every_cap() {
    let _turn = machine_turn();
    let want: Vec<f32> = (0..5_u8).map(f32::from).collect();
    for cap in [1, 2, 8] {
        let values = capped(cap, || per_pixel(5, 1, |x, _| [f32::from(x)]));
        assert_eq!(values, want, "a cap of {cap}");
    }
}

#[test]
fn per_pixel_of_an_empty_grid_is_empty() {
    assert!(per_pixel(0, 9, |_, _| [1.0]).is_empty());
    assert!(per_pixel(9, 0, |_, _| [1.0]).is_empty());
}

#[test]
fn per_pixel_keeps_to_the_process_thread_cap_on_a_wider_pool() {
    let _turn = machine_turn();
    let wide = pool(8);
    for cap in [1, 2, 3] {
        let (_, threads) = capped(cap, || wide.install(|| worked(40, 64)));
        assert!(
            threads.len() <= cap,
            "{} threads at a cap of {cap}",
            threads.len()
        );
    }
}

#[test]
fn per_pixel_keeps_to_the_process_thread_cap_off_any_pool() {
    let _turn = machine_turn();
    for cap in [1, 2] {
        let (_, threads) = capped(cap, || worked(40, 64));
        assert!(
            threads.len() <= cap,
            "{} threads at a cap of {cap}",
            threads.len()
        );
    }
}

#[test]
fn per_pixel_gives_the_same_values_under_every_cap() {
    let _turn = machine_turn();
    let (reference, _) = capped(1, || worked(37, 23));
    for cap in [2, 3, 7, 23, 64] {
        let (values, _) = capped(cap, || pool(8).install(|| worked(37, 23)));
        assert_eq!(values, reference, "a cap of {cap}");
    }
}
