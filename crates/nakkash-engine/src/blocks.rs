//! The allocator's block store, wired to the render budget ([D90]): the
//! budget counts what the store keeps and says how much it may keep, the
//! store goes stale over two rounds of frames, and `NAKKASH_CLOBBER` sets
//! its poison.
//!
//! The store lives in [`nakkash_machine::blocks`], inside the allocator a
//! program installs ([`nakkash_machine::GivesBack`]); the budget in
//! [`nakkash_raster::memory`], which depends on no allocator and is handed
//! the store's functions. A program that installs another allocator gets
//! a store that is never handed a block: the wiring then changes nothing.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

use std::env::{self, VarError};
use std::num::ParseIntError;

use nakkash_machine::blocks;
use nakkash_raster::memory::{self, Store};

/// The environment variable that sets the store's poison: `1` for the byte
/// of all ones, or the byte in hex (`ff`, `7f`). Every block the allocator
/// hands out from `alloc`, and every block the store keeps, is then filled
/// with it, so a drawing that reads what it never wrote changes its bits.
pub const CLOBBER_VAR: &str = "NAKKASH_CLOBBER";

/// Wires the store to the budget, for a session that draws on `threads`
/// threads: the budget counts and trims it, it keeps what the budget's
/// room allows, blocks unused for two rounds of frames go stale, and
/// [`CLOBBER_VAR`] sets its poison. Called once, before the first frame.
pub(crate) fn wire(threads: usize) {
    memory::set_store(Store {
        kept: blocks::kept,
        trim: blocks::trim,
        tick: blocks::tick,
        settle: blocks::settle,
        poison: blocks::set_poison,
        bytes: blocks::class_bytes_of,
    });
    blocks::set_keep(memory::keep_room);
    blocks::set_stale_ticks(stale_ticks(threads));
    match env::var(CLOBBER_VAR) {
        Err(VarError::NotPresent) => {}
        Err(VarError::NotUnicode(value)) => refused(&value.to_string_lossy(), "not text"),
        Ok(value) => match poison_named(&value) {
            Ok(byte) => memory::set_poison(Some(byte)),
            Err(e) => refused(&value, &e.to_string()),
        },
    }
}

/// The poison byte a [`CLOBBER_VAR`] value names: `1` is the byte of all
/// ones, anything else the byte in hex, around any spaces.
///
/// # Errors
/// A value that is neither `1` nor a byte in hex.
pub(crate) fn poison_named(value: &str) -> Result<u8, ParseIntError> {
    match value.trim() {
        "1" => Ok(0xFF),
        hex => u8::from_str_radix(hex, 16),
    }
}

/// How many ticks of the store's clock a kept block may stay unused: a
/// frame started on any of `threads` threads is one tick, so two rounds of
/// frames drawn at once, never fewer than two.
pub(crate) fn stale_ticks(threads: usize) -> u64 {
    2 * threads.max(1) as u64
}

/// Warns that the [`CLOBBER_VAR`] value `value` was ignored, and why.
fn refused(value: &str, reason: &str) {
    tracing::warn!(
        value,
        reason,
        "ignoring {CLOBBER_VAR}, which is neither 1 nor a byte in hex; blocks are not poisoned"
    );
}

/// Lets every block the store keeps go when dropped: held across a job (a
/// render, a fidelity sample), so a process that lives on holds nothing
/// between jobs, however the job ends.
pub(crate) struct Settles;

impl Drop for Settles {
    fn drop(&mut self) {
        memory::settle();
    }
}

#[cfg(test)]
#[path = "../tests/unit/blocks.rs"]
mod tests;
