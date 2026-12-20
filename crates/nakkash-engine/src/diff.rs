//! Fidelity against a reference render ([D35], [D42]): each reference frame
//! is compared with the scene drawn at the reference frame's exact time, and
//! the error is measured over three windows:
//!
//! - `content`, the headline: where the scene draws in that frame, and where
//!   the reference differs from the scene's background by more than the
//!   tolerance, so content the scene fails to draw counts against it;
//! - `drawn`: where the scene draws in that frame;
//! - `union`: everything it draws anywhere in the compared frames, so an
//!   element that is late still counts.
//!
//! Layers the options ignore, such as footage a template leaves to its user,
//! are neither drawn nor measured: where they would draw and the scene draws
//! nothing else, the reference is not measured either.
//!
//! Errors are on 8-bit sRGB values scaled to 0..1. A pixel fails when any
//! channel differs by more than the tolerance (Blender's render tests use
//! 0.016); the per-frame numbers are pooled by mean, 99th percentile and
//! worst frame, since a mean hides a few bad frames.
//!
//! [D35]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D035-fidelity-is-measured-against-reference-renders.md
//! [D42]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D042-fidelity-is-headlined-over-the-reference-content.md

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nakkash_format::{Address, Diagnostic, Kind, Result};
use nakkash_raster::Image;
use serde::{Deserialize, Serialize};

use crate::Session;
use crate::record::{FrameRecord, FrameRun, Replay, Reusing, Target, check_recording};

mod frames;

use frames::Origin;
pub use frames::{FrameCounts, FrameLists, Replayer, frame_counts};

/// How far into the frame before it a scene frame starts to show in a
/// render at another rate, in frames: a reference time `0.45` of a frame
/// or more short of a frame's start already shows that frame.
///
/// Measured on the corpus's 59.94 fps previews of 24 and 25 fps
/// compositions, whose held frames switch at `0.440` and `0.458`–`0.462` of
/// a frame short of the next frame's start (D192). It also covers the
/// rounding of a stored frame rate (29.970001 for 30000/1001).
const FRAME_LEAD: f64 = 0.45;

/// The scene time a reference frame at `time` seconds shows, for a scene of
/// `fps` frames a second: the start of the scene frame at or before
/// `time` plus [`FRAME_LEAD`] of a frame.
///
/// A composition is drawn at its own frame rate; a render at another rate
/// shows, at each of its frames, one of the composition's frames (D192). A
/// 59.94 fps preview of a 30 fps composition shows each frame twice, and
/// its frame at 4.5045 s shows the composition at 4.5 s, not between two of
/// its frames. Of a 25 fps composition, the preview's frame at 2.5025 s
/// (62.56 frames in) already shows frame 63. A reference whose rate is the
/// scene's keeps its frames.
#[must_use]
pub fn shown_time(time: f64, fps: f64) -> f64 {
    if !(fps.is_finite() && fps > 0.0) {
        return time;
    }
    (time * fps + FRAME_LEAD).floor() / fps
}

/// What to compare with, and how.
#[derive(Debug, Clone)]
pub struct DiffOptions {
    /// The reference frames, in order: PNG files of the scene's size.
    pub frames: Vec<PathBuf>,
    /// The reference's frame rate: frame `i` is at `start + i / fps` seconds,
    /// and shows the scene frame [`shown_time`] gives.
    pub fps: f64,
    /// The scene time of the first reference frame, in seconds.
    pub start: f64,
    /// How far a channel may differ, from 0 to 1, before its pixel fails.
    pub tolerance: f64,
    /// A folder to write one error image per frame into, if any.
    pub images: Option<PathBuf>,
    /// Layers left out of the drawing and the measure, by address: what the
    /// reference shows differently on purpose, such as a placeholder.
    pub ignore: Vec<Address>,
    /// A folder to record each frame into, if any, within its quota: its
    /// pixels and masks, as files
    /// ([`write_frame`](crate::record::write_frame)), and its record,
    /// returned by [`Session::diff_recorded`]. The caller begins the
    /// recording first ([`begin_recording`](crate::record::begin_recording)),
    /// so the folder holds no record, and writes the new one once it has
    /// measured the whole sample.
    pub record: Option<Target>,
    /// A sample's sources, its record or frames of it drawn since, whose
    /// frames may stand in for draws, if any: a frame is read from the one
    /// source the runner takes it from in place of drawing it when the
    /// runner vouches for it and the runner, the source and this run agree
    /// on what it draws ([`Reusing::frame`]). They must have been opened
    /// for this diff's replay ([`Reusing::check_replay`]). Everything after
    /// the draws is measured as always, so the diff is the one drawing
    /// every frame gives.
    pub reuse: Option<Arc<Reusing>>,
    /// Whether to report every frame ([`RecordedDiff::runs`]): the
    /// identities of the lists it drew, the content hashes of its pixels
    /// and masks and its errors, as a record names them, and whether it was
    /// drawn or read. A run that neither records nor reuses computes
    /// identities only when it reports. The frames drawn and the diff are
    /// the same either way.
    pub report: bool,
}

impl DiffOptions {
    /// Blender's per-channel tolerance for its render tests.
    pub const TOLERANCE: f64 = 0.016;

    /// The share of pixels that may fail the tolerance in a frame that
    /// still passes: Blender's rule, the fidelity limit of
    /// [Quality](https://github.com/lefinehq/nakkash/blob/main/docs/design/quality.md#fidelity).
    pub const PASSING: f64 = 0.01;

    /// How far a frame's mean content error may lie above its codec's own
    /// mean error, on a 0 to 1 scale, and still pass over its floor ([D69]):
    /// the smallest that keeps passing the local samples drawn right, whose
    /// frames lie up to 0.0038 above their error floors (m650), the floor
    /// being measured with another x264 build than the references'.
    ///
    /// [D69]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md
    pub const ERROR_MARGIN: f64 = 0.004;

    /// Whether the diff computes the identities of the lists each frame
    /// draws: when it records, reuses or reports.
    pub(crate) fn identifies(&self) -> bool {
        self.record.is_some() || self.reuse.is_some() || self.report
    }

    /// The scene time each reference frame shows, in seconds, for a scene
    /// of `scene_fps` frames a second: frame `i`, at `start + i / fps`,
    /// shows the scene frame [`shown_time`] gives (D192).
    pub fn times(&self, scene_fps: f64) -> Vec<f64> {
        (0..self.frames.len())
            .map(|i| shown_time(self.start + i as f64 / self.fps, scene_fps))
            .collect()
    }

    /// How `session` draws the frames these options compare: each frame's
    /// time, the ignored layers and the canvas.
    ///
    /// # Errors
    /// As [`Session::graph`].
    pub fn replay(&self, session: &Session) -> Result<Replay> {
        let (width, height) = session.canvas()?;
        Ok(Replay {
            times: self.times(session.scene().root.fps),
            ignore: self.ignore.clone(),
            width,
            height,
        })
    }

    /// Checks that every reference frame of `replay`, how `session` draws
    /// these options' frames ([`DiffOptions::replay`]), falls within the
    /// scene.
    ///
    /// # Errors
    /// An out-of-range diagnostic naming the first frame past the scene's
    /// end; or as [`Session::graph`].
    pub(crate) fn check_times(&self, session: &Session, replay: &Replay) -> Result<()> {
        let fps = session.scene().root.fps;
        let duration = session.graph()?.root.duration_frames;
        match (self.frames.iter().zip(&replay.times)).find(|(_, time)| **time * fps > duration) {
            Some((path, time)) => Err(Diagnostic::new(
                Kind::OutOfRange,
                format!(
                    "reference frame {} is at {time:.3}s, past the scene's end",
                    path.display()
                ),
            )
            .expected("as many reference frames as the scene lasts, or a later `--start`")),
            None => Ok(()),
        }
    }

    /// The PNG files in `dir`, sorted by name, as reference frames.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder cannot be read, or a missing-value
    /// diagnostic when it holds no PNG.
    pub fn frames_in(dir: &Path) -> Result<Vec<PathBuf>> {
        let mut frames: Vec<PathBuf> = fs::read_dir(dir)
            .map_err(|e| Diagnostic::io("read", dir, &e))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            })
            .collect();
        frames.sort();
        match frames.is_empty() {
            true => Err(Diagnostic::new(
                Kind::Missing,
                format!("no PNG frames in {}", dir.display()),
            )
            .expected("a folder of reference frames, such as `frame-0001.png`, in order")),
            false => Ok(frames),
        }
    }
}

/// The error over one set of pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Error {
    /// How many pixels were measured.
    pub pixels: u64,
    /// The mean absolute difference over their channels, 0 to 1.
    pub mean: f64,
    /// The peak signal-to-noise ratio in dB; `None` when they are equal.
    /// Required when read, null or not, as every key of a record is.
    #[serde(deserialize_with = "Option::deserialize")]
    pub psnr: Option<f64>,
    /// The share of them with a channel past the tolerance, 0 to 1.
    pub failing: f64,
}

impl Error {
    /// Whether these pixels pass the strict rule: no more than
    /// [`DiffOptions::PASSING`] of them past the tolerance.
    pub fn passes(&self) -> bool {
        self.passes_over(Floor::NONE)
    }

    /// Whether these pixels pass over a codec floor ([D69]): no more than
    /// its failing share plus [`DiffOptions::PASSING`] of them past the
    /// tolerance, and, when the floor has a mean error, a mean error no more
    /// than it plus [`DiffOptions::ERROR_MARGIN`]. [`Floor::NONE`] is the
    /// strict rule.
    ///
    /// [D69]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md
    pub fn passes_over(&self, floor: Floor) -> bool {
        self.failing <= floor.failing + DiffOptions::PASSING
            && floor
                .error
                .is_none_or(|error| self.mean <= error + DiffOptions::ERROR_MARGIN)
    }
}

/// A reference frame's codec floor ([D69]): what a render identical to the
/// original's errs against a lossy reference, such as an x264 encode, only
/// because the reference is lossy.
///
/// [D69]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Floor {
    /// The share of the content past the tolerance, 0 to 1.
    pub failing: f64,
    /// The mean content error, 0 to 1; none when it was not measured, and
    /// then only the failing share is held to the floor.
    pub error: Option<f64>,
}

impl Floor {
    /// No floor: the strict rule.
    pub const NONE: Floor = Floor {
        failing: 0.0,
        error: None,
    };
}

/// One reference frame against the scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameDiff {
    /// The reference frame's file name.
    pub file: String,
    /// The scene time it was compared at, in seconds.
    pub time: f64,
    /// The error where the scene draws in this frame, or the reference
    /// differs from the scene's background.
    pub content: Error,
    /// The error where the scene draws in this frame.
    pub drawn: Error,
    /// The error over everything the scene draws in any compared frame.
    pub union: Error,
}

/// One error measure pooled over the frames.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Pooled {
    /// The mean over the frames.
    pub mean: f64,
    /// The 99th percentile over the frames.
    pub p99: f64,
    /// The worst frame's value.
    pub worst: f64,
    /// The worst frame's file name.
    pub worst_frame: String,
}

/// The whole comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Diff {
    /// The tolerance used, 0 to 1.
    pub tolerance: f64,
    /// Every frame, in order.
    pub frames: Vec<FrameDiff>,
    /// The mean error over the content, pooled.
    pub content_mean: Pooled,
    /// The failing share over the content, pooled.
    pub content_failing: Pooled,
    /// The mean error where the scene draws, pooled.
    pub drawn_mean: Pooled,
    /// The failing share where the scene draws, pooled.
    pub drawn_failing: Pooled,
    /// The mean error over all it draws, pooled.
    pub union_mean: Pooled,
    /// The failing share over all it draws, pooled.
    pub union_failing: Pooled,
}

/// A diff, with the record of each frame when it was asked to record.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedDiff {
    /// The comparison.
    pub diff: Diff,
    /// What each frame drew, in order, when [`DiffOptions::record`] is set.
    pub frames: Option<Vec<FrameRecord>>,
    /// What each frame drew and where from, in order, when
    /// [`DiffOptions::report`] is set.
    pub runs: Option<Vec<FrameRun>>,
}

/// One frame drawn and read: our pixels, where we draw, and the reference's.
pub(crate) struct Pair {
    /// Our frame, as `render` draws it.
    ours: Image,
    /// Whether we draw each pixel, before the background.
    coverage: Vec<bool>,
    /// Whether we draw each pixel with the ignored layers shown; none when
    /// no layer is ignored.
    shown: Option<Vec<bool>>,
    /// The reference frame.
    reference: Image,
}

/// One frame's masks: drawn once in the coverage pass, or read from a
/// record, since it needs them for the union, and kept for the measure
/// pass, so it draws only our frame.
pub(crate) struct Masks {
    /// Whether the measured scene draws each pixel, before the background.
    pub(crate) coverage: Vec<bool>,
    /// Whether the scene draws each pixel with the ignored layers shown;
    /// none when no layer is ignored.
    pub(crate) shown: Option<Vec<bool>>,
}

impl Session {
    /// Compares the scene with the reference frames in `options`.
    ///
    /// # Errors
    /// As [`Session::diff_recorded`].
    pub fn diff(&self, options: &DiffOptions) -> Result<Diff> {
        self.diff_recorded(options).map(|recorded| recorded.diff)
    }

    /// Compares the scene with the reference frames in `options`, and
    /// records each frame when [`DiffOptions::record`] is set.
    ///
    /// # Errors
    /// A diagnostic when a reference frame cannot be read, is not the
    /// scene's size, or falls past the scene's end; when a frame's record
    /// cannot be written, or a frame the options reuse cannot be read
    /// ([`Reusing::frame`], [`read_ours`](crate::record::read_ours)), or
    /// the frames to reuse were opened for another replay
    /// ([`Reusing::check_replay`]); when the recording has not begun, or
    /// would be into a folder the run reuses ([`check_recording`]); or as
    /// [`Session::render_with`].
    pub fn diff_recorded(&self, options: &DiffOptions) -> Result<RecordedDiff> {
        let replay = options.replay(self)?;
        options.check_times(self, &replay)?;
        let times = &replay.times;
        if let Some(target) = &options.record {
            check_recording(&target.dir, options.reuse.iter().flat_map(|r| r.dirs()))?;
        }
        if let Some(reusing) = &options.reuse {
            reusing.check_replay(&replay)?;
        }
        // The ignored layers are hidden from what is measured, and this
        // session still draws them, to tell where the content window ends:
        // the sessions `nakkash frames` draws a recorded frame again with.
        let replayer = self.replayer(&replay)?;
        let (measured, shown) = (replayer.measured(), replayer.shown());
        // The coverage pass: every frame's masks, drawn or read, kept for
        // the measure pass.
        let covered = measured.each_frame(times.clone(), &|i, time| {
            measured.cover(shown, options, i, time)
        })?;
        let (masks, origins): (Vec<Masks>, Vec<Origin<'_>>) = covered.into_iter().unzip();
        let union = union(&masks);
        // The measure pass: each frame takes its own masks.
        let inputs: Vec<(Masks, Origin<'_>)> = masks.into_iter().zip(origins).collect();
        let measured_frames = measured.each_frame(inputs, &|i, (masks, origin)| {
            let (pair, origin) = measured.pair(options, times[i], i, masks, origin)?;
            let file = file_name(&options.frames[i]);
            let content = content(&pair, options.tolerance);
            if let Some(dir) = &options.images {
                write_error_image(dir, &file, &pair, &union, &content, options.tolerance)?;
            }
            let diff = FrameDiff {
                file,
                time: times[i],
                content: error(&pair, &content, options.tolerance),
                drawn: error(&pair, &pair.coverage, options.tolerance),
                union: error(&pair, &union, options.tolerance),
            };
            let run = origin.record(options, i, pair, &diff)?;
            Ok((diff, run))
        })?;
        let (frames, runs): (Vec<FrameDiff>, Vec<Option<FrameRun>>) =
            measured_frames.into_iter().unzip();
        // Every frame has its run when the diff records or reports.
        let runs: Vec<FrameRun> = runs.into_iter().flatten().collect();
        let pool = |pick: fn(&FrameDiff) -> f64| pooled(&frames, pick);
        let diff = Diff {
            tolerance: options.tolerance,
            content_mean: pool(|f| f.content.mean),
            content_failing: pool(|f| f.content.failing),
            drawn_mean: pool(|f| f.drawn.mean),
            drawn_failing: pool(|f| f.drawn.failing),
            union_mean: pool(|f| f.union.mean),
            union_failing: pool(|f| f.union.failing),
            frames,
        };
        let records =
            (options.record.as_ref()).map(|_| runs.iter().map(|run| run.frame.clone()).collect());
        Ok(RecordedDiff {
            diff,
            frames: records,
            runs: options.report.then_some(runs),
        })
    }
}

/// Where the scene draws in any of the frames: every frame's coverage, or'd.
fn union(masks: &[Masks]) -> Vec<bool> {
    masks.iter().fold(Vec::new(), |mut union, mask| {
        if union.is_empty() {
            return mask.coverage.clone();
        }
        union
            .iter_mut()
            .zip(&mask.coverage)
            .for_each(|(u, m)| *u |= m);
        union
    })
}

/// The content window of `pair`: where the scene draws, and where it does
/// not but the reference differs from it by more than the tolerance. There
/// our frame is the scene's background, so those are pixels where the
/// reference shows something the scene misses; except under an ignored
/// layer, which the reference fills with what the scene does not have.
fn content(pair: &Pair, tolerance: f64) -> Vec<bool> {
    let limit = tolerance * 255.0;
    let shown = pair.shown.as_deref().unwrap_or(&pair.coverage);
    pair.ours
        .pixels()
        .chunks_exact(4)
        .zip(pair.reference.pixels().chunks_exact(4))
        .zip(pair.coverage.iter().zip(shown))
        .map(|((a, b), (drawn, shown))| *drawn || (!shown && f64::from(difference(a, b)) > limit))
        .collect()
}

/// The largest difference between the colour channels of two pixels.
fn difference(a: &[u8], b: &[u8]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

/// The error of `pair` over the pixels `mask` holds.
fn error(pair: &Pair, mask: &[bool], tolerance: f64) -> Error {
    let limit = tolerance * 255.0;
    let (mut pixels, mut sum, mut squares, mut failing) = (0u64, 0.0, 0.0, 0u64);
    pair.ours
        .pixels()
        .chunks_exact(4)
        .zip(pair.reference.pixels().chunks_exact(4))
        .zip(mask)
        .filter(|(_, inside)| **inside)
        .for_each(|((a, b), _)| {
            pixels += 1;
            let differences = [0, 1, 2].map(|i| (f64::from(a[i]) - f64::from(b[i])).abs());
            sum += differences.iter().sum::<f64>();
            squares += differences.iter().map(|d| d * d).sum::<f64>();
            if differences.iter().any(|d| *d > limit) {
                failing += 1;
            }
        });
    if pixels == 0 {
        return Error::default();
    }
    #[expect(clippy::cast_precision_loss, reason = "pixel counts")]
    let (count, channels) = (pixels as f64, pixels as f64 * 3.0);
    let mse = squares / channels;
    Error {
        pixels,
        mean: sum / channels / 255.0,
        psnr: (mse > 0.0).then(|| 10.0 * (255.0 * 255.0 / mse).log10()),
        #[expect(clippy::cast_precision_loss, reason = "pixel counts")]
        failing: failing as f64 / count,
    }
}

/// `pick` of every frame, pooled.
fn pooled(frames: &[FrameDiff], pick: fn(&FrameDiff) -> f64) -> Pooled {
    let mut values: Vec<(f64, &str)> = frames.iter().map(|f| (pick(f), f.file.as_str())).collect();
    if values.is_empty() {
        return Pooled::default();
    }
    #[expect(clippy::cast_precision_loss, reason = "frame counts")]
    let mean = values.iter().map(|(v, _)| v).sum::<f64>() / values.len() as f64;
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into the frames"
    )]
    let p99 = values[((values.len() - 1) as f64 * 0.99).round() as usize].0;
    let (worst, worst_frame) = values[values.len() - 1];
    Pooled {
        mean,
        p99,
        worst,
        worst_frame: worst_frame.to_owned(),
    }
}

/// The file name of `path`, as a frame's diff names it.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Writes the error image of one frame into `dir`: the reference dimmed to
/// grey, with the error of each pixel over all drawn or the content in red
/// and the failing ones bright, so content the scene misses is bright too.
fn write_error_image(
    dir: &Path,
    file: &str,
    pair: &Pair,
    union: &[bool],
    content: &[bool],
    tolerance: f64,
) -> Result<()> {
    fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))?;
    let limit = tolerance * 255.0;
    let pixels = pair
        .ours
        .pixels()
        .chunks_exact(4)
        .zip(pair.reference.pixels().chunks_exact(4))
        .zip(union.iter().zip(content))
        .flat_map(|((a, b), (union, content))| {
            let grey = ((u16::from(b[0]) + u16::from(b[1]) + u16::from(b[2])) / 12) as u8;
            let error = difference(a, b);
            match (*union || *content, f64::from(error) > limit) {
                (true, true) => [255, grey, grey, 255],
                (true, false) => [
                    grey.saturating_add(error.saturating_mul(4)),
                    grey,
                    grey,
                    255,
                ],
                (false, _) => [grey, grey, grey.saturating_add(24), 255],
            }
        })
        .collect();
    let image = Image::new(pair.ours.width(), pair.ours.height(), pixels)?;
    let path = dir.join(file);
    fs::write(&path, image.to_png()?).map_err(|e| Diagnostic::io("write", &path, &e))
}

#[cfg(test)]
#[path = "../tests/unit/diff.rs"]
pub(crate) mod tests;
