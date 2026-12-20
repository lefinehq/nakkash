//! Each frame's draws in a diff, on every thread a render draws on: the
//! coverage pass draws a frame's masks, the measure pass reads its
//! reference and draws our frame, each once.
//!
//! A run that records, reuses or reports also computes the identities of
//! the lists each frame draws. A frame its reuse vouches for ([`Reusing::frame`]) is
//! read in place of its draws: its masks in the coverage pass, our frame in
//! the measure pass, each checked against its record. A run that records
//! writes each frame as it was drawn or read, with its record.
//!
//! A frame's draws are two: its masks ([`Session::draw_cover`]) and our
//! frame ([`Session::draw_ours`]). The diff draws them in its two passes,
//! and [`Replayer::draw_frame`] draws them one after the other, through the
//! same sessions, so `nakkash frames` draws a recorded frame as its run
//! drew it, bit for bit.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use nakkash_format::units::Time;
use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_raster::{Color, Frame, Image, RenderOptions, frame_identity};

use super::{DiffOptions, FrameDiff, Masks, Pair};
use crate::Session;
use crate::record::{
    Drawn, FrameRecord, FrameRun, Hex128, Identities, Replay, Source, Times, Vouched, mask_hash,
    pixels_hash, read_masks, read_ours, write_frame,
};

/// Frames drawn over the process: our frame and its masks.
static DRAWN: AtomicU64 = AtomicU64::new(0);

/// Frames read from a record or drawn frames in place of their draws, over
/// the process.
static READ: AtomicU64 = AtomicU64::new(0);

/// How many frames this process drew, and how many it read from a record or
/// drawn frames in place of drawing them ([`frame_counts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameCounts {
    /// Frames drawn: our frame and its masks.
    pub drawn: u64,
    /// Frames read from a record or drawn frames.
    pub read: u64,
}

/// How many compared frames diffs and replays drew over the process (each
/// `nakkash diff`, `fidelity` and `frames` frame), and how many they read
/// from a record or drawn frames instead: what `--stats` says of a run that reuses.
pub fn frame_counts() -> FrameCounts {
    FrameCounts {
        drawn: DRAWN.load(Ordering::Relaxed),
        read: READ.load(Ordering::Relaxed),
    }
}

/// A sample's scene opened to draw its frames as its fidelity run drew
/// them ([`Session::replayer`]): with its ignored layers hidden from what
/// is measured, and drawn as they are to show where they draw.
pub struct Replayer<'a> {
    /// The scene as it is.
    scene: &'a Session,
    /// The scene with the ignored layers hidden; none when none is ignored.
    hidden: Option<Session>,
    /// How the frames are drawn.
    replay: &'a Replay,
}

impl Session {
    /// This scene opened to draw the frames of `replay`, which it must have
    /// been recorded from.
    ///
    /// # Errors
    /// An invalid diagnostic when the scene's canvas is not the replay's;
    /// or as [`Session::graph`], or as an edit hiding a layer the scene
    /// lacks.
    pub fn replayer<'a>(&'a self, replay: &'a Replay) -> Result<Replayer<'a>> {
        let (width, height) = self.canvas()?;
        if (width, height) != (replay.width, replay.height) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "the sample was recorded on a {}x{} canvas, and its scene is {width}x{height}",
                    replay.width, replay.height
                ),
            )
            .expected("the scene the sample was recorded from"));
        }
        let hidden = match replay.ignore.is_empty() {
            true => None,
            false => Some(self.hiding(&replay.ignore)?),
        };
        Ok(Replayer {
            scene: self,
            hidden,
            replay,
        })
    }
}

impl Replayer<'_> {
    /// The identities of the lists each frame of the replay draws, in
    /// order, as a diff of it computes them, its lists built on the threads
    /// a render draws on and nothing drawn: what a prepared sample's plan
    /// names.
    ///
    /// # Errors
    /// As [`Session::graph`] and the lists' builds.
    pub fn identities(&self) -> Result<Vec<Identities>> {
        let every: Vec<usize> = (0..self.replay.times.len()).collect();
        self.identities_at(&every)
    }

    /// The identities of the lists the frames `indices` draw, in the order
    /// given, as [`Replayer::identities`] computes them: their lists built
    /// on the threads a render draws on, nothing drawn.
    ///
    /// # Errors
    /// An out-of-range diagnostic for an index past the sample's frames
    /// ([`Replay::time`]), before any list is built; or as
    /// [`Replayer::identities`].
    pub fn identities_at(&self, indices: &[usize]) -> Result<Vec<Identities>> {
        self.each_listed(indices, &|listed| Ok(listed.identities))
    }

    /// The lists of the frames `indices`, in the order given, built and
    /// identified as [`Replayer::identities`] builds them, on the threads a
    /// render draws on, and kept to be drawn ([`Replayer::draw_listed`]):
    /// every frame's lists held at once.
    ///
    /// # Errors
    /// As [`Replayer::identities_at`].
    pub fn list_frames(&self, indices: &[usize]) -> Result<Vec<FrameLists>> {
        self.each_listed(indices, &Ok)
    }

    /// The lists of frame `index`, built and identified, kept to be drawn.
    ///
    /// # Errors
    /// As [`Replayer::identities_at`].
    pub fn list_frame(&self, index: usize) -> Result<FrameLists> {
        let time = self.replay.time(index)?;
        self.listed(index, time)
    }

    /// `each` of the lists of every frame of `indices`, built on the
    /// threads a render draws on, in the order given; every index checked
    /// before any list is built.
    fn each_listed<T: Send>(
        &self,
        indices: &[usize],
        each: &(dyn Fn(FrameLists) -> Result<T> + Sync),
    ) -> Result<Vec<T>> {
        let frames = (indices.iter())
            .map(|&index| Ok((index, self.replay.time(index)?)))
            .collect::<Result<Vec<(usize, f64)>>>()?;
        self.measured()
            .each_frame(frames, &|_, (index, time)| each(self.listed(index, time)?))
    }

    /// The lists of frame `index`, at `time` seconds, built and identified.
    fn listed(&self, index: usize, time: f64) -> Result<FrameLists> {
        let measured = self.measured();
        let lists = measured.identified(self.shown(), frame_at(measured, time))?;
        Ok(FrameLists {
            index,
            time,
            identities: lists.identities,
            lists,
        })
    }

    /// Draws `listed`, the lists of a frame this replayer built, as
    /// [`Replayer::draw_frame`] draws a frame, from those very lists, none
    /// built again: its masks, then our frame; and how long each took.
    ///
    /// # Errors
    /// As [`Session::render_with`].
    pub fn draw_listed(&self, listed: FrameLists) -> Result<(Drawn, Times)> {
        let measured = self.measured();
        let Lists {
            bare,
            background,
            shown,
            ..
        } = listed.lists;
        let (Masks { coverage, shown }, ms) = measured.draw_masks(&bare, || Ok(shown))?;
        let (ours, draw) = measured.draw_list(&Frame { background, ..bare })?;
        let drawn = Drawn {
            ours,
            coverage,
            shown,
        };
        Ok((drawn, Times { draw, ..ms }))
    }

    /// The scene measured: with the ignored layers hidden.
    pub(crate) fn measured(&self) -> &Session {
        self.hidden.as_ref().unwrap_or(self.scene)
    }

    /// The scene that shows where the ignored layers draw; none when none
    /// is ignored.
    pub(crate) fn shown(&self) -> Option<&Session> {
        self.hidden.as_ref().map(|_| self.scene)
    }

    /// Draws frame `index` as the fidelity run drew it, on the CPU at
    /// precise quality: its masks, then our frame, each once, through the
    /// draws the diff makes; and how long each took.
    ///
    /// # Errors
    /// An out-of-range diagnostic for an index past the sample's frames
    /// ([`Replay::time`]), or as [`Session::render_with`].
    pub fn draw_frame(&self, index: usize) -> Result<(Drawn, Times)> {
        let time = self.replay.time(index)?;
        let measured = self.measured();
        let frame = frame_at(measured, time);
        let (Masks { coverage, shown }, ms) = measured.draw_cover(self.shown(), frame)?;
        let (ours, draw) = measured.draw_ours(time)?;
        let drawn = Drawn {
            ours,
            coverage,
            shown,
        };
        Ok((drawn, Times { draw, ..ms }))
    }
}

/// A frame's lists built and identified, not yet drawn
/// ([`Replayer::list_frames`], [`Replayer::draw_listed`]).
pub struct FrameLists {
    /// The frame's place among the sample's compared frames.
    pub index: usize,
    /// The scene time it is drawn at, in seconds.
    pub time: f64,
    /// The identities of its lists.
    pub identities: Identities,
    /// The lists themselves.
    lists: Lists,
}

/// The lists of a frame, built once: what a run that reuses decides by,
/// and what a phased drawing draws.
pub(crate) struct Lists {
    /// The list our frame draws, without its background: what the
    /// coverage draws.
    bare: Frame,
    /// That list's background, which our frame draws.
    background: Option<Color>,
    /// The bare list the scene showing the ignored layers gives; none when
    /// none is ignored.
    shown: Option<Frame>,
    /// The identities of the three.
    identities: Identities,
}

/// What a frame's coverage pass learnt of it, for its measure pass.
pub(crate) struct Origin<'a> {
    /// The identities of the lists the frame draws, when the run records,
    /// reuses or reports.
    identities: Option<Identities>,
    /// Where to read our frame from in place of drawing it, when reused.
    reused: Option<Vouched<'a>>,
    /// How long its draws took: its source's, when reused.
    ms: Times,
}

impl Session {
    /// Calls `each` on every frame's index and its own input from
    /// `inputs`, on the threads a render draws on (`--threads`), admitted
    /// side by side as the memory budget allows, as a render's frames are
    /// ([`crate::admission`], D90), and returns the results in frame
    /// order, or the first frame's error. Each thread enters the caller's
    /// tracing dispatcher, so its steps are timed and logged with the
    /// caller's.
    pub(crate) fn each_frame<I: Send, T: Send>(
        &self,
        inputs: Vec<I>,
        each: &(dyn Fn(usize, I) -> Result<T> + Sync),
    ) -> Result<Vec<T>> {
        // Each input is taken by the one call of its index.
        let inputs: Vec<Mutex<Option<I>>> =
            inputs.into_iter().map(|i| Mutex::new(Some(i))).collect();
        crate::admission::frames_admitted(inputs.len(), self.accelerator(), |i| {
            let input = (inputs[i].lock().unwrap_or_else(PoisonError::into_inner))
                .take()
                .expect("each frame's input is taken once, by its own call");
            each(i, input).map_err(|d| (i, d))
        })
        .map_err(|(_, d)| d)
    }

    /// The coverage pass of frame `index`, at `time` seconds: where the
    /// scene draws then, and where `shown` draws, if given; each its bare
    /// list drawn once, or read from the record `options` reuse when it
    /// vouches for the frame. A run that neither records, reuses nor
    /// reports computes no identity, and builds and draws in the order it
    /// always has, so it fails as it always has; one that records or
    /// reports without reusing builds and draws in that same order, and
    /// identifies each list as it is built, so it fails as a plain run
    /// does and holds no more lists at once.
    pub(crate) fn cover<'a>(
        &self,
        shown: Option<&Session>,
        options: &'a DiffOptions,
        index: usize,
        time: f64,
    ) -> Result<(Masks, Origin<'a>)> {
        let frame = frame_at(self, time);
        match options.identifies() {
            false => {
                let (masks, ms) = self.draw_cover(shown, frame)?;
                let origin = Origin {
                    identities: None,
                    reused: None,
                    ms,
                };
                Ok((masks, origin))
            }
            // Without a reuse, no frame is read: the lists are built and
            // drawn in the order a plain run builds and draws them, the
            // shown list after the coverage, each identified as it is
            // built.
            true if options.reuse.is_none() => {
                let (measured, ours, bare) = self.listed(frame)?;
                let identity = self.identity()?;
                let mut shown_identity = None;
                let (masks, ms) = self.draw_masks(&measured, || {
                    let list = bare_list(shown, frame)?;
                    shown_identity = list.as_ref().map(&identity);
                    Ok(list)
                })?;
                let identities = Identities {
                    ours,
                    bare,
                    shown: shown_identity,
                };
                let origin = Origin {
                    identities: Some(identities),
                    reused: None,
                    ms,
                };
                Ok((masks, origin))
            }
            // A run that reuses needs every identity before it reads or
            // draws.
            true => {
                let Lists {
                    bare: measured,
                    shown,
                    identities,
                    ..
                } = self.identified(shown, frame)?;
                let reused = match &options.reuse {
                    Some(reusing) => reusing.frame(index, &identities, time)?,
                    None => None,
                };
                let (masks, ms) = match reused {
                    Some(reused) => {
                        let (width, height) = self.canvas()?;
                        let (coverage, shown) =
                            read_masks(reused.dir, reused.stored, width, height)?;
                        (Masks { coverage, shown }, reused.ms)
                    }
                    None => self.draw_masks(&measured, || Ok(shown))?,
                };
                let origin = Origin {
                    identities: Some(identities),
                    reused,
                    ms,
                };
                Ok((masks, origin))
            }
        }
    }

    /// The lists of the frame at `frame`, built and identified, nothing
    /// drawn: the bare list the coverage draws, the bare list `shown` gives,
    /// if any, and the identities of those and of the list our frame draws,
    /// every list built before any is drawn: what a run that reuses decides
    /// by, and what a plan names. A run that records or reports without
    /// reusing builds the same lists, identified alike, in a plain run's
    /// order ([`Session::cover`]).
    fn identified(&self, shown: Option<&Session>, frame: f64) -> Result<Lists> {
        let list = self.display_list(frame)?;
        let background = list.background;
        let identity = self.identity()?;
        let ours = identity(&list);
        let measured = bare(list);
        let bare_identity = identity(&measured);
        let shown = bare_list(shown, frame)?;
        let identities = Identities {
            ours,
            bare: bare_identity,
            shown: shown.as_ref().map(&identity),
        };
        Ok(Lists {
            bare: measured,
            background,
            shown,
            identities,
        })
    }

    /// The list of the frame at `frame`, built once: without its
    /// background, as the coverage draws it, with the identities of the
    /// list our frame draws and of that bare list.
    fn listed(&self, frame: f64) -> Result<(Frame, Hex128, Hex128)> {
        let list = self.display_list(frame)?;
        let identity = self.identity()?;
        let ours = identity(&list);
        let measured = bare(list);
        let bare = identity(&measured);
        Ok((measured, ours, bare))
    }

    /// The masks of the frame at `frame` drawn, and how long they took:
    /// where this scene draws then, and where `shown` draws, if given, each
    /// its bare list, built and drawn in turn.
    fn draw_cover(&self, shown: Option<&Session>, frame: f64) -> Result<(Masks, Times)> {
        let list = self.display_list(frame)?;
        self.draw_masks(&bare(list), || bare_list(shown, frame))
    }

    /// Our frame at `time` seconds drawn as the reference draws it, and how
    /// long it took, in milliseconds; counted as a frame drawn.
    fn draw_ours(&self, time: f64) -> Result<(Image, f64)> {
        let list = self.display_list(frame_at(self, time))?;
        self.draw_list(&list)
    }

    /// Our frame drawn from `list` as the reference draws it, and how long
    /// it took, in milliseconds; counted as a frame drawn. A session given
    /// an accelerator draws it there instead, as `fidelity --gpu` measures
    /// the GPU ([D183]); the masks stay on the CPU.
    ///
    /// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md
    fn draw_list(&self, list: &Frame) -> Result<(Image, f64)> {
        let drawn = match self.accelerator() {
            Some(_) => timed(|| self.draw(list, RenderOptions::default()))?,
            None => timed(|| self.draw_reference(list, RenderOptions::default()))?,
        };
        DRAWN.fetch_add(1, Ordering::Relaxed);
        Ok(drawn)
    }

    /// The masks of a frame drawn, and how long they took: the coverage of
    /// the bare list `measured`, then the bare list `shown` gives, if any.
    fn draw_masks(
        &self,
        measured: &Frame,
        shown: impl FnOnce() -> Result<Option<Frame>>,
    ) -> Result<(Masks, Times)> {
        let (coverage, coverage_ms) = timed(|| self.coverage(measured))?;
        let (shown, shown_ms) = match shown()? {
            Some(list) => timed(|| self.coverage(&list).map(Some))?,
            None => (None, 0.0),
        };
        let ms = Times {
            draw: 0.0,
            coverage: coverage_ms,
            shown: shown_ms,
        };
        Ok((Masks { coverage, shown }, ms))
    }

    /// Reference frame `index`, read once, and the scene at `time` seconds,
    /// drawn once or read where `origin` says, with the frame's `masks`
    /// from the coverage pass.
    pub(crate) fn pair<'a>(
        &self,
        options: &DiffOptions,
        time: f64,
        index: usize,
        masks: Masks,
        origin: Origin<'a>,
    ) -> Result<(Pair, Origin<'a>)> {
        let path = &options.frames[index];
        let bytes = std::fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        let reference = Image::from_png(&bytes).map_err(|d| d.at(path.display().to_string()))?;
        let (width, height) = self.canvas()?;
        if (reference.width(), reference.height()) != (width, height) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "reference frame {} is {}x{}, the scene {width}x{height}",
                    path.display(),
                    reference.width(),
                    reference.height()
                ),
            )
            .expected("reference frames of the scene's size"));
        }
        let (ours, origin) = match origin.reused {
            Some(reused) => {
                let ours = read_ours(reused.dir, reused.stored, width, height)?;
                READ.fetch_add(1, Ordering::Relaxed);
                (ours, origin)
            }
            None => {
                let (ours, draw) = self.draw_ours(time)?;
                let ms = Times { draw, ..origin.ms };
                (ours, Origin { ms, ..origin })
            }
        };
        let Masks { coverage, shown } = masks;
        let pair = Pair {
            ours,
            coverage,
            shown,
            reference,
        };
        Ok((pair, origin))
    }

    /// The identity of a list drawn on this scene's canvas as the
    /// reference draws it: what [`Session::draw_reference`] draws with
    /// [`RenderOptions::default`].
    fn identity(&self) -> Result<impl Fn(&Frame) -> Hex128> {
        let (width, height) = self.canvas()?;
        Ok(move |list: &Frame| {
            Hex128(frame_identity(
                list,
                width,
                height,
                RenderOptions::default(),
            ))
        })
    }

    /// Whether the bare list `bare` draws each pixel of the canvas.
    fn coverage(&self, bare: &Frame) -> Result<Vec<bool>> {
        Ok(self
            .draw_reference(bare, RenderOptions::default())?
            .pixels()
            .chunks_exact(4)
            .map(|p| p[3] > 0)
            .collect())
    }
}

impl Origin<'_> {
    /// Frame `index`'s run, when `options` record or report it: its
    /// record, named by the hashes of `pair`'s pixels and masks and by its
    /// errors `diff`, and where they came from. A run that records writes
    /// them first, as files within its quota.
    ///
    /// # Errors
    /// As [`write_frame`].
    pub(crate) fn record(
        self,
        options: &DiffOptions,
        index: usize,
        pair: Pair,
        diff: &FrameDiff,
    ) -> Result<Option<FrameRun>> {
        // A run that records or reports always knows its frames' identities.
        let (true, Some(identities)) =
            (options.record.is_some() || options.report, self.identities)
        else {
            return Ok(None);
        };
        let Pair {
            ours,
            coverage,
            shown,
            ..
        } = pair;
        let drawn = Drawn {
            ours,
            coverage,
            shown,
        };
        if let Some(target) = &options.record {
            write_frame(&target.dir, index, &drawn, &target.quota)?;
        }
        let (width, height) = (drawn.ours.width(), drawn.ours.height());
        let Identities { ours, bare, shown } = identities;
        let frame = FrameRecord {
            index,
            file: diff.file.clone(),
            time: diff.time,
            ours,
            bare,
            shown,
            ours_pixels: pixels_hash(&drawn.ours),
            coverage: mask_hash(&drawn.coverage, width, height),
            shown_mask: (drawn.shown.as_ref()).map(|mask| mask_hash(mask, width, height)),
            diff: diff.clone(),
            ms: self.ms,
        };
        let source = match self.reused {
            Some(reused) => Source::Reused {
                dir: reused.dir.to_path_buf(),
            },
            None => Source::Drawn,
        };
        Ok(Some(FrameRun { frame, source }))
    }
}

/// The bare list `shown` draws at `frame`, if given: where the ignored
/// layers draw.
fn bare_list(shown: Option<&Session>, frame: f64) -> Result<Option<Frame>> {
    (shown.map(|session| session.display_list(frame).map(bare))).transpose()
}

/// `list` without its background: what the coverage draws.
fn bare(list: Frame) -> Frame {
    Frame {
        background: None,
        ..list
    }
}

/// What `draw` gives, and how long it took in milliseconds.
fn timed<T>(draw: impl FnOnce() -> Result<T>) -> Result<(T, f64)> {
    let start = Instant::now();
    let drawn = draw()?;
    Ok((drawn, start.elapsed().as_secs_f64() * 1000.0))
}

/// The frame of `session`'s scene a reference time of `time` seconds draws.
/// A time within [`Time::ON_FRAME_SECONDS`] of a frame is that frame, as
/// the scene's own times in seconds are ([D282]): frame 113 of a 25 fps
/// scene shown at `4.52` seconds is `112.99999999999999` frames by the rate
/// alone, a hair before a key or a span on frame 113.
///
/// [D282]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D282-seconds-within-a-millionth-of-a-second-of-a-frame-are-on-it.md
fn frame_at(session: &Session, time: f64) -> f64 {
    Time::Seconds(time).to_frames(session.scene().root.fps)
}

#[cfg(test)]
#[path = "../../tests/unit/diff/frames.rs"]
mod tests;
