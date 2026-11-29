//! `nakkash frames`: draw frames of a recorded or prepared sample again
//! from its folder alone (D94), and print one JSON line a frame, in index
//! order: the content hashes of our pixels, the coverage and the shown
//! mask, as the sample's record names them, and how long each draw took.
//!
//! The scene and the replay are read only against the sample's record or
//! plan, which names them by the content hashes of their bytes: files a
//! later run wrote over them, or ones beside neither, are refused.
//!
//! A frame is drawn as its fidelity run drew it, through the same draws
//! ([`Replayer::draw_frame`](nakkash_engine::Replayer::draw_frame)): on
//! the CPU at precise quality, so its hashes equal its record's bit for
//! bit. Asked to draw another way, it refuses rather than print hashes no
//! record can match. Without `--record` or `--phases`, each frame is drawn
//! alone, no identity computed, so its times are its draw's alone.
//!
//! With `--record OUT`, the frames drawn are kept in `OUT`, with
//! `OUT/draws.json` written last ([`FrameDraws`]): what each drew, and
//! what the process cost, so a run can read them in place of their draws.
//!
//! With `--record`, each frame's lists are built, identified and drawn in
//! turn, the frame drawn from the very lists it is identified by.
//!
//! With `--phases DIR`, in a binary built with coverage counters, every
//! frame's lists are built and identified first; the counters of that work
//! (opening the sample, building and identifying the lists) are written to
//! `DIR/prepare.profraw` and reset; then the frames are drawn from those
//! very lists, none built again, so the counters written at exit hold only
//! the draws ([`nakkash_machine::coverage`]).
//!
//! With `--hashes FILE`, each frame's lists are built, identified and
//! drawn in turn as with `--record`, but no frame is kept: `FILE`, written
//! last, names what `draws.json` would ([`FrameHashes`]), and nothing else
//! is written, so a runner that needs a frame's hashes, times and cost, not
//! its pixels, reads them without the frames' files.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use nakkash_engine::record::{
    Draw, DrawnFrame, FrameDraws, FrameHashes, Hex128, Quota, Replayed, SCENE, Target, Times,
    draw_frames, hash_frames, mask_hash, open_replay, pixels_hash,
};
use nakkash_engine::{Diagnostic, Kind, Quality, Result, Session};
use serde::Serialize;

use super::fidelity::{RecordCap, warn_unreusable};
use crate::build_identity;

/// What `nakkash frames` takes besides the sample's folder.
pub struct Args<'a> {
    /// The frames to draw, by index; each once, in index order.
    pub frames: &'a [usize],
    /// The quality asked for: only precise is drawn.
    pub quality: Quality,
    /// Whether the GPU was asked for: it never draws a recorded frame.
    pub gpu: bool,
    /// Where to keep the frames drawn, and the most they may take, if
    /// anywhere.
    pub record: Option<(&'a Path, RecordCap)>,
    /// Where to write the counters of the work before the draws, if
    /// anywhere.
    pub phases: Option<&'a Path>,
    /// The file to write what each frame drew to, keeping no frame, if
    /// any: never given with [`Args::record`] or [`Args::phases`].
    pub hashes: Option<&'a Path>,
}

/// The file in `--phases DIR` that holds the counters of the work before
/// the draws.
pub const PREPARE: &str = "prepare.profraw";

/// One frame's line.
#[derive(Debug, Serialize)]
struct Line {
    /// The frame's index among the sample's compared frames.
    index: usize,
    /// The content hash of our pixels.
    ours: Hex128,
    /// The content hash of the coverage.
    coverage: Hex128,
    /// The content hash of the shown mask; none when no layer is ignored.
    shown: Option<Hex128>,
    /// How long each draw took, in milliseconds.
    ms: Times,
}

impl From<&DrawnFrame> for Line {
    fn from(frame: &DrawnFrame) -> Line {
        Line {
            index: frame.index,
            ours: frame.ours_pixels,
            coverage: frame.coverage,
            shown: frame.shown_mask,
            ms: frame.ms,
        }
    }
}

/// Draws the frames `args` lists of the sample recorded or prepared in
/// `sample`, and prints a line for each as it is drawn; with
/// [`Args::record`], keeps them; with [`Args::hashes`], writes what they
/// drew to its file alone. The folder's `sample.json` and
/// `scene.json` are read only against its record or plan, and every index
/// is checked, before any frame is drawn.
///
/// # Errors
/// An invalid diagnostic when asked for the GPU or fast quality, or for
/// `--phases` in a binary without coverage counters; an I/O one
/// when the folder holds neither a record nor a plan, a file cannot be
/// read, or the cap does not fit in the free space; as
/// [`draw_frames`]: an invalid one
/// when `sample.json` or `scene.json` is not the file its record or plan
/// names, or the folder to keep the frames in is the sample's, a record's
/// or a plan's; an out-of-range one for an index past the sample's
/// frames; as the draws; with `--phases`, an I/O one when its folder
/// cannot be made or the counters cannot be written; or, with `--hashes`,
/// as [`hash_frames`]: an invalid one when the file's folder does not
/// exist, lies in the sample's folder or holds a record, a plan, a
/// failure or drawn frames.
pub fn run(sample: &Path, args: &Args<'_>) -> Result<ExitCode> {
    refuse_other_drawing(args.quality, args.gpu)?;
    if let Some(file) = args.hashes {
        return run_hashes(sample, args.frames, file);
    }
    if args.record.is_none() && args.phases.is_none() {
        return run_plain(sample, args.frames);
    }
    if args.phases.is_some() {
        nakkash_machine::coverage::require_counters()?;
    }
    let build = build_identity::current();
    let record = match args.record {
        Some((dir, cap)) => {
            let quota = Arc::new(Quota::within(dir, cap.bytes())?);
            warn_unreusable(&build, "drawn frames");
            Some(Target {
                dir: dir.to_path_buf(),
                quota,
            })
        }
        None => None,
    };
    let split = |dir: &Path| {
        fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))?;
        nakkash_machine::coverage::dump_phase(&dir.join(PREPARE))
    };
    let phases = args.phases.map(|dir| move || split(dir));
    let frames: BTreeSet<usize> = args.frames.iter().copied().collect();
    let draw = Draw {
        frames: &frames,
        record,
        build,
        listed: phases
            .as_ref()
            .map(|split| split as &dyn Fn() -> Result<()>),
    };
    let _: FrameDraws = draw_frames(sample, &draw, &mut |frame| print(&Line::from(frame)))?;
    Ok(ExitCode::SUCCESS)
}

/// Draws the frames `frames` lists of the sample in `sample` as `--record`
/// draws them, keeping none, prints a line for each as it is drawn, and
/// writes what they drew to `file`, last ([`hash_frames`]).
///
/// # Errors
/// As [`run`], with `--hashes`.
fn run_hashes(sample: &Path, frames: &[usize], file: &Path) -> Result<ExitCode> {
    let frames: BTreeSet<usize> = frames.iter().copied().collect();
    let build = build_identity::current();
    let _: FrameHashes = hash_frames(sample, &frames, build, file, &mut |frame| {
        print(&Line::from(frame))
    })?;
    Ok(ExitCode::SUCCESS)
}

/// Draws the frames `frames` lists of the sample in `sample`, each once,
/// in index order, as [`Replayer::draw_frame`](nakkash_engine::Replayer::draw_frame) draws it alone, and prints
/// a line for each as it is drawn: no identity is computed, and no list is
/// built but by the draw that draws it, so each line's times are the
/// draw's alone.
///
/// # Errors
/// As [`run`], without `--record` and `--phases`.
fn run_plain(sample: &Path, frames: &[usize]) -> Result<ExitCode> {
    let Replayed { replay, scene, .. } = open_replay(sample)?;
    let indices: BTreeSet<usize> = frames.iter().copied().collect();
    for &index in &indices {
        replay.time(index)?;
    }
    let session = Session::open_text(sample.join(SCENE), scene)?;
    let replayer = session.replayer(&replay)?;
    for index in indices {
        let (drawn, ms) = replayer.draw_frame(index)?;
        let (width, height) = (drawn.ours.width(), drawn.ours.height());
        print(&Line {
            index,
            ours: pixels_hash(&drawn.ours),
            coverage: mask_hash(&drawn.coverage, width, height),
            shown: (drawn.shown.as_ref()).map(|mask| mask_hash(mask, width, height)),
            ms,
        })?;
    }
    Ok(ExitCode::SUCCESS)
}

/// Prints a frame's `line`.
///
/// # Errors
/// An invalid diagnostic when the line cannot be written as JSON.
fn print(line: &Line) -> Result<()> {
    let text = serde_json::to_string(line)
        .map_err(|e| Diagnostic::new(Kind::Invalid, format!("cannot write a frame's line: {e}")))?;
    println!("{text}");
    Ok(())
}

/// Refuses to draw other than a fidelity run draws: on the GPU, or at fast
/// quality.
///
/// # Errors
/// An invalid diagnostic naming what was asked.
fn refuse_other_drawing(quality: Quality, gpu: bool) -> Result<()> {
    let asked = match (gpu, quality) {
        (true, _) => Some("`--gpu`"),
        (false, Quality::Fast) => Some("`--quality fast`"),
        (false, Quality::Precise) => None,
    };
    match asked {
        Some(asked) => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "a recorded frame is drawn as its fidelity run drew it, on the CPU at precise quality, and {asked} draws it otherwise"
            ),
        )
        .expected("`nakkash frames` without `--gpu`, at `--quality precise`")),
        None => Ok(()),
    }
}
