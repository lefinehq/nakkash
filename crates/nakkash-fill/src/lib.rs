//! Vectors written whole in parallel, straight into the room they hold.
//!
//! A frame's grids are made from a block the allocator may hand out dirty
//! ([D90]): every item must be written before anything reads it, and
//! written once, since a grid is tens of mebibytes and made thousands of
//! times a render. Safe Rust cannot write each item once into a vector's
//! spare room in parallel: it can collect a parallel iterator into it,
//! which pushes item by item with a check on each and does not vectorise
//! (measured at 1.6 to 4 times slower per item than a loop over a slice
//! for clears and copies, and the same for items that cost more to make
//! than to store), or it can fill the vector first and write it again,
//! which writes every item twice. [`filled`] and [`filled_from`] write the
//! spare room in chunks on the thread pool, each chunk by a plain loop over
//! its slots, and set the length once every chunk is written.
//!
//! The length is set by the one unsafe block of the crate ([D48]); the
//! crate denies unsafe code everywhere else. The function that holds it
//! runs the loops itself and takes only a maker that returns items, so it
//! is sound for every maker: every slot below the length is written before
//! the length is set, and a maker that panics leaves the vector empty.
//!
//! [D48]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d48-unsafe-code-lives-only-in-platform-bindings
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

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
    // A pair for each index that holds nothing: a vector of a zero-sized
    // type allocates nothing, and the loops pair each slot with it for free.
    let units = vec![(); len];
    filled_from(into, &units, task, |i, ()| make(i));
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
    let len = from.len();
    into.clear();
    into.reserve(len);
    into.spare_capacity_mut()[..len]
        .par_chunks_mut(task)
        .zip(from.par_chunks(task))
        .enumerate()
        .for_each(|(chunk, (slots, pairs))| {
            let first = chunk * task;
            for (i, (slot, pair)) in slots.iter_mut().zip(pairs).enumerate() {
                slot.write(make(first + i, pair));
            }
        });
    // SAFETY: `reserve` made the capacity at least `len`. The slots and the
    // pairs are both `len` long and cut into chunks of `task`, so `zip`
    // pairs every chunk of slots with one of pairs of the same length, the
    // chunks cover the `len` slots once, and each chunk's loop writes every
    // one of its slots; `for_each` returns only once every chunk is done.
    // `clear` set the length to 0, so the `len` slots are exactly the items
    // below the new length, and none held an item still alive. Had a maker
    // panicked, the unwind would have left before this line, with the
    // length 0.
    #[allow(unsafe_code, reason = "the crate's one unsafe block (D48)")]
    unsafe {
        into.set_len(len);
    }
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
