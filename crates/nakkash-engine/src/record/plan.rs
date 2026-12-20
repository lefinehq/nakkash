//! A prepared sample (`fidelity --prepare DIR`, `nakkash.FramePlan.1`):
//! what each of its frames will draw, named by the identities of its lists,
//! with the scene and replay that draw them, and nothing drawn.
//!
//! A sample's folder, `DIR/<id>`, holds `scene.json` and `sample.json`, as
//! a recording of the sample writes them, byte for byte, and `plan.json`,
//! a [`FramePlan`] naming both by the content hashes of their bytes,
//! written last, whole, by a rename. A sample that cannot be prepared
//! holds `failed.json` instead, its [`SampleRun::Failed`]. Preparing
//! begins by removing all four ([`begin_plan`]), so a folder holds a plan
//! only beside the files it names, and never in a record's folder, as a
//! recording never begins in a prepared sample's ([`refuse_prepared`]): a
//! folder is a record's or a plan's ([`open_replay`](super::open_replay)).

use std::fs;
use std::io;
use std::path::Path;

use nakkash_format::{Diagnostic, Result};
use serde::{Deserialize, Serialize};

use super::draws::refuse_draws;
use super::files::{sync_dir, temporary, write_taken};
use super::replay::{REPLAY, SCENE};
use super::sample::RECORD;
use super::{Build, Hex128, Identities, Platform, SampleRun};

/// The name of a prepared sample's plan in its folder.
pub const PLAN: &str = "plan.json";

/// The name of the failure of a sample that could not be prepared, in its
/// folder.
pub const FAILED: &str = "failed.json";

/// The form of a plan, written first so that a reader of another form
/// refuses it rather than misreading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlanSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.FramePlan.1")]
    V1,
}

/// What each frame of a prepared sample will draw. Not comparable by `==`,
/// as its [`Platform`] is not.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FramePlan {
    /// The plan's form.
    pub schema: PlanSchema,
    /// The sample's id in the manifest.
    pub sample: String,
    /// The machine it was prepared on.
    pub platform: Platform,
    /// The build that prepared it.
    pub build: Build,
    /// The content hash of the sample's manifest entry
    /// ([`Sample::entry`](crate::Sample::entry)).
    pub entry: Hex128,
    /// The content hash of the bytes of the sample's `scene.json`, as a
    /// record names it.
    pub scene: Hex128,
    /// The content hash of the bytes of the sample's `sample.json`, as a
    /// record names it.
    pub replay: Hex128,
    /// Every compared frame, in order.
    pub frames: Vec<PlannedFrame>,
}

/// What one frame of a prepared sample will draw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedFrame {
    /// The frame's place among the sample's compared frames, from 0.
    pub index: usize,
    /// The reference frame's file name.
    pub file: String,
    /// The scene time it is drawn at, in seconds.
    pub time: f64,
    /// The identities of the lists it draws.
    pub identities: Identities,
}

/// The accepted form of a plan.
const EXPECTED: &str = r#"a plan written by `fidelity --prepare`: {"schema":"nakkash.FramePlan.1","sample":"m001",…,"frames":[{"index":0,"file":"f0001.png","time":0.0,"identities":{…}}]}"#;

/// The accepted form of a failure.
const FAILED_FORM: &str =
    r#"a failure written by `fidelity --prepare`: {"Failed":{"kind":"Invalid","message":"…"}}"#;

impl FramePlan {
    /// Writes this plan as `plan.json` in `dir`, whole: to `plan.json.tmp`,
    /// flushed to disk, then renamed, and the folder flushed after it.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be written.
    pub fn write(&self, dir: &Path) -> Result<()> {
        write_json(dir, PLAN, self, "plan")
    }

    /// Reads the plan in `dir`.
    ///
    /// # Errors
    /// An I/O diagnostic when `plan.json` cannot be read, or an invalid
    /// one, with its path, when it is not a plan of this form: another
    /// schema, a key it does not know or lacks, a value of another form,
    /// or frames out of order.
    pub fn read(dir: &Path) -> Result<FramePlan> {
        let path = dir.join(PLAN);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        let plan: FramePlan = serde_json::from_slice(&bytes)
            .map_err(|e| Diagnostic::invalid_file(&path, e.to_string()).expected(EXPECTED))?;
        let misplaced = plan.frames.iter().enumerate().find(|(i, f)| f.index != *i);
        match misplaced {
            Some((i, frame)) => Err(Diagnostic::invalid_file(
                &path,
                format!("frame {i} has the index {}", frame.index),
            )
            .expected(EXPECTED)),
            None => Ok(plan),
        }
    }
}

/// Writes `failed`, a sample's failure, as `failed.json` in `dir`, whole.
///
/// # Errors
/// An I/O diagnostic when the file cannot be written.
pub fn write_failed(dir: &Path, failed: &SampleRun) -> Result<()> {
    write_json(dir, FAILED, failed, "failure")
}

/// Reads the failure in `dir`.
///
/// # Errors
/// An I/O diagnostic when `failed.json` cannot be read, or an invalid one,
/// with its path, when it is not a sample's failure.
pub fn read_failed(dir: &Path) -> Result<SampleRun> {
    let path = dir.join(FAILED);
    let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
    let run: SampleRun = serde_json::from_slice(&bytes)
        .map_err(|e| Diagnostic::invalid_file(&path, e.to_string()).expected(FAILED_FORM))?;
    match run {
        SampleRun::Failed { .. } => Ok(run),
        SampleRun::Measured { .. } => Err(Diagnostic::invalid_file(
            &path,
            "it holds a measured sample, not a failure",
        )
        .expected(FAILED_FORM)),
    }
}

/// Writes `value` as the JSON file `name` in `dir`, whole, and flushes the
/// folder.
fn write_json<T: Serialize>(dir: &Path, name: &str, value: &T, what: &str) -> Result<()> {
    let path = dir.join(name);
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| Diagnostic::invalid_file(&path, format!("cannot write the {what}: {e}")))?;
    bytes.push(b'\n');
    write_taken(&path, &bytes)?;
    sync_dir(dir)
}

/// Begins preparing a sample into `dir`, which it makes if needed: removes
/// the plan and the failure first, then the scene and replay of the plan
/// before, and their files written part way. Other files are left as they
/// are.
///
/// # Errors
/// An invalid diagnostic, with the folder, when `dir` holds a record: its scene and replay
/// are the record's, and preparing would write over them; or drawn frames
/// ([`FrameDraws`](super::FrameDraws)), which a plan would sit beside. An I/O one when
/// the folder cannot be made or a file in it cannot be removed.
pub fn begin_plan(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))?;
    if dir.join(RECORD).exists() {
        return Err(Diagnostic::invalid_file(
            dir,
            format!("the folder holds a {RECORD}, which preparing would write over"),
        )
        .expected("a folder for prepared samples apart from the records"));
    }
    refuse_draws(dir)?;
    for name in [PLAN, FAILED, SCENE, REPLAY] {
        for path in [dir.join(name), temporary(&dir.join(name))] {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    return Err(Diagnostic::io("remove", &path, &e));
                }
                _ => {}
            }
        }
    }
    sync_dir(dir)
}

/// Refuses `dir` when it is a prepared sample's folder, holding a plan or
/// a failure: a recording would write over the scene and replay its plan
/// names, and leave the plan beside a record, which no reader opens
/// ([`open_replay`](super::open_replay)). The mirror of [`begin_plan`],
/// which refuses a record's folder.
///
/// # Errors
/// An invalid diagnostic, with the folder, naming the file it holds.
pub fn refuse_prepared(dir: &Path) -> Result<()> {
    match [PLAN, FAILED]
        .into_iter()
        .find(|name| dir.join(name).exists())
    {
        Some(name) => Err(Diagnostic::invalid_file(
            dir,
            format!(
                "the folder holds a prepared sample's {name}, which recording would write over"
            ),
        )
        .expected("a folder for records apart from the prepared samples")),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/record/plan.rs"]
pub(crate) mod tests;
