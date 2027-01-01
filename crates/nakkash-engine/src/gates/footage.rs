//! `no_frame` and `upscale`: the files a scene's `video` and `image`
//! layers draw, against what the layers ask of them ([D428], [D429]).
//!
//! They need the files, so they are gates and not rules of
//! `nakkash-query`, but only a clip's tables and a picture's size: nothing
//! is drawn for them. Each frame's layers are read from the state the one
//! pass over the frames evaluated ([`super::gates`]), and those that can
//! show at a frame are measured there.
//!
//! [D428]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D428-a-video-layer-with-nothing-to-draw-is-reported.md
//! [D429]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D429-a-picture-drawn-far-above-its-own-size-is-reported.md

use std::collections::{BTreeMap, HashMap, HashSet};

use glam::{DMat2, DMat3, DVec2};
use nakkash_format::address::Id;
use nakkash_format::key::{IMAGE, VIDEO};
use nakkash_format::{Address, Diagnostic, Fitted, Result, Scene};
use nakkash_query::{Code, Measure, Report, Severity, Unit, Violation};
use nakkash_raster::kurbo::{Point, Rect};
use nakkash_scene::{ContentState, FrameState, SceneGraph, Visit, address_of, walk};

use crate::session::Session;

/// The most canvas px one px of a file is drawn over, across or down,
/// before its softness shows beside what is drawn at the output's own
/// resolution ([D429]).
///
/// [D429]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D429-a-picture-drawn-far-above-its-own-size-is-reported.md
const MOST_SCALE: f64 = 2.0;

/// How far above [`MOST_SCALE`] a scale is still it: the product of a
/// layer's scales in floating point.
const EPSILON: f64 = 1e-6;

/// The most layers of one composition `upscale` names one by one. When
/// more of them break it, as the pictures of a film's frames each on a
/// layer of its own, the `comp` layer they are in is named instead.
const MOST_NAMED: usize = 3;

/// One layer measured at one frame.
pub(super) struct Seen {
    /// Its place in the graph's paths.
    index: usize,
    frame: u32,
    what: What,
}

/// What a layer's file has for it at one frame.
enum What {
    /// A clip or a sequence, with no frame at the layer's time.
    NoFrame,
    /// A picture or a clip's frame, drawn this many times its own size.
    Drawn {
        /// Whether it is a clip's, or a sequence's.
        video: bool,
        scale: f64,
    },
    /// Something with no size of its own: vector footage.
    Vector,
}

/// Every `video` and `image` layer that can show in `state`, `frame` of
/// `graph`, measured.
///
/// # Errors
/// The first file that does not read, in paint order.
pub(super) fn sample(
    session: &Session,
    graph: &SceneGraph,
    frame: u32,
    state: &FrameState,
) -> Result<Vec<Seen>> {
    let canvas = Rect::new(0.0, 0.0, graph.root.width, graph.root.height);
    let mut seen = Vec::new();
    for visit in walk(graph, state) {
        let what = match &visit.node.content {
            ContentState::Video { .. } | ContentState::Image(_) if !shows(&visit, canvas) => {
                continue;
            }
            ContentState::Video { video, seconds } => {
                let Some(path) = &video.path else { continue };
                match session.footage_at(path, video, *seconds).at(VIDEO)? {
                    None => What::NoFrame,
                    Some(size) => {
                        let whole = Rect::from_origin_size((0.0, 0.0), size);
                        What::Drawn {
                            video: true,
                            scale: scale(&visit, video.fit.place(whole, video.frame)),
                        }
                    }
                }
            }
            ContentState::Image(image) => {
                let Some(path) = &image.path else { continue };
                match session.still_size(path, image.alpha).at(IMAGE)? {
                    None => What::Vector,
                    Some(size) => {
                        let whole = Rect::from_origin_size((0.0, 0.0), size);
                        let part = image.crop.unwrap_or(whole);
                        What::Drawn {
                            video: false,
                            scale: scale(&visit, image.fit.place(part, image.frame)),
                        }
                    }
                }
            }
            _ => continue,
        };
        seen.push(Seen {
            index: visit.index,
            frame,
            what,
        });
    }
    Ok(seen)
}

/// A failure placed at a key of its layer, unless it has a place.
trait At<T> {
    fn at(self, key: &str) -> Result<T>;
}

impl<T> At<T> for Result<T> {
    fn at(self, key: &str) -> Result<T> {
        self.map_err(|e: Diagnostic| match e.path {
            Some(_) => e,
            None => e.at(key),
        })
    }
}

/// Whether some of `visit` can show on `canvas`.
pub(super) fn shows(visit: &Visit<'_>, canvas: Rect) -> bool {
    visit.visible
        && visit.opacity > 0.0
        && visit.showing(visit.bounds()).is_some_and(|box_| {
            let inside = box_.intersect(canvas);
            inside.width() > 0.0 && inside.height() > 0.0
        })
}

/// How many canvas px a px of the picture `fitted` to its box is drawn
/// over, in the direction it is stretched most, at the middle of what it
/// covers; 0 where that is behind a camera.
fn scale(visit: &Visit<'_>, fitted: Fitted) -> f64 {
    let Fitted { shown, rect } = fitted;
    let own = DMat2::from_diagonal(DVec2::new(
        rect.width() / shown.width(),
        rect.height() / shown.height(),
    ));
    let middle = rect.center();
    let largest = largest_stretch(slope(visit.plane, DVec2::new(middle.x, middle.y)) * own);
    match largest.is_finite() {
        true => largest,
        false => 0.0,
    }
}

/// How much `plane` stretches what is drawn at `at`, in the direction it
/// stretches most; 0 behind a camera.
pub(super) fn stretch_at(plane: DMat3, at: Point) -> f64 {
    let largest = largest_stretch(slope(plane, DVec2::new(at.x, at.y)));
    match largest.is_finite() {
        true => largest,
        false => 0.0,
    }
}

/// How `plane`, a projection, moves points near `at`: its derivative there.
/// Not finite where `at` is on the camera's plane, and 0 behind it.
fn slope(plane: DMat3, at: DVec2) -> DMat2 {
    let to = plane * at.extend(1.0);
    if to.z <= 0.0 {
        return DMat2::ZERO;
    }
    let point = to.truncate() / to.z;
    let along = |axis: DVec2| {
        let moved = plane * axis.extend(0.0);
        (moved.truncate() - point * moved.z) / to.z
    };
    DMat2::from_cols(along(DVec2::X), along(DVec2::Y))
}

/// The most `m` stretches any direction: its larger singular value.
fn largest_stretch(m: DMat2) -> f64 {
    let (a, b, c, d) = (m.x_axis.x, m.x_axis.y, m.y_axis.x, m.y_axis.y);
    ((a + d).hypot(b - c) + (a - d).hypot(b + c)) / 2.0
}

/// The frames one layer broke one rule at, in order, each with how badly.
pub(super) type Broken = BTreeMap<u32, f64>;

/// One layer's measures over the frames.
#[derive(Default)]
struct Measured {
    video: bool,
    sized: bool,
    empty: Broken,
    large: Broken,
}

/// The report of both rules over `samples`, in any order, without what
/// `scene`, whose graph is `graph`, does on purpose.
///
/// # Errors
/// The failure of the lowest frame that has one.
pub(super) fn report(
    scene: &Scene,
    graph: &SceneGraph,
    mut samples: Vec<(u32, Result<Vec<Seen>>)>,
) -> Result<Report> {
    samples.sort_by_key(|(frame, _)| *frame);
    let mut layers: BTreeMap<usize, Measured> = BTreeMap::new();
    for (_, seen) in samples {
        for Seen { index, frame, what } in seen? {
            let layer = layers.entry(index).or_default();
            match what {
                What::NoFrame => {
                    layer.video = true;
                    layer.empty.insert(frame, 0.0);
                }
                What::Drawn { video, scale } => {
                    layer.video |= video;
                    layer.sized = true;
                    if scale > MOST_SCALE + EPSILON {
                        layer.large.insert(frame, scale);
                    }
                }
                What::Vector => {}
            }
        }
    }
    let paths = graph.paths();
    let fps = graph.root.fps;
    let mut report = Report::default();
    let mut upscaled = Vec::new();
    for (index, layer) in layers {
        let found = |code, (first, last, _): Run, measure| Violation {
            severity: Severity::Warning,
            code,
            address: address_of(&paths[index]),
            first_frame: first,
            last_frame: last,
            measure,
            fix: None,
            with: None,
            copies: Vec::new(),
        };
        let empty = runs(&layer.empty).map(|run| {
            let measure = Measure::Above {
                value: f64::from(run.1 - run.0 + 1) / fps,
                limit: 0.0,
                unit: Unit::Seconds,
            };
            found(Code::NoFrame, run, measure)
        });
        let large = runs(&layer.large).map(|run| {
            let measure = Measure::Above {
                value: run.2,
                limit: MOST_SCALE,
                unit: Unit::Times,
            };
            found(Code::Upscale, run, measure)
        });
        report.passed += usize::from(layer.video && layer.empty.is_empty());
        report.passed += usize::from(layer.sized && layer.large.is_empty());
        let meant = |v: &Violation| !nakkash_query::intended(scene, v);
        report.violations.extend(empty.filter(meant));
        upscaled.extend(large.filter(meant));
    }
    report.violations.extend(gathered(upscaled));
    Ok(report)
}

/// `found`, the `upscale` findings layer by layer, with those of more than
/// [`MOST_NAMED`] layers of one composition told as its `comp` layer's: one
/// for each stretch of frames, with the worst of theirs.
fn gathered(found: Vec<Violation>) -> Vec<Violation> {
    let around = |v: &Violation| {
        let (_, around) = v.address.layers.split_last()?;
        (!around.is_empty()).then(|| around.to_vec())
    };
    let mut inside: HashMap<Vec<Id>, HashSet<Id>> = HashMap::new();
    for v in &found {
        if let (Some(comp), Some(own)) = (around(v), v.address.layers.last()) {
            inside.entry(comp).or_default().insert(own.clone());
        }
    }
    let mut gathered: Vec<Violation> = Vec::new();
    let mut told = HashSet::new();
    for v in &found {
        let Some(comp) = around(v).filter(|comp| inside[comp].len() > MOST_NAMED) else {
            gathered.push(v.clone());
            continue;
        };
        if !told.insert(comp.clone()) {
            continue;
        }
        let mut broken = Broken::new();
        for v in found.iter().filter(|v| around(v).as_ref() == Some(&comp)) {
            let Measure::Above { value, .. } = v.measure else {
                continue;
            };
            for frame in v.first_frame..=v.last_frame {
                let worst = broken.entry(frame).or_insert(value);
                *worst = worst.max(value);
            }
        }
        let address = Address::layer(comp);
        gathered.extend(
            runs(&broken).map(|(first_frame, last_frame, value)| Violation {
                address: address.clone(),
                first_frame,
                last_frame,
                measure: Measure::Above {
                    value,
                    limit: MOST_SCALE,
                    unit: Unit::Times,
                },
                ..v.clone()
            }),
        );
    }
    gathered
}

/// The first and the last frame of a run, and the worst value in it.
pub(super) type Run = (u32, u32, f64);

/// The runs of consecutive frames in `broken`.
pub(super) fn runs(broken: &Broken) -> impl Iterator<Item = Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (&frame, &value) in broken {
        match runs.last_mut() {
            Some((_, last, worst)) if *last + 1 == frame => {
                *last = frame;
                *worst = worst.max(value);
            }
            _ => runs.push((frame, frame, value)),
        }
    }
    runs.into_iter()
}

#[cfg(test)]
#[path = "../../tests/unit/gates/footage.rs"]
mod tests;
