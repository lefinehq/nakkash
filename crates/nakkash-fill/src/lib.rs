//! Vectors written whole in parallel, straight into the room they hold.
//!
//! A frame's grids are made from a block the allocator may hand out dirty
//! ([D90]): every item must be written before anything reads it, and
//! written once, since a grid is tens of mebibytes and made thousands of
//! times a render. Safe Rust can fill a vector's spare room only item by
//! item through an iterator, which checks each item as it goes and does
//! not vectorise: five to eighteen times slower per item than a loop over
//! a slice. [`filled`] and [`filled_from`] write the spare room in chunks
//! on the thread pool, each chunk by a plain loop over its slots, and set
//! the length once every chunk is written.
//!
//! The length is set by the one unsafe call of the crate ([D48]), in one
//! block that says why it is sound. The API is safe: every slot below the
//! length is written by this crate's own loops before the length is set,
//! and a maker that panics leaves the vector empty.
//!
//! [D48]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d48-unsafe-code-lives-only-in-platform-bindings
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

use std::mem::MaybeUninit;

use rayon::prelude::*;

/// Makes `into` hold `len` items, each the one `make` gives for its index,
/// written on the thread pool in chunks of `task` items (at least one).
/// What `into` held is dropped first. Its room is kept when it holds `len`
/// items, so a block asked for at a size is the block written; else it
/// grows.
///
/// A maker that panics leaves `into` empty; the items made before it are
/// leaked, never dropped or read.
pub fn filled<T: Send>(
    into: &mut Vec<T>,
    len: usize,
    task: usize,
    make: impl Fn(usize) -> T + Sync,
) {
    let task = task.max(1);
    write_spare(into, len, |slots| {
        slots
            .par_chunks_mut(task)
            .enumerate()
            .for_each(|(chunk, slots)| {
                let first = chunk * task;
                for (i, slot) in slots.iter_mut().enumerate() {
                    slot.write(make(first + i));
                }
            });
    });
}

/// Makes `into` hold an item for each of `from`, the one `make` gives for
/// its index and its pair, written on the thread pool in chunks of `task`
/// items (at least one), as [`filled`] does: for copies, where indexing
/// the source item by item would check every index.
pub fn filled_from<T: Send, U: Sync>(
    into: &mut Vec<T>,
    from: &[U],
    task: usize,
    make: impl Fn(usize, &U) -> T + Sync,
) {
    let task = task.max(1);
    write_spare(into, from.len(), |slots| {
        slots
            .par_chunks_mut(task)
            .zip(from.par_chunks(task))
            .enumerate()
            .for_each(|(chunk, (slots, pairs))| {
                let first = chunk * task;
                for (i, (slot, pair)) in slots.iter_mut().zip(pairs).enumerate() {
                    slot.write(make(first + i, pair));
                }
            });
    });
}

/// Empties `into`, makes room for `len` items, has `write` write the first
/// `len` slots of its spare room, and sets its length to `len`.
///
/// Private: both callers hand `write` a loop that writes every slot of the
/// slice it is given, in chunks that cover the slice exactly once
/// (`par_chunks_mut`, and `zip` with chunks of a slice of the same length,
/// which pairs every chunk), and `for_each` returns only once every chunk
/// is done, or unwinds.
fn write_spare<T>(into: &mut Vec<T>, len: usize, write: impl FnOnce(&mut [MaybeUninit<T>])) {
    into.clear();
    into.reserve(len);
    write(&mut into.spare_capacity_mut()[..len]);
    // SAFETY: `reserve` made the capacity at least `len`, and `write`
    // initialised every one of the first `len` spare slots (see above);
    // `clear` set the length to 0, so these are exactly the items below the
    // new length, and none was an item still alive. Had a maker panicked,
    // the unwind would have left before this line, with the length 0.
    unsafe { into.set_len(len) };
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
