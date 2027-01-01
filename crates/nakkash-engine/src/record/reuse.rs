//! Reusing a recorded or drawn frame in place of drawing it.
//!
//! Three parties must agree before a frame is read rather than drawn:
//!
//! - the runner, which vouches that the code a frame runs has not changed
//!   since its frame was drawn, and lists the frame with the identities of
//!   the lists it expects it to draw, under the one source it takes the
//!   frame from ([`FrameSource`], in a [`SampleReuse`] of a [`Reuse`]
//!   list): a sample's record ([`SourceKind::Record`]), or frames of it
//!   drawn since ([`SourceKind::Draws`], [`FrameDraws`]);
//! - the source, which names the identities of the lists the frame drew;
//! - this run, which computes the identities of the lists the frame draws
//!   now.
//!
//! [`Reusing::frame`] holds the rule, the same for every source. A sample's
//! sources vouch for disjoint frames, and drawn frames stand in only for
//! the scene and replay this run draws ([`DrawnFrom`]). A reused frame's
//! pixels are then read only against the source that names them, so a file
//! that does not hold them is an error, never a wrong pixel.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};

use super::draws::{DRAWS, refuse_draws};
use super::pixels::Stored;
use super::plan::refuse_prepared;
use super::replay::{replay_hash, scene_hash};
use super::sample::{RECORD, begin_sample, read_pinned};
use super::{DrawnFrame, FrameDraws, FrameRecord, Hex128, Platform, Replay, SampleRecord, Times};

/// The identities of the lists one frame draws, each its
/// [`frame_identity`](nakkash_raster::frame_identity) on the scene's canvas
/// with the reference's render options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identities {
    /// The list our frame draws.
    pub ours: Hex128,
    /// That list without its background, which the coverage draws.
    pub bare: Hex128,
    /// The bare list with the ignored layers shown; none when no layer is
    /// ignored. Required, null or not.
    #[serde(deserialize_with = "Option::deserialize")]
    pub shown: Option<Hex128>,
}

impl FrameRecord {
    /// The identities of the lists this frame drew.
    pub fn identities(&self) -> Identities {
        Identities {
            ours: self.ours,
            bare: self.bare,
            shown: self.shown,
        }
    }
}

/// The form of a reuse list, written first so that a reader of another
/// form refuses it rather than misreading it. The first form, of one
/// record per sample (`nakkash.FidelityReuse.1`), is refused: only an
/// evaluator writes reuse lists, and none outlives its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReuseSchema {
    /// The form this module reads.
    #[default]
    #[serde(rename = "nakkash.FidelityReuse.2")]
    V2,
}

/// What a frame source's folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    /// A sample's record (`record.json`, [`SampleRecord`]).
    Record,
    /// Frames of a sample drawn since (`draws.json`, [`FrameDraws`]).
    Draws,
}

/// One folder a sample's frames are read from, and the frames the runner
/// takes from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameSource {
    /// The folder; in a reuse list, relative to the list's folder.
    pub dir: PathBuf,
    /// What it holds.
    pub kind: SourceKind,
    /// The content hash of the bytes of the file that names its frames, as
    /// the runner judged it ([`read_pinned`], [`FrameDraws::read_pinned`]):
    /// one written over since, by another build that may draw the same
    /// lists to other bits, is refused.
    pub pin: Hex128,
    /// Each frame it vouches for, by index, with the identities of the
    /// lists it expects the frame to draw.
    pub frames: BTreeMap<usize, Identities>,
}

/// The frames of one sample the runner allows to be reused, from one or
/// more sources, each frame from one at most.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SampleReuse {
    /// Where the frames are read from.
    pub sources: Vec<FrameSource>,
}

impl SampleReuse {
    /// Vouches for every frame of the record in `dir`, as it was recorded,
    /// pinned to that record: what a runner writes for a build whose
    /// drawing code is unchanged.
    ///
    /// # Errors
    /// As [`read_pinned`].
    pub fn every_frame(dir: PathBuf) -> Result<SampleReuse> {
        let (record, pin) = read_pinned(&dir)?;
        let frames = (record.frames.iter())
            .map(|frame| (frame.index, frame.identities()))
            .collect();
        Ok(SampleReuse {
            sources: vec![FrameSource {
                dir,
                kind: SourceKind::Record,
                pin,
                frames,
            }],
        })
    }
}

/// The frames a runner allows a fidelity run to reuse, by sample id
/// (`nakkash.FidelityReuse.2`). Not comparable by `==`, as its
/// [`Platform`] is not.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reuse {
    /// The list's form.
    pub schema: ReuseSchema,
    /// The machine the list was made for: its sources were drawn there.
    pub platform: Platform,
    /// Each sample's frames, by the sample's id.
    pub samples: BTreeMap<String, SampleReuse>,
}

/// The accepted form of a reuse list.
const REUSE: &str = r#"a reuse list: {"schema":"nakkash.FidelityReuse.2","platform":{"target":…,"simd":…,"system":…,"codegen":…},"samples":{"m001":{"sources":[{"dir":"records/m001","kind":"Record","pin":"<32 hex>","frames":{"0":{"ours":"<32 hex>","bare":"<32 hex>","shown":null}}},{"dir":"draws/m001","kind":"Draws","pin":"<32 hex>","frames":{"1":{…}}}]}}}"#;

impl Reuse {
    /// Reads the reuse list at `path`; a relative source folder in it is
    /// relative to its folder.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be read, or an invalid one,
    /// with its path, when it is not a reuse list of this form (a list of
    /// the first form among them) or was made for another platform
    /// ([`Platform::unlike`]).
    pub fn read(path: &Path) -> Result<Reuse> {
        let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        let mut reuse: Reuse = serde_json::from_str(&text)
            .map_err(|e| Diagnostic::invalid_file(path, e.to_string()).expected(REUSE))?;
        if let Some(unlike) = reuse.platform.unlike(&Platform::current()) {
            return Err(Diagnostic::invalid_file(
                path,
                format!("the reuse list was made for another platform: {unlike}"),
            )
            .expected("a reuse list made on this platform"));
        }
        let base = path.parent().unwrap_or(Path::new("."));
        let sources = reuse.samples.values_mut().flat_map(|s| &mut s.sources);
        for source in sources {
            source.dir = base.join(&source.dir);
        }
        Ok(reuse)
    }
}

/// What a run draws a sample from: the sample's id, and the content hashes
/// of the bytes of its measured scene and of its replay, as `scene.json`
/// and `sample.json` hold them in a record or a prepared sample's folder.
/// Drawn frames stand in only for draws of the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnFrom {
    /// The sample's id in the manifest.
    pub sample: String,
    /// The hash of the scene's bytes.
    pub scene: Hex128,
    /// The hash of the replay's bytes.
    pub replay: Hex128,
}

impl DrawnFrom {
    /// What a run that draws the sample `sample` from the scene `text` as
    /// `replay` draws from.
    ///
    /// # Errors
    /// An invalid diagnostic when the replay cannot be written as JSON.
    pub fn of(sample: &str, text: &str, replay: &Replay) -> Result<DrawnFrom> {
        Ok(DrawnFrom {
            sample: sample.to_owned(),
            scene: scene_hash(text),
            replay: replay_hash(replay)?,
        })
    }
}

/// What a source's folder holds, opened.
#[derive(Debug, Clone)]
enum Held {
    /// A sample's record.
    Record(SampleRecord),
    /// Frames of a sample drawn since.
    Draws(FrameDraws),
}

/// What one frame of a source names: its lists, its time, its files and
/// its draw times.
struct Named {
    /// The identities of the lists it drew.
    identities: Identities,
    /// The scene time it was drawn at, in seconds.
    time: f64,
    /// What its files hold.
    stored: Stored,
    /// How long its draws took.
    ms: Times,
}

impl Held {
    /// Frame `index`, as the source names it, if it holds it.
    fn frame(&self, index: usize) -> Option<Named> {
        match self {
            Held::Record(record) => record.frames.get(index).map(|frame| Named {
                identities: frame.identities(),
                time: frame.time,
                stored: frame.into(),
                ms: frame.ms,
            }),
            Held::Draws(draws) => (draws.frames)
                .binary_search_by_key(&index, |frame| frame.index)
                .ok()
                .map(|at| {
                    let frame: &DrawnFrame = &draws.frames[at];
                    Named {
                        identities: frame.identities,
                        time: frame.time,
                        stored: frame.into(),
                        ms: frame.ms,
                    }
                }),
        }
    }

    /// Why it holds no frame `index`, as an error says.
    fn missing(&self, index: usize) -> String {
        match self {
            Held::Record(record) => format!(
                "frame {index} is vouched for, but the record holds {} frames",
                record.frames.len()
            ),
            Held::Draws(draws) => format!(
                "frame {index} is vouched for, but the drawn frames hold {}",
                listed(draws.frames.iter().map(|frame| frame.index))
            ),
        }
    }
}

/// `indices`, as an error lists them: `frames 1, 3`, or `no frame`.
fn listed(indices: impl Iterator<Item = usize>) -> String {
    let indices: Vec<String> = indices.map(|index| index.to_string()).collect();
    match indices.is_empty() {
        true => "no frame".to_owned(),
        false => format!("frames {}", indices.join(", ")),
    }
}

/// How each kind of source is named in its files and its refusals.
struct Kinded {
    /// The file that names its frames.
    file: &'static str,
    /// What that file is called in a refusal, and its verbs: `the record
    /// … hashes … was`, `the drawn frames … hash … were`.
    the: &'static str,
    /// `hashes` or `hash`.
    hashes: &'static str,
    /// `was` or `were`.
    was: &'static str,
    /// What names a frame's lists in a refusal.
    names: &'static str,
    /// What names a frame's time in a refusal.
    at: &'static str,
    /// The accepted form of a source other than the one pinned.
    pinned: &'static str,
    /// The accepted form of a source that cannot vouch for its pixels.
    reusable: &'static str,
    /// The accepted form of a frame the runner vouches for.
    vouched: &'static str,
}

impl SourceKind {
    /// How this kind of source is named.
    fn named(self) -> Kinded {
        match self {
            SourceKind::Record => Kinded {
                file: RECORD,
                the: "the record",
                hashes: "hashes",
                was: "was",
                names: "its record names",
                at: "its record at",
                pinned: PINNED,
                reusable: REUSABLE,
                vouched: VOUCHED,
            },
            SourceKind::Draws => Kinded {
                file: DRAWS,
                the: "the drawn frames",
                hashes: "hash",
                was: "were",
                names: "the drawn frames name",
                at: "the drawn frame at",
                pinned: PINNED_DRAWS,
                reusable: REDRAWN,
                vouched: VOUCHED_DRAWS,
            },
        }
    }
}

/// One source opened for reuse.
#[derive(Debug, Clone)]
struct Opened {
    /// Its folder.
    dir: PathBuf,
    /// What it holds.
    kind: SourceKind,
    /// The frames the runner takes from it, with the identities it expects.
    vouched: BTreeMap<usize, Identities>,
    /// What it holds.
    held: Held,
}

/// A sample's sources opened for reuse: each read once, and only when it
/// can vouch for its pixels, with the frames the runner takes from it.
#[derive(Debug, Clone)]
pub struct Reusing {
    /// The sources, in the list's order.
    sources: Vec<Opened>,
    /// What the run draws the sample from.
    drawn_from: DrawnFrom,
}

/// A frame read from a source in place of its draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vouched<'a> {
    /// The source's folder.
    pub dir: &'a Path,
    /// What the frame's files hold, which they are checked against.
    pub stored: Stored,
    /// How long its draws took when it was drawn.
    pub ms: Times,
}

/// The accepted form of the record a reuse list names.
const PINNED: &str =
    "the record the runner judged; make the reuse list again from the records as they are";

/// The accepted form of the drawn frames a reuse list names.
const PINNED_DRAWS: &str = "the drawn frames the runner judged; make the reuse list again from the drawn frames as they are";

/// The accepted form of a record opened for reuse.
const REUSABLE: &str =
    "a record made on this platform by a build that knows its commit; record the sample again";

/// The accepted form of drawn frames opened for reuse.
const REDRAWN: &str =
    "drawn frames made on this platform by a build that knows its commit; draw them again";

/// The accepted form of drawn frames of another sample.
const SAME_SAMPLE: &str = "frames drawn of the sample this run measures";

/// The accepted form of drawn frames of another scene or replay.
const SAME_SCENE: &str = "frames drawn from the scene and replay this run draws; draw them again from the sample as this run prepares it";

/// The accepted form of a frame the runner vouches for.
const VOUCHED: &str = "a record of the frame's lists at the frame's time; record the sample again, or leave the frame out of the reuse list";

/// The accepted form of a frame the runner takes from drawn frames.
const VOUCHED_DRAWS: &str = "a drawn frame of the frame's lists at the frame's time; draw it again, or leave the frame out of the reuse list";

/// The accepted form of a sample's sources.
const DISJOINT: &str = "sources that each vouch for other frames of the sample";

impl Reusing {
    /// Opens every source of `reuse` for the frames it vouches for, for a
    /// run that draws the sample from `drawn_from`: a record with
    /// [`read_pinned`], drawn frames with [`FrameDraws::read_pinned`].
    ///
    /// # Errors
    /// An invalid diagnostic, with the first folder, when two sources vouch
    /// for one frame; as [`read_pinned`] or [`FrameDraws::read_pinned`];
    /// or an invalid one, with the source's file, when it is not the file
    /// `reuse` pins, so the runner never judged it; when the build that
    /// made it did not know its commit, so nothing says what code drew it;
    /// when it was drawn on another platform ([`Platform::unlike`]), whose
    /// processor, maths library or machine code may draw the same lists to
    /// other bits, or on one that did not know its system or code
    /// generation; or, for drawn frames, when they were drawn from another
    /// scene or replay than `drawn_from`.
    pub fn open(reuse: &SampleReuse, drawn_from: &DrawnFrom) -> Result<Reusing> {
        disjoint(&reuse.sources)?;
        let sources = (reuse.sources.iter())
            .map(|source| open_source(source, drawn_from))
            .collect::<Result<Vec<Opened>>>()?;
        Ok(Reusing {
            sources,
            drawn_from: drawn_from.clone(),
        })
    }

    /// The sources' folders, in the list's order.
    pub fn dirs(&self) -> impl Iterator<Item = &Path> {
        self.sources.iter().map(|source| source.dir.as_path())
    }

    /// The records among the sources, in the list's order.
    pub fn records(&self) -> impl Iterator<Item = &SampleRecord> {
        self.sources.iter().filter_map(|source| match &source.held {
            Held::Record(record) => Some(record),
            Held::Draws(_) => None,
        })
    }

    /// What the run it was opened for draws the sample from.
    #[cfg(test)]
    pub(crate) fn drawn_from(&self) -> &DrawnFrom {
        &self.drawn_from
    }

    /// Checks that a diff drawing the frames of `replay` is the run these
    /// sources were opened for: its replay is the one [`DrawnFrom`] names.
    /// A diff cannot see the text of its scene, which its caller vouches
    /// for when it opens the sources.
    ///
    /// # Errors
    /// An invalid diagnostic naming both replays; or one when the replay
    /// cannot be written as JSON.
    pub fn check_replay(&self, replay: &Replay) -> Result<()> {
        let drawn = replay_hash(replay)?;
        match drawn == self.drawn_from.replay {
            true => Ok(()),
            false => Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "the frames to reuse were opened for the replay {}, and this diff draws the replay {drawn}",
                    self.drawn_from.replay
                ),
            )
            .expected("frames to reuse opened for the replay the diff draws")),
        }
    }

    /// The frame `index` to read in place of drawing it, which draws the
    /// lists `fresh` at `time` seconds; none when it is to be drawn.
    ///
    /// The rule, so that no frame is ever read where its draw could differ,
    /// the same for every source:
    ///
    /// - a frame the runner does not list is drawn;
    /// - a frame it lists with other identities than `fresh` is drawn: what
    ///   it draws now is not what the runner vouched for;
    /// - a frame it lists with `fresh` is read from the one source it lists
    ///   it under when that source names `fresh` too, at `time`; when the
    ///   source does not, or holds no such frame, it is an error: the
    ///   runner vouched for a source that cannot stand in for the draw, and
    ///   a draw in its place would hide that the runner and the source
    ///   disagree.
    ///
    /// # Errors
    /// An invalid diagnostic, with the source's file, for a frame the
    /// runner vouched for that the source does not hold, holds with other
    /// lists, or holds at another time.
    pub fn frame(
        &self,
        index: usize,
        fresh: &Identities,
        time: f64,
    ) -> Result<Option<Vouched<'_>>> {
        let Some(source) = (self.sources.iter()).find(|source| source.vouched.contains_key(&index))
        else {
            return Ok(None);
        };
        if source.vouched.get(&index) != Some(fresh) {
            return Ok(None);
        }
        let named = source.kind.named();
        let disagreement = match source.held.frame(index) {
            None => source.held.missing(index),
            Some(frame) if frame.identities != *fresh => format!(
                "frame {index} draws {}, and {} {}",
                lists(fresh),
                named.names,
                lists(&frame.identities)
            ),
            Some(frame) if frame.time.to_bits() != time.to_bits() => format!(
                "frame {index} is at {time}s, and {} {}s",
                named.at, frame.time
            ),
            Some(frame) => {
                return Ok(Some(Vouched {
                    dir: &source.dir,
                    stored: frame.stored,
                    ms: frame.ms,
                }));
            }
        };
        Err(
            Diagnostic::invalid_file(&source.dir.join(named.file), disagreement)
                .expected(named.vouched),
        )
    }
}

/// Refuses `sources` when two of them vouch for one frame.
///
/// # Errors
/// An invalid diagnostic, with the first source's folder, naming the frame
/// and the second's folder.
fn disjoint(sources: &[FrameSource]) -> Result<()> {
    let mut taken: BTreeMap<usize, &Path> = BTreeMap::new();
    for source in sources {
        for &index in source.frames.keys() {
            if let Some(first) = taken.insert(index, &source.dir) {
                return Err(Diagnostic::invalid_file(
                    first,
                    format!(
                        "frame {index} is vouched for here and in {}",
                        source.dir.display()
                    ),
                )
                .expected(DISJOINT));
            }
        }
    }
    Ok(())
}

/// Opens `source` for a run that draws its sample from `drawn_from`.
///
/// # Errors
/// As [`Reusing::open`], for one source.
fn open_source(source: &FrameSource, drawn_from: &DrawnFrom) -> Result<Opened> {
    let named = source.kind.named();
    let (held, pin, platform, identified) = match source.kind {
        SourceKind::Record => {
            let (record, pin) = read_pinned(&source.dir)?;
            let (platform, identified) = (record.platform.clone(), record.build.identified());
            (Held::Record(record), pin, platform, identified)
        }
        SourceKind::Draws => {
            let (draws, pin) = FrameDraws::read_pinned(&source.dir)?;
            let (platform, identified) = (draws.platform.clone(), draws.build.identified());
            (Held::Draws(draws), pin, platform, identified)
        }
    };
    let unlike = platform.unlike(&Platform::current());
    let elsewhere = match &held {
        Held::Draws(draws) => drawn_elsewhere(draws, drawn_from),
        Held::Record(_) => None,
    };
    let Kinded {
        the, hashes, was, ..
    } = named;
    let refusal = match (pin == source.pin, identified, unlike, elsewhere) {
        (false, _, _, _) => Some((
            format!(
                "{the} {hashes} to {pin}, not to the {} the reuse list was made from",
                source.pin
            ),
            named.pinned,
        )),
        (true, false, _, _) => Some((
            format!("{the} {was} made by a build that does not know its commit"),
            named.reusable,
        )),
        (true, true, Some(unlike), _) => Some((
            format!("{the} {was} drawn on another platform: {unlike}"),
            named.reusable,
        )),
        (true, true, None, Some(elsewhere)) => Some(elsewhere),
        (true, true, None, None) => None,
    };
    match refusal {
        Some((message, expected)) => {
            Err(Diagnostic::invalid_file(&source.dir.join(named.file), message).expected(expected))
        }
        None => Ok(Opened {
            dir: source.dir.clone(),
            kind: source.kind,
            vouched: source.frames.clone(),
            held,
        }),
    }
}

/// Why `draws` cannot stand in for draws of what `drawn_from` names, and
/// the form a refusal expects: drawn of another sample, or from another
/// scene or replay; none when they can.
fn drawn_elsewhere(draws: &FrameDraws, drawn_from: &DrawnFrom) -> Option<(String, &'static str)> {
    let scene = (draws.scene, draws.replay);
    match (
        draws.sample == drawn_from.sample,
        scene == (drawn_from.scene, drawn_from.replay),
    ) {
        (false, _) => Some((
            format!(
                "the drawn frames are of the sample `{}`, and this run measures `{}`",
                draws.sample, drawn_from.sample
            ),
            SAME_SAMPLE,
        )),
        (true, false) => Some((
            format!(
                "the drawn frames were drawn from the scene {} and the replay {}, and this run draws the scene {} and the replay {}",
                draws.scene, draws.replay, drawn_from.scene, drawn_from.replay
            ),
            SAME_SCENE,
        )),
        (true, true) => None,
    }
}

/// `identities`, as an error names them.
fn lists(identities: &Identities) -> String {
    let shown = identities
        .shown
        .map_or_else(|| "none".to_owned(), |shown| shown.to_string());
    format!(
        "ours {}, bare {}, shown {shown}",
        identities.ours, identities.bare
    )
}

/// Begins a recording into `dir` ([`begin_sample`]), while frames may be
/// read from the sources in the folders `reused`, if any.
///
/// # Errors
/// An invalid diagnostic when `dir` is one of the folders `reused`, under
/// any spelling of its path: beginning would remove the frames the run is
/// about to read; or, with the folder, when `dir` is a prepared sample's
/// ([`refuse_prepared`]) or holds drawn frames
/// ([`FrameDraws`](super::FrameDraws)). Otherwise as [`begin_sample`].
pub fn begin_recording<'a>(dir: &Path, reused: impl IntoIterator<Item = &'a Path>) -> Result<()> {
    refuse_same_folder(dir, reused)?;
    refuse_prepared(dir)?;
    refuse_draws(dir)?;
    begin_sample(dir)
}

/// Checks that a recording into `dir` has begun ([`begin_recording`]),
/// while frames may be read from the sources in the folders `reused`, if
/// any: a frame is never written beside a record of another recording.
///
/// # Errors
/// An invalid diagnostic when `dir` is one of the folders `reused`, under
/// any spelling of its path, since a recording would write over the frames
/// it reads; or when `dir` is not a folder or holds a record, since the
/// recording has not begun.
pub fn check_recording<'a>(dir: &Path, reused: impl IntoIterator<Item = &'a Path>) -> Result<()> {
    refuse_same_folder(dir, reused)?;
    let unbegun = match (dir.is_dir(), dir.join(RECORD).exists()) {
        (false, _) => Some("the folder does not exist"),
        (true, true) => Some("the folder holds a record"),
        (true, false) => None,
    };
    match unbegun {
        Some(why) => Err(Diagnostic::invalid_file(
            &dir.join(RECORD),
            format!("{why}, and a recording into it has not begun"),
        )
        .expected("a recording begun with `begin_recording`, which makes the folder and removes its record first")),
        None => Ok(()),
    }
}

/// Refuses `dir` when it is one of the folders `reused`, under any
/// spelling of its path.
fn refuse_same_folder<'a>(dir: &Path, reused: impl IntoIterator<Item = &'a Path>) -> Result<()> {
    match reused.into_iter().find(|reused| same_folder(dir, reused)) {
        Some(reused) => Err(Diagnostic::invalid_file(
            reused,
            format!(
                "the run would record into {}, a folder it reuses",
                dir.display()
            ),
        )
        .expected("a record folder other than those the run reuses")),
        None => Ok(()),
    }
}

/// Refuses to record into `dir` when it is `work`, the sample's work
/// folder, under any spelling of its path, made or not: every fidelity run
/// writes its scene there, over the record's.
///
/// # Errors
/// An invalid diagnostic naming the folder.
pub fn refuse_work_folder(dir: &Path, work: &Path) -> Result<()> {
    match same_folder(dir, work) {
        true => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "the run would record into {}, the sample's work folder, where every run writes its scene",
                dir.display()
            ),
        )
        .expected("a record folder apart from the work folder (`--work`)")),
        false => Ok(()),
    }
}

/// Whether `a` and `b` are the same folder, made or not: each resolved
/// through the part of it that exists, links and `..` included, and the
/// names below it as written.
pub(super) fn same_folder(a: &Path, b: &Path) -> bool {
    matches!((resolved(a), resolved(b)), (Some(a), Some(b)) if a == b)
}

/// Whether `inner` is the folder `outer` or lies under it, each path
/// resolved as [`same_folder`] resolves it.
pub(super) fn within_folder(inner: &Path, outer: &Path) -> bool {
    matches!((resolved(inner), resolved(outer)), (Some(inner), Some(outer)) if inner.starts_with(&outer))
}

/// `path` from the root, resolved part by part: each part that exists to
/// the folder it is, links followed, so a `..` after it leaves the folder
/// it really is in; a part that does not exist, which cannot be a link, as
/// written.
fn resolved(path: &Path) -> Option<PathBuf> {
    let mut real = PathBuf::new();
    for part in std::path::absolute(path).ok()?.components() {
        match part {
            Component::ParentDir => {
                real.pop();
            }
            Component::CurDir => {}
            part => real.push(part),
        }
        if let Ok(canonical) = nakkash_machine::real_path(&real) {
            real = canonical;
        }
    }
    Some(real)
}

#[cfg(test)]
#[path = "../../tests/unit/record/reuse.rs"]
mod tests;
