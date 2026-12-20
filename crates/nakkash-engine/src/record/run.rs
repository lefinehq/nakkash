//! A fidelity run's report (`fidelity --report FILE`,
//! `nakkash.FidelityRun.1`): for every sample, each compared frame with the
//! identities of the lists it drew, the content hashes of its pixels and
//! masks and its unrounded errors, as a record names them
//! ([`FrameRecord`]), and whether it was drawn or read from a record; or
//! the failure that stopped the sample.
//!
//! It is extra output only: the run computes its identities and hashes
//! with the functions a recording uses
//! ([`frame_identity`](nakkash_raster::frame_identity), [`pixels_hash`](super::pixels_hash),
//! [`mask_hash`](super::mask_hash)), after the draws, and writes nothing
//! else, so its ledger is the one a run without it writes, byte for byte.
//! What an evaluator compares, frame by frame and bit for bit, is this
//! report, never the rounded ledger.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};

use super::files::{sync_dir, write_taken};
use super::sample::check_frames;
use super::{Build, FrameRecord, Hex128, Platform};
use crate::fidelity::under;

/// The form of a run's report, written first so that a reader of another
/// form refuses it rather than misreading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RunSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.FidelityRun.1")]
    V1,
}

/// What a fidelity run measured, frame by frame (`nakkash.FidelityRun.1`).
/// Not comparable by `==`, as its [`Platform`] is not.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FidelityRun {
    /// The report's form.
    pub schema: RunSchema,
    /// The machine the run drew on.
    pub platform: Platform,
    /// The build that drew it.
    pub build: Build,
    /// How many threads drew.
    pub threads: usize,
    /// Each sample the run measured or failed, by id.
    pub samples: BTreeMap<String, SampleRun>,
}

/// One sample of a run: measured, with its frames, or failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SampleRun {
    /// The sample was measured.
    Measured {
        /// The content hash of the sample's manifest entry
        /// ([`Sample::entry`](crate::Sample::entry)).
        entry: Hex128,
        /// Every compared frame, in order.
        frames: Vec<FrameRun>,
    },
    /// The sample could not be measured, and the run exits 1.
    Failed {
        /// The kind of its diagnostic.
        kind: Kind,
        /// Its diagnostic, as the run prints it.
        message: String,
    },
}

impl SampleRun {
    /// A sample that failed with `error`.
    pub fn failed(error: &Diagnostic) -> SampleRun {
        SampleRun::Failed {
            kind: error.kind,
            message: error.to_string(),
        }
    }
}

/// One compared frame of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRun {
    /// What the frame drew and how it compared, as a recording names it;
    /// its draw times are the record's when it was read from one.
    pub frame: FrameRecord,
    /// Whether it was drawn, or read from a record.
    pub source: Source,
}

/// Where a reported frame's pixels and masks came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Source {
    /// Drawn by this run.
    Drawn,
    /// Read in place of its draws from the source in `dir`: a record, or
    /// frames drawn since ([`FrameDraws`](super::FrameDraws)).
    Reused {
        /// The source's folder.
        dir: PathBuf,
    },
}

/// The accepted form of a run's report.
const EXPECTED: &str = r#"a run's report: {"schema":"nakkash.FidelityRun.1","platform":{…},"build":{…},"threads":10,"samples":{"m001":{"Measured":{"entry":"<32 hex>","frames":[{"frame":{…},"source":"Drawn"}]}}}}"#;

impl FidelityRun {
    /// Writes this report as the file at `path`, whole: to `path` with
    /// `.tmp` added, flushed to disk, then renamed, and its folder flushed
    /// after it.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be written or renamed.
    pub fn write(&self, path: &Path) -> Result<()> {
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Diagnostic::invalid_file(path, format!("cannot write the report: {e}")))?;
        bytes.push(b'\n');
        write_taken(path, &bytes)?;
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        sync_dir(folder.unwrap_or(Path::new(".")))
    }

    /// Readies `path` for a report written at the end of a run, before
    /// the run measures anything: makes the folder it goes into, and
    /// refuses a path that is a folder, so a path no report can be written
    /// at fails first, not after the run.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder cannot be made; an invalid one,
    /// with the path, when it is a folder.
    pub fn ready(path: &Path) -> Result<()> {
        if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
        }
        match path.is_dir() {
            true => Err(Diagnostic::invalid_file(path, "it is a folder")
                .expected("a file for the report, such as `run.json`")),
            false => Ok(()),
        }
    }

    /// Reads the report at `path`.
    ///
    /// # Errors
    /// An I/O diagnostic when the file cannot be read, or an invalid one,
    /// with its path, when it is not a report of this form: another schema,
    /// a key it does not know or lacks, a value of another form, or a
    /// sample whose frames are out of order or disagree with their errors.
    pub fn read(path: &Path) -> Result<FidelityRun> {
        let bytes = fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        let run: FidelityRun = serde_json::from_slice(&bytes)
            .map_err(|e| Diagnostic::invalid_file(path, e.to_string()).expected(EXPECTED))?;
        for (id, sample) in &run.samples {
            if let SampleRun::Measured { frames, .. } = sample {
                check_frames(path, frames.iter().map(|run| &run.frame), EXPECTED)
                    .map_err(under(id))?;
            }
        }
        Ok(run)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/record/run.rs"]
pub(crate) mod tests;
