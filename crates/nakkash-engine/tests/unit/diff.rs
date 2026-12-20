//! Unit tests for `src/diff.rs`: a scene against references drawn from
//! itself, moved, missing, sampled between frames, and refused.

use std::fmt;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pretty_assertions::assert_eq;
use rstest::rstest;
use tracing::Subscriber;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};

use super::*;
use crate::record::{DrawnFrom, SampleReuse};
use crate::telemetry::timing::{STAGE_FIELD, STAGE_SPAN, STAGE_TARGET};
use crate::test_support::with_subscriber;

/// A 40x20 scene at 10 fps lasting 1 s: a white square crossing a black
/// canvas, and a grey bar that a reference may leave out.
pub(crate) const SCENE: &str = r##"{"nakkash":1,"size":"40x20","fps":10,"dur":"1s","bg":"#000000","layers":[
{"id":"bar","rect":"40x4","fill":"#808080","at":"20 18"},
{"id":"box","rect":"10x10","fill":"#FFFFFF","anim":{"position":"5,10 -> 35,10 @0-10f"}}]}"##;

/// A session on `text`.
pub(crate) fn session(text: &str) -> Session {
    text.parse().expect("a valid scene")
}

/// A scratch folder for the test `name`, empty.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-diff-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create a scratch folder");
    dir
}

/// Writes `session` drawn at each of `frames` into a new scratch folder.
pub(crate) fn references(name: &str, session: &Session, frames: &[f64]) -> Vec<PathBuf> {
    let dir = scratch(name);
    frames
        .iter()
        .enumerate()
        .map(|(i, frame)| {
            let path = dir.join(format!("f{i:03}.png"));
            let image = session.render(*frame).expect("draw a reference");
            fs::write(&path, image.to_png().expect("encode")).expect("write");
            path
        })
        .collect()
}

/// Options comparing with `frames` at `fps` from the start.
pub(crate) fn options(frames: Vec<PathBuf>, fps: f64) -> DiffOptions {
    DiffOptions {
        frames,
        fps,
        start: 0.0,
        tolerance: DiffOptions::TOLERANCE,
        images: None,
        ignore: Vec::new(),
        record: None,
        reuse: None,
        report: false,
    }
}

/// The sources of `reuse` opened for a diff of a scene of [`SCENE`]'s
/// canvas with `opts`: a diff sees its replay, never its scene's text.
pub(crate) fn opened_for(opts: &DiffOptions, reuse: &SampleReuse) -> Reusing {
    let replay = opts.replay(&session(SCENE)).unwrap();
    let drawn_from = DrawnFrom::of("m001", SCENE, &replay).unwrap();
    Reusing::open(reuse, &drawn_from).unwrap()
}

/// A layer that counts the engine's steps named `name` as they start, on
/// any thread the subscriber is entered on.
#[derive(Clone)]
pub(crate) struct Steps {
    /// The step's name, such as `render` or `display`.
    name: &'static str,
    /// How many started.
    count: Arc<AtomicUsize>,
}

impl Steps {
    /// A layer counting the steps named `name`, none yet.
    pub(crate) fn named(name: &'static str) -> Steps {
        Steps {
            name,
            count: Arc::default(),
        }
    }

    /// How many started so far.
    pub(crate) fn count(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }
}

impl<S: Subscriber> Layer<S> for Steps {
    fn on_new_span(&self, attrs: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
        let meta = attrs.metadata();
        if meta.target() == STAGE_TARGET && meta.name() == STAGE_SPAN {
            let mut step = IsStep(self.name, false);
            attrs.record(&mut step);
            self.count.fetch_add(usize::from(step.1), Ordering::Relaxed);
        }
    }
}

/// Whether a step span's name is the one sought.
struct IsStep(&'static str, bool);

impl Visit for IsStep {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.1 |= field.name() == STAGE_FIELD && value == self.0;
    }

    // Step names are strings, which arrive through `record_str`.
    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
}

/// Runs `body` with each of `steps` counting.
pub(crate) fn counting(steps: &[&Steps], body: impl FnOnce()) {
    let layers: Vec<Steps> = steps.iter().map(|&steps| steps.clone()).collect();
    with_subscriber(tracing_subscriber::registry().with(layers), body);
}

/// How many renders the engine draws while `body` runs.
pub(crate) fn renders(body: impl FnOnce()) -> usize {
    let steps = Steps::named("render");
    counting(&[&steps], body);
    steps.count()
}

#[rstest]
#[case::plain(&[], 2)]
#[case::with_an_ignored_layer(&["bar"], 3)]
fn each_frame_is_drawn_once_with_its_masks(#[case] ignore: &[&str], #[case] per_frame: usize) {
    let scene = session(SCENE);
    // A folder per case: `cargo test` runs the cases as threads of one process.
    let name = format!("once-{}", ignore.join("-"));
    let frames = references(&name, &scene, &[0.0, 5.0, 10.0]);
    let mut opts = options(frames, 10.0);
    opts.ignore = ignore.iter().map(|a| a.parse().unwrap()).collect();
    let n = renders(|| {
        scene.diff(&opts).unwrap();
    });
    assert_eq!(n, 3 * per_frame);
}

#[test]
fn a_scene_matches_its_own_frames_exactly() {
    let scene = session(SCENE);
    let frames = references("own", &scene, &[0.0, 3.0, 6.0, 9.0]);
    let diff = scene.diff(&options(frames, 10.0 / 3.0)).unwrap();
    assert_eq!(diff.frames.len(), 4);
    let errors: Vec<[f64; 6]> = diff
        .frames
        .iter()
        .map(|f| {
            [f.content, f.drawn, f.union]
                .iter()
                .flat_map(|e| [e.mean, e.failing])
                .collect::<Vec<_>>()
                .try_into()
                .unwrap()
        })
        .collect();
    assert_eq!(errors, [[0.0; 6]; 4]);
    assert_eq!(diff.content_failing.worst, 0.0);
    assert!(
        diff.frames
            .iter()
            .all(|f| f.content.pixels == f.drawn.pixels)
    );
    assert!(diff.frames.iter().all(|f| f.drawn.psnr.is_none()));
    assert!((diff.frames[1].time - 0.3).abs() < 1e-12);
    assert!(diff.frames[0].drawn.pixels > 0);
    assert!(diff.frames[0].union.pixels > diff.frames[0].drawn.pixels);
}

#[test]
fn reference_frames_show_the_scene_frame_at_or_before_their_time() {
    // A 20 fps render of a 10 fps scene shows each scene frame twice (D192).
    let scene = session(SCENE);
    let held: Vec<f64> = (0..20).map(|i| f64::from(i / 2)).collect();
    let frames = references("held", &scene, &held);
    let diff = scene.diff(&options(frames, 20.0)).unwrap();
    assert_eq!(diff.union_mean.worst, 0.0);
    assert!(
        (diff.frames[3].time - 0.1).abs() < 1e-12,
        "{}",
        diff.frames[3].time
    );
    // Drawn between the scene's frames, the references no longer match.
    let halves: Vec<f64> = (0..20).map(|i| f64::from(i) * 0.5).collect();
    let between = references("halves", &scene, &halves);
    let diff = scene.diff(&options(between.clone(), 20.0)).unwrap();
    assert!(diff.union_mean.worst > 0.0);
    let wrong = scene.diff(&options(between, 10.0));
    assert_eq!(wrong.unwrap_err().kind, Kind::OutOfRange);
}

#[rstest]
#[case::on_a_frame(0.1, 10.0, 0.1)]
#[case::between_frames(4.5045, 30.0, 4.5)]
#[case::well_before_the_next(0.499, 25.0, 0.48)]
#[case::a_preview_shows_the_next_frame_early(2.5025, 25.0, 2.52)]
#[case::a_preview_holds_a_faster_scene(4.5045, 60.0, 4.5)]
#[case::past_the_half_of_a_frame(1.021, 25.0, 1.0)]
#[case::rounded_rate(15.0 / (30_000.0 / 1001.0), 29.970_001, 15.0 / 29.970_001)]
#[case::no_rate(0.37, 0.0, 0.37)]
fn a_reference_time_shows_the_scene_frame_it_leads_into(
    #[case] time: f64,
    #[case] fps: f64,
    #[case] shown: f64,
) {
    assert!(
        (shown_time(time, fps) - shown).abs() < 1e-9,
        "{}",
        shown_time(time, fps)
    );
}

#[test]
fn a_misplaced_element_counts_over_all_the_scene_draws() {
    let scene = session(SCENE);
    let late = session(&SCENE.replace("5,10 -> 35,10", "15,10 -> 45,10"));
    let frames = references("late", &late, &[0.0, 1.0, 2.0]);
    let diff = scene.diff(&options(frames, 10.0)).unwrap();
    let first = &diff.frames[0];
    assert!(first.drawn.failing > 0.0, "{first:?}");
    assert!(first.union.pixels > first.drawn.pixels);
    assert!(diff.union_failing.worst > 0.0);
    assert_eq!(
        diff.union_failing.worst_frame,
        diff.frames
            .iter()
            .max_by(|a, b| a.union.failing.total_cmp(&b.union.failing))
            .map(|f| f.file.clone())
            .unwrap()
    );
}

#[test]
fn content_the_scene_misses_counts_only_over_the_content() {
    let empty = session(&SCENE.replace(r#""fill":"#, r#""hidden":true,"fill":"#));
    let frames = references("missing", &session(SCENE), &[0.0, 5.0]);
    let diff = empty.diff(&options(frames, 2.0)).unwrap();
    let first = &diff.frames[0];
    assert_eq!((first.drawn.pixels, first.union.pixels), (0, 0));
    assert_eq!(
        (diff.drawn_failing.worst, diff.union_failing.worst),
        (0.0, 0.0)
    );
    assert!(first.content.pixels > 0, "{first:?}");
    assert_eq!(diff.content_failing.mean, 1.0);
    assert!(diff.content_mean.mean > 0.0);
}

#[test]
fn an_ignored_layer_is_neither_drawn_nor_measured() {
    let scene = session(SCENE);
    // The reference fills the bar with something else, as footage would.
    let filled = session(&SCENE.replace("#808080", "#20C0FF"));
    let frames = references("ignored", &filled, &[0.0, 5.0]);
    let measured = scene.diff(&options(frames.clone(), 2.0)).unwrap();
    assert!(measured.union_mean.worst > 0.0);
    assert!(measured.content_failing.worst > 0.0);
    let ignoring = DiffOptions {
        ignore: vec!["bar".parse().unwrap()],
        ..options(frames, 2.0)
    };
    let diff = scene.diff(&ignoring).unwrap();
    assert_eq!(diff.union_mean.worst, 0.0);
    assert_eq!(diff.content_failing.worst, 0.0);
    assert_eq!(diff.frames[0].content.pixels, diff.frames[0].drawn.pixels);
    let unknown = DiffOptions {
        ignore: vec!["nope".parse().unwrap()],
        ..ignoring
    };
    assert!(scene.diff(&unknown).is_err());
}

#[test]
fn error_images_mark_the_failing_pixels() {
    let scene = session(SCENE);
    let late = session(&SCENE.replace("5,10 -> 35,10", "15,10 -> 45,10"));
    let dir = scratch("images");
    let mut with_images = options(references("images-ref", &late, &[0.0]), 10.0);
    with_images.images = Some(dir.clone());
    scene.diff(&with_images).unwrap();
    let image = Image::from_png(&fs::read(dir.join("f000.png")).unwrap()).unwrap();
    assert_eq!(image.pixel(5, 10), Some([255, 0, 0, 255]));
    // The reference's box where the scene draws nothing: missed content.
    assert_eq!(image.pixel(15, 10), Some([255, 63, 63, 255]));
}

#[test]
fn refuses_frames_of_another_size_and_folders_without_frames() {
    let scene = session(SCENE);
    let dir = scratch("size");
    let small = Image::new(2, 2, vec![0; 16]).unwrap();
    let path = dir.join("f000.png");
    fs::write(&path, small.to_png().unwrap()).unwrap();
    let error = scene.diff(&options(vec![path], 10.0)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(
        error.message.contains("is 2x2, the scene 40x20"),
        "{}",
        error.message
    );
    let empty = scratch("empty");
    assert_eq!(
        DiffOptions::frames_in(&empty).unwrap_err().kind,
        Kind::Missing
    );
}

#[test]
fn pooling_takes_the_mean_the_99th_percentile_and_the_worst_frame() {
    let frame = |file: &str, mean: f64| FrameDiff {
        file: file.into(),
        time: 0.0,
        content: Error::default(),
        drawn: Error {
            mean,
            ..Error::default()
        },
        union: Error::default(),
    };
    let frames: Vec<FrameDiff> = (0..100)
        .map(|i| frame(&format!("f{i}"), f64::from(i) / 100.0))
        .collect();
    let pooled = pooled(&frames, |f| f.drawn.mean);
    assert!((pooled.mean - 0.495).abs() < 1e-9);
    assert_eq!((pooled.p99, pooled.worst), (0.98, 0.99));
    assert_eq!(pooled.worst_frame, "f99");
    assert_eq!(super::pooled(&[], |f| f.drawn.mean), Pooled::default());
}
