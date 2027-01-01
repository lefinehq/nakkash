use rstest::rstest;

use super::super::BIG;
use super::super::class::class_of;
use super::*;

const MIB: u64 = 1 << 20;

#[rstest]
#[case::room_for_it(0, MIB, 2 * MIB, Some(MIB))]
#[case::exactly_the_room(MIB, MIB, 2 * MIB, Some(2 * MIB))]
#[case::one_byte_past(MIB, MIB + 1, 2 * MIB, None)]
#[case::no_room_at_all(0, MIB, 0, None)]
#[case::already_past_a_lowered_room(3 * MIB, MIB, 2 * MIB, None)]
#[case::no_overflow(u64::MAX - 1, MIB, u64::MAX, None)]
fn a_block_is_kept_only_inside_the_room(
    #[case] kept: u64,
    #[case] bytes: u64,
    #[case] room: u64,
    #[case] raised_to: Option<u64>,
) {
    assert_eq!(raised(kept, bytes, room), raised_to);
}

#[rstest]
#[case::freed_now(5, 5, 2, false)]
#[case::idle_the_ticks(7, 5, 2, false)]
#[case::idle_past_them(8, 5, 2, true)]
#[case::no_ticks_kept(6, 5, 0, true)]
#[case::freed_after_a_tick_read(5, 6, 2, false)]
fn a_block_is_stale_once_idle_past_the_ticks(
    #[case] now: u64,
    #[case] freed: u64,
    #[case] after: u64,
    #[case] is_stale: bool,
) {
    assert_eq!(stale(now, freed, after), is_stale);
}

#[test]
fn poison_is_none_until_set_then_a_byte_or_none() {
    let _turn = turn();
    // No variable of the environment is read: none until set.
    assert_eq!(poison(), None);
    for byte in [Some(0x00), Some(0x7F), Some(0xFF), None] {
        set_poison(byte);
        assert_eq!(poison(), byte);
    }
}

#[test]
fn a_store_without_a_keep_function_has_no_room() {
    // The library's own tests never register one.
    assert_eq!(room(), 0);
}

#[test]
fn every_class_starts_empty() {
    let _turn = turn();
    assert!(FREE.iter().all(|class| class.lock().is_empty()));
}

/// One test at a time for the tests that read or set the store's own
/// state.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The bytes the allocator maps for a block, as a ledger counts them: a
/// small block is the system allocator's, at its own size; a big one is
/// its class's, where blocks are mapped.
#[cfg(any(unix, windows))]
#[rstest]
#[case::nothing(0, 0)]
#[case::a_byte(1, 1)]
#[case::one_below_big(BIG - 1, BIG - 1)]
#[case::big(BIG, BIG)]
#[case::a_byte_past_big(BIG + 1, BIG + BIG / 16)]
#[case::a_1080p_float_grid(1920 * 1080 * 16, 1920 * 1080 * 16 + 376_832)]
#[case::a_720p_float_grid(1280 * 720 * 16, 15 * BIG - BIG / 2)]
#[case::a_1080p_byte_pixmap(1920 * 1080 * 4, 8 * BIG)]
#[case::past_any_layout(isize::MAX as usize + 1, isize::MAX as usize + 1)]
#[case::the_most_a_size_can_be(usize::MAX, usize::MAX)]
fn a_block_is_counted_at_the_bytes_mapped_for_it(#[case] size: usize, #[case] bytes: usize) {
    assert_eq!(class_bytes_of(size), bytes, "{size} bytes");
}

proptest::proptest! {
    #[cfg(any(unix, windows))]
    #[test]
    fn a_big_block_is_counted_at_its_class_s_bytes(size in BIG..=isize::MAX as usize) {
        let bytes = class_bytes_of(size);
        proptest::prop_assert_eq!(bytes, class_bytes(class_of(size)));
        proptest::prop_assert!(bytes >= size && bytes - size <= size / 16);
        // Counted again, the class's bytes are their own.
        proptest::prop_assert_eq!(class_bytes_of(bytes), bytes);
    }

    #[test]
    fn a_small_block_is_counted_at_its_own_size(size in 0..BIG) {
        proptest::prop_assert_eq!(class_bytes_of(size), size);
    }
}
