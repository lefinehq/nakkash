//! A render, a diff and a fidelity run on the allocator's block store
//! ([D90], [D97]): the same ledger and the same exact errors on one thread
//! or many, with every block poisoned or not, and under a budget of a
//! mebibyte, with frames admitted side by side as the budget allows; and
//! the store holds nothing once a job has ended.
//!
//! The budget, the threads and the store are the process's, so these tests
//! take turns.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
//! [D97]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D097-big-blocks-are-kept-in-one-store-inside-the-budget-and-the.md

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nakkash_engine::{
    Diff, DiffError, DiffOptions, ImportOptions, Ledger, MeasureOptions, RecordedDiff,
    RenderOptions, Sample, Session, import_scene, limit_memory, limit_threads, measure,
    write_document,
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

/// The first launch example (a fixture since `examples/launch.json` was
/// rewritten), at 1920 × 1080: its first 27 frames all differ, so a render
/// draws each, and its pixmaps pass the store's mebibyte.
const LAUNCH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-format/tests/fixtures/title-and-card.json"
);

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
/// seconds, against reference frames drawn into `dir` from another scene
/// of its size, the launch example: so each frame has pixels to measure
/// and errors that are not zero, and a change in their last bit shows.
fn sample(dir: &Path) -> Sample {
    let launch = Session::open(LAUNCH).expect("the example opens");
    let reference = dir.join("reference");
    fs::create_dir_all(&reference).expect("a reference folder");
    for (i, frame) in [0.0, 12.0, 24.0].iter().enumerate() {
        let png = launch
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

/// What a run of the sample on `threads` threads, with blocks poisoned
/// with `poison`, gave: its ledger, the exact errors of its frames, the
/// most frames it drew at once, and the store's holding at the end.
#[derive(Debug, PartialEq)]
struct Run {
    /// The sample's ledger, as `fidelity` writes it.
    ledger: String,
    /// Each frame's errors, unrounded ([`nkxd`]).
    errors: Vec<String>,
    /// The most frames the measure and its diff drew at once.
    frames_at_once: u64,
    /// What the store kept once the sample was measured.
    kept: u64,
}

/// The sample, measured as `fidelity` measures it, then diffed again for
/// its frames' exact errors, on `threads` threads with blocks poisoned
/// with `poison`.
fn run(dir: &Path, threads: usize, poison: Option<u8>) -> Run {
    limit_threads(NonZero::new(threads).expect("a thread or more"));
    let sample = sample(dir);
    blocks::set_poison(poison);
    nakkash_raster::memory::reset_peaks();
    let measured = measure(&sample, &dir.join("work"), &MeasureOptions::default());
    let kept = blocks::kept();
    let diff = diffed(&sample).diff;
    blocks::set_poison(None);
    let ledger = Ledger {
        samples: BTreeMap::from([("layers".to_owned(), measured.expect("measured").measure)]),
    };
    Run {
        ledger: ledger.to_json(),
        errors: nkxd(&diff),
        frames_at_once: nakkash_raster::memory::stats().frames_at_once,
        kept,
    }
}

/// The sample's scene diffed against its reference frames, as its
/// measure diffs it.
fn diffed(sample: &Sample) -> RecordedDiff {
    let (session, _) = layers();
    let options = DiffOptions {
        frames: DiffOptions::frames_in(&sample.reference).expect("reference frames"),
        fps: sample.fps,
        start: sample.start,
        tolerance: DiffOptions::TOLERANCE,
        images: None,
        ignore: Vec::new(),
        record: None,
        reuse: None,
        report: false,
    };
    session.diff_recorded(&options).expect("diffed")
}

/// One line for each frame of `diff`, as the corpus's probed runs print
/// their `NKXD` lines: the frame, then for each of the content, drawn and
/// union windows the pixels measured and the mean, the PSNR and the
/// failing share by their bits, so a change in the last place shows.
fn nkxd(diff: &Diff) -> Vec<String> {
    let bits = |error: &DiffError| {
        let psnr = error
            .psnr
            .map_or_else(|| "-".to_owned(), |p| format!("{:016x}", p.to_bits()));
        format!(
            "{}\t{:016x}\t{psnr}\t{:016x}",
            error.pixels,
            error.mean.to_bits(),
            error.failing.to_bits()
        )
    };
    (diff.frames.iter())
        .map(|f| {
            let windows = [&f.content, &f.drawn, &f.union].map(bits).join("\t");
            format!("NKXD\t{}\t{:016x}\t{windows}", f.file, f.time.to_bits())
        })
        .collect()
}

/// The sample's three frames on one thread are drawn one at a time; on
/// three or eight, the first alone, while what a frame costs is not known,
/// then the other two side by side (D90 step 3, in every frame loop).
fn frames_at_once_on(threads: usize) -> u64 {
    match threads {
        1 => 1,
        _ => 2,
    }
}

#[test]
fn a_sample_measures_the_same_on_every_thread_count_with_blocks_poisoned_or_not() {
    let _turn = turn();
    let dir = scratch("threads");
    limit_memory(u64::MAX);
    let reference = run(&dir, 1, None);
    assert_eq!(reference.errors.len(), 3, "{:?}", reference.errors);
    // Every frame has pixels to measure, so its errors say something.
    assert!(
        (reference.errors.iter()).all(|line| line.split('\t').nth(3) != Some("0")),
        "{:?}",
        reference.errors
    );
    for threads in [1, 3, 8] {
        for poison in [None, Some(0xFF), Some(0x7F)] {
            let got = run(&dir, threads, poison);
            let expected = Run {
                frames_at_once: frames_at_once_on(threads),
                ..reference_of(&reference)
            };
            // The same ledger and the same errors to the bit, the frames
            // admitted side by side as the threads allow, and the store
            // empty once the sample was measured.
            assert_eq!(got, expected, "{threads} threads, poison {poison:?}");
        }
    }
    let used = blocks::stats();
    assert!(
        used.reused > 0,
        "the store handed blocks out again: {used:?}"
    );
}

/// `run`'s fields that do not depend on the threads: its ledger and
/// errors, and an empty store.
fn reference_of(run: &Run) -> Run {
    Run {
        ledger: run.ledger.clone(),
        errors: run.errors.clone(),
        frames_at_once: run.frames_at_once,
        kept: 0,
    }
}

#[test]
fn a_sample_measures_the_same_under_a_mebibyte_budget() {
    let _turn = turn();
    let dir = scratch("mebibyte");
    limit_memory(u64::MAX);
    let roomy = run(&dir, 3, None);
    limit_memory(1 << 20);
    let tight = run(&dir, 3, Some(0xFF));
    limit_memory(u64::MAX);
    // Under a mebibyte, every frame is drawn alone, with the same errors.
    let expected = Run {
        frames_at_once: 1,
        ..reference_of(&roomy)
    };
    assert_eq!(tight, expected);
}

/// A diff under a budget of a mebibyte gives the diff drawn without one,
/// with every frame drawn alone; without one, its frames are drawn side by
/// side.
#[test]
fn a_diff_under_a_mebibyte_budget_is_the_diff_without_one() {
    let _turn = turn();
    let dir = scratch("diff");
    limit_threads(NonZero::new(3).expect("three"));
    limit_memory(u64::MAX);
    let sample = sample(&dir);
    nakkash_raster::memory::reset_peaks();
    let roomy = diffed(&sample);
    let roomy_at_once = nakkash_raster::memory::stats().frames_at_once;
    limit_memory(1 << 20);
    nakkash_raster::memory::reset_peaks();
    let tight = diffed(&sample);
    let tight_at_once = nakkash_raster::memory::stats().frames_at_once;
    limit_memory(u64::MAX);
    assert_eq!(tight, roomy);
    assert_eq!(nkxd(&tight.diff), nkxd(&roomy.diff));
    assert_eq!((tight_at_once, roomy_at_once), (1, 2));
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
