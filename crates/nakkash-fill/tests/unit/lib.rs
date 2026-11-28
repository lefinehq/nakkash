//! Unit tests for `src/lib.rs`: every item written once, in order, the
//! vector's room kept, and a maker that panics leaves the vector empty.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use proptest::prelude::*;
use rstest::rstest;

use super::*;

proptest! {
    /// Each item is what `make` gave for its index, however the work is
    /// split, and whatever the vector held before.
    #[test]
    fn every_item_is_made_once_in_order(
        held in 0usize..300,
        len in 0usize..3000,
        task in 1usize..700,
    ) {
        let mut into: Vec<u64> = (0..held as u64).map(|i| i ^ 0xdead).collect();
        filled(&mut into, len, task, |i| (i as u64) * 3 + 1);
        let want: Vec<u64> = (0..len as u64).map(|i| i * 3 + 1).collect();
        prop_assert_eq!(into, want);
    }

    /// Each item is what `make` gave for its pair in `from`.
    #[test]
    fn every_item_is_made_from_its_pair(
        from in proptest::collection::vec(any::<u32>(), 0..3000),
        task in 1usize..700,
    ) {
        let mut into = vec![7u64; 5];
        filled_from(&mut into, &from, task, |i, &v| u64::from(v) + i as u64);
        let want: Vec<u64> = from.iter().enumerate().map(|(i, &v)| u64::from(v) + i as u64).collect();
        prop_assert_eq!(into, want);
    }
}

/// The room the vector holds is kept when it is enough, so a block asked
/// for at a size is the block written.
#[rstest]
#[case::exactly(1000, 1000)]
#[case::more_than_needed(4096, 1000)]
#[case::none(0, 0)]
fn the_vector_keeps_its_room(#[case] room: usize, #[case] len: usize) {
    let mut into: Vec<[f32; 4]> = Vec::with_capacity(room);
    let block = into.as_ptr();
    filled(&mut into, len, 64, |_| [0.0; 4]);
    assert_eq!((into.len(), into.capacity()), (len, room));
    if room > 0 {
        assert_eq!(into.as_ptr(), block);
    }
}

/// A vector with too little room grows to hold every item.
#[test]
fn a_vector_too_small_grows() {
    let mut into: Vec<u8> = Vec::with_capacity(3);
    filled(&mut into, 100, 7, |i| i as u8);
    assert_eq!(into, (0..100).map(|i| i as u8).collect::<Vec<_>>());
}

/// An item that counts its drops.
struct Counted(Arc<AtomicUsize>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_add(1, Relaxed);
    }
}

/// A maker that panics leaves the vector empty: the items made before are
/// never dropped twice, never read, and the items it held were dropped
/// once.
#[test]
fn a_maker_that_panics_leaves_the_vector_empty() {
    let drops = Arc::new(AtomicUsize::new(0));
    let mut into: Vec<Counted> = (0..4).map(|_| Counted(Arc::clone(&drops))).collect();
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        filled(&mut into, 500, 16, |i| match i {
            300 => panic!("item 300 cannot be made"),
            _ => Counted(Arc::clone(&drops)),
        });
    }));
    assert!(made.is_err());
    assert!(into.is_empty());
    // The four it held, dropped once each when it was cleared; the items
    // made before the panic are leaked, not dropped.
    assert_eq!(drops.load(Relaxed), 4);
}
