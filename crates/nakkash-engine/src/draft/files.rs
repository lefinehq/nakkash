//! The files a draft carries: media and fonts copied into its folder, and
//! the pictures nakkash draws for it. The application that opens the draft
//! may not be allowed to read any other folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Result};

/// What a path inside the draft starts with, in place of the draft's own
/// folder, so that the folder can be moved.
const HERE: &str = "##_draftpath_placeholder_0E685133-18CE-45ED-8CB8-2904A212EC80_##";

/// The folder of a draft its media are in.
pub(crate) const MEDIA: &str = "media";
/// The folder of a draft its fonts are in.
const FONTS: &str = "fonts";

/// The folder of a draft being written, and what is in it.
#[derive(Debug)]
pub(crate) struct Files {
    folder: PathBuf,
    /// Where each file copied went, as the draft names it.
    copied: BTreeMap<PathBuf, String>,
    /// Where each font went, by its content.
    fonts: BTreeMap<u128, String>,
    /// Every name given, in lower case: some disks do not tell case apart.
    taken: BTreeSet<String>,
}

impl Files {
    pub(crate) fn new(folder: &Path) -> Files {
        Files {
            folder: folder.to_owned(),
            copied: BTreeMap::new(),
            fonts: BTreeMap::new(),
            taken: BTreeSet::new(),
        }
    }

    /// Copies the file at `from` into `kind`, a folder of the draft, once,
    /// and returns its path as the draft writes it.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be read or written.
    pub(crate) fn copy(&mut self, from: &Path, kind: &str) -> Result<String> {
        if let Some(path) = self.copied.get(from) {
            return Ok(path.clone());
        }
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        let (to, path) = self.place(kind, &name)?;
        fs::copy(from, &to).map_err(|e| Diagnostic::io("read", from, &e))?;
        self.copied.insert(from.to_owned(), path.clone());
        Ok(path)
    }

    /// Writes the font `bytes` as `name`, once, and returns its path as the
    /// draft writes it.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be written.
    pub(crate) fn font(&mut self, bytes: &[u8], name: &str) -> Result<String> {
        let content = nakkash_hash::content_hash("draft font", bytes);
        if let Some(path) = self.fonts.get(&content) {
            return Ok(path.clone());
        }
        let path = self.write(bytes, FONTS, name)?;
        self.fonts.insert(content, path.clone());
        Ok(path)
    }

    /// Writes `bytes` into `kind` under `name`, or one like it that is free,
    /// and returns its path as the draft writes it.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be written.
    pub(crate) fn write(&mut self, bytes: &[u8], kind: &str, name: &str) -> Result<String> {
        let (to, path) = self.place(kind, name)?;
        fs::write(&to, bytes).map_err(|e| Diagnostic::io("write", &to, &e))?;
        Ok(path)
    }

    /// A free place for a file called `name` in `kind`: where it is, and its
    /// path as the draft writes it.
    ///
    /// # Errors
    /// An I/O diagnostic when the folder cannot be made.
    pub(crate) fn place(&mut self, kind: &str, name: &str) -> Result<(PathBuf, String)> {
        let folder = self.folder.join(kind);
        fs::create_dir_all(&folder).map_err(|e| Diagnostic::io("create", &folder, &e))?;
        let (stem, end) = match name.rsplit_once('.') {
            Some((stem, end)) if !stem.is_empty() => (stem, format!(".{end}")),
            _ => (name, String::new()),
        };
        let free = (1..)
            .map(|n| match n {
                1 => format!("{stem}{end}"),
                n => format!("{stem}-{n}{end}"),
            })
            .find(|name| self.taken.insert(format!("{kind}/{name}").to_lowercase()))
            .expect("some number is free");
        Ok((folder.join(&free), format!("{HERE}/{kind}/{free}")))
    }
}
