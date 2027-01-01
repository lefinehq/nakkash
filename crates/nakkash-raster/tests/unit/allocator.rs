//! The allocator the crate's unit tests run on: [`GivesBack`], with its
//! block store wired to the budget as the engine wires it ([`wired`]), so
//! big grids and byte buffers are handed out again dirty, and poison
//! ([`crate::memory::set_poison`]) reaches every one of them.

use std::sync::Once;

use nakkash_machine::{GivesBack, blocks};

use crate::memory::{self, Store};

#[global_allocator]
static ALLOCATOR: GivesBack = GivesBack;

/// Wires the block store to the budget, once for the process: the ledger
/// counts what the store keeps, and the store keeps what the budget's room
/// allows.
pub(crate) fn wired() {
    static WIRED: Once = Once::new();
    WIRED.call_once(|| {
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
    });
}
