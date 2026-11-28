//! Work on a few items at once, on no more threads than the process's cap
//! ([`crate::threads`], [D90]).
//!
//! For work that is not drawing, such as resampling a sound's channels:
//! one item a thread would start as many threads as there are items,
//! whatever `--threads` said. [`map`] cuts the items into at most as many
//! runs as the cap, and works them where the caller is:
//!
//! - called from a thread of a pool, such as a render's while it loads a
//!   sound for a frame, on that pool: no thread is started, and a busy
//!   pool works the runs on the caller's thread;
//! - called from any other thread, one run a scoped thread of its own, the
//!   first on the caller's, so the cap holds counting the caller.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

use rayon::prelude::*;

/// `work` on every item of `items`, the results in the items' order, on at
/// most [`crate::threads`] threads counting the caller's: on the caller's
/// pool when it is a pool's thread.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_on(items, crate::threads(), work)
}

/// [`map`] on at most `threads` threads counting the caller's: runs of
/// whole items, as even as they divide, one run a task.
fn map_on<T: Sync, R: Send>(items: &[T], threads: usize, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let run = items.len().div_ceil(threads.max(1)).max(1);
    let each = |run: &[T]| run.iter().map(&work).collect::<Vec<R>>();
    let runs: Vec<Vec<R>> = match rayon::current_thread_index() {
        Some(_) => items.par_chunks(run).map(each).collect(),
        None => on_scoped_threads(items.chunks(run), each),
    };
    runs.into_iter().flatten().collect()
}

/// `each` of `runs`, in order: the first on the caller's thread, every
/// other on a scoped thread of its own; a run's panic reaches the caller.
fn on_scoped_threads<'a, T: Sync + 'a, R: Send>(
    mut runs: impl Iterator<Item = &'a [T]>,
    each: impl Fn(&'a [T]) -> Vec<R> + Sync,
) -> Vec<Vec<R>> {
    let Some(first) = runs.next() else {
        return Vec::new();
    };
    let each = &each;
    std::thread::scope(|scope| {
        let others: Vec<_> = runs.map(|run| scope.spawn(move || each(run))).collect();
        let mut done = vec![each(first)];
        for other in others {
            done.push(
                other
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            );
        }
        done
    })
}

#[cfg(test)]
#[path = "../tests/unit/fan.rs"]
mod tests;
