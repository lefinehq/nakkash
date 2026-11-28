//! [`GivesBack`] counts the big blocks each thread holds ([`held`]): what
//! a frame drawn on a thread costs beyond its grids, counted at the bytes
//! each block is mapped at, kept blocks not included.
//!
//! The counts are each thread's own, so these tests run side by side; each
//! counts only what its own thread takes and gives back.

use std::hint::black_box;

use nakkash_machine::blocks::{self, class_bytes_of};
use nakkash_machine::{BIG, GivesBack, MIB, held};

#[global_allocator]
static ALLOCATOR: GivesBack = GivesBack;

/// The store may keep whatever is freed, so blocks are handed out again
/// and kept between the tests.
fn roomy() -> u64 {
    u64::MAX
}

/// A block of `bytes` bytes, never written: its pages are not touched,
/// but it is held.
fn block(bytes: usize) -> Vec<u8> {
    black_box(Vec::with_capacity(bytes))
}

/// The bytes a block of `bytes` is mapped at, as the count holds it.
fn mapped(bytes: usize) -> u64 {
    class_bytes_of(bytes) as u64
}

#[test]
fn a_thread_counts_the_big_blocks_it_holds_at_their_mapped_bytes() {
    held::start();
    let one = block(BIG);
    let two = block(3 * BIG + 1);
    assert_eq!(held::now(), mapped(BIG) + mapped(3 * BIG + 1));
    drop(one);
    assert_eq!(held::now(), mapped(3 * BIG + 1));
    // The most held at once stays, after a block is let go.
    assert_eq!(held::peak(), mapped(BIG) + mapped(3 * BIG + 1));
    drop(two);
    assert_eq!(held::now(), 0);
}

#[test]
fn zeroed_blocks_are_counted_too() {
    held::start();
    let zeros = black_box(vec![0u8; 2 * BIG]);
    assert_eq!(held::now(), mapped(2 * BIG));
    drop(zeros);
    assert_eq!((held::now(), held::peak()), (0, mapped(2 * BIG)));
}

#[test]
fn small_blocks_are_not_counted() {
    held::start();
    let small: Vec<Vec<u8>> = (0..1024).map(|_| block(BIG / 2)).collect();
    assert_eq!((held::now(), held::peak()), (0, 0));
    drop(small);
}

#[test]
fn a_start_counts_from_nothing_again() {
    let before = block(8 * MIB as usize);
    held::start();
    assert_eq!((held::now(), held::peak()), (0, 0));
    // A block held from before the start, let go after it, takes nothing
    // off what the thread holds since.
    drop(before);
    assert_eq!(held::now(), 0);
    let after = block(2 * BIG);
    assert_eq!(
        (held::now(), held::peak()),
        (mapped(2 * BIG), mapped(2 * BIG))
    );
    drop(after);
}

#[test]
fn another_thread_s_blocks_are_its_own() {
    held::start();
    let theirs = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                held::start();
                let held_there = block(64 * MIB as usize);
                let counted = (held::now(), held::peak());
                drop(held_there);
                counted
            })
            .join()
            .expect("the thread ran")
    });
    assert_eq!(theirs, (mapped(64 << 20), mapped(64 << 20)));
    assert_eq!((held::now(), held::peak()), (0, 0));
}

#[test]
fn a_block_given_back_by_another_thread_stays_counted_where_it_was_taken() {
    held::start();
    let mine = block(4 * BIG);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            held::start();
            drop(mine);
            // Another thread's block takes nothing off this one's count.
            assert_eq!(held::now(), 0);
        });
    });
    assert_eq!(held::now(), mapped(4 * BIG));
    held::start();
}

#[test]
fn a_block_resized_within_its_class_is_counted_once() {
    held::start();
    // A mebibyte and a byte, and a sixteenth more, are of one class.
    let mut grown = block(BIG + 1);
    grown.reserve_exact(BIG + BIG / 16);
    assert_eq!(mapped(BIG + BIG / 16), mapped(BIG + 1), "one class");
    assert_eq!(
        (held::now(), held::peak()),
        (mapped(BIG + 1), mapped(BIG + 1))
    );
    drop(grown);
}

#[test]
fn a_block_moved_to_another_class_is_counted_at_its_new_class() {
    held::start();
    let mut grown = block(BIG);
    grown.reserve_exact(4 * BIG);
    assert_eq!(held::now(), mapped(4 * BIG));
    // Moved by the system, or copied into a new block before the old one
    // is let go: never more than both at once.
    let peak = held::peak();
    assert!(
        peak >= mapped(4 * BIG) && peak <= mapped(4 * BIG) + mapped(BIG),
        "{peak}"
    );
    drop(grown);
    assert_eq!(held::now(), 0);
}

#[test]
fn blocks_the_store_keeps_are_not_held_and_blocks_it_hands_out_are() {
    blocks::set_keep(roomy);
    held::start();
    let freed = block(6 * BIG);
    drop(freed);
    assert_eq!(
        held::now(),
        0,
        "a kept block is the store's, not the thread's"
    );
    let again = block(6 * BIG);
    assert_eq!(held::now(), mapped(6 * BIG));
    drop(again);
    assert_eq!(held::peak(), mapped(6 * BIG));
}

#[test]
fn a_block_lent_to_a_shared_drawing_is_not_the_thread_s_own_until_taken_back() {
    held::start();
    let drawing = block(8 * BIG);
    held::shared(mapped(8 * BIG));
    assert_eq!(held::now(), 0, "lent to something shared");
    let working = block(2 * BIG);
    // The most held counts the drawing once, when it was made, and the
    // working block beside nothing it lent.
    assert_eq!(held::peak(), mapped(8 * BIG));
    held::unshared(mapped(8 * BIG));
    assert_eq!(held::now(), mapped(8 * BIG) + mapped(2 * BIG));
    assert_eq!(
        held::peak(),
        mapped(8 * BIG),
        "taking it back is no new peak"
    );
    drop(drawing);
    drop(working);
    assert_eq!(held::now(), 0);
}
