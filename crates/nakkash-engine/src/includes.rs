//! Scenes whose compositions are in files of their own ([D91]): read
//! flattened, saved back to the files they were read from ([D105]), and
//! written split on request.
//!
//! [D91]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d91-an-agent-fills-a-template-through-a-pinned-instance-a-brief-and-one-merge-point
//! [D105]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d105-an-edit-writes-over-the-text-it-read

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Place, Result, canon, include, write_document};
use serde_json::Value as Json;

/// The scene text `text`, read from `path`, with each included composition
/// read from its file, relative to the scene file's folder; `text` as it
/// is when it includes none.
///
/// # Errors
/// A [`Kind::Io`] diagnostic for a file that cannot be read, or the
/// format's for an include that does not read, at `comps.<id>.include`.
pub(crate) fn flattened(path: &Path, text: String) -> Result<String> {
    if !text.contains("\"include\"") {
        return Ok(text);
    }
    let Ok(raw) = serde_json::from_str::<Json>(&text) else {
        // Not JSON: the parse reports it.
        return Ok(text);
    };
    if !include::has_includes(&raw) {
        return Ok(text);
    }
    let folder = path.parent().unwrap_or(Path::new(""));
    let flat = include::flatten(&raw, |file| {
        let file = folder.join(file);
        fs::read_to_string(&file).map_err(|e| Diagnostic::io("read", &file, &e))
    })?;
    Ok(flat.to_string())
}

/// The files that saving `raw`, a scene's JSON, to the scene file at
/// `path` writes, each with its text, the scene's own last ([D105]).
///
/// Each file is written over the text it holds now, so only the values the
/// edit changed are written again ([`write_over`]); a file that does not
/// exist yet is written in canonical form. A split scene goes back to its
/// files: each composition the scene file includes to the file it names,
/// relative to the scene file's folder, and a composition the edit added to
/// the scene file. The files must read back, flattened, as `raw`.
///
/// [D105]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d105-an-edit-writes-over-the-text-it-read
///
/// # Errors
/// A [`Kind::Io`] diagnostic for a file that cannot be read, a syntax one
/// for a file that is not JSON, or an invalid-value one when the files
/// would not read back as `raw`.
pub(crate) fn saved(path: &Path, raw: &Json) -> Result<Vec<(PathBuf, String)>> {
    let Some(text) = text_of(path)? else {
        return Ok(vec![(path.to_owned(), write_document(raw))]);
    };
    let written = serde_json::from_str::<Json>(&text).ok();
    let Some(written) = written.filter(include::has_includes) else {
        return Ok(vec![(path.to_owned(), write_over(path, &text, raw)?)]);
    };
    let folder = path.parent().unwrap_or(Path::new(""));
    let (top, comps) = include::split_as(raw, &written);
    let mut files = Vec::with_capacity(comps.len() + 1);
    for (file, comp) in &comps {
        let full = folder.join(file);
        let comp_text = match text_of(&full)? {
            Some(was) => write_over(&full, &was, comp)?,
            None => write_document(comp),
        };
        files.push((full, comp_text));
    }
    let top_text = write_over(path, &text, &top)?;
    let read_back = serde_json::from_str::<Json>(&top_text)
        .ok()
        .and_then(|top| {
            include::flatten(&top, |file| {
                comps
                    .iter()
                    .zip(&files)
                    .find(|((name, _), _)| name == file)
                    .map(|(_, (_, comp_text))| comp_text.clone())
                    .ok_or_else(|| Diagnostic::new(Kind::Missing, file.to_owned()))
            })
            .ok()
        });
    if read_back.is_none_or(|flat| canon::canonical(&flat) != canon::canonical(raw)) {
        return Err(Diagnostic::invalid_file(
            path,
            "the edit written over the scene and its compositions' files does not read back as the edited scene",
        )
        .expected("a split scene whose files each read as JSON"));
    }
    files.push((path.to_owned(), top_text));
    Ok(files)
}

/// [`nakkash_format::write_over`] of `value` over `text`, the text of the
/// file at `path`, with an error placed at that file.
fn write_over(path: &Path, text: &str, value: &Json) -> Result<String> {
    nakkash_format::write_over(text, value)
        .map_err(|e| e.at(Place::other(path.display().to_string())))
}

/// The text of the file at `path`; `None` when there is no such file.
///
/// # Errors
/// A [`Kind::Io`] diagnostic when the file exists but cannot be read.
fn text_of(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Diagnostic::io("read", path, &e)),
    }
}

#[cfg(test)]
#[path = "../tests/unit/includes.rs"]
mod tests;
