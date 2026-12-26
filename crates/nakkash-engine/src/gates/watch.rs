//! `still` and `small_text`: what somebody watching the scene meets, over
//! the whole frame ([D432]). `still` is a stretch in which the picture does
//! not change at all; `small_text` one in which the largest text on screen
//! is too small to read on a phone.
//!
//! Both are measured in the one pass over the frames ([`super::gates`]):
//! `still` compares the drawings `flash` reads, `small_text` reads the
//! sizes from the evaluated frame.
//!
//! [D432]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D432-a-picture-that-stands-still-and-text-too-small-are.md

use nakkash_format::Address;
use nakkash_format::address::SCENE;
use nakkash_hash::ContentHasher;
use nakkash_query::{Code, Measure, Report, Severity, Unit, Violation};
use nakkash_raster::Image;
use nakkash_raster::kurbo::Rect;
use nakkash_scene::{ContentState, FrameState, SceneGraph, address_of, walk};

use super::footage::{shows, stretch_at};

/// The longest a picture may stand still, in seconds. A closing card is
/// held 1 to 1.5 s; past that a viewer takes the film for stopped.
const LONGEST_STILL: f64 = 1.5;

/// The shortest scene `still` measures, in seconds. A shorter one is a
/// title card or a lower third, which is held on purpose.
const SHORTEST_FILM: f64 = 10.0;

/// The least size of the largest text on screen, as a share of the
/// canvas's shorter side: 32 px of 1080.
const SMALLEST: f64 = 32.0 / 1080.0;

/// The longest every text on screen may be smaller than that, in seconds:
/// a pass through a wide shot before the camera closes in.
const LONGEST_SMALL: f64 = 1.0;

/// At least this opaque, a text is there to be read, as `text_hold` has it.
const READABLE_OPACITY: f64 = 0.9;

/// A comparison of sizes and times in floating point.
const EPSILON: f64 = 1e-6;

/// The largest text of one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Largest {
    /// Its layer's place in the graph's paths.
    index: usize,
    /// The size its type is drawn at, in canvas px.
    size: f64,
}

/// What `image`, a frame drawn whole, is told from another by.
pub(super) fn picture(image: &Image) -> u128 {
    ContentHasher::new("gate-frame")
        .bytes(image.pixels())
        .finish()
}

/// The largest text that can be read in `state`, a frame of `graph`.
pub(super) fn largest(graph: &SceneGraph, state: &FrameState) -> Option<Largest> {
    let canvas = Rect::new(0.0, 0.0, graph.root.width, graph.root.height);
    walk(graph, state)
        .filter(|visit| visit.opacity >= READABLE_OPACITY && shows(visit, canvas))
        .filter_map(|visit| {
            let ContentState::Text { text, .. } = &visit.node.content else {
                return None;
            };
            let size = text
                .layout
                .runs
                .iter()
                .filter(|run| !run.glyphs.is_empty())
                .map(|run| run.size * run.stretch)
                .fold(0.0, f64::max);
            let size = size * stretch_at(visit.plane, visit.bounds().center());
            (size > 0.0).then_some(Largest {
                index: visit.index,
                size,
            })
        })
        .max_by(|a, b| a.size.total_cmp(&b.size))
}

/// The report of both rules on `graph`: `pictures` holds each frame's
/// [`picture`], in order, none when the frames were not drawn; `texts` each
/// frame's [`largest`].
pub(super) fn report(graph: &SceneGraph, pictures: &[u128], texts: &[Option<Largest>]) -> Report {
    let mut report = still(pictures, graph.root.fps);
    report.join(small_text(graph, texts));
    report
}

/// A scene that is short or never changes is a card, not a film, and passes.
fn still(pictures: &[u128], fps: f64) -> Report {
    let scene: Address = SCENE.parse().expect("the scene's address");
    let runs: Vec<&[u128]> = pictures.chunk_by(|a, b| a == b).collect();
    let mut report = Report::default();
    let film = pictures.len() as f64 / fps >= SHORTEST_FILM - EPSILON;
    if film && runs.len() > 1 {
        let mut first = 0;
        for run in runs {
            let frames = run.len() as u32;
            let seconds = f64::from(frames) / fps;
            if seconds > LONGEST_STILL + EPSILON {
                report.violations.push(warning(
                    Code::Still,
                    scene.clone(),
                    (first, first + frames - 1),
                    Measure::Above {
                        value: tenths_up(seconds),
                        limit: LONGEST_STILL,
                        unit: Unit::Seconds,
                    },
                ));
            }
            first += frames;
        }
    }
    report.passed = usize::from(film && report.violations.is_empty());
    report
}

/// The stretches in which there is text and none of it is large enough.
fn small_text(graph: &SceneGraph, texts: &[Option<Largest>]) -> Report {
    let least = graph.root.width.min(graph.root.height) * SMALLEST;
    let small = |text: &Option<Largest>| text.is_some_and(|t| t.size < least - EPSILON);
    let paths = graph.paths();
    let mut report = Report::default();
    let mut first = 0;
    for run in texts.chunk_by(|a, b| small(a) == small(b)) {
        let frames = run.len() as u32;
        let seconds = f64::from(frames) / graph.root.fps;
        if small(&run[0]) && seconds > LONGEST_SMALL + EPSILON {
            // The layer that comes closest is the one to enlarge.
            let best = run
                .iter()
                .flatten()
                .max_by(|a, b| a.size.total_cmp(&b.size))
                .expect("a small text in the run");
            report.violations.push(warning(
                Code::SmallText,
                address_of(&paths[best.index]),
                (first, first + frames - 1),
                Measure::Below {
                    value: best.size.floor(),
                    limit: least.ceil(),
                    unit: Unit::Px,
                },
            ));
        }
        first += frames;
    }
    let any = texts.iter().any(Option::is_some);
    report.passed = usize::from(any && report.violations.is_empty());
    report
}

/// `seconds` in tenths, rounded away from the limit so the gap shows.
fn tenths_up(seconds: f64) -> f64 {
    (seconds * 10.0 - EPSILON).ceil() / 10.0
}

/// A warning of `code` on `address` over the frames of `run`.
fn warning(code: Code, address: Address, run: (u32, u32), measure: Measure) -> Violation {
    Violation {
        severity: Severity::Warning,
        code,
        address,
        first_frame: run.0,
        last_frame: run.1,
        measure,
        fix: None,
        with: None,
        copies: Vec::new(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/gates/watch.rs"]
mod tests;
