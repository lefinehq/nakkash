//! What the tests that draw on the block store share: [`GivesBack`] as the
//! allocator, the store wired to the budget as the engine wires it, one
//! test at a time, and the ways a test draws: with the store keeping
//! nothing, keeping, and keeping with either poison byte.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use nakkash_machine::{GivesBack, blocks};
use nakkash_raster::memory::{self, Store};

#[global_allocator]
static ALLOCATOR: GivesBack = GivesBack;

/// How the block store serves a draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code, reason = "each test binary draws in the ways it needs")]
pub enum Way {
    /// The store keeps nothing: every big block freed is unmapped.
    Off,
    /// The store keeps what the budget's room allows.
    On,
    /// As [`Way::On`], with every block from `alloc` and every block kept
    /// filled with this byte.
    Poisoned(u8),
}

/// Every way, the unbounded reference's first.
#[allow(dead_code, reason = "each test binary draws in the ways it needs")]
pub const WAYS: [Way; 4] = [Way::Off, Way::On, Way::Poisoned(0xFF), Way::Poisoned(0x7F)];

/// Whether the store keeps nothing ([`Way::Off`]).
static OFF: AtomicBool = AtomicBool::new(false);

/// The keep function: the budget's room, or none while the store is off.
fn keep() -> u64 {
    match OFF.load(Relaxed) {
        true => 0,
        false => memory::keep_room(),
    }
}

/// Sets how the store serves what is drawn next, from an empty store.
pub fn draw_in(way: Way) {
    OFF.store(way == Way::Off, Relaxed);
    memory::set_poison(match way {
        Way::Poisoned(byte) => Some(byte),
        Way::Off | Way::On => None,
    });
    memory::settle();
}

/// One test at a time, with the store wired, empty and on, and the budget
/// as the test found it; dropped, it leaves them so again.
pub struct Turn {
    _turn: MutexGuard<'static, ()>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        draw_in(Way::On);
        memory::set_budget(memory::DEFAULT_BUDGET);
    }
}

/// Takes this test's turn: the budget and the store are the process's.
pub fn turn() -> Turn {
    static TURN: Mutex<()> = Mutex::new(());
    static WIRED: Once = Once::new();
    let turn = Turn {
        _turn: TURN.lock().unwrap_or_else(PoisonError::into_inner),
    };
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
        blocks::set_keep(keep);
        blocks::set_ceiling(memory::block_ceiling);
    });
    draw_in(Way::On);
    turn
}
