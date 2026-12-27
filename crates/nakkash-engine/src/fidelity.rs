//! The fidelity ledger ([D35], hardening plan H2): every local sample
//! imported, its text held against the stored layout, and its frames
//! compared with its reference render, reduced to one line of numbers per
//! sample, and compared with the numbers before.
//!
//! The manifest names local files (projects, references, fonts) and stays
//! out of the repository; the ledger holds only sample ids and numbers, so
//! it can be committed and a pull request shows what it changed as numbers.
//!
//! A reference that is a lossy encode fails some pixels of even a perfect
//! render. A sample may give each reference frame its codec floor, the share
//! that fails and the mean error for that reason alone ([`Floors`]); a frame
//! passes when its failing share is at most its floor plus
//! [`DiffOptions::PASSING`] and its mean error at most its error floor plus
//! [`DiffOptions::ERROR_MARGIN`] ([D69]),
//! and the score is given both that way and strictly ([`Rule`]).
//!
//! Some references show the background in another colour than the
//! project's, a property of how each was rendered that no project data
//! tells apart. Such a sample gives the colour its reference shows (`bg`)
//! and is measured over it; the import and the engine do not change, and
//! the ledger records the colour.
//!
//! [D35]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D035-fidelity-is-measured-against-reference-renders.md
//! [D69]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use nakkash_format::{Address, Diagnostic, Kind, Result};
use nakkash_hash::content_hash;
use nakkash_import::map::{Import, Options};
use serde::{Deserialize, Serialize};

use crate::diff::{Floor, FrameDiff, file_name};
use crate::record::{
    Build, DrawnFrom, FramePlan, Hex128, PlanSchema, PlannedFrame, Platform, Quota, Reuse, Reusing,
    SCENE, SampleRecord, SampleRun, Schema, Target, begin_plan, begin_recording,
    refuse_work_folder, write_failed, write_prepared, write_sample, write_scene,
};
use crate::{
    DiffOptions, Session, import_scene, measure_layouts, substitute_fonts, write_document,
};

/// The samples to measure, as a manifest file lists them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The samples, in the order they are measured.
    pub samples: Vec<Sample>,
}

/// One sample: a project, the composition to import, and its reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// The id the ledger knows it by; never a product or template name.
    pub id: String,
    /// The `.aep` project.
    pub project: PathBuf,
    /// The composition to import, by name; by default the one no other draws.
    #[serde(default)]
    pub comp: Option<String>,
    /// Font files and folders its text is set in.
    #[serde(default)]
    pub fonts: Vec<PathBuf>,
    /// The folder of reference frames, PNG files in order.
    pub reference: PathBuf,
    /// The reference's frame rate.
    pub fps: f64,
    /// The scene time of the first reference frame, in seconds.
    #[serde(default)]
    pub start: f64,
    /// Layers left out of the drawing and the measure, by address, such as
    /// a placeholder the reference fills with footage: `plate`, or
    /// `card/photo` inside a composition.
    #[serde(default)]
    pub ignore: Vec<Address>,
    /// From when, in seconds, the sample has settled: its numbers from then
    /// on are kept apart from the entrance's.
    #[serde(default)]
    pub settled: Option<f64>,
    /// Why the sample cannot pass however well nakkash draws it, such as a
    /// reference rendered from other footage than the project names. It is
    /// still measured, so a change to it shows, but kept out of the score.
    #[serde(default)]
    pub excluded: Option<String>,
    /// The codec floor of each reference frame, a [`Floors`] file; without
    /// one, every frame's floor is 0 and the floor rule is the strict one.
    #[serde(default)]
    pub floor: Option<PathBuf>,
    /// The background the reference shows where nothing covers it, when it
    /// is not the project's, such as `#000000` for a reference rendered
    /// over black; a colour as a scene's `bg` takes it. The imported scene
    /// is measured over it in place of the project's.
    #[serde(default)]
    pub bg: Option<String>,
    /// The folder of the manifest the sample was read from, which its
    /// relative paths were read from; empty for a sample made otherwise.
    /// Not part of the entry: its paths are hashed relative to it
    /// ([`Sample::entry`]).
    #[serde(skip)]
    pub folder: PathBuf,
}

/// The codec floor of each reference frame of a sample, as its floor file
/// holds them ([D69]): `{"frames":{"f0001.png":0.0128},"errors":{"f0001.png":0.0021}}`,
/// by the reference frame's file name, in `frames` the share of content, 0
/// to 1, that fails the tolerance only because the reference is a lossy
/// encode, and in `errors` the mean content error it causes. A file without
/// `errors` holds the failing share alone to its floor. It is measured
/// outside nakkash, on nakkash's own render encoded and decoded as the
/// reference was; other keys of the file, such as what it was measured
/// from, are not read.
///
/// [D69]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Floors {
    /// Each reference frame's failing-share floor, by its file name.
    pub frames: BTreeMap<String, f64>,
    /// Each reference frame's mean-error floor, by its file name, if
    /// measured.
    #[serde(default)]
    pub errors: Option<BTreeMap<String, f64>>,
}

impl Floors {
    /// Reads the floor file at `path`.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be read, or an invalid one
    /// when it is not a floor file or a floor is not a share from 0 to 1.
    pub fn read(path: &Path) -> Result<Floors> {
        let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        let floors: Floors = serde_json::from_str(&text).map_err(|e| {
            Diagnostic::new(Kind::Invalid, format!("{}: {e}", path.display()))
                .expected(r#"{"frames":{"f0001.png":0.0128}}"#)
        })?;
        if let Some((file, floor)) = (floors.frames.iter())
            .chain(floors.errors.iter().flatten())
            .find(|(_, floor)| !(0.0..=1.0).contains(*floor))
        {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("{}: the floor of `{file}` is {floor}", path.display()),
            )
            .expected("a share or an error from 0 to 1"));
        }
        Ok(floors)
    }

    /// The floor of each of `frames`, reference frame files, in order.
    ///
    /// # Errors
    /// An invalid diagnostic when a frame has no floor or no error floor
    /// while others have one, or a floor names a frame the reference lacks:
    /// floors measured for other frames.
    pub fn of(&self, frames: &[PathBuf]) -> Result<Vec<Floor>> {
        let names: Vec<String> = frames.iter().map(|f| file_name(f)).collect();
        let stale = |what: String| {
            Diagnostic::new(Kind::Invalid, what)
                .expected("floors measured on the reference's own frames, one for each")
        };
        let named = self
            .frames
            .keys()
            .chain(self.errors.iter().flat_map(|e| e.keys()));
        if let Some(extra) = named.into_iter().find(|name| !names.contains(name)) {
            return Err(stale(format!(
                "the floors name `{extra}`, which the reference lacks"
            )));
        }
        names
            .iter()
            .map(|name| {
                let failing = self.frames.get(name).copied();
                let failing = failing
                    .ok_or_else(|| stale(format!("the floors give no floor for `{name}`")))?;
                let error = match &self.errors {
                    Some(errors) => Some(errors.get(name).copied().ok_or_else(|| {
                        stale(format!("the floors give no error floor for `{name}`"))
                    })?),
                    None => None,
                };
                Ok(Floor { failing, error })
            })
            .collect()
    }
}

/// The tag of [`Sample::entry`].
const ENTRY: &str = "nakkash.record.entry";

impl Sample {
    /// The content hash of this entry as serialised, its paths relative to
    /// its manifest's folder, so a manifest named another way (`m.json`,
    /// `./m.json` or from the root) gives the same entry: a record names
    /// the entry it was made from, and a sample whose entry changed is a
    /// changed sample, drawn whole.
    ///
    /// # Errors
    /// An invalid diagnostic when the entry cannot be serialised, such as
    /// a path that is not Unicode.
    pub fn entry(&self) -> Result<Hex128> {
        let mut entry = self.clone();
        for path in entry.paths() {
            if let Ok(relative) = path.strip_prefix(&self.folder) {
                *path = relative.to_path_buf();
            }
        }
        let bytes = serde_json::to_vec(&entry).map_err(|e| {
            Diagnostic::new(
                Kind::Invalid,
                format!("cannot hash the manifest entry: {e}"),
            )
            .expected("a manifest entry whose paths are Unicode")
        })?;
        Ok(Hex128(content_hash(ENTRY, &bytes)))
    }

    /// The paths a manifest names relative to its folder: the project, the
    /// reference, the fonts and the floor file.
    fn paths(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        [&mut self.project, &mut self.reference]
            .into_iter()
            .chain(&mut self.fonts)
            .chain(&mut self.floor)
    }

    /// Refuses an id that is not one folder name: a sample's work and
    /// record folders are named by it, and `""`, `.`, `..`, `a/b` or a path
    /// from the root would name another folder.
    ///
    /// # Errors
    /// An invalid diagnostic naming the id.
    pub fn check_id(&self) -> Result<()> {
        let mut parts = Path::new(&self.id).components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(name)), None) if name == self.id.as_str() => Ok(()),
            _ => Err(Diagnostic::new(
                Kind::Invalid,
                format!("the sample id `{}` is not one folder name", self.id),
            )
            .expected("an id that names one folder, such as `m001`, with no `/`, `.` or `..`")),
        }
    }
}

/// How [`measure`] runs, besides the measure itself.
#[derive(Debug, Clone, Default)]
pub struct MeasureOptions {
    /// Whether to write an error image per frame, into `errors/` in the
    /// sample's work folder.
    pub images: bool,
    /// Where and with what build to record the sample, if anywhere.
    pub record: Option<Recording>,
    /// The frames a runner allows to be reused, if any.
    pub reuse: Option<Arc<Reuse>>,
    /// Whether to report every frame ([`Measured::run`]).
    pub report: bool,
    /// Whether to draw each sample's frames on a GPU opened for it alone,
    /// its masks still on the CPU ([D183]): refused with a recording or
    /// reuse ([D94]), and a sample fails when no GPU opens, never measured
    /// on the CPU instead.
    ///
    /// [D94]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D094-a-fidelity-run-reuses-what-it-drew-by-identity-and-a-pinned.md
    /// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md
    pub gpu: bool,
}

/// How far a sample's content error measured on the GPU may lie from the
/// CPU's at the same commit, either way: one 8-bit level, what D74 holds
/// whole frames to ([D183]).
///
/// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md
pub const GPU_TOLERANCE: f64 = 1.0 / 255.0;

/// Where a sample's frames were drawn, when a run drew them on a GPU
/// ([D183]): a ledger that holds it says so for that sample.
///
/// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuDrawn {
    /// The compared frames drawn on the GPU and kept.
    pub frames: usize,
    /// The compared frames drawn again on the CPU because the device
    /// reported an error while they were drawn ([D182]).
    ///
    /// [D182]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D182-a-device-error-redraws-the-frame-on-the-cpu.md
    pub redrawn: usize,
}

/// What the GPU of a sample measured with [`MeasureOptions::gpu`] held and
/// reported, which a ledger does not keep, as it changes from run to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The adapter it drew on.
    pub adapter: String,
    /// The most bytes it held at once.
    pub peak_bytes: u64,
    /// Errors the device reported.
    pub faults: u64,
    /// The first of them, in its words.
    pub first_fault: Option<String>,
}

/// A sample measured: its numbers, and its frames when the run reports.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// The sample's numbers, as the ledger holds them.
    pub measure: Measure,
    /// Every compared frame, in order, with its identities, hashes and
    /// unrounded errors and where it came from, and the sample's manifest
    /// entry, when [`MeasureOptions::report`] is set: always
    /// [`SampleRun::Measured`].
    pub run: Option<SampleRun>,
    /// The GPU the sample was drawn on, when [`MeasureOptions::gpu`] is set.
    pub device: Option<Device>,
}

/// Where a fidelity run records its samples, and what build it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// The folder of the records: each sample's goes into the folder named
    /// by its id.
    pub dir: PathBuf,
    /// The build drawing them, as the binary names itself.
    pub build: Build,
    /// The room the run's records may take, shared by its samples: the
    /// sample whose write would pass it fails, and every sample after it is
    /// refused unmeasured; the records of the samples before it are kept.
    pub quota: Arc<Quota>,
}

impl Manifest {
    /// Reads the manifest at `path`; relative paths in it are relative to
    /// its folder.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be read, or an invalid one
    /// when it is not a manifest, with where, or names a sample by an id
    /// that is not one folder name ([`Sample::check_id`]).
    pub fn read(path: &Path) -> Result<Manifest> {
        let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        let mut manifest: Manifest = serde_json::from_str(&text).map_err(|e| {
            Diagnostic::new(Kind::Invalid, format!("{}: {e}", path.display())).expected(
                r#"{"samples":[{"id":"s1","project":"a.aep","reference":"frames/","fps":25}]}"#,
            )
        })?;
        let base = path.parent().unwrap_or(Path::new("."));
        for sample in &mut manifest.samples {
            sample.check_id().map_err(|d| {
                let message = format!("{}: {}", path.display(), d.message);
                Diagnostic { message, ..d }
            })?;
            sample.folder = base.to_path_buf();
            for path in sample.paths() {
                *path = base.join(&*path);
            }
        }
        Ok(manifest)
    }
}

/// One sample's numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// What the import could not support, by what, with how many places.
    pub unsupported: BTreeMap<String, usize>,
    /// How many text layers were checked.
    pub texts: usize,
    /// How many of them lie within the tolerance of the stored layout.
    pub texts_within: usize,
    /// How far the worst line lies from the stored one, in pixels; none
    /// when a line is missing or breaks elsewhere.
    pub text_worst: Option<f64>,
    /// Every compared frame.
    pub all: Window,
    /// The frames from when the sample has settled, if it says when.
    pub settled: Option<Window>,
    /// The background measured over in place of the project's, when the
    /// sample gives one (`bg`); none in a ledger written before it, whose
    /// samples were measured over the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    /// How many frames were drawn on a GPU, when the run drew them there
    /// (`fidelity --gpu`, [D183]); none for the CPU, the reference.
    ///
    /// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuDrawn>,
}

/// The errors over a run of frames, each the mean of the frames' own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// From when, in seconds.
    pub from: f64,
    /// How many frames.
    pub frames: usize,
    /// Colour error where the scene draws or the reference differs from its
    /// background, 0 to 1; none in a ledger written before it was measured.
    #[serde(default)]
    pub content_error: Option<f64>,
    /// Failing fraction where the scene draws or the reference differs from
    /// its background: the headline number.
    #[serde(default)]
    pub content_failing: Option<f64>,
    /// How many frames pass over the content under the strict rule: no
    /// more than [`DiffOptions::PASSING`] of its pixels past the tolerance.
    /// None in a ledger written before it was counted.
    #[serde(default)]
    pub frames_passing: Option<usize>,
    /// How many frames pass over their codec floor: no more than their
    /// floor plus [`DiffOptions::PASSING`] past the tolerance, and a mean
    /// error no more than their error floor plus
    /// [`DiffOptions::ERROR_MARGIN`] when they have one. The strict
    /// count when the sample gives no floor. None in a ledger written
    /// before floors, whose frames were measured strictly
    /// ([`Window::passing`]).
    #[serde(default)]
    pub frames_passing_floor: Option<usize>,
    /// The frames' mean codec floor, 0 to 1; none when the sample gives no
    /// floor. Recorded, not compared: it is what the reference allows, not
    /// how well nakkash draws.
    #[serde(default)]
    pub floor: Option<f64>,
    /// The frames' mean error floor, 0 to 1; none when the sample gives
    /// none. Recorded, not compared, as `floor` is.
    #[serde(default)]
    pub error_floor: Option<f64>,
    /// How many frames have no content at all: the scene draws nothing and
    /// the reference is its background. They pass without showing anything,
    /// so a window of only these proves nothing. None in a ledger written
    /// before it was counted.
    #[serde(default)]
    pub frames_empty: Option<usize>,
    /// Colour error where the scene draws, 0 to 1.
    pub drawn_error: f64,
    /// Failing fraction where the scene draws.
    pub drawn_failing: f64,
    /// Colour error over everything the scene draws in any frame.
    pub union_error: f64,
    /// Failing fraction over everything the scene draws in any frame.
    pub union_failing: f64,
}

/// Which pass rule a frame is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The headline: failing on no more than the frame's codec floor plus
    /// [`DiffOptions::PASSING`] ([D69]).
    ///
    /// [D69]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md
    Floor,
    /// Failing on no more than [`DiffOptions::PASSING`], whatever the floor.
    Strict,
}

impl Window {
    /// How many frames pass under `rule`; none in a ledger written before
    /// frames were counted. A window written before floors counts as
    /// measured with none, its floor-rule count its strict one.
    pub fn passing(&self, rule: Rule) -> Option<usize> {
        match rule {
            Rule::Strict => self.frames_passing,
            Rule::Floor => self.frames_passing_floor.or(self.frames_passing),
        }
    }
}

/// Every sample's numbers, by id, as the ledger file holds them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    /// The samples.
    pub samples: BTreeMap<String, Measure>,
}

impl Ledger {
    /// Reads the ledger at `path`, or an empty one when there is none yet.
    ///
    /// # Errors
    /// An I/O diagnostic when the file exists but cannot be read, or an
    /// invalid one when it is not a ledger.
    pub fn read(path: &Path) -> Result<Ledger> {
        if !path.exists() {
            return Ok(Ledger::default());
        }
        let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        serde_json::from_str(&text)
            .map_err(|e| Diagnostic::new(Kind::Invalid, format!("{}: {e}", path.display())))
    }

    /// The ledger as its file holds it: pretty JSON, numbers rounded so a
    /// change below what the measure can tell does not show.
    pub fn to_json(&self) -> String {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        round(&mut value);
        let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// Rounds every number under `value` to six decimals.
fn round(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Number(n) if n.is_f64() => {
            let rounded = (n.as_f64().unwrap_or_default() * 1e6).round() / 1e6;
            *value = serde_json::json!(rounded);
        }
        serde_json::Value::Array(values) => values.iter_mut().for_each(round),
        serde_json::Value::Object(map) => map.values_mut().for_each(round),
        _ => {}
    }
}

/// Imports `sample`, writes its scene and error images under `work`, and
/// measures it, each frame over its codec floor when the sample gives one,
/// and over the sample's background in place of the project's when it
/// gives one.
///
/// A font the sample does not give is set in the closest face it has
/// ([`substitute_fonts`]), and every use counts as unsupported, so the
/// sample is measured without its gap being hidden.
///
/// With [`MeasureOptions::record`], the sample is recorded into its folder,
/// within the run's quota: the folder's record is removed before anything
/// else, the frames are written as they are drawn, then the measured scene
/// and its [`Replay`](crate::record::Replay), and the record
/// ([`SampleRecord`]) last, once the whole sample has measured, so a sample
/// that fails leaves none. The sample whose write would pass the quota
/// fails, and a run whose quota is spent measures nothing more: each sample
/// after it is refused, unmeasured, before its recording begins, while the
/// records of the samples before it are kept. With
/// [`MeasureOptions::reuse`] naming the sample, its sources are opened once
/// it is imported, for the scene and replay it draws ([`Reusing::open`]),
/// and their frames stand in for draws where the runner vouches for them
/// ([`Reusing::frame`]); when a record among them was made from another
/// entry ([`Sample::entry`]), nothing is reused, and the sample is drawn
/// whole.
///
/// # Errors
/// The import's, the session's or the diff's diagnostics, under the
/// sample's id; text that cannot be laid out (a glyph no face has) is an
/// error too, since a measure without it would flatter the sample, and so
/// are floors that do not give one for each reference frame and a
/// background that is not a colour; and so are a record that cannot be
/// opened for reuse or written, and a reused frame that cannot be read.
///
/// With [`MeasureOptions::report`], every frame is returned with what it
/// drew and where from ([`Measured::run`]); nothing else changes.
pub fn measure(sample: &Sample, work: &Path, options: &MeasureOptions) -> Result<Measured> {
    // The sample is a job: once it is measured, however it ends, the
    // block store keeps nothing.
    let _settles = crate::blocks::Settles;
    let under = under(&sample.id);
    if options.gpu && (options.record.is_some() || options.reuse.is_some()) {
        return Err(under(
            Diagnostic::new(
                Kind::Conflict,
                "frames drawn on the GPU are neither recorded nor reused (D94)",
            )
            .expected("`--gpu` without `--record` and `--reuse`"),
        ));
    }
    let listed = (options.reuse.as_ref()).and_then(|reuse| reuse.samples.get(&sample.id));
    // The recording begins first, so a sample that fails anywhere leaves no
    // record, not even the one of the run before it.
    let recording = match &options.record {
        Some(record) => {
            sample.check_id().map_err(under)?;
            // A run whose records reached their cap begins no recording, so
            // the sample keeps the record it had.
            record.quota.check().map_err(under)?;
            let dir = record.dir.join(&sample.id);
            // The work folder is written by every run, so a record there
            // would be written over.
            refuse_work_folder(&dir, &work.join(&sample.id)).map_err(under)?;
            let reused = listed.into_iter().flat_map(|listed| &listed.sources);
            begin_recording(&dir, reused.map(|source| source.dir.as_path())).map_err(under)?;
            Some((dir, record))
        }
        None => None,
    };
    // Only a run that records or reuses names its entry here: a report
    // names it after the measure, so it changes nothing the run does.
    let entry = (recording.is_some() || listed.is_some())
        .then(|| sample.entry())
        .transpose()
        .map_err(under)?;
    let dir = work.join(&sample.id);
    fs::create_dir_all(&dir).map_err(|e| under(Diagnostic::io("create", &dir, &e)))?;
    let (import, text) = import_sample(sample).map_err(under)?;
    let scene = dir.join("scene.json");
    fs::write(&scene, &text).map_err(|e| under(Diagnostic::io("write", &scene, &e)))?;
    // Drawn from the text written, not the file read back: another run on
    // the same work folder may write over it, and the record names this
    // text's hash.
    let mut session = Session::open_text(&scene, text.clone()).map_err(under)?;
    // A GPU of its own: what a sample's frames keep on the device goes with
    // it, so a run holds one sample's device memory, not the corpus'.
    let adapter = match options.gpu {
        true => Some(accelerate(&mut session).map_err(under)?),
        false => None,
    };
    let geometry = session.text_geometry(&import.texts).map_err(under)?;
    let frames = DiffOptions::frames_in(&sample.reference).map_err(under)?;
    let floors = match &sample.floor {
        Some(path) => Some(
            Floors::read(path)
                .and_then(|floors| floors.of(&frames))
                .map_err(under)?,
        ),
        None => None,
    };
    let base = compared(sample, frames);
    // The sources are opened for the scene and replay this run draws, which
    // drawn frames must have been drawn from; a record made from another
    // entry is of another sample, and the sample is drawn whole.
    let reusing = match listed {
        Some(listed) => {
            let replay = base.replay(&session).map_err(under)?;
            let drawn_from = DrawnFrom::of(&sample.id, &text, &replay).map_err(under)?;
            Some(Reusing::open(listed, &drawn_from).map_err(under)?)
                .filter(|reusing| reusing.records().all(|record| Some(record.entry) == entry))
                .map(Arc::new)
        }
        None => None,
    };
    let diff_options = DiffOptions {
        images: options.images.then(|| dir.join("errors")),
        record: (recording.as_ref()).map(|(dir, recording)| Target {
            dir: dir.clone(),
            quota: recording.quota.clone(),
        }),
        reuse: reusing,
        report: options.report,
        ..base
    };
    let recorded = session.diff_recorded(&diff_options).map_err(under)?;
    let diff = recorded.diff;
    let mut unsupported = BTreeMap::new();
    for finding in &import.mapping.unsupported {
        *unsupported.entry(finding.what.clone()).or_insert(0) += 1;
    }
    let worst = geometry.texts.iter().map(|t| t.off()).fold(0.0, f64::max);
    let measure = Measure {
        unsupported,
        texts: geometry.texts.len(),
        texts_within: geometry.texts.len() - geometry.failing().count(),
        text_worst: worst.is_finite().then_some(worst),
        all: window(&diff.frames, floors.as_deref(), sample.start),
        settled: sample.settled.map(|from| {
            let (frames, held): (Vec<FrameDiff>, Vec<Floor>) = diff
                .frames
                .iter()
                .enumerate()
                .filter(|(_, f)| f.time >= from)
                .map(|(i, f)| {
                    (
                        f.clone(),
                        floors.as_ref().map_or(Floor::NONE, |floors| floors[i]),
                    )
                })
                .unzip();
            window(&frames, floors.is_some().then_some(&held[..]), from)
        }),
        bg: sample.bg.clone(),
        gpu: session.tally().map(|tally| {
            let redrawn = usize::try_from(tally.redrawn).unwrap_or(usize::MAX);
            GpuDrawn {
                frames: diff.frames.len().saturating_sub(redrawn),
                redrawn,
            }
        }),
    };
    let device = adapter.zip(session.tally()).map(|(adapter, tally)| Device {
        adapter,
        peak_bytes: tally.peak_bytes,
        faults: tally.faults,
        first_fault: tally.first_fault,
    });
    if let (Some((dir, recording)), Some(frames), Some(entry)) = (recording, recorded.frames, entry)
    {
        // What draws its frames again from the folder alone, then the
        // record last, which names the recording whole.
        let quota = &recording.quota;
        let scene = write_scene(&dir, &text, quota).map_err(under)?;
        let replay = diff_options.replay(&session).map_err(under)?;
        let replay = replay.write(&dir, quota).map_err(under)?;
        let record = SampleRecord {
            schema: Schema::V1,
            sample: sample.id.clone(),
            platform: Platform::current(),
            build: recording.build.clone(),
            entry,
            scene,
            replay,
            frames,
        };
        write_sample(&dir, &record, quota).map_err(under)?;
    }
    // A report that cannot name the entry says so for the sample, whose
    // numbers stand as a plain run measures them.
    let run = recorded
        .runs
        .map(|frames| match entry.map_or_else(|| sample.entry(), Ok) {
            Ok(entry) => SampleRun::Measured { entry, frames },
            Err(error) => SampleRun::failed(&under(error)),
        });
    Ok(Measured {
        measure,
        run,
        device,
    })
}

/// Hands `session`'s frames to a GPU opened for it alone, and names its
/// adapter ([D183]).
///
/// # Errors
/// A missing diagnostic when no GPU opens, or this build has none.
///
/// [D183]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D183-fidelity-gpu-measures-the-frames-the-gpu-draws.md
fn accelerate(session: &mut Session) -> Result<String> {
    #[cfg(feature = "gpu")]
    {
        let opened = crate::gpu::open().map_err(|refusal| {
            Diagnostic::new(Kind::Missing, format!("no GPU to draw on: {refusal}"))
                .expected("a hardware GPU, or a run without `--gpu`")
        })?;
        session.set_accelerator(Some(opened.accelerator));
        Ok(opened.adapter.to_string())
    }
    #[cfg(not(feature = "gpu"))]
    {
        let _ = session;
        Err(
            Diagnostic::new(Kind::Missing, "this build has no GPU backend")
                .expected("a build with the engine's `gpu` feature"),
        )
    }
}

/// The samples whose content error, over all frames or settled, lies
/// more than `tolerance` from `before`'s, either way: what a GPU run is
/// held to against the CPU ledger of its commit ([`GPU_TOLERANCE`]).
pub fn beyond(before: &Ledger, after: &Ledger, tolerance: f64) -> Vec<Change> {
    compare(before, after)
        .into_iter()
        .filter(|c| c.metric.ends_with(" content_error"))
        .filter(|c| match (c.before, c.after) {
            (Some(b), Some(a)) => (a - b).abs() > tolerance,
            _ => false,
        })
        .collect()
}

/// What a diagnostic of the sample `id` says: its message under the
/// sample's id.
pub(crate) fn under(id: &str) -> impl Fn(Diagnostic) -> Diagnostic + Copy + '_ {
    move |d: Diagnostic| {
        let message = format!("sample `{id}`: {}", d.message);
        Diagnostic { message, ..d }
    }
}

/// `sample` imported as a fidelity run measures it, and the text of its
/// measured scene. A font the sample does not give is set in the closest
/// face it has ([`substitute_fonts`]); the stored layouts are measured; the
/// sample's background, if it gives one, replaces the project's.
///
/// # Errors
/// The import's and the session's diagnostics.
fn import_sample(sample: &Sample) -> Result<(Import, String)> {
    let fonts = sample
        .fonts
        .iter()
        .map(|font| absolute(font).display().to_string())
        .collect();
    let import_options = Options {
        comp: sample.comp.clone(),
        fonts,
        ..Options::default()
    };
    // Footage is named by absolute paths, as fonts are, so the scene finds
    // it from the work folder without a copy.
    let mut import = import_scene(&sample.project, &import_options, None)?;
    // The sample's fonts are absolute, so the scene finds them from anywhere.
    let unset: Session = write_document(&import.json).parse()?;
    let fonts = unset.fonts()?;
    substitute_fonts(&mut import, fonts)?;
    measure_layouts(&sample.project, &import_options, None, &mut import, fonts)?;
    // Only the measured scene changes: the background is how the reference
    // was rendered, not what the project holds.
    if let (Some(bg), Some(scene)) = (&sample.bg, import.json.as_object_mut()) {
        lay_over(scene, bg);
    }
    let text = write_document(&import.json);
    Ok((import, text))
}

/// Gives `scene` the background `bg`. A scene without one is drawn by itself
/// and then laid over `bg`, as a page shows it, so a layer that blends does
/// not blend with the page: its layers become a composition of its size.
fn lay_over(scene: &mut serde_json::Map<String, serde_json::Value>, bg: &str) {
    let clear = scene
        .get("bg")
        .and_then(nakkash_format::color)
        .is_some_and(|[.., alpha]| alpha <= 0.0);
    if clear {
        let comps = scene.get("comps").and_then(serde_json::Value::as_object);
        let mut id = String::from("drawing");
        while comps.is_some_and(|comps| comps.contains_key(&id)) {
            id.push_str("-1");
        }
        let mut drawing = serde_json::Map::new();
        for key in ["size", "dur"] {
            if let Some(value) = scene.get(key) {
                drawing.insert(key.into(), value.clone());
            }
        }
        let layer = serde_json::json!([{
            "id": id, "comp": id, "anchor": [0, 0], "position": [0, 0], "continuous": true,
        }]);
        if let Some(layers) = scene.insert("layers".into(), layer) {
            drawing.insert("layers".into(), layers);
        }
        // They name layers of the scene, which are the composition's now, and
        // change nothing that is drawn.
        scene.remove("roles");
        let comps = scene
            .entry("comps")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(comps) = comps.as_object_mut() {
            comps.insert(id, drawing.into());
        }
    }
    scene.insert("bg".into(), serde_json::json!(bg));
}

/// How a fidelity run compares `sample` with its reference `frames`:
/// neither writing error images, recording, reusing nor reporting.
fn compared(sample: &Sample, frames: Vec<PathBuf>) -> DiffOptions {
    DiffOptions {
        frames,
        fps: sample.fps,
        start: sample.start,
        tolerance: DiffOptions::TOLERANCE,
        images: None,
        ignore: sample.ignore.clone(),
        record: None,
        reuse: None,
        report: false,
    }
}

/// Prepares `sample` into its folder under `dir`, `dir/<id>`, as `build`:
/// what each of its frames will draw, by the identities a run computes
/// for it, and the scene and replay a recording of it writes, byte for
/// byte ([`FramePlan`]). It is imported and its lists are built as
/// [`measure`] imports and builds them, and nothing is drawn: no reference
/// frame is opened, only their names listed, and no frame of the scene is
/// drawn.
///
/// The folder's plan and failure are removed first, and the plan is
/// written last, whole. A sample that fails after that is written as
/// `failed.json` ([`SampleRun::Failed`]), with the diagnostic a measure of
/// it fails with when it fails in the import, the text layouts, the floors
/// or the frame times.
///
/// # Errors
/// An invalid diagnostic when the sample's id is not one folder name, or
/// its folder holds a record ([`begin_plan`]); the import's, the session's
/// or the lists' diagnostics, under the sample's id; an I/O diagnostic
/// when a file cannot be written.
pub fn prepare(sample: &Sample, dir: &Path, build: &Build) -> Result<FramePlan> {
    // As a measure, the sample is a job: the block store keeps nothing.
    let _settles = crate::blocks::Settles;
    let under = under(&sample.id);
    sample.check_id().map_err(under)?;
    let folder = dir.join(&sample.id);
    begin_plan(&folder).map_err(under)?;
    match plan_sample(sample, &folder, build).map_err(under) {
        Ok(plan) => {
            plan.write(&folder).map_err(under)?;
            Ok(plan)
        }
        Err(error) => {
            write_failed(&folder, &SampleRun::failed(&error)).map_err(under)?;
            Err(error)
        }
    }
}

/// The plan of `sample`, its scene and replay written into `folder`.
fn plan_sample(sample: &Sample, folder: &Path, build: &Build) -> Result<FramePlan> {
    let entry = sample.entry()?;
    let (import, text) = import_sample(sample)?;
    let session = Session::open_text(folder.join(SCENE), text.clone())?;
    // Held as a measure holds it, so a sample that fails there fails here.
    session.text_geometry(&import.texts)?;
    let frames = DiffOptions::frames_in(&sample.reference)?;
    if let Some(path) = &sample.floor {
        Floors::read(path)?.of(&frames)?;
    }
    let options = compared(sample, frames);
    let replay = options.replay(&session)?;
    options.check_times(&session, &replay)?;
    let identities = session.replayer(&replay)?.identities()?;
    let (scene, replay_hash) = write_prepared(folder, &text, &replay)?;
    let frames = (options.frames.iter().zip(&replay.times).zip(identities))
        .enumerate()
        .map(|(index, ((path, time), identities))| PlannedFrame {
            index,
            file: file_name(path),
            time: *time,
            identities,
        })
        .collect();
    Ok(FramePlan {
        schema: PlanSchema::V1,
        sample: sample.id.clone(),
        platform: Platform::current(),
        build: build.clone(),
        entry,
        scene,
        replay: replay_hash,
        frames,
    })
}

/// `path` from the filesystem root, so a scene written elsewhere finds it.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The mean errors of `frames`, from `from`, each frame held to its
/// codec floor in `floors`, if given.
fn window(frames: &[FrameDiff], floors: Option<&[Floor]>, from: f64) -> Window {
    let mean = |get: fn(&FrameDiff) -> f64| match frames.len() {
        0 => 0.0,
        n => frames.iter().map(get).sum::<f64>() / n as f64,
    };
    let floor = |i: usize| floors.map_or(Floor::NONE, |floors| floors[i]);
    let average = |values: Vec<f64>| match values.len() {
        0 => 0.0,
        n => values.iter().sum::<f64>() / n as f64,
    };
    Window {
        from,
        frames: frames.len(),
        content_error: Some(mean(|f| f.content.mean)),
        content_failing: Some(mean(|f| f.content.failing)),
        frames_passing: Some(frames.iter().filter(|f| f.content.passes()).count()),
        frames_passing_floor: Some(
            (frames.iter().enumerate())
                .filter(|(i, f)| f.content.passes_over(floor(*i)))
                .count(),
        ),
        floor: floors.map(|floors| average(floors.iter().map(|f| f.failing).collect())),
        error_floor: floors
            .and_then(|floors| floors.iter().map(|f| f.error).collect::<Option<Vec<f64>>>())
            .map(average),
        frames_empty: Some(frames.iter().filter(|f| f.content.pixels == 0).count()),
        drawn_error: mean(|f| f.drawn.mean),
        drawn_failing: mean(|f| f.drawn.failing),
        union_error: mean(|f| f.union.mean),
        union_failing: mean(|f| f.union.failing),
    }
}

/// Where one sample stands against the fidelity limit under a [`Rule`]:
/// every compared frame within [`DiffOptions::TOLERANCE`] on all but
/// [`DiffOptions::PASSING`] of its content (plus the frame's codec floor
/// under [`Rule::Floor`]), and at least one frame with content to show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Every compared frame passes.
    Passes,
    /// Every frame from when it has settled passes, and one of them has
    /// content, but not every frame of its entrance passes.
    Settles,
    /// It fails, and the import named what it could not support: the gaps,
    /// by what.
    Blocked(Vec<String>),
    /// It fails with nothing named unsupported: something is drawn wrong or
    /// lost without a word, which is the first thing to look at.
    Unexplained,
    /// Its manifest says it cannot pass, and why.
    Excluded(String),
    /// Its numbers were written before frames were counted.
    Unscored,
}

impl Measure {
    /// The sample's verdict under `rule`; `excluded` is its manifest's
    /// reason, if any.
    pub fn verdict(&self, excluded: Option<&str>, rule: Rule) -> Verdict {
        if let Some(reason) = excluded {
            return Verdict::Excluded(reason.to_owned());
        }
        // A window passes when all its frames do and one has content: no
        // frame, or only empty ones, shows nothing either way.
        let passes = |w: &Window| {
            let (passing, empty) = (w.passing(rule)?, w.frames_empty?);
            Some(passing == w.frames && empty < w.frames)
        };
        match (passes(&self.all), self.settled.as_ref().and_then(passes)) {
            (None, _) => Verdict::Unscored,
            (Some(true), _) => Verdict::Passes,
            (Some(false), Some(true)) => Verdict::Settles,
            (Some(false), _) if self.unsupported.is_empty() => Verdict::Unexplained,
            (Some(false), _) => Verdict::Blocked(self.unsupported.keys().cloned().collect()),
        }
    }
}

/// Every measured sample's verdict, in the manifest's order: the score
/// the fidelity work is steered by, one sample at a time rather than one
/// feature at a time, since a sample passes only once all its gaps close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scoreboard {
    /// The rule the verdicts hold frames to.
    pub rule: Rule,
    /// Each sample's id and verdict.
    pub samples: Vec<(String, Verdict)>,
    /// How many frames of the scored samples pass under the rule, over all
    /// their frames.
    pub frames_passing: usize,
    /// How many frames the scored samples compare, over all their frames.
    pub frames: usize,
}

impl Scoreboard {
    /// The verdicts under `rule` of `samples` that `ledger` has numbers for.
    pub fn new<'a>(
        samples: impl IntoIterator<Item = &'a Sample>,
        ledger: &Ledger,
        rule: Rule,
    ) -> Scoreboard {
        let mut board = Scoreboard {
            rule,
            samples: Vec::new(),
            frames_passing: 0,
            frames: 0,
        };
        for sample in samples {
            let Some(measure) = ledger.samples.get(&sample.id) else {
                continue;
            };
            let verdict = measure.verdict(sample.excluded.as_deref(), rule);
            if !matches!(verdict, Verdict::Excluded(_) | Verdict::Unscored) {
                board.frames_passing += measure.all.passing(rule).unwrap_or_default();
                board.frames += measure.all.frames;
            }
            board.samples.push((sample.id.clone(), verdict));
        }
        board
    }

    /// The ids whose verdict `matches`.
    pub fn ids(&self, matches: impl Fn(&Verdict) -> bool) -> Vec<&str> {
        self.samples
            .iter()
            .filter(|(_, verdict)| matches(verdict))
            .map(|(id, _)| id.as_str())
            .collect()
    }

    /// How many samples count: all but the excluded and the unscored.
    pub fn scored(&self) -> usize {
        self.ids(|v| !matches!(v, Verdict::Excluded(_) | Verdict::Unscored))
            .len()
    }

    /// The failing samples one gap away from the limit, by that gap, the
    /// gap that blocks the most first: what closing one feature would
    /// bring nearest to passing.
    pub fn single_gaps(&self) -> Vec<(&str, Vec<&str>)> {
        let mut by_gap: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, verdict) in &self.samples {
            if let Verdict::Blocked(gaps) = verdict
                && let [gap] = gaps.as_slice()
            {
                by_gap.entry(gap.as_str()).or_default().push(id.as_str());
            }
        }
        let mut gaps: Vec<_> = by_gap.into_iter().collect();
        gaps.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
        gaps
    }
}

/// How far a number may move before it counts as a change: below what the
/// measure can tell apart on compressed references.
pub const NOISE: f64 = 1e-4;

/// One number that moved between two ledgers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    /// The sample's id.
    pub sample: String,
    /// What moved, such as `settled drawn_failing`.
    pub metric: String,
    /// Before, or none when the sample or the metric is new.
    pub before: Option<f64>,
    /// After, or none when the sample or the metric is gone.
    pub after: Option<f64>,
    /// Whether it moved the right way; none when it appeared or vanished.
    pub better: Option<bool>,
}

/// Every number that moved from `before` to `after`, sample by sample.
pub fn compare(before: &Ledger, after: &Ledger) -> Vec<Change> {
    let ids: std::collections::BTreeSet<&String> =
        before.samples.keys().chain(after.samples.keys()).collect();
    let mut changes = Vec::new();
    for id in ids {
        let old = before.samples.get(id).map(metrics).unwrap_or_default();
        let new = after.samples.get(id).map(metrics).unwrap_or_default();
        let names: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for name in names {
            let (b, a) = (old.get(name).copied(), new.get(name).copied());
            let better = match (b, a) {
                // Equal covers a line wholly off in both, infinitely far.
                (Some(b), Some(a)) if a == b || (a - b).abs() <= NOISE => continue,
                (Some(b), Some(a)) => Some(if higher_is_better(name) { a > b } else { a < b }),
                _ => None,
            };
            changes.push(Change {
                sample: id.clone(),
                metric: name.clone(),
                before: b,
                after: a,
                better,
            });
        }
    }
    changes
}

/// Whether more of `metric` is better.
fn higher_is_better(metric: &str) -> bool {
    metric == "texts_within" || metric.contains("frames_passing")
}

/// A measure's numbers by name; a text line that is wholly off counts as
/// infinitely far. A window's floor is not among them, being what the
/// reference allows, but its count of frames passing over it is, and a
/// window written before floors counts its strict passes there.
fn metrics(measure: &Measure) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for (what, count) in &measure.unsupported {
        out.insert(format!("unsupported: {what}"), *count as f64);
    }
    out.insert("texts_within".into(), measure.texts_within as f64);
    out.insert(
        "text_worst".into(),
        measure.text_worst.unwrap_or(f64::INFINITY),
    );
    let windows = [
        ("all", Some(&measure.all)),
        ("settled", measure.settled.as_ref()),
    ];
    for (name, window) in windows {
        let Some(w) = window else { continue };
        let content = [
            ("content_error", w.content_error),
            ("content_failing", w.content_failing),
        ];
        for (metric, value) in content {
            if let Some(value) = value {
                out.insert(format!("{name} {metric}"), value);
            }
        }
        if let Some(passing) = w.frames_passing {
            out.insert(format!("{name} frames_passing"), passing as f64);
        }
        if let Some(passing) = w.passing(Rule::Floor) {
            out.insert(format!("{name} frames_passing_floor"), passing as f64);
        }
        if let Some(empty) = w.frames_empty {
            out.insert(format!("{name} frames_empty"), empty as f64);
        }
        out.insert(format!("{name} drawn_error"), w.drawn_error);
        out.insert(format!("{name} drawn_failing"), w.drawn_failing);
        out.insert(format!("{name} union_error"), w.union_error);
        out.insert(format!("{name} union_failing"), w.union_failing);
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/fidelity.rs"]
pub(crate) mod tests;
