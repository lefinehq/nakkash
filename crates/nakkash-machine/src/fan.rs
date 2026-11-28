//! Work on a few items at once, on no more threads than the process's cap
//! ([`crate::threads`], [D90]).
//!
//! For work that is not drawing, which runs on the thread pool of the
//! render instead: one item a thread would start as many threads as there
//! are items, whatever `--threads` said. [`map`] cuts the items into at
//! most as many runs as the cap and works each run on a thread of its own,
//! the first on the caller's, so the cap holds counting the caller.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

/// `work` on every item of `items`, the results in the items' order, on at
/// most [`crate::threads`] threads counting the caller's.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_on(items, crate::threads(), work)
}

/// [`map`] on at most `threads` threads counting the caller's: runs of
/// whole items, as even as they divide, one run a thread, the first worked
/// on the caller's thread while the others run.
fn map_on<T: Sync, R: Send>(items: &[T], threads: usize, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let run = items.len().div_ceil(threads.max(1)).max(1);
    let mut runs = items.chunks(run);
    let Some(first) = runs.next() else {
        return Vec::new();
    };
    let work = &work;
    let each = move |run: &[T]| run.iter().map(work).collect::<Vec<R>>();
    std::thread::scope(|scope| {
        let others: Vec<_> = runs.map(|run| scope.spawn(move || each(run))).collect();
        let mut results = each(first);
        for other in others {
            let done = other
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            results.extend(done);
        }
        results
    })
}

#[cfg(test)]
#[path = "../tests/unit/fan.rs"]
mod tests;
