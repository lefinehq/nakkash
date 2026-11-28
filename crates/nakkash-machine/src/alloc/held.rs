//! The big blocks each thread holds: what [`GivesBack`](super::GivesBack)
//! handed it, less what it gave back, counted at the bytes each block is
//! mapped at ([D97]).
//!
//! A render draws a frame on one thread, which makes the frame's buffers
//! (its grids, its 8-bit pixmaps, its masks) even when other threads work
//! its rows. So what a frame holds at most beyond its grids is what its
//! thread held at most between [`start`] and its end ([`peak`]): exact for
//! the blocks the frame's own thread takes and gives back, and for no
//! other thread's, with no reading of the system.
//!
//! What the count does not see, by design:
//! - blocks below [`BIG`](super::BIG), which the system allocator serves:
//!   they are in what the process holds resident, which the budget reads
//!   at every decision;
//! - blocks the store keeps: they are the store's, not the thread's, and
//!   the budget counts them as held on their own;
//! - blocks lent to something shared ([`shared`]), such as drawings a
//!   frame keeps for later uses, which the budget counts as a share of its
//!   own: they count once, at the most held when they were made, and not
//!   beside what the thread holds after;
//! - a block taken before [`start`], or by another thread, and given back
//!   by this one after takes the count down to nothing at most, never
//!   below; so a thread that gives back such blocks while it holds its own
//!   counts less than it holds, by at most the bytes of such blocks it
//!   gives back, as the grids' own count per frame does;
//! - blocks taken on this thread by work of another frame (rows it works
//!   while it waits) count here, and blocks a frame's rows take on other
//!   threads count there: the count is the thread's, and a frame's only as
//!   far as its thread does its work.
//!
//! The count is a thread-local pair of numbers with no destructor, so the
//! allocator reads and writes it without allocating, on every thread, at
//! every moment of its life.
//!
//! [D97]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d97-big-blocks-are-kept-in-one-store-inside-the-budget-and-the-budget-grows-with-the-frames-drawn-at-once

use std::cell::Cell;

/// What a thread holds of big blocks, and the most it held, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Count {
    /// What it holds now.
    pub(crate) now: u64,
    /// The most it held at once since the count started.
    pub(crate) peak: u64,
}

impl Count {
    /// Nothing held, nothing held before.
    pub(crate) const START: Count = Count { now: 0, peak: 0 };

    /// The count after a block of `bytes` was taken.
    pub(crate) fn took(self, bytes: u64) -> Count {
        let now = self.now.saturating_add(bytes);
        Count {
            now,
            peak: self.peak.max(now),
        }
    }

    /// The count after a block of `bytes` was given back: never below
    /// nothing, as the block may have been taken before the count started
    /// or on another thread.
    pub(crate) fn gave(self, bytes: u64) -> Count {
        Count {
            now: self.now.saturating_sub(bytes),
            peak: self.peak,
        }
    }

    /// The count after a block of `bytes` it holds was lent to something
    /// shared, such as a drawing kept for later uses: no longer its own,
    /// and the most held stays.
    pub(crate) fn lent(self, bytes: u64) -> Count {
        self.gave(bytes)
    }

    /// The count after a block of `bytes` lent to something shared was
    /// taken back, to be let go: its own again, without raising the most
    /// held, as it was counted there when it was taken.
    pub(crate) fn back(self, bytes: u64) -> Count {
        Count {
            now: self.now.saturating_add(bytes),
            peak: self.peak,
        }
    }
}

thread_local! {
    /// This thread's count.
    static HELD: Cell<Count> = const { Cell::new(Count::START) };
}

/// Counts a big block of `bytes` taken by this thread.
pub(super) fn took(bytes: usize) {
    HELD.with(|held| held.set(held.get().took(bytes as u64)));
}

/// Counts a big block of `bytes` given back by this thread.
pub(super) fn gave(bytes: usize) {
    HELD.with(|held| held.set(held.get().gave(bytes as u64)));
}

/// Counts `bytes` of big blocks this thread holds as lent to something
/// shared beyond its frame, such as a drawing kept for later uses, which a
/// budget counts on its own: no longer the thread's, and the most it held
/// stays.
pub fn shared(bytes: u64) {
    HELD.with(|held| held.set(held.get().lent(bytes)));
}

/// Counts `bytes` of big blocks lent by [`shared`] as this thread's again,
/// as they are taken back to be let go, without raising the most it held.
pub fn unshared(bytes: u64) {
    HELD.with(|held| held.set(held.get().back(bytes)));
}

/// Starts this thread's count from nothing: a frame starts on it.
pub fn start() {
    HELD.with(|held| held.set(Count::START));
}

/// The bytes of big blocks this thread holds now, of those taken since
/// [`start`].
pub fn now() -> u64 {
    HELD.with(|held| held.get().now)
}

/// The most bytes of big blocks this thread held at once since [`start`]:
/// what the frame it draws held beyond the blocks of other threads. 0 in
/// a program that installs another allocator.
pub fn peak() -> u64 {
    HELD.with(|held| held.get().peak)
}

#[cfg(test)]
#[path = "../../tests/unit/alloc/held.rs"]
mod tests;
