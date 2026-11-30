//! A case: a scene with the predicate it keeps, the frames the predicate
//! looks at and the signature it saw, as a folder a test replays.
//!
//! A case folder holds `case.json` (`nakkash.Case.1`) and `scene.json`, the
//! scene as the format's writer writes it. Its status says what a replay
//! asserts: an `open` case still reproduces (the predicate holds with its
//! signature), a `fixed` one no longer does. Fixing the bug a case names is
//! flipping it to `fixed` in the same change.

use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Document, Kind, Result, write_document};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::predicate::{Signature, Spec};
use crate::reduce::Stats;

/// The case file in a case folder.
pub const CASE: &str = "case.json";

/// The scene file in a case folder.
pub const SCENE: &str = "scene.json";

/// The schema a case file names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Schema {
    /// The first.
    #[serde(rename = "nakkash.Case.1")]
    V1,
}

/// What a replay of a case asserts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum Status {
    /// The bug is there: the predicate holds with the case's signature.
    Open,
    /// The bug is fixed: the predicate no longer holds with it.
    Fixed,
}

/// A case, as `case.json` holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// `nakkash.Case.1`.
    pub schema: Schema,
    /// What a replay asserts.
    pub status: Status,
    /// What the scene keeps true.
    pub predicate: Spec,
    /// The frames the predicate looks at.
    pub frames: Vec<u32>,
    /// What the predicate saw.
    pub signature: Signature,
    /// A line on what the case shows, for people.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What the reduction that made it did, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduction: Option<Stats>,
}

/// A case read from its folder, with its scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    /// The folder.
    pub path: PathBuf,
    /// Its case.
    pub case: Case,
    /// Its scene, as written.
    pub scene: Value,
}

/// Writes `case` and `scene` into `dir`, created if missing; `scene.json`
/// first, so a folder with a `case.json` always has its scene.
///
/// # Errors
/// An I/O diagnostic when the folder or a file cannot be written; the
/// format's when `scene` is not a scene.
pub fn write(dir: &Path, case: &Case, scene: &Value) -> Result<()> {
    Document::from_value(scene.clone())?;
    fs::create_dir_all(dir).map_err(|e| Diagnostic::invalid_file(dir, e.to_string()))?;
    write_scene(&dir.join(SCENE), scene)?;
    let text = serde_json::to_string_pretty(case)
        .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
    let case_path = dir.join(CASE);
    fs::write(&case_path, format!("{text}\n"))
        .map_err(|e| Diagnostic::invalid_file(&case_path, e.to_string()))
}

/// Writes `scene` to `path` as the format's writer writes it.
///
/// # Errors
/// An I/O diagnostic when the file cannot be written.
pub fn write_scene(path: &Path, scene: &Value) -> Result<()> {
    fs::write(path, write_document(scene))
        .map_err(|e| Diagnostic::invalid_file(path, e.to_string()))
}

/// Reads the case folder `dir`.
///
/// # Errors
/// An I/O diagnostic when a file cannot be read, a syntax one when a file
/// is not what it should be, and the format's when the scene is not a
/// scene.
pub fn read(dir: &Path) -> Result<Folder> {
    let read_text = |name: &str| {
        let path = dir.join(name);
        fs::read_to_string(&path)
            .map_err(|e| Diagnostic::invalid_file(&path, e.to_string()))
            .map(|text| (path, text))
    };
    let (case_path, case_text) = read_text(CASE)?;
    let case: Case = serde_json::from_str(&case_text).map_err(|e| {
        Diagnostic::syntax(format!("{}: {e}", case_path.display()))
            .expected("a `nakkash.Case.1` case file")
    })?;
    let (scene_path, scene_text) = read_text(SCENE)?;
    let scene: Value = serde_json::from_str(&scene_text)
        .map_err(|e| Diagnostic::syntax(format!("{}: {e}", scene_path.display())))?;
    Document::from_value(scene.clone())?;
    Ok(Folder {
        path: dir.to_owned(),
        case,
        scene,
    })
}

/// Every case folder directly under `dir`, in name order: each folder
/// holding a `case.json`.
///
/// # Errors
/// An I/O diagnostic when `dir` cannot be listed.
pub fn folders(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(dir).map_err(|e| Diagnostic::invalid_file(dir, e.to_string()))?;
    let mut out: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.join(CASE).is_file())
        .collect();
    out.sort();
    Ok(out)
}

#[cfg(test)]
#[path = "../tests/unit/case.rs"]
mod tests;
