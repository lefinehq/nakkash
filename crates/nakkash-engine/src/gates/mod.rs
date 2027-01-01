//! The pixel gates of the craft lint ([D59]), `contrast` and `flash`, and
//! the gates that need the files a scene draws or plays, `no_frame` and
//! `upscale` ([`footage`]), `sound_cut`, `overload` and `no_sound`
//! ([`sound`]).
//! The first two measure what is drawn, so they draw the scene, at a quarter of its
//! size; `nakkash-query` reads the scene and draws nothing.
//!
//! All are measured in one pass over the frames ([D90]). Each frame is
//! evaluated once, and every display list made of it shares that state
//! and the moments its motion blur evaluates, which cost far more than
//! the rest of a list. `flash` draws each frame whole, copied from a frame
//! of the same identity drawn before ([`crate::held`]); at each of
//! `contrast`'s samples the texts read are drawn alone, over and without,
//! against that same drawing of the frame.
//!
//! [D59]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D059-craft-lint-measures-motion-from-the-scene-and-reports.md
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md

mod contrast;
mod flash;
mod footage;
mod sound;
mod watch;

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use nakkash_format::Result;
use nakkash_query::Report;
use nakkash_raster::kurbo::Affine;
use nakkash_raster::{BlendMode, Frame, Image, Layer, Node, RenderOptions};
use nakkash_scene::{FrameState, SceneGraph};

use crate::held::Held;
use crate::render::Moments;
use crate::session::Session;
use contrast::{Contrast, Sampled};
use flash::Flash;

/// How much smaller than the canvas the gates draw it, on each side.
const SHRINK: f64 = 0.25;

/// The gates over the whole scene: `flash`, `contrast`, then `no_frame`
/// and `upscale` layer by layer, `still` and `small_text`, and the sound's.
///
/// # Errors
/// The failure to draw a frame whole, of the lowest frame that fails; else
/// `contrast`'s first failure, in frame order and then paint order; else
/// the first file that does not read, in the same order.
pub(crate) fn gates(session: &Session) -> Result<Report> {
    let Found {
        mut flash,
        contrast,
        footage,
        watch,
    } = pass(session)?;
    flash.join(contrast);
    flash.join(footage);
    flash.join(watch);
    flash.join(sound::report(session, session.graph()?)?);
    // What the scene says a layer does on purpose is not reported ([D132]).
    //
    // [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md
    let scene = session.scene();
    flash
        .violations
        .retain(|v| !nakkash_query::intended(scene, v));
    Ok(flash)
}

/// What the pass over the frames found, gate by gate.
struct Found {
    /// `flash`'s report: nothing measured for a scene of one frame.
    flash: Report,
    /// `contrast`'s report.
    contrast: Report,
    /// The report of `no_frame` and `upscale`.
    footage: Report,
    /// The report of `still` and `small_text`.
    watch: Report,
}

/// The gates measured in one pass over the frames of `session`'s scene,
/// as [`gates`] fails.
fn pass(session: &Session) -> Result<Found> {
    let graph = session.graph()?;
    let frames = session.frames()?;
    let fps = graph.root.fps;
    // A scene of one frame cannot flash, so its frame is drawn whole only
    // if a text is measured.
    let flashes = frames.len() >= 2;
    let contrast = Contrast::new(graph);
    let held = held(session)?;
    let flash = match flashes {
        true => Some(Flash::new(small_size(session, SHRINK)?, fps)),
        false => None,
    };
    let samples: Mutex<Vec<Sampled>> = Mutex::new(Vec::new());
    let files = Mutex::new(Vec::new());
    let pictures = Mutex::new(vec![0_u128; if flashes { frames.len() } else { 0 }]);
    let texts = Mutex::new(vec![None; frames.len()]);
    let stays: Mutex<BTreeMap<usize, Vec<u32>>> = Mutex::default();
    session.on_threads(frames, |frame| {
        let state = session.frame(f64::from(frame)).map_err(|d| (frame, d))?;
        // Every list of this frame shares the moments its motion blur
        // evaluates.
        let moments = Moments::new(graph);
        let lists =
            |graph: &SceneGraph, state: &FrameState| session.list_in(graph, state, &moments);
        let whole = match flashes {
            true => Some(
                lists(graph, &state)
                    .and_then(|list| whole(session, &held, list))
                    .map_err(|d| (frame, d))?,
            ),
            false => None,
        };
        if let Some((flash, whole)) = flash.as_ref().zip(whole.as_ref()) {
            flash.take(frame, whole);
            pictures.lock().unwrap_or_else(PoisonError::into_inner)[frame as usize] =
                watch::picture(whole);
        }
        texts.lock().unwrap_or_else(PoisonError::into_inner)[frame as usize] =
            watch::largest(graph, &state);
        if contrast.samples(frame) {
            let seen = contrast.sample(session, frame, &state, &lists, whole.as_ref(), None);
            samples
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((frame, seen));
        }
        {
            let mut stays = stays.lock().unwrap_or_else(PoisonError::into_inner);
            for index in contrast.readable(&state) {
                stays.entry(index).or_default().push(frame);
            }
        }
        let seen = footage::sample(session, graph, frame, &state);
        files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((frame, seen));
        Ok(())
    })?;
    let flash = flash.map(Flash::report).unwrap_or_default();
    let stays = stays.into_inner().unwrap_or_else(PoisonError::into_inner);
    between(session, &contrast, stays, &samples)?;
    let samples = samples.into_inner().unwrap_or_else(PoisonError::into_inner);
    let contrast = contrast.report(session, samples)?;
    let files = files.into_inner().unwrap_or_else(PoisonError::into_inner);
    let footage = footage::report(session.scene(), graph, files)?;
    let pictures = pictures
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let texts = texts.into_inner().unwrap_or_else(PoisonError::into_inner);
    let watch = watch::report(graph, &pictures, &texts);
    Ok(Found {
        flash,
        contrast,
        footage,
        watch,
    })
}

/// Measures the texts that come and go between two samples of `contrast`,
/// into `samples`: `stays` are the frames each text is readable at.
fn between(
    session: &Session,
    contrast: &Contrast<'_>,
    stays: BTreeMap<usize, Vec<u32>>,
    samples: &Mutex<Vec<Sampled>>,
) -> Result<()> {
    let graph = session.graph()?;
    let between: Vec<(u32, Vec<usize>)> = contrast.between(stays).into_iter().collect();
    if between.is_empty() {
        return Ok(());
    }
    session.on_threads(0..between.len() as u32, |at| {
        let (frame, texts) = &between[at as usize];
        let state = session.frame(f64::from(*frame)).map_err(|d| (*frame, d))?;
        let moments = Moments::new(graph);
        let lists =
            |graph: &SceneGraph, state: &FrameState| session.list_in(graph, state, &moments);
        let seen = contrast.sample(session, *frame, &state, &lists, None, Some(texts));
        samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((*frame, seen));
        Ok(())
    })
}

/// The frames drawn whole by the gates, by identity: room for two a
/// thread, within the memory budget.
fn held(session: &Session) -> Result<Held> {
    let (width, height) = small_size(session, SHRINK)?;
    let bytes = u64::from(width) * u64::from(height) * 4;
    Ok(Held::new(bytes, crate::session::threads()))
}

/// `list`, a frame of `session`'s scene, drawn whole at [`SHRINK`] of its
/// size: copied when a frame of the same identity was drawn before and is
/// still held.
fn whole(session: &Session, held: &Held, list: Frame) -> Result<Image> {
    let small = shrunk_list(list, SHRINK);
    let (width, height) = small_size(session, SHRINK)?;
    let options = RenderOptions::default();
    let id = nakkash_raster::frame_identity(&small, width, height, options);
    held.image(id, || draw_small(session, &small, SHRINK, options))
}

/// `list`, a frame of `session`'s scene, drawn at [`SHRINK`] of its size.
fn shrunk(session: &Session, list: Frame) -> Result<Image> {
    shrunk_by(session, list, SHRINK, RenderOptions::default())
}

/// `list`, a frame of `session`'s scene, drawn at `scale` of its size with
/// `options`: a picture of the whole frame that costs a fraction of a
/// render, for measures that need no full resolution.
pub(crate) fn shrunk_by(
    session: &Session,
    list: Frame,
    scale: f64,
    options: RenderOptions,
) -> Result<Image> {
    draw_small(session, &shrunk_list(list, scale), scale, options)
}

/// The size in px of `session`'s canvas drawn at `scale` of its size.
pub(crate) fn small_size(session: &Session, scale: f64) -> Result<(u32, u32)> {
    let (width, height) = session.canvas()?;
    let side = |px: u32| ((f64::from(px) * scale).ceil() as u32).max(1);
    Ok((side(width), side(height)))
}

/// `list` drawn at `scale` of its size: its nodes in one layer that scales
/// them.
pub(crate) fn shrunk_list(list: Frame, scale: f64) -> Frame {
    Frame {
        background: list.background,
        blending: list.blending,
        nodes: vec![Node::Layer(Layer {
            transform: Affine::scale(scale),
            opacity: 1.0,
            blend: BlendMode::Normal,
            clip: None,
            masks: Vec::new(),
            effects: Vec::new(),
            children: list.nodes,
            isolate: false,
            matte: None,
            adjust: false,
            bounds: None,
            time: 0.0,
            motion: Vec::new(),
            shutter: false,
            projection: None,
            shared: None,
            rasterized: false,
            crossing: false,
            ..Layer::new(Vec::new())
        })],
    }
}

/// `small`, a list [`shrunk_list`] made at `scale`, drawn with `options`.
fn draw_small(
    session: &Session,
    small: &Frame,
    scale: f64,
    options: RenderOptions,
) -> Result<Image> {
    let (width, height) = small_size(session, scale)?;
    // On the render's threads, as every drawing is: off them, the rows
    // would go to the thread pool library's own pool, one thread per
    // processor whatever `--threads` says.
    crate::session::on_pool(|| nakkash_raster::render_with(small, width, height, options))
}

/// Frame `frame` of `session`'s scene drawn at `shrink` of its size: what
/// the sheets of `vary` show and its reframing reads ([D78]).
///
/// [D78]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D078-generated-variants-move-along-measured-axes-and-pass-when.md
pub(crate) fn small(session: &Session, frame: f64, shrink: f64) -> Result<Image> {
    shrunk_by(
        session,
        session.display_list(frame)?,
        shrink,
        RenderOptions::default(),
    )
}

/// Linear light of each 8-bit sRGB level.
static LINEAR: LazyLock<[f64; 256]> = LazyLock::new(|| {
    std::array::from_fn(|level| {
        let c = level as f64 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
});

/// The relative luminance of an sRGB colour, 0 for black to 1 for white,
/// as WCAG 2 defines it.
fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let lin = |c: u8| LINEAR[usize::from(c)];
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// The colour a straight-alpha RGBA8 px shows over black, blended on the
/// gamma-encoded values as the scene's layers are.
fn over_black(px: &[u8]) -> [u8; 3] {
    let alpha = f64::from(px[3]) / 255.0;
    std::array::from_fn(|c| (f64::from(px[c]) * alpha).round() as u8)
}

#[cfg(test)]
#[path = "../../tests/unit/gates/mod.rs"]
mod tests;
