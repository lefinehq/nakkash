//! `.drfx` bundles ([D402]): a zip archive of `.setting` files, titles,
//! generators, effects and transitions made to be reused, beside pictures of
//! them. Each imports under the name of its file as it does alone
//! ([`crate::nodes`]).
//!
//! [D402]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D402-an-archive-is-known-by-what-is-in-it.md

use std::fmt;

use nakkash_format::{Diagnostic, Kind, Result};
use serde::Serialize;
use serde_json::Value as Json;

use crate::bake::Layouts;
use crate::format::{Format, Layered, Opened};
use crate::nodes::{self, Composition, Part};
use crate::report::Report;
use crate::unpack;

/// The most bytes the files of a bundle may inflate to together.
pub const MAX_TOTAL: u64 = nodes::MAX_BYTES as u64;

/// The ending of the files of nodes.
const SETTING: &str = ".setting";
/// The folder archives of one system add, whose files only look like others.
const SHADOWS: &str = "__MACOSX/";

/// A bundle: what its `.setting` files hold.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bundle {
    /// The files, in the order of the archive.
    pub settings: Vec<Setting>,
}

/// One `.setting` file of a bundle.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Setting {
    /// The name of the file, without its folders and its ending.
    pub name: String,
    /// Its place in the archive.
    pub file: String,
    /// What it holds.
    pub composition: Composition,
}

/// The `.drfx` format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drfx;

/// Whether the entry `name` is a file of nodes.
fn is_setting(name: &str) -> bool {
    unpack::ends_with(name, SETTING) && !name.starts_with(SHADOWS)
}

impl Format for Drfx {
    fn extension(&self) -> &'static str {
        ".drfx"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        unpack::archive(file)
            .and_then(|archive| unpack::names(&archive, "bundle").ok())
            .is_some_and(|names| names.iter().any(|name| is_setting(name)))
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }
}

/// Reads the `.setting` files of a `.drfx`.
///
/// # Errors
/// An invalid diagnostic when the archive or a `.setting` in it is damaged,
/// or they pass one of the bounds together; a missing one when it has none.
pub fn read(file: &[u8]) -> Result<Bundle> {
    let mut archive = unpack::archive(file).ok_or_else(|| {
        Diagnostic::new(Kind::Invalid, "the file is not a zip archive").expected("a `.drfx` bundle")
    })?;
    let mut settings = Vec::new();
    let mut bytes = MAX_TOTAL;
    let mut values = nodes::MAX_VALUES;
    for file in unpack::names(&archive, "bundle")? {
        if !is_setting(&file) {
            continue;
        }
        let text = unpack::entry(&mut archive, &file, bytes, "bundle")?.unwrap_or_default();
        bytes = bytes.saturating_sub(u64::try_from(text.len()).unwrap_or(u64::MAX));
        let composition = nodes::read_split(&text, None, &mut values).map_err(|error| {
            let message = format!("`{file}` in the bundle: {}", error.message);
            Diagnostic { message, ..error }
        })?;
        let last = file.rsplit('/').next().unwrap_or(&file);
        settings.push(Setting {
            name: last[..last.len() - SETTING.len()].to_owned(),
            composition,
            file,
        });
    }
    match settings.is_empty() {
        true => Err(
            Diagnostic::new(Kind::Missing, "the bundle holds no `.setting` file")
                .expected("a `.drfx` with a `.setting` in it"),
        ),
        false => Ok(Bundle { settings }),
    }
}

impl fmt::Display for Bundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.settings.iter().try_for_each(|setting| {
            writeln!(f, "setting {:?}, in {}", setting.name, setting.file)?;
            setting.composition.fmt(f)
        })
    }
}

impl Opened for Bundle {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        Report::of_compositions(self.settings.iter().map(|setting| &setting.composition))
    }

    fn layered(&self) -> Layered<'_> {
        self.measured(&Layouts::default())
    }

    fn measured(&self, layouts: &Layouts) -> Layered<'_> {
        let parts = self.settings.iter().map(|setting| Part {
            name: &setting.name,
            composition: &setting.composition,
            left_out: None,
        });
        nodes::layered(parts, Vec::new(), layouts)
    }
}

#[cfg(test)]
#[path = "../tests/unit/drfx.rs"]
mod tests;
