//! `contrast`: a text layer's glyphs against what is drawn behind them, as
//! WCAG 2's contrast ratio, at least 4.5:1, or 3:1 for text of 24 px and up
//! on a canvas whose short side is 1080 px.
//!
//! The scene is drawn for each readable text layer at a sample of frames:
//! without the layer, for what is behind it (the `bg` of the scene and of
//! each composition it sits in, and the layers below it); with only the
//! layer, inside the `comp` layers it sits in but with no `bg` drawn, for
//! its glyphs; and with only what is drawn over it, for where it shows
//! ([D104]). What is drawn over a glyph hides it by its alpha, so the text
//! is measured on the coverage that shows: a text covered whole at a sample
//! is not measured there.
//!
//! Copies of one text, the same words drawn over each other where a
//! template stacks them for a split, an echo or a glow, are read as one
//! text: each copy's glyphs are the others' too, so against the others
//! every copy would read 1:1, and no change to the film around them could
//! read worse. The copies are drawn together, and measured against what
//! is behind all of them.
//!
//! A sample is measured as the one pass over the frames meets it
//! ([`super::gates`], [D90]): each of its drawings is made from the frame
//! evaluated once, its motion blur's moments too, and the frame whole is
//! the one `flash` drew.
//!
//! A text drawn with an outline thick enough to frame its letters
//! ([`OUTLINE_PX`], [`OUTLINE_SHARE`]) reads against its outline as well
//! as against what is behind it ([D132]): white captions ringed in black
//! read over a white sky. Its ratio is the better of the two: the frame
//! behind, read as above, and its fill against its outline, each read in
//! the frame as drawn.
//!
//! A text none of whose samples shows it may be one no frame shows
//! ([D531]): then the frames are drawn with it and without it, and when
//! every pair is the same picture, it is reported as `unseen`.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
//! [D104]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D104-the-checks-measure-text-where-it-can-show.md
//! [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use nakkash_format::Result;
use nakkash_query::{Code, Measure, Report, Severity, Unit, Unseen, Violation};
use nakkash_raster::kurbo::Rect;
use nakkash_raster::{BlendMode, Frame, Image};
use nakkash_scene::{
    ContentState, FrameState, GlyphState, Node, NodeState, SceneGraph, TextNode, Visit, address_of,
    walk,
};

use super::{luminance, over_black, shrunk};
use crate::render::Moments;
use crate::session::Session;

/// The least ratio for text below [`LARGE_PX`].
const NORMAL: f64 = 4.5;
/// The least ratio for text of [`LARGE_PX`] and up.
const LARGE: f64 = 3.0;
/// The size from which text is large, in px of a canvas whose short side
/// is 1080 px: a screen shows a portrait canvas's width as it shows a
/// landscape one's height.
const LARGE_PX: f64 = 24.0;
/// The share of a layer's glyph coverage that must reach the ratio: thin
/// edges and the odd glyph over a busy patch may fall short.
const MOST_OF: f64 = 0.9;
/// A text layer is readable from this opacity up, as for `text_hold`.
const READABLE: f64 = 0.9;
/// Samples a second. A text that comes and goes between two of them is
/// measured once more, in the middle of its stay ([`Contrast::between`]).
const SAMPLES_A_SECOND: f64 = 2.0;
/// The shortest stay a text is measured in, in seconds: a flicker of a frame
/// or two is over before anything is read.
const SHORTEST: f64 = 0.1;
/// The least stroke an outline frames letters with, in px of a canvas
/// whose short side is 1080 px: half of it rings each letter outside its
/// edge, and a ring under a px and a half is lost to the eye at a glance.
const OUTLINE_PX: f64 = 3.0;
/// The least stroke an outline frames letters with, as a share of the
/// size the text is set in: a hairline around a headline does not.
const OUTLINE_SHARE: f64 = 0.02;
/// A ratio below this is that of two colours nobody tells apart.
const NOTHING: f64 = 1.05;

/// One text layer measured at one frame.
pub(super) struct Seen {
    /// Its place in the graph's paths.
    index: usize,
    frame: u32,
    /// The ratio most of its glyphs reach; `None` when less than a px of
    /// them shows.
    ratio: Option<f64>,
    /// The least ratio it needs.
    limit: f64,
    /// The places of the copies it was measured together with, itself
    /// among them.
    copies: Arc<[usize]>,
}

impl Seen {
    /// The ratio it has where it falls short of its limit.
    fn short(&self) -> Option<f64> {
        self.ratio.filter(|&ratio| ratio < self.limit)
    }
}

/// What one sample found, by its frame: each text measured, or the first
/// failure to draw.
pub(super) type Sampled = (u32, Result<Vec<Seen>>);

/// Makes the display list of a frame's state in a graph: the scene's, or a
/// copy of it with only what is drawn changed ([`bare`], [`Contrast::under`]). The
/// gates pass one that shares what the lists of one frame evaluate.
pub(super) type Lists<'a> = dyn Fn(&SceneGraph, &FrameState) -> Result<Frame> + 'a;

/// The `contrast` gate over one scene: what its samples share. The pass
/// over the frames ([`super::gates`]) measures each sample with
/// [`Contrast::sample`] as it meets it, and [`Contrast::report`] reads
/// them all.
pub(super) struct Contrast<'a> {
    /// The scene's graph.
    graph: &'a SceneGraph,
    /// It with no composition's background ([`bare`]).
    bare: SceneGraph,
    /// The graphs what is drawn over a text is drawn in
    /// ([`Contrast::under`]), made
    /// as the samples first need them.
    unders: Mutex<BTreeMap<Vec<usize>, Arc<SceneGraph>>>,
    /// Frames from one sample to the next.
    stride: u32,
}

impl<'a> Contrast<'a> {
    /// The gate over `graph`'s scene, sampled [`SAMPLES_A_SECOND`] times a
    /// second.
    pub(super) fn new(graph: &'a SceneGraph) -> Contrast<'a> {
        Contrast {
            graph,
            bare: bare(graph, |_| true),
            unders: Mutex::default(),
            stride: ((graph.root.fps / SAMPLES_A_SECOND).round() as u32).max(1),
        }
    }

    /// Whether `frame` is one of the samples.
    pub(super) fn samples(&self, frame: u32) -> bool {
        frame.is_multiple_of(self.stride)
    }

    /// The places of the texts readable in `state`, a frame of the scene.
    pub(super) fn readable(&self, state: &FrameState) -> Vec<usize> {
        walk(self.graph, state)
            .filter(|visit| readable(visit).is_some())
            .map(|visit| visit.index)
            .collect()
    }

    /// The frames to measure besides the samples, each with the texts to
    /// measure there: the middle of every stay between two samples of a
    /// text in `stays`, the frames each text is readable at, by its place.
    pub(super) fn between(&self, stays: BTreeMap<usize, Vec<u32>>) -> BTreeMap<u32, Vec<usize>> {
        let shortest = SHORTEST * self.graph.root.fps;
        let mut between: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (index, mut frames) in stays {
            frames.sort_unstable();
            for stay in frames.chunk_by(|a, b| b - a == 1) {
                let missed = !stay.iter().any(|&frame| self.samples(frame));
                if missed && stay.len() as f64 >= shortest {
                    let middle = stay[stay.len() / 2];
                    between.entry(middle).or_default().push(index);
                }
            }
        }
        between
    }

    /// Every readable text of `state`, the sample at `frame`, measured: one
    /// measure for each text, in paint order, the copies of one text
    /// measured together ([`copies`]). Each display list is made by
    /// `lists`. `whole` is the frame drawn whole, when it has been drawn
    /// without failing: then drawing it with texts left out cannot fail
    /// either, and a text whose glyphs show less than a px is passed over
    /// without drawing what is behind it, which it would not be measured
    /// against. Without it, the frame is drawn for each text. With `only`,
    /// the texts at those places alone are measured.
    ///
    /// # Errors
    /// The first failure to draw, in paint order.
    pub(super) fn sample(
        &self,
        session: &Session,
        frame: u32,
        state: &FrameState,
        lists: &Lists<'_>,
        whole: Option<&Image>,
        only: Option<&[usize]>,
    ) -> Result<Vec<Seen>> {
        let texts = texts(self.graph, frame, state);
        let wanted = |index: usize| only.is_none_or(|only| only.contains(&index));
        let mut seen = Vec::new();
        for group in copies(&texts) {
            if !group.iter().any(|&i| wanted(texts[i].index)) {
                continue;
            }
            let members: Vec<&Text> = group.iter().map(|&i| &texts[i]).collect();
            let under = self.under(holding(&members));
            let graphs = Graphs {
                graph: self.graph,
                bare: &self.bare,
                under: under.as_deref().unwrap_or(self.graph),
            };
            let found = measure(session, graphs, state, &members, lists, whole)?;
            seen.extend(found.into_iter().filter(|seen| wanted(seen.index)));
        }
        Ok(seen)
    }

    /// The graph what is drawn over a text sitting in the compositions
    /// `held` is drawn in: their own backgrounds, which are behind it, left
    /// out, every other composition's drawn. A text in no composition
    /// needs none: the scene's own graph draws it.
    fn under(&self, held: Vec<usize>) -> Option<Arc<SceneGraph>> {
        if held.is_empty() {
            return None;
        }
        let mut unders = self.unders.lock().unwrap_or_else(PoisonError::into_inner);
        let under = unders.entry(held).or_insert_with_key(|held| {
            Arc::new(bare(self.graph, |index| held.binary_search(&index).is_ok()))
        });
        Some(Arc::clone(under))
    }

    /// The `contrast` report of the scene from what each sample found, by
    /// its frame: one error line per run of failing samples of a text
    /// layer, a pass for each text layer measured that never fails, and the
    /// texts no frame shows ([`Contrast::unseen`]).
    ///
    /// # Errors
    /// The failure of the first sample that failed, in frame order, with
    /// its frame; else the first failure to draw a frame for a text no
    /// sample shows.
    pub(super) fn report(&self, session: &Session, mut found: Vec<Sampled>) -> Result<Report> {
        found.sort_by_key(|(frame, _)| *frame);
        let mut seen = Vec::new();
        for (frame, found) in found {
            // The first failure in frame order, then paint order, as one
            // frame after another would meet it.
            match found {
                Ok(found) => seen.extend(found),
                Err(mut d) => {
                    d.message = format!("frame {frame}: {}", d.message);
                    return Err(d);
                }
            }
        }
        seen.sort_by_key(|s| (s.index, s.frame));

        let paths = self.graph.paths();
        let mut report = Report {
            violations: Vec::new(),
            passed: 0,
        };
        let mut hidden: Vec<&Arc<[usize]>> = Vec::new();
        for layer in seen.chunk_by(|a, b| a.index == b.index) {
            if layer.iter().all(|s| s.ratio.is_none_or(|r| r < NOTHING))
                && !hidden.contains(&&layer[0].copies)
            {
                hidden.push(&layer[0].copies);
            }
            let layer: Vec<&Seen> = layer.iter().filter(|s| s.ratio.is_some()).collect();
            let failing: Vec<&Seen> = layer
                .iter()
                .copied()
                .filter(|s| s.short().is_some())
                .collect();
            if failing.is_empty() && !layer.is_empty() {
                report.passed += 1;
            }
            for run in failing.chunk_by(|a, b| b.frame == a.frame + self.stride) {
                let worst = run
                    .iter()
                    .filter_map(|s| Some((s.short()?, s)))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                let (ratio, worst) = worst.expect("a run has a sample");
                report.violations.push(Violation {
                    copies: Vec::new(),
                    severity: Severity::Error,
                    code: Code::Contrast,
                    address: address_of(&paths[worst.index]),
                    first_frame: run[0].frame,
                    last_frame: run[run.len() - 1].frame,
                    // Down to a tenth, so a ratio just short never prints
                    // as its limit.
                    measure: Measure::Below {
                        value: (ratio * 10.0).floor() / 10.0,
                        limit: worst.limit,
                        unit: Unit::Ratio,
                    },
                    fix: None,
                    with: None,
                });
            }
        }
        for copies in hidden {
            report
                .violations
                .extend(self.unseen(session, &paths, copies)?);
        }
        Ok(report)
    }

    /// The finding on `copies`, the copies of one text by their places in
    /// `paths`, when every frame they draw in is the same picture without
    /// them: something covers them whole, or they are the colour of what is
    /// behind them. `None` at the first frame that is not, or when they
    /// draw in none.
    fn unseen(
        &self,
        session: &Session,
        paths: &[Vec<&str>],
        copies: &[usize],
    ) -> Result<Option<Violation>> {
        let all: Vec<Vec<&str>> = copies.iter().map(|&i| paths[i].clone()).collect();
        let shows = AtomicBool::new(false);
        let drawn = Mutex::new(None::<(u32, u32)>);
        session.on_threads(session.frames()?, |frame| {
            if shows.load(Ordering::Relaxed) {
                return Ok(());
            }
            let state = session.frame(f64::from(frame)).map_err(|d| (frame, d))?;
            let there = walk(self.graph, &state)
                .any(|v| copies.contains(&v.index) && v.visible && v.opacity > 0.0);
            if !there {
                return Ok(());
            }
            let moments = Moments::new(self.graph);
            let draw = |state: &FrameState| {
                session
                    .list_in(self.graph, state, &moments)
                    .and_then(|list| shrunk(session, list))
                    .map_err(|d| (frame, d))
            };
            if draw(&state)?.pixels() != draw(&without(&state, &all))?.pixels() {
                shows.store(true, Ordering::Relaxed);
                return Ok(());
            }
            let mut drawn = drawn.lock().unwrap_or_else(PoisonError::into_inner);
            *drawn = Some(drawn.map_or((frame, frame), |(first, last)| {
                (first.min(frame), last.max(frame))
            }));
            Ok(())
        })?;
        let drawn = drawn.into_inner().unwrap_or_else(PoisonError::into_inner);
        let Some((first_frame, last_frame)) = drawn.filter(|_| !shows.into_inner()) else {
            return Ok(None);
        };
        let mut addresses = all.iter().map(|ids| address_of(ids));
        Ok(addresses.next().map(|address| Violation {
            // Within a composition something often lies over words on
            // purpose: a placeholder over its label, one language's screen
            // over another's.
            severity: match address.layers.len() {
                1 => Severity::Warning,
                _ => Severity::Measured,
            },
            code: Code::Unseen,
            address,
            first_frame,
            last_frame,
            measure: Measure::Unseen(Unseen::Covered),
            fix: None,
            with: None,
            copies: addresses.collect(),
        }))
    }
}

/// Every text of `state`, the sample at `frame` of `graph`'s scene, that is
/// readable there, in paint order.
fn texts(graph: &SceneGraph, frame: u32, state: &FrameState) -> Vec<Text> {
    walk(graph, state)
        .filter_map(|visit| {
            let size = readable(&visit)?;
            let ContentState::Text { text, glyphs } = &visit.node.content else {
                return None;
            };
            Some(Text {
                frame,
                index: visit.index,
                ids: visit.ids.iter().map(|id| (*id).to_owned()).collect(),
                holders: holders(state, &visit.ids),
                size,
                scale: visit.transform.determinant().abs().sqrt(),
                words: text.content.text.clone(),
                area: visit.transform.transform_rect_bbox(text.layout.bounds()),
                outline: outline(text, glyphs),
            })
        })
        .collect()
}

/// A text layer readable at one sample, to be measured there.
struct Text {
    /// The frame of its sample.
    frame: u32,
    /// Its place in the graph's paths.
    index: usize,
    /// The ids leading to it.
    ids: Vec<String>,
    /// The compositions it sits in, by their index in the graph's comps,
    /// outermost first.
    holders: Vec<usize>,
    /// The smallest size it is set in, in its own px.
    size: f64,
    /// How much its transform scales it, on the canvas.
    scale: f64,
    /// Its words.
    words: String,
    /// Its layout's box on the canvas.
    area: Rect,
    /// The thinnest stroke any of its glyphs is drawn with, in its own px:
    /// zero when one has no opaque stroke.
    outline: f64,
}

/// The share of the smaller of two boxes the two must share for two texts
/// of the same words to be copies of one.
const SAME_PLACE: f64 = 0.6;

/// `texts`, the texts of one sample, gathered into the copies of one
/// text, in the order they come: the same words over most of the same box
/// as the first of the gathering, or the same text layer drawn by
/// instances of the same compositions (paths as long, to the same layer),
/// wherever a split or a glitch has moved each. Each gathering is measured
/// once.
fn copies(texts: &[Text]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, text) in texts.iter().enumerate() {
        let found = groups.iter_mut().find(|group| {
            let first = &texts[group[0]];
            first.words == text.words
                && (overlap(first.area, text.area) >= SAME_PLACE
                    || instances(&first.ids, &text.ids))
        });
        match found {
            Some(group) => group.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
}

/// Whether `a` and `b` lead to one text layer through instances of the
/// same compositions: as long and the same last id, however many of the
/// instances on the way differ, as a split built of instances of instances
/// draws one title.
fn instances(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.len() > 1 && a.last() == b.last() && a != b
}

/// The share of the smaller of boxes `a` and `b` the two share.
fn overlap(a: Rect, b: Rect) -> f64 {
    let shared = a.intersect(b);
    let smaller = a.area().min(b.area());
    match smaller > 0.0 && shared.width() > 0.0 && shared.height() > 0.0 {
        true => shared.area() / smaller,
        false => 0.0,
    }
}

/// `graph` with no background drawn by the compositions `picked` picks, by
/// their index in its comps. A `comp` layer draws its composition's `bg`
/// across its canvas: behind the text it holds, which would cover the
/// glyphs' surroundings and read as glyphs, or over a text it does not.
fn bare(graph: &SceneGraph, picked: impl Fn(usize) -> bool) -> SceneGraph {
    let mut bare = graph.clone();
    for (index, comp) in bare.comps.iter_mut().enumerate() {
        if picked(index) {
            comp.background = [0.0; 4];
        }
    }
    bare
}

/// The indices, in the graph's comps, of the compositions the node `ids`
/// leads to sits in, in `state`, outermost first.
fn holders(state: &FrameState, ids: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut list = state;
    for id in ids.iter().take(ids.len().saturating_sub(1)) {
        let node = list.nodes.iter().find(|node| node.id == *id);
        let Some(ContentState::Comp(index, Some(inner))) = node.map(|node| &node.content) else {
            break;
        };
        found.push(*index);
        list = inner;
    }
    found
}

/// The compositions any of `members` sits in, sorted, each once: the key
/// of the graph [`Contrast::under`] draws what is over them in.
fn holding(members: &[&Text]) -> Vec<usize> {
    let mut held: Vec<usize> = members
        .iter()
        .flat_map(|t| t.holders.iter().copied())
        .collect();
    held.sort_unstable();
    held.dedup();
    held
}

/// The graphs one text is drawn in.
#[derive(Clone, Copy)]
struct Graphs<'a> {
    /// The scene's, for the frame whole and what is behind the text.
    graph: &'a SceneGraph,
    /// With no composition's background ([`bare`]), for its glyphs.
    bare: &'a SceneGraph,
    /// With no background of the compositions it sits in
    /// ([`Contrast::under`]), for what is drawn over it.
    under: &'a SceneGraph,
}

/// `members`, the copies of one text, measured together at their sample,
/// `state`, in `graphs`, each display list made by `lists`: one measure for
/// each, the same ratio against its own limit, or no ratio when the glyph
/// coverage that shows, what is drawn over them taken off, is less than a
/// px. With `whole`, the frame drawn whole, as [`Contrast::sample`] says,
/// what is behind such glyphs is not drawn; else it is drawn first, so a
/// failure to draw it is the one met.
///
/// Each text at each sample is drawn four times: its glyphs (their shape
/// and where their drawing reaches, two drawings of the text alone), what
/// is drawn over it and the frame without it; and the frame whole, which
/// the texts of one sample share with `flash` when it has drawn it.
fn measure(
    session: &Session,
    graphs: Graphs<'_>,
    state: &FrameState,
    members: &[&Text],
    lists: &Lists<'_>,
    whole: Option<&Image>,
) -> Result<Vec<Seen>> {
    let all: Vec<Vec<&str>> = members
        .iter()
        .map(|text| text.ids.iter().map(String::as_str).collect())
        .collect();
    let only = alone(state, &all);
    let draw = |graph: &SceneGraph, state: &FrameState| {
        lists(graph, state).and_then(|mut list| {
            list.background = None;
            shrunk(session, list)
        })
    };
    // The glyphs' shape, where their drawing reaches: an effect that wipes
    // or mattes the text away leaves no glyph there.
    let glyphs = draw(graphs.bare, &shape(&only))
        .and_then(|shape| draw(graphs.bare, &only).and_then(|drawn| reached(&shape, &drawn)));
    // What is drawn over the glyphs, which hides them by its alpha.
    let over = draw(graphs.under, &above(graphs.graph, state, &all));
    if whole.is_some()
        && let (Ok(glyphs), Ok(over)) = (&glyphs, &over)
        && showing(glyphs, over) < 1.0
    {
        return Ok(hidden(graphs.graph, members, glyphs));
    }
    let behind = shrunk(session, lists(graphs.graph, &without(state, &all))?)?;
    let whole = match whole {
        Some(whole) => Cow::Borrowed(whole),
        None => Cow::Owned(shrunk(session, lists(graphs.graph, state)?)?),
    };
    let over = over?;
    let glyphs = glyphs?;
    let Some(ratio) = ratio(&glyphs, &behind, &whole, &over) else {
        return Ok(hidden(graphs.graph, members, &glyphs));
    };
    let short = graphs.graph.root.width.min(graphs.graph.root.height);
    let ratio = match members.iter().all(|text| outlined(text, short)) {
        true => {
            let fill = draw(graphs.bare, &unstroked(&shape(&only), &all))?;
            framed(&glyphs, &fill, &behind, &whole, &over).map_or(ratio, |r| r.max(ratio))
        }
        false => ratio,
    };
    Ok(seen(graphs.graph, members, Some(ratio)))
}

/// What a sample says of `members`, the copies of one text in `graph`,
/// where nothing of them shows: that they are hidden when `glyphs`, their
/// own drawing, covers a px, and nothing when it does not, as for a line
/// that waits off the canvas or outside its mask.
fn hidden(graph: &SceneGraph, members: &[&Text], glyphs: &Image) -> Vec<Seen> {
    let cover: f64 = glyphs
        .pixels()
        .chunks_exact(4)
        .map(|px| f64::from(px[3]) / 255.0)
        .sum();
    match cover >= 1.0 {
        true => seen(graph, members, None),
        false => Vec::new(),
    }
}

/// `members`, the copies of one text in `graph`, measured together at
/// `ratio`, each against its own limit.
fn seen(graph: &SceneGraph, members: &[&Text], ratio: Option<f64>) -> Vec<Seen> {
    let short = graph.root.width.min(graph.root.height);
    let copies: Arc<[usize]> = members.iter().map(|text| text.index).collect();
    members
        .iter()
        .map(|text| {
            let large = text.size * text.scale * 1080.0 / short;
            Seen {
                index: text.index,
                frame: text.frame,
                ratio,
                limit: if large >= LARGE_PX { LARGE } else { NORMAL },
                copies: Arc::clone(&copies),
            }
        })
        .collect()
}

/// The smallest size a text layer is set in, in its own px, when it is
/// readable at the frame: drawn, and opaque enough.
fn readable(visit: &Visit<'_>) -> Option<f64> {
    let ContentState::Text { text, .. } = &visit.node.content else {
        return None;
    };
    if !visit.visible || visit.opacity < READABLE {
        return None;
    }
    let content = &text.content;
    let sizes = content.runs.iter().map(|run| run.style.font.size);
    Some(sizes.fold(content.base.font.size, f64::min))
}

/// The ratio [`MOST_OF`] of the glyphs' coverage that shows reaches, px by
/// px, read in the frame as drawn: `glyphs` is the shape of the text
/// alone, with no effect of its own or of its compositions, where its
/// drawing reaches, `whole` the frame, `behind` the frame without the text
/// and `over` what is drawn over it alone. `None` when the coverage that
/// shows is less than a px.
///
/// What is drawn over a glyph hides it by its alpha: a px's coverage that
/// shows is the glyph's times what `over` leaves through. A text something
/// opaque covers whole is not read; one under a veil is read where the
/// veil lets it through, as the frame shows it.
///
/// The text's colour is the frame's where its glyphs are, with all that
/// is drawn over it, its effects and its compositions' and the way they
/// are blended, so a title a template draws through fills, tints and glows
/// reads as it shows. At a glyph's edge the frame is the glyph laid over
/// what is behind at the glyph's cover, and that cover is taken off again,
/// so the edge reads as the core does; where that gives the glyph's own
/// colour, within the frame's rounding, the text is drawn as set and its
/// colour is read exactly.
fn ratio(glyphs: &Image, behind: &Image, whole: &Image, over: &Image) -> Option<f64> {
    let mut seen: Vec<(f64, f64)> = Vec::new();
    let mut total = 0.0;
    let all = glyphs
        .pixels()
        .chunks_exact(4)
        .zip(behind.pixels().chunks_exact(4))
        .zip(whole.pixels().chunks_exact(4))
        .zip(over.pixels().chunks_exact(4));
    for (((glyph, behind), whole), over) in all {
        let shows = shown(glyph, over);
        if shows <= 0.0 {
            continue;
        }
        let text = colour(glyph, behind, whole);
        let ratio = contrast(text, over_black(behind));
        seen.push((ratio, shows));
        total += shows;
    }
    if total < 1.0 {
        return None;
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut under = 0.0;
    seen.into_iter().find_map(|(ratio, cover)| {
        under += cover;
        (under >= (1.0 - MOST_OF) * total).then_some(ratio)
    })
}

/// The colour a glyph px `glyph` shows in the frame `whole`, over
/// `behind`, the frame without it ([`ratio`]): at its edge the glyph's
/// cover is taken off again, and within the frame's rounding of the
/// glyph's own colour that colour is read exactly.
fn colour(glyph: &[u8], behind: &[u8], whole: &[u8]) -> [u8; 3] {
    let a = f64::from(glyph[3]) / 255.0;
    let back = over_black(behind);
    let drawn = over_black(whole);
    let unmixed: [f64; 3] =
        std::array::from_fn(|c| (f64::from(drawn[c]) - (1.0 - a) * f64::from(back[c])) / a);
    // Within the frame's rounding of the glyph's own colour, the text
    // is drawn as set: read that colour, exactly.
    let slack = 0.5 / a + 1.0;
    let as_set = (0..3).all(|c| (unmixed[c] - f64::from(glyph[c])).abs() <= slack);
    match as_set {
        true => [glyph[0], glyph[1], glyph[2]],
        false => unmixed.map(|v| v.round().clamp(0.0, 255.0) as u8),
    }
}

/// The WCAG contrast of two colours.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The thinnest stroke the glyphs of `text` are drawn with, in its own
/// px, as `glyphs` (their states under the animators, or none) leave
/// them: zero when one glyph has no stroke opaque enough to read.
fn outline(text: &TextNode, glyphs: &[GlyphState]) -> f64 {
    let width = |stroke: [f64; 4], width: f64| match stroke[3] >= READABLE {
        true => width,
        false => 0.0,
    };
    let widths: Vec<f64> = match glyphs.is_empty() {
        true => (0..text.layout.runs.len())
            .filter(|&r| !text.layout.runs[r].glyphs.is_empty())
            .map(|r| {
                let style = text.style_of(r);
                width(style.stroke, style.stroke_width)
            })
            .collect(),
        false => glyphs
            .iter()
            .filter(|glyph| glyph.opacity > 0.0)
            .map(|glyph| width(glyph.stroke, glyph.stroke_width))
            .collect(),
    };
    match widths.is_empty() {
        true => 0.0,
        false => widths.into_iter().fold(f64::INFINITY, f64::min),
    }
}

/// Whether `text`'s outline is thick enough to frame its letters on a
/// canvas whose short side is `short` px ([`OUTLINE_PX`],
/// [`OUTLINE_SHARE`]).
fn outlined(text: &Text, short: f64) -> bool {
    let on_canvas = |px: f64| px * text.scale * 1080.0 / short;
    let width = on_canvas(text.outline);
    width >= OUTLINE_PX && width >= OUTLINE_SHARE * on_canvas(text.size)
}

/// The contrast of an outlined text's fill with its outline, each read in
/// the frame as drawn: `glyphs` and `behind`, `whole` and `over` as
/// [`ratio`] reads them, and `fill` the glyphs' shape without their
/// strokes. A px the fill covers is the fill's, one only the stroke
/// covers the outline's; each is the luminance half the coverage that
/// shows of its kind reaches, so the outline's edges that fall on the
/// fill and the fill's that the outline covers do not move it. `None`
/// when either covers less than a px that shows.
fn framed(
    glyphs: &Image,
    fill: &Image,
    behind: &Image,
    whole: &Image,
    over: &Image,
) -> Option<f64> {
    let mut fills: Vec<(f64, f64)> = Vec::new();
    let mut rings: Vec<(f64, f64)> = Vec::new();
    let all = glyphs
        .pixels()
        .chunks_exact(4)
        .zip(fill.pixels().chunks_exact(4))
        .zip(behind.pixels().chunks_exact(4))
        .zip(whole.pixels().chunks_exact(4))
        .zip(over.pixels().chunks_exact(4));
    for ((((glyph, fill), behind), whole), over) in all {
        let shows = shown(glyph, over);
        if shows <= 0.0 {
            continue;
        }
        let lum = luminance(colour(glyph, behind, whole));
        match fill[3] > 0 {
            true => fills.push((
                lum,
                shows * f64::from(fill[3]) / f64::from(glyph[3]).max(1.0),
            )),
            false => rings.push((lum, shows)),
        }
    }
    let (a, b) = (half(fills)?, half(rings)?);
    Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
}

/// The value half the weight of `seen`, value and weight pairs, reaches;
/// `None` under a px of weight.
fn half(mut seen: Vec<(f64, f64)>) -> Option<f64> {
    let total: f64 = seen.iter().map(|(_, w)| w).sum();
    if total < 1.0 {
        return None;
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut under = 0.0;
    seen.into_iter().find_map(|(value, weight)| {
        under += weight;
        (under >= total / 2.0).then_some(value)
    })
}

/// `state` with the strokes of the texts the paths in `all` lead to
/// taken off, glyph by glyph: their fill alone.
fn unstroked(state: &FrameState, all: &[Vec<&str>]) -> FrameState {
    let mut state = state.clone();
    for ids in all {
        let Some(node) = node_mut(&mut state, ids) else {
            continue;
        };
        let ContentState::Text { text, glyphs } = &mut node.content else {
            continue;
        };
        let mut bare = TextNode::clone(text);
        for run in &mut bare.content.runs {
            run.style.stroke[3] = 0.0;
        }
        bare.content.base.stroke[3] = 0.0;
        *text = Arc::new(bare);
        for glyph in glyphs {
            glyph.stroke[3] = 0.0;
        }
    }
    state
}

/// How much of a px the glyph px `glyph` covers shows through `over`, the
/// px drawn over it: its coverage times what `over`'s alpha leaves.
fn shown(glyph: &[u8], over: &[u8]) -> f64 {
    f64::from(glyph[3]) / 255.0 * (1.0 - f64::from(over[3]) / 255.0)
}

/// How many px of the glyphs in `glyphs` show through `over`, what is
/// drawn over them ([`shown`]), adding up px by px.
fn showing(glyphs: &Image, over: &Image) -> f64 {
    glyphs
        .pixels()
        .chunks_exact(4)
        .zip(over.pixels().chunks_exact(4))
        .filter(|(glyph, _)| glyph[3] > 0)
        .map(|(glyph, over)| shown(glyph, over))
        .sum()
}

/// `state` with the nodes at each of `all` hidden.
fn without(state: &FrameState, all: &[Vec<&str>]) -> FrameState {
    let mut state = state.clone();
    for ids in all {
        if let Some(node) = node_mut(&mut state, ids) {
            node.hidden = true;
        }
    }
    state
}

/// `state` with only the nodes at each of `all` drawn, inside the `comp`
/// nodes around them.
fn alone(state: &FrameState, all: &[Vec<&str>]) -> FrameState {
    let mut state = state.clone();
    let all: Vec<&[&str]> = all.iter().map(Vec::as_slice).collect();
    keep(&mut state, &all);
    state
}

/// `state`, a frame of `graph`, with only what is drawn over the nodes at
/// each of `all` and hides them: at each level of the compositions they
/// lie in, the nodes painted after the last of them, with their masks,
/// mattes, opacity and effects, inside the `comp` layers around them with
/// theirs. A node painted after them that does not lay its px over what is
/// below ([`hides`]) mixes with the text rather than hiding it, and is left
/// out: what it does to the text is read off the frame.
fn above(graph: &SceneGraph, state: &FrameState, all: &[Vec<&str>]) -> FrameState {
    fn mark(graph: &SceneGraph, nodes: &[Node], state: &mut FrameState, all: &[&[&str]]) {
        let on = |node: &NodeState| all.iter().any(|ids| ids.first() == Some(&node.id.as_str()));
        let Some(last) = state.nodes.iter().rposition(on) else {
            return;
        };
        for (i, node) in state.nodes.iter_mut().enumerate() {
            if i > last {
                over(graph, nodes.get(i), node);
                continue;
            }
            let inner: Vec<&[&str]> = all
                .iter()
                .filter_map(|ids| ids.split_first())
                .filter(|(id, _)| **id == node.id)
                .map(|(_, inner)| inner)
                .filter(|inner| !inner.is_empty())
                .collect();
            match (&mut node.content, inner.is_empty()) {
                (ContentState::Comp(index, Some(comp)), false) => {
                    mark(graph, &graph.comps[*index].nodes, comp, &inner);
                }
                _ => node.hidden = true,
            }
        }
    }
    let mut state = state.clone();
    let all: Vec<&[&str]> = all.iter().map(Vec::as_slice).collect();
    mark(graph, &graph.root.nodes, &mut state, &all);
    state
}

/// `node`, a node painted over a text, and `drawn`, its state, left to
/// draw only where it hides the text: hidden when it does not ([`hides`]),
/// else with each node inside its composition that does not hidden too.
fn over(graph: &SceneGraph, node: Option<&Node>, drawn: &mut NodeState) {
    if !node.is_some_and(hides) {
        drawn.hidden = true;
        return;
    }
    if let ContentState::Comp(index, Some(inner)) = &mut drawn.content {
        let nodes = &graph.comps[*index].nodes;
        for (i, drawn) in inner.nodes.iter_mut().enumerate() {
            over(graph, nodes.get(i), drawn);
        }
    }
}

/// Whether `node`, drawn over a text, hides it by its alpha: it lays its
/// px over what is below, in the normal blend mode, and is no adjusting
/// layer. One that multiplies, screens or adjusts what is below changes
/// the text's colour where it shows instead.
fn hides(node: &Node) -> bool {
    !node.adjust && BlendMode::named(node.blend).is_ok_and(|mode| mode == BlendMode::Normal)
}

/// `shape` where `drawn` reaches: each px's cover the less of the two.
fn reached(shape: &Image, drawn: &Image) -> Result<Image> {
    let px: Vec<u8> = shape
        .pixels()
        .chunks_exact(4)
        .zip(drawn.pixels().chunks_exact(4))
        .flat_map(|(s, d)| [s[0], s[1], s[2], s[3].min(d[3])])
        .collect();
    Image::new(shape.width(), shape.height(), px)
}

/// `state` with no node's effects but its corner pins: what is drawn is
/// the nodes' shapes, a text's glyphs where they fall in the frame, and a
/// pin is what lays a layer's plane in the frame.
fn shape(state: &FrameState) -> FrameState {
    fn strip(state: &mut FrameState) {
        for node in &mut state.nodes {
            let fx = std::mem::take(&mut node.fx);
            for pin in &mut node.pins {
                let item = fx[pin.fx].clone();
                pin.fx = node.fx.len();
                node.fx.push(item);
            }
            if let ContentState::Comp(_, Some(comp)) = &mut node.content {
                strip(comp);
            }
        }
    }
    let mut state = state.clone();
    strip(&mut state);
    state
}

/// Hides every node of `state` but those the paths in `all` lead through.
fn keep(state: &mut FrameState, all: &[&[&str]]) {
    for node in &mut state.nodes {
        let inner: Vec<&[&str]> = all
            .iter()
            .filter_map(|ids| ids.split_first())
            .filter(|(id, _)| **id == node.id)
            .map(|(_, inner)| inner)
            .collect();
        if inner.is_empty() {
            node.hidden = true;
        } else if let ContentState::Comp(_, Some(comp)) = &mut node.content {
            // A path that ends here keeps the whole composition.
            if inner.iter().all(|ids| !ids.is_empty()) {
                keep(comp, &inner);
            }
        }
    }
}

/// The node `ids` leads to from `state`, through the `comp` nodes.
fn node_mut<'a>(state: &'a mut FrameState, ids: &[&str]) -> Option<&'a mut NodeState> {
    let (id, inner) = ids.split_first()?;
    let node = state.nodes.iter_mut().find(|n| n.id == *id)?;
    if inner.is_empty() {
        return Some(node);
    }
    match &mut node.content {
        ContentState::Comp(_, Some(comp)) => node_mut(comp, inner),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/gates/contrast.rs"]
mod tests;
