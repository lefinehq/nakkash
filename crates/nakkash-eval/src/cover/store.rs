//! What `cover` writes in `R/coverage/`:
//!
//! - `coverage.json` (`nakkash.Coverage.1`, [`Coverage`]), written last:
//!   the base build and platform, the run conditions, the instrumented
//!   binary's function table, and each sample's file with its content
//!   hash;
//! - `<id>.lz4` per sample: serde JSON compressed with LZ4, every frame's
//!   functions under each condition, before and while drawing
//!   ([`FrameCoverage`]); read only against the hash `coverage.json`
//!   names;
//! - `jobs/<id>/<index>-<condition>.json.lz4` while it runs: one frame
//!   job's result ([`JobResult`]), what a resumed run does not draw again.
//!   They are removed once `coverage.json` is written.
//!
//! Every file is written whole: to a `.tmp` beside it, flushed, then
//! renamed.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{Build, Cost, DrawnFrame, Hex128, Platform};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::profile::table::{Executed, FunctionTable};
use crate::rules::Condition;

/// The file naming a coverage record.
pub const COVERAGE: &str = "coverage.json";

/// The tag of the content hash of a sample's coverage file.
const PIN: &str = "nakkash.eval.coverage";

/// The form of a coverage record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoverageSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.Coverage.1")]
    V1,
}

/// What a coverage's binary kept of what each frame ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageSource {
    /// Coverage counters (`-C instrument-coverage`, D98): source functions,
    /// counted wherever their code ran, inlined or not.
    #[default]
    Counters,
    /// Flags (D109): the atoms of a flag build that a frame ran, compared
    /// with the candidate's flag build by the compiled code alone.
    Flags,
}

impl CoverageSource {
    /// Whether this is [`CoverageSource::Counters`], the default.
    pub fn is_counters(&self) -> bool {
        *self == CoverageSource::Counters
    }
}

/// Which functions each frame of a base record runs, under every run
/// condition (`nakkash.Coverage.1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    /// The record's form.
    pub schema: CoverageSchema,
    /// The build the base record was made with; the instrumented binary
    /// was built from the same tree.
    pub base: Build,
    /// The platform the base record was drawn on.
    pub platform: Platform,
    /// The run conditions, in the order each frame's list holds them.
    pub conditions: Vec<Condition>,
    /// The thread count of the production conditions.
    pub production_threads: usize,
    /// Whether each frame's functions were split at its lists (`frames
    /// --phases`); without it, `prepare` is empty and `draw` holds the
    /// whole process.
    pub phases: bool,
    /// The instrumented binary's functions of the base tree; in a flag
    /// coverage, the flag build's atoms that hold flags.
    pub table: FunctionTable,
    /// What the binary kept of what ran: counters (D98), or flags (D109).
    #[serde(default, skip_serializing_if = "CoverageSource::is_counters")]
    pub source: CoverageSource,
    /// Each sample's coverage file, by id.
    pub samples: BTreeMap<String, CoverageFile>,
}

/// A sample's coverage file, named by its content hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageFile {
    /// Its name in the coverage folder.
    pub file: String,
    /// The content hash of its bytes.
    pub hash: Hex128,
}

/// One frame's functions under each run condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameCoverage {
    /// The frame's index among the sample's compared frames.
    pub index: usize,
    /// Its functions under each condition, in [`Coverage::conditions`]'
    /// order.
    pub conditions: Vec<Phases>,
}

impl FrameCoverage {
    /// Every function the frame ran, under any condition, in either phase:
    /// what a change must not reach for the frame to be reused.
    pub fn executed(&self) -> Executed {
        (self.conditions.iter())
            .flat_map(|phases| [&phases.prepare, &phases.draw])
            .fold(Executed::default(), |all, one| all.union(one))
    }
}

/// A frame process's functions, before and while drawing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phases {
    /// Opening the sample, building and identifying the frame's lists.
    pub prepare: Executed,
    /// Drawing the frame; the whole process without phases.
    pub draw: Executed,
}

/// The form of a frame job's result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum JobSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.CoverFrame.1")]
    V1,
}

/// One frame drawn under one condition by the instrumented binary
/// (`nakkash.CoverFrame.1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobResult {
    /// The result's form.
    pub schema: JobSchema,
    /// The sample's id.
    pub sample: String,
    /// The condition it was drawn under.
    pub condition: Condition,
    /// The threads it was drawn on.
    pub threads: usize,
    /// The memory budget it was drawn within, in MiB, when its condition
    /// sets one.
    pub mem_mib: Option<u64>,
    /// Whether its counters were split at its lists.
    pub phases_split: bool,
    /// What the frame drew: its identities and hashes, checked against the
    /// base record's.
    pub frame: DrawnFrame,
    /// Its functions.
    pub phases: Phases,
    /// What the process cost.
    pub cost: Cost,
}

/// An invalid diagnostic at the file `path`.
fn invalid(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string()))
}

/// Writes `bytes` as the file at `path`, whole: to `path.tmp`, flushed,
/// then renamed; the folder is made first.
///
/// # Errors
/// An I/O diagnostic when the folder or file cannot be made or renamed.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
    }
    let mut taken = path.as_os_str().to_owned();
    taken.push(".tmp");
    let taken = PathBuf::from(taken);
    let mut file = File::create(&taken).map_err(|e| Diagnostic::io("create", &taken, &e))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| Diagnostic::io("write", &taken, &e))?;
    fs::rename(&taken, path).map_err(|e| Diagnostic::io("rename", &taken, &e))
}

/// `value` as JSON, compressed with LZ4 (its size first).
fn packed(path: &Path, value: &impl Serialize) -> Result<Vec<u8>> {
    let json =
        serde_json::to_vec(value).map_err(|e| invalid(path, format!("cannot write it: {e}")))?;
    Ok(lz4_flex::compress_prepend_size(&json))
}

/// The most LZ4 can expand a block: each byte of it to 255 at most.
const MOST_EXPANSION: usize = 255;

/// The value packed in `bytes`, read from `path`. A size given first that
/// LZ4 could not expand `bytes` to is refused before anything is made of
/// that size.
fn unpacked<T: DeserializeOwned>(path: &Path, bytes: &[u8], expected: &'static str) -> Result<T> {
    let (size, block) = lz4_flex::block::uncompressed_size(bytes)
        .map_err(|e| invalid(path, format!("not LZ4 data: {e}")).expected(expected))?;
    if size > block.len().saturating_mul(MOST_EXPANSION) {
        let message = format!(
            "it says it expands to {size} bytes, more than LZ4 can make of {}",
            block.len()
        );
        return Err(invalid(path, message).expected(expected));
    }
    let json = lz4_flex::decompress_size_prepended(bytes)
        .map_err(|e| invalid(path, format!("not LZ4 data: {e}")).expected(expected))?;
    serde_json::from_slice(&json).map_err(|e| invalid(path, e.to_string()).expected(expected))
}

/// The accepted form of a frame job's result.
const JOB_EXPECTED: &str = "a frame job's result written by `nakkash-eval cover`, `nakkash.CoverFrame.1` compressed with LZ4";

impl JobResult {
    /// Writes this result as the file at `path`, whole.
    ///
    /// # Errors
    /// As [`write_whole`].
    pub fn write(&self, path: &Path) -> Result<()> {
        write_whole(path, &packed(path, self)?)
    }

    /// Reads the result at `path`.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be read; an invalid one, with its
    /// path, when it is not a result of this form.
    pub fn read(path: &Path) -> Result<JobResult> {
        let bytes = fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        unpacked(path, &bytes, JOB_EXPECTED)
    }
}

/// The accepted form of a coverage record.
const EXPECTED: &str = r#"a coverage record written by `nakkash-eval cover`: {"schema":"nakkash.Coverage.1","base":{…},"platform":{…},"conditions":[…],"production_threads":10,"phases":true,"table":{"functions":[…]},"samples":{"m001":{"file":"m001.lz4","hash":"<32 hex>"}}}"#;

/// The accepted form of a sample's coverage file.
const SAMPLE_EXPECTED: &str = "a sample's coverage written by `nakkash-eval cover`, a list of frames compressed with LZ4, whose content hash `coverage.json` names";

impl Coverage {
    /// Writes the sample `id`'s `frames` into the folder `dir` as
    /// `<id>.lz4`, whole, and names the file here by its content hash.
    ///
    /// # Errors
    /// As [`write_whole`].
    pub fn write_sample(&mut self, dir: &Path, id: &str, frames: &[FrameCoverage]) -> Result<()> {
        let file = format!("{id}.lz4");
        let path = dir.join(&file);
        let bytes = packed(&path, &frames)?;
        write_whole(&path, &bytes)?;
        let hash = Hex128(nakkash_hash::content_hash(PIN, &bytes));
        self.samples
            .insert(id.to_owned(), CoverageFile { file, hash });
        Ok(())
    }

    /// Writes this record as `coverage.json` in `dir`, whole.
    ///
    /// # Errors
    /// As [`write_whole`].
    pub fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join(COVERAGE);
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| invalid(&path, format!("cannot write it: {e}")))?;
        bytes.push(b'\n');
        write_whole(&path, &bytes)
    }

    /// Reads the record in `dir`.
    ///
    /// # Errors
    /// An I/O diagnostic when `coverage.json` cannot be read; an invalid
    /// one, with its path, when it is not a record of this form.
    pub fn read(dir: &Path) -> Result<Coverage> {
        let path = dir.join(COVERAGE);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        serde_json::from_slice(&bytes).map_err(|e| invalid(&path, e.to_string()).expected(EXPECTED))
    }

    /// The frames of the sample `id`, read from its file in `dir`, which
    /// must hold the bytes this record names.
    ///
    /// # Errors
    /// An invalid diagnostic when the record names no such sample, when
    /// its file's bytes do not hash to what the record names, or when they
    /// are not frames of this form, in index order, each with one list per
    /// condition of functions in the record's table; an I/O one when it
    /// cannot be read.
    pub fn frames(&self, dir: &Path, id: &str) -> Result<Vec<FrameCoverage>> {
        let named = self.samples.get(id).ok_or_else(|| {
            invalid(
                &dir.join(COVERAGE),
                format!("the coverage record names no sample `{id}`"),
            )
            .expected("a sample of the base record")
        })?;
        let path = dir.join(&named.file);
        let bytes = fs::read(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
        let found = Hex128(nakkash_hash::content_hash(PIN, &bytes));
        if found != named.hash {
            return Err(invalid(
                &path,
                format!(
                    "its bytes hash to {found}, not to the {} its record names",
                    named.hash
                ),
            )
            .expected("the coverage file its record names; take the coverage again"));
        }
        let frames: Vec<FrameCoverage> = unpacked(&path, &bytes, SAMPLE_EXPECTED)?;
        let misplaced = (frames.iter().enumerate()).find(|(at, frame)| {
            frame.index != *at || frame.conditions.len() != self.conditions.len()
        });
        if let Some((at, _)) = misplaced {
            return Err(invalid(
                &path,
                format!("its frame {at} is out of order or lacks a condition"),
            )
            .expected(SAMPLE_EXPECTED));
        }
        let functions = self.table.functions().len();
        let lists =
            (frames.iter()).flat_map(|f| f.conditions.iter().flat_map(|c| [&c.prepare, &c.draw]));
        for list in lists {
            list.check(functions)
                .map_err(|e| e.at(Place::other(path.display().to_string())))?;
        }
        Ok(frames)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/cover/store.rs"]
mod tests;
