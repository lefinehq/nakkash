//! A render and a fidelity run on the allocator's block store ([D90]):
//! the same ledger on one thread or many, with every block poisoned or
//! not, and under a budget of a mebibyte; and the store holds nothing once
//! a job has ended.
//!
//! The budget, the threads and the store are the process's, so these tests
//! take turns.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nakkash_engine::{
    ImportOptions, Ledger, MeasureOptions, RenderOptions, Sample, Session, import_scene,
    limit_memory, limit_threads, measure, write_document,
};
use nakkash_machine::{GivesBack, blocks};

#[global_allocator]
static ALLOCATOR: GivesBack = GivesBack;

/// A fixture project of shape layers at 1920 × 1080: its pixmaps, grids
/// and masks pass the mebibyte from which the store keeps a block.
const LAYERS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-import/tests/fixtures/Layer-01.aep"
);

/// An example scene at 1920 × 1080 whose first 27 frames all differ, so
/// a render draws each: its pixmaps pass the store's mebibyte.
const LAUNCH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/launch.json");

/// One test at a time: the budget, the threads and the store are the
/// process's.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A scratch folder for the test `name`, empty.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create a scratch folder");
    dir
}

/// The project's scene, as the import makes it, and its frames a second.
fn layers() -> (Session, f64) {
    let import = import_scene(LAYERS, &ImportOptions::default(), None).expect("imported");
    let fps = import.json["fps"].as_f64().expect("frames a second");
    let session = write_document(&import.json).parse().expect("a scene");
    (session, fps)
}

/// The project as a sample, compared every second over its first two
/// seconds, with its reference drawn from its own scene into `dir`.
fn sample(dir: &Path) -> Sample {
    let (session, fps) = layers();
    let reference = dir.join("reference");
    fs::create_dir_all(&reference).expect("a reference folder");
    for (i, frame) in [0.0, fps, 2.0 * fps].iter().enumerate() {
        let png = session
            .render(*frame)
            .expect("drawn")
            .to_png()
            .expect("encoded");
        fs::write(reference.join(format!("f{i}.png")), png).expect("written");
    }
    Sample {
        id: "layers".into(),
        project: LAYERS.into(),
        comp: None,
        fonts: Vec::new(),
        reference,
        fps: 1.0,
        start: 0.0,
        ignore: Vec::new(),
        settled: Some(1.0),
        excluded: None,
        floor: None,
        bg: None,
        folder: PathBuf::new(),
    }
}

/// The ledger of the sample measured on `threads` threads, with
/// blocks poisoned with `poison`, and the store's holding at the end.
fn ledger(dir: &Path, threads: usize, poison: Option<u8>) -> (String, u64) {
    limit_threads(NonZero::new(threads).expect("a thread or more"));
    blocks::set_poison(poison);
    let sample = sample(dir);
    let measured = measure(&sample, &dir.join("work"), &MeasureOptions::default());
    blocks::set_poison(None);
    let ledger = Ledger {
        samples: BTreeMap::from([("layers".to_owned(), measured.expect("measured"))]),
    };
    (ledger.to_json(), blocks::kept())
}

#[test]
fn a_sample_measures_the_same_on_every_thread_count_with_blocks_poisoned_or_not() {
    let _turn = turn();
    let dir = scratch("threads");
    limit_memory(u64::MAX);
    let (reference, _) = ledger(&dir, 1, None);
    for threads in [1, 3, 8] {
        for poison in [None, Some(0xFF), Some(0x7F)] {
            let (got, kept) = ledger(&dir, threads, poison);
            assert_eq!(got, reference, "{threads} threads, poison {poison:?}");
            // The job ended: the store let every block go.
            assert_eq!(kept, 0, "{threads} threads, poison {poison:?}");
        }
    }
    let used = blocks::stats();
    assert!(
        used.reused > 0,
        "the store handed blocks out again: {used:?}"
    );
}

#[test]
fn a_sample_measures_the_same_under_a_mebibyte_budget() {
    let _turn = turn();
    let dir = scratch("mebibyte");
    limit_memory(u64::MAX);
    let (roomy, _) = ledger(&dir, 3, None);
    limit_memory(1 << 20);
    let (tight, kept) = ledger(&dir, 3, Some(0xFF));
    limit_memory(u64::MAX);
    assert_eq!(tight, roomy);
    assert_eq!(kept, 0);
}

#[test]
fn a_render_leaves_the_store_empty() {
    let _turn = turn();
    limit_memory(u64::MAX);
    limit_threads(NonZero::new(3).expect("three"));
    let (session, _) = layers();
    session
        .render_frames(0..6, RenderOptions::default(), |_, _| Ok(()))
        .expect("drawn");
    // The render ended: the store let every block go.
    assert_eq!(blocks::kept(), 0, "{:?}", blocks::stats());
    assert!(blocks::stats().mapped > 0, "{:?}", blocks::stats());
}

/// How many frames a render drew at once, under `budget`, with the store
/// keeping blocks or `keeping` nothing.
fn frames_at_once(budget: u64, keeping: bool) -> u64 {
    let session = Session::open(LAUNCH).expect("the example opens");
    limit_memory(budget);
    nakkash_raster::memory::reset_peaks();
    let nothing = (!keeping).then(nakkash_raster::memory::keep_nothing);
    session
        .render_frames(0..27, RenderOptions::default(), |_, _| Ok(()))
        .expect("drawn");
    drop(nothing);
    nakkash_raster::memory::stats().frames_at_once
}

/// The blocks the store keeps are not memory a frame needs: they are given
/// back the moment the budget wants them. So a render admits as many
/// frames beside each other with the store keeping blocks as with it
/// keeping none. (The decision itself, with kept blocks that fill the
/// budget, is the session's unit test `kept_blocks_are_room_a_frame_may_take`.)
#[test]
fn kept_blocks_hold_back_no_frame() {
    let _turn = turn();
    limit_threads(NonZero::new(3).expect("three"));
    // Drawn once first, so the fonts, caches and the process's peak are
    // what both runs find.
    frames_at_once(u64::MAX, true);
    // Room for the process as it is and a few frames beside each other,
    // and for the store to fill what the frames leave.
    let budget = nakkash_machine::resident().expect("this system says") + (384 << 20);
    let with = frames_at_once(budget, true);
    let without = frames_at_once(budget, false);
    limit_memory(u64::MAX);
    assert!(
        without > 1,
        "the budget lets frames beside each other: {without}"
    );
    assert_eq!(with, without, "{:?}", nakkash_raster::memory::stats());
}
