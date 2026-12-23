//! What a clip keeps its compositions in: a table of named values, packed,
//! with each composition in it as its text, whose tools are packed again.
//!
//! - The table is a size, four bytes from the highest, and a zlib stream of
//!   as many bytes: a format number, how many entries, and for each its name,
//!   the kind of its value and the value.
//! - A text is its length in bytes and UTF-16 from the highest byte; a run of
//!   bytes is its length and the bytes. A length of all ones is nothing.
//! - A composition is `Composition { …, Compressed = true, }` and a zero
//!   byte, a size from the lowest byte, and a zlib stream of the table of its
//!   tools. One that is not packed is only the text.
//!
//! Every length is checked against what is there before it is used, and what
//! unpacks is counted against what is `left` of the whole file.

use std::collections::BTreeMap;

use nakkash_format::{Diagnostic, Kind, Result};

use crate::nodes::{self, Composition};
use crate::unpack;

/// The format of the table that is known.
const FORMAT: u32 = 1;
/// The most entries a table may have.
const MAX_ENTRIES: u32 = 100_000;
/// The length that stands for no text or bytes.
const NOTHING: u32 = u32::MAX;

/// What may still be unpacked of a file.
#[derive(Debug, Clone, Copy)]
pub(super) struct Left {
    /// In bytes.
    pub(super) bytes: usize,
    /// In values of compositions.
    pub(super) values: usize,
}

/// The compositions a clip keeps, in order, each with the name of its
/// version.
///
/// # Errors
/// An invalid diagnostic when the table is damaged, holds a kind of value
/// that is not known, or unpacks to more than is `left`.
pub(super) fn versions(packed: &[u8], left: &mut Left) -> Result<Vec<(String, Vec<u8>)>> {
    let (size, stream) = packed
        .split_first_chunk::<4>()
        .ok_or_else(|| damaged("it is cut short"))?;
    let table = inflate(stream, u32::from_be_bytes(*size), left)?;
    let mut entries = entries(&table)?;
    let count = match entries.remove("count") {
        Some(Kept::Number(count)) => usize::try_from(count).unwrap_or_default(),
        _ => return Err(damaged("it does not say how many it holds")),
    };
    let mut versions = Vec::new();
    // It holds no more than its entries, whatever it says.
    for at in 0..count.min(entries.len()) {
        let Some(Kept::Bytes(data)) = entries.remove(&format!("{at}_data")) else {
            continue;
        };
        let name = match entries.remove(&format!("{at}_name")) {
            Some(Kept::Text(name)) => name,
            _ => String::new(),
        };
        versions.push((name, data.to_vec()));
    }
    Ok(versions)
}

/// The composition `data` is, as its version holds it.
///
/// # Errors
/// As [`versions`], or as [`nodes::read`] when its text is damaged.
pub(super) fn composition(data: &[u8], left: &mut Left) -> Result<Composition> {
    let end = data.iter().position(|b| *b == 0).unwrap_or(data.len());
    let (text, rest) = data.split_at(end);
    // What is left of a file whose compositions are not packed is its zeros.
    let tools = match rest.get(1..).and_then(<[u8]>::split_first_chunk::<4>) {
        Some((size, stream)) if !stream.is_empty() => {
            Some(inflate(stream, u32::from_le_bytes(*size), left)?)
        }
        _ => None,
    };
    nodes::read_split(text, tools.as_deref(), &mut left.values)
}

/// What `stream` holds, the `size` bytes it says.
fn inflate(stream: &[u8], size: u32, left: &mut Left) -> Result<Vec<u8>> {
    let size = usize::try_from(size).unwrap_or(usize::MAX);
    left.bytes = left.bytes.checked_sub(size).ok_or_else(|| {
        Diagnostic::new(
            Kind::Invalid,
            format!(
                "the project's compositions unpack past {} MiB",
                super::MAX_UNPACKED >> 20
            ),
        )
        .expected("a smaller project")
    })?;
    let bytes = unpack::inflate(stream, size)?;
    match bytes.len() == size {
        true => Ok(bytes),
        false => Err(damaged(&format!(
            "it unpacks to {} bytes and says {size}",
            bytes.len()
        ))),
    }
}

/// A value of the table.
#[derive(Debug, PartialEq)]
enum Kept<'a> {
    Number(i64),
    Text(String),
    Bytes(&'a [u8]),
    /// One that says nothing of a composition.
    Other,
}

/// The entries of `table`, by name.
fn entries(table: &[u8]) -> Result<BTreeMap<String, Kept<'_>>> {
    let mut reader = Reader(table);
    let format = reader.number()?;
    if format != FORMAT {
        return Err(damaged(&format!("format {format} of it is not known")));
    }
    let count = reader.number()?;
    if count > MAX_ENTRIES {
        return Err(damaged(&format!("it says it has {count} entries")));
    }
    let mut entries = BTreeMap::new();
    for _ in 0..count {
        let name = reader.text()?;
        let kind = reader.number()?;
        let _nothing = reader.bytes(1)?;
        let value = match kind {
            1 => {
                reader.bytes(1)?;
                Kept::Other
            }
            2 | 3 => Kept::Number(i64::from(reader.number()?)),
            4..=6 => {
                reader.bytes(8)?;
                Kept::Other
            }
            10 => Kept::Text(reader.text()?),
            11 => {
                for _ in 0..reader.number()? {
                    reader.run()?;
                }
                Kept::Other
            }
            12 => Kept::Bytes(reader.run()?),
            _ => {
                return Err(damaged(&format!(
                    "`{name}` in it is of kind {kind}, which is not known"
                )));
            }
        };
        entries.insert(name, value);
    }
    Ok(entries)
}

/// The rest of a table.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let (bytes, rest) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| damaged("it is cut short"))?;
        self.0 = rest;
        Ok(bytes)
    }

    fn number(&mut self) -> Result<u32> {
        let (bytes, rest) = self
            .0
            .split_first_chunk::<4>()
            .ok_or_else(|| damaged("it is cut short"))?;
        self.0 = rest;
        Ok(u32::from_be_bytes(*bytes))
    }

    /// Bytes after their number.
    fn run(&mut self) -> Result<&'a [u8]> {
        match self.number()? {
            NOTHING => Ok(&[]),
            count => self.bytes(usize::try_from(count).unwrap_or(usize::MAX)),
        }
    }

    fn text(&mut self) -> Result<String> {
        let units: Vec<u16> = self
            .run()?
            .chunks_exact(2)
            .map(|unit| u16::from_be_bytes([unit[0], unit[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

fn damaged(why: &str) -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        format!("the table of compositions does not read: {why}"),
    )
    .expected("a whole project, as its application exports it")
}

#[cfg(test)]
#[path = "../../tests/unit/drp/kept.rs"]
mod tests;
