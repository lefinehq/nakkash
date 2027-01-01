//! Unit tests for `src/memory.rs`: the room the block store may keep in,
//! grids written whole in one pass and counted at the bytes mapped for
//! them, and poison passed on to the store.
//!
//! The crate's unit tests run on the block store ([`crate::allocator`]),
//! shared by every test of the process, so these tests read only what is
//! theirs: their own grids, the counts of their own thread, and pure
//! functions.

use nakkash_machine::blocks;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::allocator::wired;

/// A length no other test makes, past the fewest pixels the store keeps.
const ODD: usize = STORED_LEAST + 4_093;

/// What this thread's frame counts as alive now, in bytes.
fn frame_live() -> u64 {
    FRAME.with(|frame| frame.get().0)
}

/// What is beside the big blocks is never read as more than it is: a block
/// mapped or given back while the system was asked counts as mapped.
#[rstest]
#[case::nothing_moved(300, 260, 260, 40)]
#[case::one_was_given_back(300, 260, 228, 40)]
#[case::one_was_mapped(268, 228, 260, 8)]
#[case::pages_not_touched_yet(200, 260, 260, 0)]
fn what_is_beside_the_blocks(
    #[case] resident: u64,
    #[case] before: u64,
    #[case] after: u64,
    #[case] apart: u64,
) {
    assert_eq!(apart_of(resident, before, after), apart);
}

/// The store may keep the room the grids being worked leave, and nothing
/// while the process holds more than the budget resident.
#[rstest]
#[case::the_room_the_grids_leave(100, 30, false, 70)]
#[case::all_of_it_with_no_grids(100, 0, false, 100)]
#[case::none_with_the_room_worked(100, 100, false, 0)]
#[case::none_with_grids_past_the_room(100, 130, false, 0)]
#[case::none_over_the_resident_budget(100, 30, true, 0)]
#[case::none_without_room(0, 0, false, 0)]
fn blocks_are_kept_in_the_room_the_grids_leave(
    #[case] room: u64,
    #[case] working: u64,
    #[case] none: bool,
    #[case] keep: u64,
) {
    assert_eq!(keep_room_of(room, working, none), keep);
}

proptest! {
    /// Grids being worked and blocks kept in the room they leave never
    /// pass the room together.
    #[test]
    fn grids_and_kept_blocks_stay_in_the_room(room in any::<u64>(), working in any::<u64>()) {
        let keep = keep_room_of(room, working, false);
        prop_assert!(keep <= room);
        prop_assert!(working >= room || working + keep == room);
    }

    /// A grid holds what `make` gave for each index, in order, and a copy
    /// what its maker gave for each pair, however the work is split.
    #[test]
    fn a_grid_holds_what_its_maker_gave(len in 0usize..3000, split in 1usize..700) {
        crate::par::split_in_tests(Some(split));
        let made = grid(len, |i| [i as f32, 0.5, -(i as f32), 1.0]);
        crate::par::split_in_tests(None);
        let want: Vec<Pixel> = (0..len).map(|i| [i as f32, 0.5, -(i as f32), 1.0]).collect();
        prop_assert_eq!(&made, &want);
        crate::par::split_in_tests(Some(split));
        let copied = grid_from(&made, |i, p| [p[0] + 1.0, p[1], p[2], i as f32]);
        crate::par::split_in_tests(None);
        let want: Vec<Pixel> = want.iter().enumerate().map(|(i, p)| [p[0] + 1.0, p[1], p[2], i as f32]).collect();
        prop_assert_eq!(&copied, &want);
        release(made);
        release(copied);
    }
}

#[rstest]
#[case::poison_ff(0xFF)]
#[case::poison_7f(0x7F)]
fn a_big_grid_from_a_poisoned_store_holds_only_what_it_was_made_of(#[case] byte: u8) {
    wired();
    // A block of the grid's class freed with poison, so the grid is made
    // in poison, fresh or from the store.
    set_poison(Some(byte));
    drop(vec![1u8; ODD * 16]);
    let cleared = cleared(ODD);
    let made = grid(ODD, |i| [i as f32; 4]);
    let copied = grid_from(&made, |_, p| *p);
    set_poison(None);
    assert!(cleared.iter().all(|p| p.map(f32::to_bits) == [0; 4]));
    assert!(made.iter().enumerate().all(|(i, p)| *p == [i as f32; 4]));
    assert!(copied == made);
    release(cleared);
    release(made);
    release(copied);
}

#[test]
fn a_big_grid_is_counted_at_its_class_s_bytes_until_released() {
    wired();
    frame_start();
    let before = frame_live();
    let big = cleared(ODD);
    let bytes = blocks::class_bytes_of(ODD * PIXEL_BYTES as usize) as u64;
    assert_eq!(big.len(), ODD);
    // Asked for at the class's whole bytes, which the allocator maps
    // anyway, so the ledger counts what is mapped.
    assert_eq!(big.capacity() as u64 * PIXEL_BYTES, bytes);
    assert_eq!(frame_live() - before, bytes);
    assert_eq!(frame_peak(), frame_live());
    release(big);
    assert_eq!(frame_live(), before);
    assert!(frame_peak() >= bytes);
}

#[test]
fn small_grids_are_left_to_the_allocator_at_their_own_size() {
    wired();
    let before = frame_live();
    let small = grid(STORED_LEAST - 1, |_| [0.0; 4]);
    assert_eq!(small.capacity(), STORED_LEAST - 1);
    assert_eq!(frame_live() - before, bytes_of(STORED_LEAST - 1));
    release(small);
    assert_eq!(frame_live(), before);
}

#[test]
fn a_grid_made_elsewhere_is_counted_at_its_capacity() {
    let before = frame_live();
    let mut data: Vec<Pixel> = Vec::with_capacity(40);
    data.resize(30, [0.0; 4]);
    made(data.capacity());
    assert_eq!(frame_live() - before, bytes_of(40));
    release(data);
    assert_eq!(frame_live(), before);
}

#[test]
fn without_a_store_nothing_is_kept_and_sizes_are_as_asked() {
    let none = Store::NONE;
    assert_eq!((none.kept)(), 0);
    assert_eq!((none.trim)(u64::MAX), 0);
    assert_eq!((none.bytes)(ODD * 16 + 1), ODD * 16 + 1);
    (none.tick)();
    (none.settle)();
    (none.poison)(Some(0xFF));
}

/// A drawing kept for later uses is the frame's working memory while it
/// is drawn, then a share the budget counts on its own: it leaves the
/// frame's live grids and the allocator's count of the thread's blocks,
/// and the most the frame kept is counted apart. Taken back to be let go,
/// it comes back to both without raising their most.
#[test]
fn a_kept_drawing_leaves_the_frame_s_working_grids_for_its_own_share() {
    wired();
    frame_start();
    nakkash_machine::held::start();
    let drawing = cleared(ODD);
    let bytes = drawing.capacity() as u64 * PIXEL_BYTES;
    assert_eq!(nakkash_machine::held::now(), bytes);
    keep(bytes, At::Host, true);
    assert_eq!((frame_live(), frame_kept_peak()), (0, bytes));
    assert_eq!(nakkash_machine::held::now(), 0);
    let working = cleared(ODD);
    // The frame's most counts the drawing once, as it was drawn, and the
    // grid worked after it beside none of it.
    assert_eq!(frame_peak(), bytes);
    assert_eq!(nakkash_machine::held::peak(), bytes);
    keep(bytes, At::Host, false);
    assert_eq!(frame_live(), 2 * bytes);
    assert_eq!(nakkash_machine::held::now(), 2 * bytes);
    assert_eq!(
        (frame_peak(), nakkash_machine::held::peak()),
        (bytes, bytes)
    );
    release(drawing);
    release(working);
    assert_eq!((frame_live(), nakkash_machine::held::now()), (0, 0));
    assert_eq!(frame_kept_peak(), bytes);
}

/// A drawing kept in the accelerator is no memory of the process: it
/// moves no count of the frame's or the thread's.
#[test]
fn a_drawing_kept_in_the_accelerator_moves_no_count() {
    wired();
    frame_start();
    nakkash_machine::held::start();
    let grid = cleared(ODD);
    let live = frame_live();
    keep(64 << 20, At::Accelerator, true);
    assert_eq!((frame_live(), frame_kept_peak()), (live, 0));
    assert_eq!(nakkash_machine::held::now(), live);
    keep(64 << 20, At::Accelerator, false);
    assert_eq!(frame_live(), live);
    release(grid);
}
