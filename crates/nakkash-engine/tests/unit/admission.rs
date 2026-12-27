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
use crate::test_support::{machine_turn, with_subscriber};

const MIB: u64 = 1 << 20;

/// An admission under a 1 GiB budget, with 200 MiB held before the frames
/// and frames measured at 80 MiB (100 MiB with the quarter more).
fn admission(beside: u64, resident: u64, kept: u64) -> Admission {
    Admission {
        budget: 1024 * MIB,
        base: 200 * MIB,
        per_frame: Some(works(80 * MIB)),
        beside,
        resident,
        kept,
        drawings: 0,
    }
}

/// A frame that works with `bytes` and keeps no drawing.
fn works(bytes: u64) -> FrameCost {
    FrameCost {
        working: bytes,
        kept: 0,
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
/// Drawings kept from one frame to the next are counted in what is held
/// before the frames and in what is resident: they give way when, and only
/// when, the frame starts without them.
#[rstest]
#[case::in_their_room(700, true)]
#[case::by_far_too_little(5000, false)]
fn drawings_kept_across_frames_give_way_only_to_a_frame_that_then_starts(
    #[case] resident: u64,
    #[case] starts: bool,
) {
    let across = 600;
    let held = Admission {
        budget: 1000,
        base: across,
        per_frame: Some(works(400)),
        beside: 0,
        resident,
        kept: 0,
        drawings: 0,
    };
    assert!(!held.admits(|_| resident));
    assert_eq!(held.admits_without(across), starts);
}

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
        per_frame: Some(works(0)),
        ..admission(3, resident, 0)
    };
    assert_eq!(free.admits(|_| resident), starts);
}

/// Drawings kept for later uses are one share of the budget for every
/// frame at once (half of it at most), not a share for each frame: frames
/// that each kept 400 MiB (500 with the quarter more) and worked with 80
/// (100) plan as 200 MiB before them, 100 for each frame and at most 512
/// for every drawing kept. The new frame's own drawings take at most what
/// the share has left beside the drawings kept now.
#[rstest]
// Two frames: 200 + 200 + 512 fit; what is resident, 700, with the new
// frame's 100 and the 112 left of the share beside 400 kept, fits too.
#[case::two_frames_and_one_share(1, 700 * MIB, 400 * MIB, true)]
// Four frames: 200 + 400 + 512 do not.
#[case::four_frames_past_the_plan(3, 300 * MIB, 0, false)]
// Three: 200 + 300 + 512 fit.
#[case::three_frames_within_it(2, 300 * MIB, 0, true)]
// What is resident leaves no room for the new frame and its drawings.
#[case::no_room_for_the_new_frame_s_drawings(1, 850 * MIB, 0, false)]
// The same reading beside a share already kept to its end: the new frame
// keeps nothing more, and its 100 fit.
#[case::the_share_already_kept(1, 850 * MIB, 512 * MIB, true)]
fn kept_drawings_are_one_share_for_every_frame(
    #[case] beside: u64,
    #[case] resident: u64,
    #[case] drawings: u64,
    #[case] starts: bool,
) {
    let admission = Admission {
        per_frame: Some(FrameCost {
            working: 80 * MIB,
            kept: 400 * MIB,
        }),
        drawings,
        ..admission(beside, resident, 0)
    };
    assert_eq!(admission.admits(|_| resident), starts);
}

/// A frame works with the more of the grids it held at once and the big
/// blocks its thread held at once, drawings it kept left out of both: the
/// grids past a mebibyte are big blocks too, so the two are not added, and
/// grids are counted where the allocator counts nothing (another
/// allocator, or grids too small for a block). What it kept is its own
/// part.
#[rstest]
#[case::grids_only(30 * MIB, 0, 0, works(30 * MIB))]
#[case::blocks_beyond_the_grids(30 * MIB, 90 * MIB, 0, works(90 * MIB))]
#[case::small_grids_and_no_block(MIB / 2, 0, 0, works(MIB / 2))]
#[case::nothing(0, 0, 0, works(0))]
#[case::drawings_kept(30 * MIB, 40 * MIB, 500 * MIB, FrameCost { working: 40 * MIB, kept: 500 * MIB })]
fn a_frame_costs_what_it_works_with_and_what_it_kept(
    #[case] grids: u64,
    #[case] held: u64,
    #[case] kept: u64,
    #[case] cost: FrameCost,
) {
    assert_eq!(frame_cost(grids, held, kept), cost);
}

/// What a frame costs is unknown until a frame is noted, then the most
/// any frame noted worked with and the most any kept, each its own most:
/// a frame heavier than the first raises it, a lighter one leaves it.
#[test]
fn the_cost_of_a_frame_is_the_most_any_frame_cost() {
    let costs = Costs::default();
    assert_eq!(costs.most(), None);
    costs.note(works(0));
    assert_eq!(costs.most(), Some(works(0)));
    costs.note(FrameCost {
        working: 10 * MIB,
        kept: 300 * MIB,
    });
    costs.note(works(50 * MIB));
    costs.note(works(20 * MIB));
    assert_eq!(
        costs.most(),
        Some(FrameCost {
            working: 50 * MIB,
            kept: 300 * MIB
        })
    );
    costs.note(works(u64::MAX));
    assert_eq!(costs.most().map(|c| c.working), Some(u64::MAX));
}

/// Every index is worked once, with its own input, and the answers come
/// back in index order, however many threads take them.
#[test]
fn every_index_is_worked_once_and_answered_in_order() {
    let _turn = machine_turn();
    let worked = Mutex::new(Vec::new());
    let answers = frames_admitted(40, None, |i| {
        worked.lock().unwrap().push(i);
        Ok(i * 2)
    })
    .unwrap();
    assert_eq!(answers, (0..40).map(|i| i * 2).collect::<Vec<_>>());
    let mut worked = worked.into_inner().unwrap();
    worked.sort_unstable();
    assert_eq!(worked, (0..40).collect::<Vec<_>>());
    assert_eq!(frames_admitted(0, None, Ok).unwrap(), Vec::<usize>::new());
}

/// The failure reported is the one of the lowest key, whatever order the
/// threads fail in; once a frame failed, no frame not yet started starts.
#[test]
fn the_failure_of_the_lowest_key_is_reported_and_stops_the_rest() {
    let _turn = machine_turn();
    let started = AtomicUsize::new(0);
    let failed = frames_admitted(200, None, |i| {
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
    let _turn = machine_turn();
    let seen = Seen::default();
    let count = seen.clone();
    with_subscriber(tracing_subscriber::registry().with(seen), || {
        frames_admitted(12, None, |i| {
            let _span = tracing::info_span!("frame_event", i).entered();
            Ok(())
        })
        .unwrap();
    });
    assert_eq!(count.0.load(Ordering::SeqCst), 12);
}

/// A frame that panics stops the loop and the panic reaches the caller at
/// once, whichever frame it is: the first, while what a frame costs is
/// unknown and every other thread waits for it to end, or a later one. It
/// never leaves the other threads waiting for a frame that will not end.
#[rstest]
#[case::the_first_frame(0)]
#[case::a_later_frame(5)]
fn a_frame_that_panics_reaches_the_caller_promptly(#[case] panics: usize) {
    let _turn = machine_turn();
    let (done, finished) = std::sync::mpsc::channel();
    let caller = std::thread::spawn(move || {
        let run = std::panic::catch_unwind(|| {
            frames_admitted(16, None, |i| {
                assert_ne!(i, panics, "frame {i} panics");
                std::thread::sleep(std::time::Duration::from_millis(2));
                Ok(i)
            })
        });
        let _ = done.send(run.is_err());
    });
    let panicked = finished
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("the loop ended within 20 s instead of waiting forever");
    assert!(panicked, "the frame's panic reached the caller");
    caller.join().expect("the caller's thread ended");
}

/// In an accelerator's memory a frame is planned as in the process's: a
/// 1 GiB budget, 200 MiB in use before the frames, frames that held 80 MiB
/// (100 with the quarter more); what it keeps for reuse is let go before
/// a frame waits, and frames keep no drawings there.
#[rstest]
#[case::room(1, 300 * MIB, 0, true)]
#[case::planned_past_the_budget(8, 300 * MIB, 0, false)]
#[case::held_past_the_budget(1, 1000 * MIB, 0, false)]
#[case::idle_let_go(1, 1000 * MIB, 700 * MIB, true)]
fn a_frame_is_admitted_within_the_accelerators_budget(
    #[case] beside: u64,
    #[case] held: u64,
    #[case] idle: u64,
    #[case] starts: bool,
) {
    let device = nakkash_raster::DeviceHeld {
        held,
        idle,
        peak: held,
        budget: 1024 * MIB,
    };
    let planned = Admission::on_device(device, 200 * MIB, beside, Some(80 * MIB));
    assert_eq!(
        planned,
        Admission {
            per_frame: Some(works(80 * MIB)),
            resident: held,
            kept: idle,
            ..admission(beside, held, idle)
        }
    );
    // Letting the idle buffers go down to `keep` leaves `held - idle` and
    // what is kept.
    let mut kept_after = None;
    let started = planned.admits(|keep| {
        kept_after = Some(keep);
        held - idle + keep.min(idle)
    });
    assert_eq!(started, starts);
    if starts && idle > 0 {
        assert!(kept_after.is_some_and(|keep| held - idle + keep + 100 * MIB <= 1024 * MIB));
    }
}

/// While no frame has ended, frames start one at a time on the
/// accelerator's side too.
#[test]
fn an_unknown_frame_cost_on_the_device_admits_nothing() {
    let device = nakkash_raster::DeviceHeld {
        budget: 1024 * MIB,
        ..Default::default()
    };
    assert!(!Admission::on_device(device, 0, 1, None).admits(|_| 0));
}

/// A frame's device cost is known once a frame ended, and is the most any
/// frame held there.
#[test]
fn the_device_cost_is_the_most_a_frame_held_once_one_ended() {
    let costs = Costs::default();
    costs.note_device(30);
    assert_eq!(costs.device(), None, "known once a frame ended");
    costs.note(works(1));
    costs.note_device(10);
    assert_eq!(costs.device(), Some(30));
}
