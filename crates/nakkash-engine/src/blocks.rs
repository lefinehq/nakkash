//! The allocator's block store, wired to the render budget ([D90]): the
//! budget counts what the store keeps and says how much it may keep, the
//! store goes stale over two rounds of frames, and `NAKKASH_CLOBBER` sets
//! its poison.
//!
//! The store lives in [`nakkash_machine::blocks`], inside the allocator a
//! program installs ([`nakkash_machine::GivesBack`]); the budget in
//! [`nakkash_raster::memory`], which depends on no allocator and is handed
//! the store's functions. A program that installs another allocator gets
//! a store that is never handed a block, so nothing is kept; its grids are
//! still asked for and counted at their size class's whole bytes, up to a
//! sixteenth more than their pixels, which it never writes and the budget
//! counts as held.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

use std::env::{self, VarError};
use std::fmt;
use std::num::ParseIntError;

use nakkash_machine::blocks;
use nakkash_raster::memory::{self, Store};

/// The environment variable that sets the store's poison: `1` for the byte
/// of all ones, or the byte in hex (`ff`, `7f`). Every block the allocator
/// hands out from `alloc`, and every block the store keeps, is then filled
/// with it, so a drawing that reads what it never wrote changes its bits.
pub(crate) const CLOBBER_VAR: &str = "NAKKASH_CLOBBER";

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
        shared: |bytes, shared| match shared {
            true => nakkash_machine::held::shared(bytes),
            false => nakkash_machine::held::unshared(bytes),
        },
        mapped: blocks::mapped,
        gave_way: blocks::gave_way,
    });
    blocks::set_keep(memory::keep_room);
    blocks::set_ceiling(memory::block_ceiling);
    threads_set(threads);
    match env::var(CLOBBER_VAR) {
        Err(VarError::NotPresent) => {}
        Err(VarError::NotUnicode(value)) => refused(&value.to_string_lossy(), "not text"),
        Ok(value) => match poison_named(&value) {
            Ok(byte) => memory::set_poison(Some(byte)),
            Err(e) => refused(&value, &e.to_string()),
        },
    }
}

/// Sets how long the store keeps a block unused for a session that draws
/// on `threads` threads: when the store is wired, and whenever the limit
/// of threads changes.
pub(crate) fn threads_set(threads: usize) {
    blocks::set_stale_ticks(stale_ticks(threads));
}

/// Why a [`CLOBBER_VAR`] value names no poison byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refused {
    /// Neither `1` nor a byte in hex.
    NotAByte(ParseIntError),
    /// The byte zero, which zeroed memory holds: a read of memory never
    /// written would not show.
    Zero,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::NotAByte(e) => write!(f, "{e}"),
            Refused::Zero => {
                f.write_str("zero is the byte zeroed memory holds, so poison of it shows nothing")
            }
        }
    }
}

/// The poison byte a [`CLOBBER_VAR`] value names: `1` is the byte of all
/// ones, anything else the byte in hex, around any spaces.
///
/// # Errors
/// A value that is neither `1` nor a byte in hex, or that names zero.
pub(crate) fn poison_named(value: &str) -> Result<u8, Refused> {
    let byte = match value.trim() {
        "1" => Ok(0xFF),
        hex => u8::from_str_radix(hex, 16).map_err(Refused::NotAByte),
    }?;
    match byte {
        0 => Err(Refused::Zero),
        byte => Ok(byte),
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
        "ignoring {CLOBBER_VAR}, which names no poison byte (1, or a byte in hex other than zero); blocks are not poisoned"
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
