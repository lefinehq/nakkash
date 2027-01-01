//! Saving the files a project's own file holds: the pictures and sounds
//! inside it, and the fonts made of the outlines it keeps ([D438]). A scene
//! names files, so they are put where it can.
//!
//! [D438]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D438-files-inside-a-project-are-saved-beside-its-scene.md

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Result};
use nakkash_hash::ContentHasher;
use nakkash_import::format::Embedded;

/// What ends the name of the folder beside a scene that holds them.
const FOLDER: &str = "_files";

/// Files saved, by the name the project has for each.
#[derive(Debug, Default)]
pub(crate) struct Saved {
    /// The footage.
    pub(crate) footage: BTreeMap<String, PathBuf>,
    /// The fonts.
    pub(crate) fonts: Vec<PathBuf>,
}

/// Saves `embedded` in a folder beside `scene`, named after it, or without a
/// scene in a temporary folder that is the same for the same files.
///
/// # Errors
/// An I/O diagnostic when the folder or a file cannot be written.
pub(crate) fn save(embedded: &[Embedded], scene: Option<&Path>) -> Result<Saved> {
    let mut saved = Saved::default();
    if embedded.is_empty() {
        return Ok(saved);
    }
    let folder = match scene {
        Some(scene) => beside(scene),
        None => std::env::temp_dir()
            .join("nakkash-embedded")
            .join(content(embedded)),
    };
    fs::create_dir_all(&folder).map_err(|e| Diagnostic::io("create", &folder, &e))?;
    let folder =
        nakkash_machine::real_path(&folder).map_err(|e| Diagnostic::io("read", &folder, &e))?;
    for file in embedded {
        // Whatever the name says, the file goes into the folder.
        let Some(name) = Path::new(&file.name).file_name() else {
            continue;
        };
        let path = folder.join(name);
        // An import that measures runs again, and writes nothing twice.
        if fs::read(&path).ok().as_deref() != Some(file.bytes.as_slice()) {
            fs::write(&path, &file.bytes).map_err(|e| Diagnostic::io("write", &path, &e))?;
        }
        match file.font {
            true => saved.fonts.push(path),
            false => {
                saved.footage.insert(file.name.clone(), path);
            }
        }
    }
    Ok(saved)
}

/// The folder beside `scene` that holds the files of its project.
pub fn beside(scene: &Path) -> PathBuf {
    let stem = scene.file_stem().unwrap_or_default().to_string_lossy();
    scene.with_file_name(format!("{stem}{FOLDER}"))
}

/// A name that the files `embedded` alone have.
fn content(embedded: &[Embedded]) -> String {
    let mut hasher = ContentHasher::new("embedded");
    for file in embedded {
        hasher.bytes(file.name.as_bytes()).bytes(&file.bytes);
    }
    format!("{:032x}", hasher.finish())
}

#[cfg(test)]
#[path = "../tests/unit/embedded.rs"]
mod tests;
