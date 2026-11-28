//! What a sample's record keeps so that its frames can be drawn again from
//! its folder alone (`nakkash frames`): `scene.json`, the measured scene as
//! the run drew it, and `sample.json`, a [`Replay`]: each frame's time, the
//! ignored layers and the canvas. Both are written whole within the run's
//! quota before the record, which names each by the content hash of its
//! bytes, and removed with it when another recording begins. They are read
//! only against that record ([`open_replay`]): a file another run wrote
//! over them, or one beside no record, is refused, never drawn. A prepared
//! sample's folder (`fidelity --prepare`) holds them beside its plan
//! ([`FramePlan`]) in place of a record, and is read against the plan.

use std::fs;
use std::path::Path;

use nakkash_format::{Address, Diagnostic, Kind, Result};
use nakkash_hash::content_hash;
use serde::{Deserialize, Serialize};

use super::files::{write_taken, write_whole};
use super::plan::PLAN;
use super::sample::RECORD;
use super::{FramePlan, Hex128, Quota, SampleRecord, read_sample};

/// The tag of the hash of a `scene.json`'s bytes.
const SCENE_TAG: &str = "nakkash.record.scene";

/// The tag of the hash of a `sample.json`'s bytes.
const REPLAY_TAG: &str = "nakkash.record.replay";

/// The accepted form of a scene or replay file read against its record.
const RECORDED: &str =
    "the file the sample was recorded with, as its record names it; record the sample again";

/// The accepted form of a scene or replay file read against its plan.
const PLANNED: &str =
    "the file the sample was prepared with, as its plan names it; prepare the sample again";

/// The name of a sample's replay file in its record's folder.
pub const REPLAY: &str = "sample.json";

/// The name of the copy of a sample's measured scene in its record's
/// folder.
pub const SCENE: &str = "scene.json";

/// The accepted form of a replay file.
const EXPECTED: &str =
    r#"a replay written by a recording: {"times":[0.0],"ignore":[],"width":1920,"height":1080}"#;

/// How a sample's frames are drawn, besides its scene: what draws them
/// again as its fidelity run drew them
/// ([`Session::replayer`](crate::Session::replayer)).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replay {
    /// The scene time of each compared frame, in seconds, in order; a
    /// frame's index is its place here.
    pub times: Vec<f64>,
    /// The layers left out of the drawing and the measure, by address.
    pub ignore: Vec<Address>,
    /// The canvas's width, in pixels.
    pub width: u32,
    /// The canvas's height, in pixels.
    pub height: u32,
}

impl Replay {
    /// The scene time of frame `index`.
    ///
    /// # Errors
    /// An out-of-range diagnostic for an index past the sample's frames.
    pub fn time(&self, index: usize) -> Result<f64> {
        self.times.get(index).copied().ok_or_else(|| {
            let count = self.times.len();
            let expected = match count {
                0 => "a sample with frames".to_owned(),
                n => format!("a frame index from 0 to {}", n - 1),
            };
            Diagnostic::new(
                Kind::OutOfRange,
                format!("frame {index} is past the sample's {count} frames"),
            )
            .expected(expected)
        })
    }

    /// Reads the replay in `dir`.
    ///
    /// # Errors
    /// An I/O diagnostic when `sample.json` cannot be read, or an invalid
    /// one, with its path, when it is not a replay: a key it does not know
    /// or lacks, or a value of another form.
    pub fn read(dir: &Path) -> Result<Replay> {
        let path = dir.join(REPLAY);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        Replay::parse(&path, &bytes)
    }

    /// The replay in `bytes`, read from the file at `path`.
    fn parse(path: &Path, bytes: &[u8]) -> Result<Replay> {
        serde_json::from_slice(bytes)
            .map_err(|e| Diagnostic::invalid_file(path, e.to_string()).expected(EXPECTED))
    }

    /// Writes this replay as `sample.json` in `dir`, whole, within `quota`;
    /// the content hash of its bytes, which the record names it by.
    ///
    /// # Errors
    /// An I/O diagnostic when `quota` has no room for it or the file
    /// cannot be written.
    pub fn write(&self, dir: &Path, quota: &Quota) -> Result<Hex128> {
        let path = dir.join(REPLAY);
        let bytes = self.bytes(&path)?;
        write_whole(&path, &bytes, quota)?;
        Ok(Hex128(content_hash(REPLAY_TAG, &bytes)))
    }

    /// The bytes of this replay as `sample.json` at `path` holds them.
    fn bytes(&self, path: &Path) -> Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Diagnostic::invalid_file(path, format!("cannot write the replay: {e}")))?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}

/// Writes `scene` as `scene.json` and `replay` as `sample.json` in `dir`,
/// each whole, outside any quota: what a prepared sample draws its frames
/// from, as a recording of it writes them, byte for byte. The content
/// hashes of their bytes, scene first, which its plan names them by.
///
/// # Errors
/// An I/O diagnostic when a file cannot be written.
pub fn write_prepared(dir: &Path, scene: &str, replay: &Replay) -> Result<(Hex128, Hex128)> {
    write_taken(&dir.join(SCENE), scene.as_bytes())?;
    let path = dir.join(REPLAY);
    let bytes = replay.bytes(&path)?;
    write_taken(&path, &bytes)?;
    Ok((scene_hash(scene), Hex128(content_hash(REPLAY_TAG, &bytes))))
}

/// The content hash of the bytes of `scene.json` holding the scene `text`,
/// as a record or a plan names it.
pub(super) fn scene_hash(text: &str) -> Hex128 {
    Hex128(content_hash(SCENE_TAG, text.as_bytes()))
}

/// The content hash of the bytes of `sample.json` holding `replay`, as a
/// record or a plan names it.
///
/// # Errors
/// An invalid diagnostic when the replay cannot be written as JSON.
pub(super) fn replay_hash(replay: &Replay) -> Result<Hex128> {
    let bytes = replay.bytes(Path::new(REPLAY))?;
    Ok(Hex128(content_hash(REPLAY_TAG, &bytes)))
}

/// Writes `scene`, the text of a sample's measured scene, as `scene.json`
/// in `dir`, whole, within `quota`; the content hash of its bytes, which the
/// record names it by.
///
/// # Errors
/// An I/O diagnostic when `quota` has no room for it or the file cannot be
/// written.
pub fn write_scene(dir: &Path, scene: &str, quota: &Quota) -> Result<Hex128> {
    write_whole(&dir.join(SCENE), scene.as_bytes(), quota)?;
    Ok(scene_hash(scene))
}

/// What names a sample's scene and replay in its folder: a record, or the
/// plan of a prepared sample.
#[derive(Debug, Clone, Serialize)]
pub enum ReplaySource {
    /// A recorded sample's record (`record.json`).
    Record(SampleRecord),
    /// A prepared sample's plan (`plan.json`).
    Plan(FramePlan),
}

impl ReplaySource {
    /// The id of the sample it names.
    pub fn sample(&self) -> &str {
        match self {
            ReplaySource::Record(record) => &record.sample,
            ReplaySource::Plan(plan) => &plan.sample,
        }
    }

    /// The content hashes of the bytes of the scene and the replay it
    /// names, scene first.
    pub fn hashes(&self) -> (Hex128, Hex128) {
        let (scene, replay, _, _) = self.names();
        (scene, replay)
    }

    /// The content hashes of the scene's and the replay's bytes it names,
    /// what it is called in a refusal, and the file a refusal expects.
    fn names(&self) -> (Hex128, Hex128, &'static str, &'static str) {
        match self {
            ReplaySource::Record(record) => (record.scene, record.replay, "record", RECORDED),
            ReplaySource::Plan(plan) => (plan.scene, plan.replay, "plan", PLANNED),
        }
    }
}

/// A recorded or prepared sample opened to draw its frames again: its
/// record or plan, its replay and the text of its scene, each file checked
/// against the record or plan.
#[derive(Debug, Clone)]
pub struct Replayed {
    /// The sample's record or plan.
    pub source: ReplaySource,
    /// How its frames are drawn.
    pub replay: Replay,
    /// The text of its measured scene, as `scene.json` holds it.
    pub scene: String,
}

/// Opens the sample recorded or prepared in `dir` to draw its frames
/// again: its record or its plan first, whichever the folder holds, then
/// `sample.json` and `scene.json`, each read once and refused unless its
/// bytes hash to what the record or plan names.
///
/// # Errors
/// An invalid diagnostic, with the folder, when it holds both a record and
/// a plan; as [`read_sample`] for a folder with neither, or as
/// [`FramePlan::read`] for one with a plan; an I/O diagnostic when a file
/// cannot be read; an invalid one, with its path, when a file is not the
/// one the record or plan names, or `sample.json` is not a replay, or
/// `scene.json` is not text.
pub fn open_replay(dir: &Path) -> Result<Replayed> {
    let source = match (dir.join(RECORD).exists(), dir.join(PLAN).exists()) {
        (true, true) => {
            return Err(Diagnostic::invalid_file(
                dir,
                format!("the folder holds both a {RECORD} and a {PLAN}"),
            )
            .expected("a sample's folder, recorded or prepared, never both"));
        }
        (false, true) => ReplaySource::Plan(FramePlan::read(dir)?),
        _ => ReplaySource::Record(read_sample(dir)?),
    };
    let (scene, replay, by, expected) = source.names();
    let replay_path = dir.join(REPLAY);
    let bytes = recorded(&replay_path, REPLAY_TAG, replay, (by, expected))?;
    let replay = Replay::parse(&replay_path, &bytes)?;
    let scene_path = dir.join(SCENE);
    let scene = String::from_utf8(recorded(&scene_path, SCENE_TAG, scene, (by, expected))?)
        .map_err(|e| Diagnostic::invalid_file(&scene_path, e.to_string()).expected(expected))?;
    Ok(Replayed {
        source,
        replay,
        scene,
    })
}

/// The bytes of the file at `path`, whose content hash, tagged `tag`, its
/// record or plan names as `named`; `by` is what names it and the file a
/// refusal expects.
fn recorded(
    path: &Path,
    tag: &str,
    named: Hex128,
    (by, expected): (&str, &'static str),
) -> Result<Vec<u8>> {
    let bytes = fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
    let found = Hex128(content_hash(tag, &bytes));
    match found == named {
        true => Ok(bytes),
        false => Err(Diagnostic::invalid_file(
            path,
            format!("the file hashes to {found}, not to the {named} its {by} names"),
        )
        .expected(expected)),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/record/replay.rs"]
pub(crate) mod tests;
