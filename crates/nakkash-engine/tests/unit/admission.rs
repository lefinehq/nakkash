//! Unit tests for `src/admission.rs`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use pretty_assertions::assert_eq;
use rstest::rstest;
use tracing::Subscriber;
use tracing::span::{Attributes, Id};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};

use super::*;
use crate::test_support::with_subscriber;

const MIB: u64 = 1 << 20;

/// An admission under a 1 GiB budget, with 200 MiB held before the frames
/// and frames measured at 80 MiB (100 MiB with the quarter more).
fn admission(beside: u64, resident: u64, kept: u64) -> Admission {
    Admission {
        budget: 1024 * MIB,
        base: 200 * MIB,
        per_frame: Some(80 * MIB),
        beside,
        resident,
        kept,
    }
}

/// The blocks the store keeps are room a frame may take: when a frame
/// could start were they not resident, they are let go down to the room
/// the frame leaves, and what is resident then decides; without kept
/// blocks, the same frames start or wait. Each case gives what is resident
/// after the blocks are let go, as a page reading would show it.
#[rstest]
// Two frames drawn, the store full to the budget, every kept block
// resident: letting 100 MiB of them go leaves the third its room, and the
// store keeps what is left beside it.
#[case::a_full_store_holds_no_frame_back(2, 1024 * MIB, 524 * MIB, 924 * MIB, Some(424 * MIB), true)]
// The same frames without the store: the same answer, the same room.
#[case::the_same_without_the_store(2, 500 * MIB, 0, 500 * MIB, Some(424 * MIB), true)]
// Room for exactly the frame: the store keeps nothing beside it.
#[case::room_for_the_frame_only(2, 924 * MIB, 0, 924 * MIB, Some(0), true)]
// The kept blocks are counted at their mapped bytes, but none of their
// pages is resident: letting 26 MiB of them go gives nothing back, what
// is resident still leaves no room, and the frame waits.
#[case::kept_blocks_not_resident(2, 950 * MIB, 300 * MIB, 950 * MIB, Some(274 * MIB), false)]
// Some of them resident: letting them go gives back only those pages.
#[case::kept_blocks_partly_resident(2, 950 * MIB, 300 * MIB, 930 * MIB, Some(274 * MIB), false)]
#[case::kept_blocks_resident_enough(2, 950 * MIB, 300 * MIB, 924 * MIB, Some(274 * MIB), true)]
// What the frames themselves hold leaves no room: the frame waits,
// whatever the store keeps, and no block is let go.
#[case::frames_that_fill_the_budget(2, 1000 * MIB, 0, 1000 * MIB, None, false)]
#[case::frames_that_fill_it_beside_kept_blocks(2, 1100 * MIB, 100 * MIB, 1000 * MIB, None, false)]
// The plan of base and frames is past the budget: eight frames do not fit.
#[case::too_many_frames_planned(8, 300 * MIB, 0, 300 * MIB, None, false)]
// Kept blocks past what is resident (counted between two readings) leave
// what is resident at nothing.
#[case::kept_past_resident(0, 100 * MIB, 300 * MIB, 100 * MIB, Some(924 * MIB), true)]
fn kept_blocks_are_room_a_frame_may_take(
    #[case] beside: u64,
    #[case] resident: u64,
    #[case] kept: u64,
    #[case] after: u64,
    #[case] let_go_to: Option<u64>,
    #[case] starts: bool,
) {
    let mut asked = None;
    let admits = admission(beside, resident, kept).admits(|keep| {
        asked = Some(keep);
        after
    });
    assert_eq!((asked, admits), (let_go_to, starts));
}

/// What is resident after the blocks are let go decides alone: a reading
/// that fits admits whatever the first reading was, as long as the frame
/// could start were the kept blocks not resident.
#[rstest]
fn the_reading_after_letting_go_decides(
    #[values(0, 300 * MIB, 524 * MIB)] kept: u64,
    #[values(0, 500 * MIB, 924 * MIB, 925 * MIB, 1024 * MIB)] after: u64,
) {
    let admission = admission(2, 500 * MIB + kept, kept);
    assert_eq!(admission.admits(|_| after), after <= 924 * MIB);
}

/// A frame's cost unknown, frames start one at a time.
#[test]
fn an_unknown_frame_cost_admits_nothing() {
    let unknown = Admission {
        per_frame: None,
        ..admission(1, 0, 0)
    };
    let mut asked = false;
    assert!(!unknown.admits(|_| {
        asked = true;
        0
    }));
    assert!(!asked, "no block is let go while a frame's cost is unknown");
}

/// A frame measured to hold nothing the budget counts is a known cost:
/// frames start beside it while what is resident leaves room.
#[rstest]
#[case::room(500 * MIB, true)]
#[case::no_room(1025 * MIB, false)]
fn a_frame_that_held_nothing_is_a_known_cost(#[case] resident: u64, #[case] starts: bool) {
    let free = Admission {
        per_frame: Some(0),
        ..admission(3, resident, 0)
    };
    assert_eq!(free.admits(|_| resident), starts);
}

/// A frame costs the more of the grids it held at once and the big blocks
/// its thread held at once: the grids past a mebibyte are big blocks too,
/// so the two are not added, and grids are counted where the allocator
/// counts nothing (another allocator, or grids too small for a block).
#[rstest]
#[case::grids_only(30 * MIB, 0, 30 * MIB)]
#[case::blocks_beyond_the_grids(30 * MIB, 90 * MIB, 90 * MIB)]
#[case::small_grids_and_no_block(MIB / 2, 0, MIB / 2)]
#[case::nothing(0, 0, 0)]
fn a_frame_costs_the_more_of_its_grids_and_its_blocks(
    #[case] grids: u64,
    #[case] held: u64,
    #[case] cost: u64,
) {
    assert_eq!(frame_cost(grids, held), cost);
}

/// What a frame costs is unknown until a frame is noted, then the most
/// any frame noted cost: a frame heavier than the first raises it, and a
/// lighter one leaves it.
#[test]
fn the_cost_of_a_frame_is_the_most_any_frame_cost() {
    let costs = Costs::default();
    assert_eq!(costs.most(), None);
    costs.note(0);
    assert_eq!(costs.most(), Some(0));
    costs.note(10 * MIB);
    costs.note(50 * MIB);
    costs.note(20 * MIB);
    assert_eq!(costs.most(), Some(50 * MIB));
    costs.note(u64::MAX);
    assert_eq!(costs.most(), Some(u64::MAX));
}

/// Every index is worked once, with its own input, and the answers come
/// back in index order, however many threads take them.
#[test]
fn every_index_is_worked_once_and_answered_in_order() {
    let worked = Mutex::new(Vec::new());
    let answers = frames_admitted(40, |i| {
        worked.lock().unwrap().push(i);
        Ok(i * 2)
    })
    .unwrap();
    assert_eq!(answers, (0..40).map(|i| i * 2).collect::<Vec<_>>());
    let mut worked = worked.into_inner().unwrap();
    worked.sort_unstable();
    assert_eq!(worked, (0..40).collect::<Vec<_>>());
    assert_eq!(frames_admitted(0, Ok).unwrap(), Vec::<usize>::new());
}

/// The failure reported is the one of the lowest key, whatever order the
/// threads fail in; once a frame failed, no frame not yet started starts.
#[test]
fn the_failure_of_the_lowest_key_is_reported_and_stops_the_rest() {
    let started = AtomicUsize::new(0);
    let failed = frames_admitted(200, |i| {
        started.fetch_add(1, Ordering::SeqCst);
        match i {
            7 | 3 | 150 => Err((
                i,
                crate::Diagnostic::new(crate::Kind::Invalid, format!("frame {i}")),
            )),
            _ => {
                std::thread::sleep(std::time::Duration::from_millis(1));
                Ok(i)
            }
        }
    })
    .unwrap_err();
    assert_eq!((failed.0, failed.1.message.as_str()), (3, "frame 3"));
    assert!(
        started.into_inner() < 200,
        "the frames after the failure did not all start"
    );
}

/// A layer that counts the events named `frame_event` it is given.
#[derive(Clone, Default)]
struct Seen(std::sync::Arc<AtomicUsize>);

impl<S: Subscriber> Layer<S> for Seen {
    fn on_new_span(&self, attrs: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
        if attrs.metadata().name() == "frame_event" {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// Each thread enters the caller's tracing dispatcher, so what a frame
/// logs and times reaches the caller's subscriber, from whichever thread
/// draws it.
#[test]
fn the_caller_s_subscriber_sees_every_frame() {
    let seen = Seen::default();
    let count = seen.clone();
    with_subscriber(tracing_subscriber::registry().with(seen), || {
        frames_admitted(12, |i| {
            let _span = tracing::info_span!("frame_event", i).entered();
            Ok(())
        })
        .unwrap();
    });
    assert_eq!(count.0.load(Ordering::SeqCst), 12);
}
