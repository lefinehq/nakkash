//! Unit tests for `src/session.rs`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tracing::Subscriber;
use tracing::span::{Attributes, Id};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::telemetry::timing::Timings;
use crate::test_support::{machine_turn, with_subscriber};

/// The first launch example, a title and a card that fade up, kept as a
/// fixture when `examples/launch.json` was rewritten (2026-12-20): these
/// tests hold its ids, places and counts.
const LAUNCH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-format/tests/fixtures/title-and-card.json"
);

/// A copy of the launch example in a fresh directory of its own.
fn scratch_copy(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-engine-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    let path = dir.join("scene.json");
    fs::copy(LAUNCH, &path).expect("copy scene");
    path
}

#[test]
fn the_launch_example_checks_ok() {
    let session = Session::open(LAUNCH).expect("open");
    assert_eq!(session.check().expect("check").to_string(), "OK 10");
    assert_eq!(session.path(), Some(Path::new(LAUNCH)));
}

#[test]
fn at_reads_seconds_with_the_scene_fps() {
    let session = Session::open(LAUNCH).expect("open");
    let ids = ["title".to_string()];
    let secs = session.at("1s", &ids).expect("at 1s");
    assert!(secs.starts_with("title x="), "{secs}");
    assert_eq!(session.at("30f", &ids), Ok(secs));
}

#[test]
fn at_rejects_a_bad_time_and_an_unknown_id() {
    let session = Session::open(LAUNCH).expect("open");
    assert_eq!(session.at("soon", &[]).unwrap_err().kind, Kind::Syntax);
    let unknown = session.at("1s", &["nope".to_string()]).unwrap_err();
    assert_eq!(unknown.kind, Kind::UnknownName);
    assert!(unknown.message.contains("`nope`"), "{unknown}");
}

#[test]
fn frame_evaluates_every_node() {
    let session = Session::open(LAUNCH).expect("open");
    let state = session.frame(30.0).expect("frame");
    assert_eq!(state.frame, 30.0);
    assert_eq!(state.nodes.len(), 2);
}

#[test]
fn a_missing_file_is_an_io_diagnostic() {
    let e = Session::open("/definitely/not/here.json").unwrap_err();
    assert_eq!(e.kind, Kind::Io);
    assert!(e.message.contains("/definitely/not/here.json"), "{e}");
}

#[test]
fn edit_then_save_writes_the_edited_value_over_the_file() {
    let path = scratch_copy("edit_save");
    let mut session = Session::open(&path).expect("open");
    let report = session.edit("card at=\"center 2000\"").expect("edit");
    assert!(report.has_errors(), "{report}");
    session.save().expect("save");
    let text = fs::read_to_string(&path).expect("read back");
    // The example is in canonical form, which the edit keeps.
    assert_eq!(text, write_document(session.doc.raw()));
    let reopened = Session::open(&path).expect("reopen");
    assert_eq!(reopened.scene(), session.scene());
    assert!(!temp_path(&path).exists());
}

#[test]
fn a_failed_edit_leaves_the_session_and_file_as_they_were() {
    let path = scratch_copy("edit_failure");
    let before = fs::read(&path).expect("read");
    let mut session = Session::open(&path).expect("open");
    let scene = session.scene().clone();
    assert_eq!(
        session.edit("card fill=blue").unwrap_err().kind,
        Kind::Syntax
    );
    assert!(session.edit("card").is_err());
    assert_eq!(session.scene(), &scene);
    assert_eq!(fs::read(&path).expect("read"), before);
}

#[test]
fn a_replaced_scene_is_taken_once_it_validates() {
    let path = scratch_copy("replace");
    let mut session = Session::open(&path).expect("open");
    let scene = session.scene().clone();
    // A tool's change that does not validate leaves the session as it was.
    let mut broken = session.document().raw().clone();
    broken["dur"] = serde_json::json!("soon");
    assert!(session.replace(broken).is_err());
    assert_eq!(session.scene(), &scene);
    // One that does is taken, and saved as an edit is.
    let mut raw = session.document().raw().clone();
    raw["dur"] = serde_json::json!("7s");
    session.replace(raw).expect("replace");
    assert_ne!(session.scene(), &scene);
    session.save().expect("save");
    let text = fs::read_to_string(&path).expect("read back");
    assert_eq!(text, write_document(session.doc.raw()));
}

#[test]
fn an_edit_drops_the_compiled_graph() {
    let mut session = Session::open(LAUNCH).expect("open");
    let width = |s: &Session| s.graph().expect("graph").root.nodes[1].bounds.width();
    assert_eq!(width(&session), 300.0);
    // The edit's check compiles the new scene, so the graph is fresh.
    session.edit("card rect=500x400").expect("edit");
    assert_eq!(width(&session), 500.0);
}

#[test]
fn a_parsed_session_has_nowhere_to_save() {
    let text = fs::read_to_string(LAUNCH).expect("read");
    let session: Session = text.parse().expect("parse");
    assert_eq!(session.path(), None);
    assert_eq!(session.save().unwrap_err().kind, Kind::Missing);
}

#[rstest]
#[case("dir/scene.json", "dir/scene.json.tmp")]
#[case("scene.json", "scene.json.tmp")]
fn temp_path_is_a_sibling_with_a_suffix(#[case] path: &str, #[case] temp: &str) {
    assert_eq!(temp_path(Path::new(path)), Path::new(temp));
}

/// A layer that counts the `compile` spans of `nakkash-scene`, one per
/// compiled graph.
#[derive(Clone, Default)]
struct Compiles(Arc<AtomicUsize>);

impl Compiles {
    fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

impl<S: Subscriber> Layer<S> for Compiles {
    fn on_new_span(&self, attrs: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
        let meta = attrs.metadata();
        if meta.target() == "nakkash_scene::compile" && meta.name() == "compile" {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[test]
fn queries_on_one_session_compile_once_until_an_edit() {
    let compiles = Compiles::default();
    let subscriber = tracing_subscriber::registry().with(compiles.clone());
    with_subscriber(subscriber, || {
        let mut session = Session::open(LAUNCH).expect("open");
        assert!(!session.check().expect("check").has_errors());
        session.at("1s", &[]).expect("at");
        session.frame(30.0).expect("frame");
        assert_eq!(compiles.count(), 1);
        // The edit's check compiles the new scene; later queries reuse it.
        session.edit("card rect=500x400").expect("edit");
        session.at("1s", &[]).expect("at");
        assert_eq!(compiles.count(), 2);
    });
}

#[test]
fn every_step_is_timed_under_its_own_name() {
    let timings = Timings::default();
    let subscriber = tracing_subscriber::registry().with(timings.layer());
    with_subscriber(subscriber, || {
        let session = Session::open(LAUNCH).expect("open");
        session.at("1s", &[]).expect("at");
        session.frame(30.0).expect("frame");
    });
    let names: Vec<String> = timings.steps().into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        names,
        [
            "read", "parse", "time", "fonts", "compile", "at", "evaluate"
        ]
    );
}

/// The raster crate's fixture font, an OFL subset whose PostScript name is
/// `FixtureSans-Black`.
const FIXTURE_FONT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-raster/tests/fixtures/FixtureSans-Black.ttf"
);

/// A scene file in a fresh directory, with the fixture font copied into
/// `fonts/` beside it, holding `json`.
fn scene_with_fonts(name: &str, json: &str) -> PathBuf {
    let path = scratch_copy(name);
    let fonts = path.with_file_name("fonts");
    fs::create_dir_all(&fonts).expect("create fonts dir");
    fs::copy(FIXTURE_FONT, fonts.join("FixtureSans-Black.ttf")).expect("copy font");
    fs::write(&path, json).expect("write scene");
    path
}

#[test]
fn fonts_resolve_beside_the_scene_file_and_set_its_text() {
    let path = scene_with_fonts(
        "fonts",
        r#"{"nakkash":1,"dur":"1s","fonts":["fonts"],"layers":[{"id":"t","text":"AB","font":"FixtureSans-Black 40"}]}"#,
    );
    let session = Session::open(&path).expect("open");
    let fonts = session.fonts().expect("fonts");
    assert!(
        fonts
            .faces()
            .iter()
            .any(|f| f.postscript_name == "FixtureSans-Black")
    );
    let graph = session.graph().expect("graph");
    assert!(graph.root.nodes[0].bounds.width() > 0.0);
}

#[test]
fn a_missing_font_file_or_face_is_reported() {
    let missing = scene_with_fonts(
        "missing-font",
        r#"{"nakkash":1,"dur":"1s","fonts":["fonts","nowhere.ttf"],"layers":[]}"#,
    );
    let error = Session::open(&missing).expect("open").graph().unwrap_err();
    assert_eq!(
        (error.kind, error.path_text().as_deref()),
        (Kind::Io, Some("fonts[1]"))
    );
    let unknown = scene_with_fonts(
        "unknown-face",
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"t","text":"A","font":"Nope-Bold 10"}]}"#,
    );
    let error = Session::open(&unknown).expect("open").check().unwrap_err();
    assert_eq!(
        (error.kind, error.path_text().as_deref()),
        (Kind::UnknownName, Some("t.font"))
    );
}

/// A 4x2 scene of 5 frames whose background is red.
const TINY: &str = r##"{"nakkash":1,"size":"4x2","fps":5,"dur":"1s","bg":"#FF0000","layers":[]}"##;

#[test]
fn a_frame_is_drawn_at_the_scene_size() {
    let session: Session = TINY.parse().unwrap();
    let image = session.render_with(0.0, RenderOptions::GOLDEN).unwrap();
    assert_eq!((image.width(), image.height()), (4, 2));
    assert_eq!(image.pixel(3, 1), Some([255, 0, 0, 255]));
    assert_eq!(session.render(0.0).unwrap(), image);
}

#[test]
fn the_frames_run_to_the_length_rounded_up() {
    let session: Session = TINY.parse().unwrap();
    assert_eq!(session.frames().unwrap(), 0..5);
    let session: Session = TINY.replace("1s", "1.1s").parse().unwrap();
    assert_eq!(session.frames().unwrap(), 0..6);
}

#[test]
fn every_frame_of_a_range_is_drawn_once() {
    let session: Session = TINY.parse().unwrap();
    let drawn = Mutex::new(Vec::new());
    session
        .render_frames(1..5, RenderOptions::GOLDEN, |frame, image| {
            assert_eq!(image.width(), 4);
            drawn.lock().unwrap().push(frame);
            Ok(())
        })
        .unwrap();
    let mut drawn = drawn.into_inner().unwrap();
    drawn.sort_unstable();
    assert_eq!(drawn, [1, 2, 3, 4]);
}

#[rstest]
#[case::past_the_end(3..6)]
#[case::backwards(Range { start: 3, end: 2 })]
fn frames_outside_the_scene_are_refused(#[case] frames: Range<u32>) {
    let session: Session = TINY.parse().unwrap();
    let error = session
        .render_frames(frames, RenderOptions::GOLDEN, |_, _| {
            panic!("nothing is drawn")
        })
        .unwrap_err();
    assert_eq!(error.kind, Kind::OutOfRange);
    assert_eq!(
        error.expected.as_deref(),
        Some("frames within the scene's 0..5 (an end past the last frame)")
    );
}

#[test]
fn the_first_failing_frame_is_reported_with_its_number() {
    let session: Session = TINY.parse().unwrap();
    let error = session
        .render_frames(0..5, RenderOptions::GOLDEN, |frame, _| match frame {
            2 | 4 => Err(Diagnostic::new(Kind::Io, "disk full")),
            _ => Ok(()),
        })
        .unwrap_err();
    assert_eq!(error.kind, Kind::Io);
    assert_eq!(error.message, "frame 2: disk full");
}

#[test]
fn frames_in_order_are_handed_over_in_order() {
    let session: Session = TINY.parse().unwrap();
    let mut handed = Vec::new();
    session
        .render_in_order(0..5, RenderOptions::GOLDEN, |frame, image| {
            assert_eq!(image.width(), 4);
            handed.push(frame);
            Ok(())
        })
        .unwrap();
    assert_eq!(handed, [0, 1, 2, 3, 4]);
}

#[test]
fn no_frame_after_a_failure_is_handed_over() {
    let session: Session = TINY.parse().unwrap();
    let mut handed = Vec::new();
    let error = session
        .render_in_order(0..5, RenderOptions::GOLDEN, |frame, _| {
            handed.push(frame);
            match frame {
                2 => Err(Diagnostic::new(Kind::Io, "disk full")),
                _ => Ok(()),
            }
        })
        .unwrap_err();
    assert_eq!(error.message, "frame 2: disk full");
    assert_eq!(handed, [0, 1, 2]);
}

#[test]
fn frames_drawn_ahead_wait_for_their_turn() {
    let session: Session = TINY.parse().unwrap();
    let image = session.render(0.0).unwrap();
    let mut handed = Vec::new();
    let mut order = InOrder {
        next: 0,
        waiting: BTreeMap::new(),
        failed: false,
        each: |frame, _| {
            handed.push(frame);
            Ok(())
        },
    };
    for frame in [2, 0, 3, 1] {
        order.hand(frame, image.clone()).unwrap();
    }
    assert!(order.waiting.is_empty());
    assert_eq!(handed, [0, 1, 2, 3]);
}

#[test]
fn render_is_timed_as_display_and_render_steps() {
    let timings = Timings::default();
    with_subscriber(tracing_subscriber::registry().with(timings.layer()), || {
        let session: Session = TINY.parse().unwrap();
        session.render(0.0).unwrap();
    });
    let steps: Vec<String> = timings.steps().into_iter().map(|(s, _)| s).collect();
    for step in ["evaluate", "display", "render"] {
        assert!(steps.iter().any(|s| s == step), "{step} in {steps:?}");
    }
}

#[test]
fn a_frame_is_the_same_drawn_on_one_thread_and_on_many() {
    const UI_REVEAL: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/advanced/ui-reveal.json"
    );
    let session = Session::open(UI_REVEAL).unwrap();
    let _turn = machine_turn();
    let before = nakkash_machine::thread_limit();
    let drawn = |threads: usize| {
        limit_threads(NonZero::new(threads).unwrap());
        session.render_with(40.0, RenderOptions::GOLDEN).unwrap()
    };
    let (one, many) = (drawn(1), drawn(5));
    nakkash_machine::set_thread_limit(before);
    assert!(one == many, "the frame differs between one thread and five");
}

#[test]
fn frames_share_the_pool_with_their_rows() {
    let session: Session = TINY.parse().unwrap();
    let pools = Mutex::new(Vec::new());
    session
        .on_threads(0..5, |_| {
            pools.lock().unwrap().push(rayon::current_thread_index());
            Ok(())
        })
        .unwrap();
    let pools = pools.into_inner().unwrap();
    assert_eq!(pools.len(), 5);
    assert!(
        pools.iter().all(Option::is_some),
        "every frame is drawn on the pool"
    );
}

/// A frame starts beside others only once one was drawn alone and what a
/// frame costs is known: two threads that both see no frame being drawn
/// do not both start one.
#[test]
fn the_first_frame_of_a_render_is_drawn_alone() {
    let session: Session = TINY.parse().unwrap();
    for _ in 0..20 {
        let events = Mutex::new(Vec::new());
        session
            .on_threads(0..8, |frame| {
                events.lock().unwrap().push((frame, "starts"));
                std::thread::sleep(std::time::Duration::from_millis(1));
                events.lock().unwrap().push((frame, "ends"));
                Ok(())
            })
            .unwrap();
        let events = events.into_inner().unwrap();
        assert_eq!(events.len(), 16);
        assert_eq!(events[1], (events[0].0, "ends"), "{events:?}");
    }
}

/// A layer at scale 0 draws, its displacement and grid included. Both read
/// its pixels back through its transform, whose inverse is not finite
/// there: a NaN reached a clamp in `grid` and panicked (found by the
/// evolver, 2026-11-28).
#[test]
fn a_layer_at_scale_zero_with_a_displacement_and_a_grid_draws() {
    let session: Session = r##"{"nakkash": 1, "size": "80x80", "fps": 12, "dur": "6f", "bg": "#940C20",
        "layers": [{"id": "e0", "rect": "20x20", "anim": {"scale": "0 -> 0.92 @0-1f linear"},
        "fx": [{"displacement-map": 24, "vertical": -24, "horizontal-from": "red", "behaviour": "tile", "edges": "wrap"},
               {"grid": 3.01, "anchor": [89.99, 14.25], "corner": [41.333, 71.001], "color": "#8DDB2E", "mode": "difference"}]}]}"##
        .parse()
        .unwrap();
    session.render_with(0.0, RenderOptions::GOLDEN).unwrap();
}

/// A frame whose work panics ends the render with that panic. The first
/// frame is drawn alone; when it panicked, its place was never given back,
/// and every other thread waited for room for ever (found by the evolver,
/// 2026-11-28: a layer at scale 0 panicked in `grid`, and the render hung).
#[test]
fn a_frame_that_panics_ends_the_render_instead_of_hanging_it() {
    let (sent, got) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let session: Session = TINY.parse().unwrap();
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.on_threads(0..8, |frame| {
                std::thread::sleep(std::time::Duration::from_millis(2));
                assert_ne!(frame, 0, "the first frame fails");
                Ok(())
            })
        }));
        let _ = sent.send(ended.is_err());
    });
    let panicked = got
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("the render ends");
    assert!(panicked, "the panic reaches the caller");
}

/// Holds a block of `bytes`, every page of it written, so resident, for
/// `ms` milliseconds, as a frame holds its buffers while it is drawn.
fn hold(bytes: usize, ms: u64) {
    let block = std::hint::black_box(vec![1u8; bytes]);
    std::thread::sleep(std::time::Duration::from_millis(ms));
    drop(block);
}

/// Runs `body` on `threads` threads under a budget of what the process
/// holds resident now plus `room`, then sets both back.
fn within<T>(threads: usize, room: u64, body: impl FnOnce() -> T) -> T {
    limit_threads(NonZero::new(threads).unwrap());
    // The pool and the probes are made before what is resident is read.
    on_pool(|| ());
    nakkash_raster::memory::settle();
    let resident = nakkash_machine::resident().expect("this system says what is resident");
    limit_memory(resident + room);
    nakkash_raster::memory::reset_peaks();
    let done = body();
    limit_memory(u64::MAX);
    nakkash_machine::set_thread_limit(None);
    done
}

/// What a frame costs is the most any frame drawn so far held, not what
/// the first one held: a frame that holds more beyond its grids than the
/// first raises it, so the frames started once it ended fit the budget
/// beside each other. Here the first frame holds a mebibyte and every
/// later one 64; the budget leaves room for 140 MiB, so once a 64 MiB
/// frame has ended (80 MiB with the quarter more), the frames started
/// after it are drawn one at a time.
#[test]
fn a_frame_heavier_than_the_first_raises_what_a_frame_costs() {
    let _turn = machine_turn();
    let session: Session = TINY.parse().unwrap();
    // When the first heavy frame ended, and the frames started a while
    // after it: how many are drawn now, and the most at once.
    let heavy_ended: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let (late_now, late_most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    within(6, 140 << 20, || {
        session
            .on_threads(0..24, |frame| {
                let late = (heavy_ended.lock().unwrap())
                    .is_some_and(|at| at.elapsed() > std::time::Duration::from_millis(3));
                if late {
                    let now = late_now.fetch_add(1, Ordering::SeqCst) + 1;
                    late_most.fetch_max(now, Ordering::SeqCst);
                }
                match frame {
                    0 => hold(1 << 20, 5),
                    _ => hold(64 << 20, 40),
                }
                if late {
                    late_now.fetch_sub(1, Ordering::SeqCst);
                }
                if frame > 0 {
                    heavy_ended
                        .lock()
                        .unwrap()
                        .get_or_insert_with(std::time::Instant::now);
                }
                Ok(())
            })
            .unwrap();
    });
    assert_eq!(
        late_most.into_inner(),
        1,
        "frames started once a heavy one ended"
    );
}

/// What a frame costs is what the frames of this render hold, not the
/// process's peak: a render after one that held a lot, in the same
/// process, still draws its light frames side by side.
#[test]
fn an_earlier_peak_holds_no_frame_back() {
    let _turn = machine_turn();
    let session: Session = TINY.parse().unwrap();
    // The process's peak rises by 768 MiB, which is then let go.
    hold(768 << 20, 0);
    nakkash_raster::memory::settle();
    let at_once = within(4, 512 << 20, || {
        session
            .on_threads(0..16, |_| {
                hold(16 << 20, 30);
                Ok(())
            })
            .unwrap();
        nakkash_raster::memory::stats().frames_at_once
    });
    assert!(at_once > 1, "frames drawn at once: {at_once}");
}

/// A scene of fifty frames whose second is far heavier than the rest: a
/// disc blurred by 300 px on frame 1, not blurred before or after it. At
/// 960x540 (debug, two threads) frame 1 takes 1.1 s and a plain frame
/// 0.08 s, against 2.6 s and 0.3 s at 1920x1080: less work, and the four
/// frames drawn ahead still end well before frame 1 does.
const HEAVY_FIRST: &str = r##"{"nakkash":1,"size":"960x540","fps":5,"dur":"10s","layers":[{"id":"disc","at":"480 270","shapes":[{"ellipse":[400,400]},{"fill":"#4656D8"}],"fx":[{"gaussian-blur":0,"anim":{"blurriness":"0 -> 300 -> 0 @0f-2f"}}]}]}"##;

/// How long the panic may take to reach the caller. Before #325 the frames
/// waiting their turn were never let go: the render hung for good, which
/// any limit catches. At 1920x1080 the test took 8.3 to 9.2 s alone on the
/// box (debug) and failed a 20 s limit under a full suite's load (about 45
/// on 14 cores); at 960x540 it takes 2.5 times less, and two minutes leave
/// room for far more load than that.
const PANIC_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

/// A frame that panics while frames drawn ahead of their turn wait for it
/// reaches the caller at once: the frames waiting their turn are let go,
/// not left waiting for a frame that will never be handed over.
#[test]
fn a_panic_in_order_reaches_the_caller_promptly() {
    let _turn = machine_turn();
    let before = nakkash_machine::thread_limit();
    // Two threads hand four frames ahead at most; fifty frames wait.
    limit_threads(NonZero::new(2).unwrap());
    let (done, finished) = std::sync::mpsc::channel();
    let caller = std::thread::spawn(move || {
        // Frame 1 is blurred far, so the other thread draws the frames
        // after it and waits for its turn long before it is handed over.
        // (Frame 0 is drawn alone, while what a frame costs is unknown.)
        let session: Session = HEAVY_FIRST.parse().unwrap();
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.render_in_order(0..50, RenderOptions::GOLDEN, |frame, _| {
                assert_ne!(frame, 1, "frame 1, drawn last, panics");
                Ok(())
            })
        }));
        let _ = done.send(run.is_err());
    });
    let panicked = finished.recv_timeout(PANIC_LIMIT);
    nakkash_machine::set_thread_limit(before);
    assert_eq!(
        panicked,
        Ok(true),
        "the panic reached the caller within {PANIC_LIMIT:?}"
    );
    caller.join().expect("the caller's thread ended");
}

/// A diff's frames, and a fidelity run's, are drawn on the drawing pool,
/// as a render's are, so frames and their rows share its threads ([D75]).
///
/// [D75]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D075-a-frame-is-drawn-on-every-thread-of-its-render.md
#[test]
fn each_frame_draws_on_the_pool() {
    let _turn = machine_turn();
    let session: Session = TINY.parse().unwrap();
    let pools = session
        .each_frame((0..6).collect(), &|_, _: usize| {
            Ok(rayon::current_thread_index())
        })
        .unwrap();
    assert_eq!(pools.len(), 6);
    assert!(pools.iter().all(Option::is_some), "{pools:?}");
}

/// A diff's frames are admitted side by side only as the budget allows,
/// as a render's are: under a budget with no room, one at a time; with
/// room, several at once.
#[rstest]
#[case::no_room(0, false)]
#[case::room_for_every_frame(1 << 30, true)]
fn each_frame_admits_frames_under_the_budget(#[case] room: u64, #[case] side_by_side: bool) {
    let _turn = machine_turn();
    let session: Session = TINY.parse().unwrap();
    let at_once = within(4, room, || {
        session
            .each_frame((0..12).collect(), &|_, _: usize| {
                hold(16 << 20, 20);
                Ok(())
            })
            .unwrap();
        nakkash_raster::memory::stats().frames_at_once
    });
    assert_eq!(at_once > 1, side_by_side, "frames drawn at once: {at_once}");
    assert!(at_once >= 1, "frames drawn at once: {at_once}");
}

/// Without a budget set by hand, the budget is the machine's for the
/// threads a render draws on; one set by hand stays.
#[rstest]
#[case::the_machine_s_for_one_thread(false, Some(36 << 30), 1, Some(4 << 30))]
#[case::the_machine_s_for_ten_threads(false, Some(36 << 30), 10, Some(9 << 30))]
#[case::memory_not_known(false, None, 10, Some(nakkash_machine::DEFAULT_BUDGET_UNKNOWN))]
#[case::set_by_hand(true, Some(36 << 30), 10, None)]
fn the_default_budget_follows_the_threads(
    #[case] by_hand: bool,
    #[case] memory: Option<u64>,
    #[case] threads: usize,
    #[case] budget: Option<u64>,
) {
    assert_eq!(default_budget(by_hand, memory, threads), budget);
}

#[rstest::rstest]
#[case::one_per_processor(100, 8, 0, 8)]
#[case::the_limit(100, 8, 2, 2)]
#[case::a_limit_past_the_processors(100, 8, 12, 12)]
#[case::no_more_than_there_are_frames(3, 8, 0, 3)]
#[case::one_for_no_frames(0, 8, 2, 1)]
fn renders_draw_on_one_thread_per_processor_or_the_limit(
    #[case] frames: usize,
    #[case] processors: usize,
    #[case] limit: usize,
    #[case] threads: u32,
) {
    assert_eq!(threads_for(frames, processors, limit), threads);
}

#[test]
fn check_and_at_measure_a_fitted_text_as_it_is_drawn() {
    let scene = |fit: &str| {
        format!(
            r##"{{"nakkash":1,"size":"1280x720","fps":10,"dur":"1s","layers":[{{"id":"title","at":"400 360","text":"Extraordinarily","font":"Inter Variable 120","fill":"#FFFFFF"{fit}}}]}}"##
        )
    };
    let session = |fit: &str| scene(fit).parse::<Session>().expect("a valid scene");
    let found = |session: &Session| {
        let report = session.check().expect("check");
        report
            .violations
            .iter()
            .map(|v| v.code.to_string())
            .collect::<Vec<_>>()
    };
    let ids = ["title".to_string()];
    let written = session("");
    let fitted = session(r#","fit":"shrink 600x300""#);
    // Set as written the word runs off the canvas's left edge; fitted it is inside.
    assert!(
        found(&written).contains(&"offscreen".to_string()),
        "{:?}",
        found(&written)
    );
    assert_eq!(found(&fitted), Vec::<String>::new());
    assert_ne!(written.at("0s", &ids), fitted.at("0s", &ids));
    // A text that already fits is the same scene.
    let roomy = session(r#","fit":"shrink 4000x1000""#);
    assert_eq!(written.at("0s", &ids), roomy.at("0s", &ids));
    assert_eq!(written.display_list(0.0), roomy.display_list(0.0));
}

/// A layout a scene file may be written in, as the tool or person that
/// wrote it would write any value.
#[derive(Debug, Clone, Copy)]
enum Layout {
    /// The canonical form: keys on the first line, one layer per line.
    Canonical,
    /// Two spaces a level, one key per line.
    Indent2,
    /// Four spaces a level.
    Indent4,
    /// One line, no spaces.
    Minified,
    /// Two spaces a level, lines ended with CR LF.
    Crlf,
}

impl Layout {
    /// `value` written in this layout.
    fn write(self, value: &serde_json::Value) -> String {
        use serde::Serialize;
        let pretty = |indent: &[u8]| {
            let mut out = Vec::new();
            let formatter = serde_json::ser::PrettyFormatter::with_indent(indent);
            let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
            value.serialize(&mut serializer).unwrap();
            String::from_utf8(out).unwrap() + "\n"
        };
        match self {
            Layout::Canonical => write_document(value),
            Layout::Indent2 => pretty(b"  "),
            Layout::Indent4 => pretty(b"    "),
            Layout::Minified => value.to_string(),
            Layout::Crlf => pretty(b"  ").replace('\n', "\r\n"),
        }
    }
}

/// A scene with what edits reach: slots, roles, a composition shown by a
/// layer, text, and numbers in lists.
fn edited_scene() -> serde_json::Value {
    serde_json::json!({
        "nakkash": 1, "size": "1920x1080", "fps": 30, "dur": "30f", "bg": "$paper",
        "slots": {"paper": "#F1EEE7", "ink": "#15171C"},
        "roles": {"headline": "title", "accent": "$ink"},
        "comps": {"card": {"size": "600x300", "dur": "30f", "layers": [
            {"id": "label", "text": "New", "font": "Inter Variable 48 700", "fill": "$ink"}
        ]}},
        "layers": [
            {"id": "title", "text": "Every frame, checked.", "font": "Inter Variable 150 800",
             "fill": "$ink", "anchor": [0, 0], "position": [320, 600]},
            {"id": "card", "comp": "card", "position": [960, 300]}
        ]
    })
}

/// The scene written in `layout` to a fresh folder; split, the scene
/// file and its composition's file.
fn written_scene(name: &str, layout: Layout, split: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-engine-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("comps")).expect("create scratch dir");
    let path = dir.join("scene.json");
    let raw = edited_scene();
    let (top, comps) = match split {
        true => nakkash_format::include::split(&raw),
        false => (raw, Vec::new()),
    };
    for (file, comp) in comps {
        fs::write(dir.join(file), layout.write(&comp)).expect("write composition");
    }
    fs::write(&path, layout.write(&top)).expect("write scene");
    path
}

/// Each file of the scene at `path`, with its text.
fn texts(path: &Path) -> Vec<(PathBuf, String)> {
    let card = path.with_file_name("comps").join("card.json");
    [path.to_owned(), card]
        .into_iter()
        .filter(|file| file.exists())
        .map(|file| {
            let text = fs::read_to_string(&file).expect("read");
            (file, text)
        })
        .collect()
}

/// An edit saved over a scene file, in any layout and split or not, is
/// the edited scene in that layout: every byte it does not change is
/// kept, and what it adds is written as its neighbours are.
#[rstest]
fn a_saved_edit_keeps_the_layout(
    #[values(
        Layout::Canonical,
        Layout::Indent2,
        Layout::Indent4,
        Layout::Minified,
        Layout::Crlf
    )]
    layout: Layout,
    #[values(false, true)] split: bool,
    #[values(
        "title fill=#E2583E",
        "title position=[320,650]",
        "$paper=#15171C $ink=#F1EEE7",
        "@headline text=\"Every cut, checked.\"",
        "@accent=#E2583E",
        "card/label text=Sale",
        "title anchor=none",
        "title hidden=true",
        "scene comps.card.layers[label].text=Sale",
        "scene layers[card]=none"
    )]
    line: &str,
) {
    let words: String = line.chars().filter(char::is_ascii_alphanumeric).collect();
    let name = format!("layout-{layout:?}-{split}-{words}");
    let path = written_scene(&name, layout, split);
    let mut session = Session::open(&path).expect("open");
    session.apply(line).expect("edit");
    session.save().expect("save");
    let raw = session.document().raw();
    let (top, comps) = match split {
        true => nakkash_format::include::split(raw),
        false => (raw.clone(), Vec::new()),
    };
    let mut want = vec![(path.clone(), layout.write(&top))];
    for (file, comp) in comps {
        want.push((path.with_file_name(file), layout.write(&comp)));
    }
    assert_eq!(texts(&path), want, "{line} in {layout:?}, split {split}");
    assert_eq!(
        Session::open(&path).expect("reopen").scene(),
        session.scene()
    );
}

/// The finding's repro: a scene written two spaces a level, one key per
/// line, was written back whole in canonical form by `title
/// fill=#E2583E`; the edit changes that one line now.
#[test]
fn a_one_value_edit_of_a_pretty_file_is_a_one_line_diff() {
    let before = r##"{
  "nakkash": 1,
  "size": "1920x1080",
  "fps": 30,
  "dur": "30f",
  "bg": "#F1EEE7",
  "layers": [
    {
      "id": "title",
      "text": "Every frame, checked.",
      "font": "Inter Variable 150 800",
      "fill": "#15171C",
      "anchor": [
        0,
        0
      ],
      "position": [
        320,
        600
      ]
    }
  ]
}
"##;
    let path = scratch_copy("pretty_repro");
    fs::write(&path, before).expect("write");
    let mut session = Session::open(&path).expect("open");
    session.edit("title fill=#E2583E").expect("edit");
    session.save().expect("save");
    let after = fs::read_to_string(&path).expect("read back");
    assert_eq!(after, before.replace("#15171C", "#E2583E"));
    let changed: Vec<(&str, &str)> = before
        .lines()
        .zip(after.lines())
        .filter(|(was, now)| was != now)
        .collect();
    assert_eq!(
        changed,
        [(
            "      \"fill\": \"#15171C\",",
            "      \"fill\": \"#E2583E\","
        )]
    );
}

/// A scene file that is no longer JSON when the session saves is not
/// written over.
#[test]
fn a_file_that_turned_to_another_text_is_not_written_over() {
    let path = scratch_copy("turned");
    let mut session = Session::open(&path).expect("open");
    session.apply("card fill=#E2583E").expect("edit");
    fs::write(&path, "not json").expect("write");
    assert_eq!(session.save().unwrap_err().kind, Kind::Syntax);
    assert_eq!(fs::read_to_string(&path).expect("read"), "not json");
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(24))]

    /// Whatever values an edit sets, the scene saved over its file reads
    /// back as exactly the edited scene.
    #[test]
    fn a_saved_edit_reads_back_as_the_edited_scene(
        layout in proptest::prop_oneof![
            proptest::prelude::Just(Layout::Canonical),
            proptest::prelude::Just(Layout::Indent2),
            proptest::prelude::Just(Layout::Minified),
            proptest::prelude::Just(Layout::Crlf),
        ],
        split in proptest::bool::ANY,
        fill in "#[0-9A-F]{6}",
        x in -4000i32..4000,
        y in -4000.0f64..4000.0,
        text in "[A-Za-z0-9 ,.!]{0,24}",
    ) {
        let path = written_scene("property", layout, split);
        let mut session = Session::open(&path).expect("open");
        let line = format!(
            "title fill={fill} position=[{x},{y}] text={}",
            serde_json::Value::from(text.as_str())
        );
        session.apply(&line).expect("edit");
        session.apply(&format!("card/label text={}", serde_json::Value::from(text))).expect("edit");
        session.save().expect("save");
        let reopened = Session::open(&path).expect("reopen");
        proptest::prop_assert_eq!(
            nakkash_format::canon::canonical(reopened.document().raw()),
            nakkash_format::canon::canonical(session.document().raw())
        );
        proptest::prop_assert_eq!(reopened.scene(), session.scene());
    }
}

/// A composition grown 1920 times whose layer has a soft mask used to panic
/// inside the rasteriser, where the mask's canvas passed 16 bits.
#[test]
fn a_mask_grown_past_what_can_be_drawn_is_an_error_that_names_its_layer() {
    let scene = r##"{"nakkash":1,"size":"64x36","fps":25,"dur":"1s","bg":"#000000",
        "comps":{"glow":{"size":"64x36","dur":"1s","layers":[
            {"id":"light","rect":"60x20","fill":"#ffffff","position":[32,18],
             "mask":[{"mask":"M-20,-5 L20,-5 L20,5 L-20,5 Z","feather":[40,40]}]}]}},
        "layers":[{"id":"grown","comp":"glow","collapse":true,"anchor":[32,18],
                   "position":[32,18],"scale":SCALE}]}"##;
    let open = |scale: &str| {
        let text = scene.replace("SCALE", scale);
        Session::open_text("grown.json", text).expect("open")
    };
    assert!(open("1").render(0.0).is_ok());
    let e = open("1920").render(0.0).unwrap_err();
    assert_eq!(e.kind, Kind::OutOfRange);
    let said = e.to_string();
    assert!(said.contains("light") && said.contains("feather"), "{said}");
}
