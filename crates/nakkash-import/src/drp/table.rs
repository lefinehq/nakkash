//! Tables of named values, which a project keeps in one number of bytes: a
//! format number, how many entries, and for each its name, the kind of its
//! value and the value.
//!
//! - Numbers are written from the highest byte.
//! - A text is its length in bytes and UTF-16 from the highest byte; a run of
//!   bytes is its length and the bytes. A length of all ones is nothing.
//!
//! Every length is checked against what is there before it is used.

use std::collections::BTreeMap;

/// The format of the table that is known.
pub(super) const FORMAT: u32 = 1;
/// The most entries a table may have.
const MAX_ENTRIES: u32 = 100_000;
/// The length that stands for no text or bytes.
const NOTHING: u32 = u32::MAX;

/// A value of a table.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Kept<'a> {
    Number(i64),
    Real(f64),
    Text(String),
    Bytes(&'a [u8]),
    /// One that nothing here asks for.
    Other,
}

/// The entries of `table`, by name, or why it does not read.
pub(super) fn entries(table: &[u8]) -> Result<BTreeMap<String, Kept<'_>>, String> {
    let mut reader = Reader(table);
    let format = reader.number()?;
    if format != FORMAT {
        return Err(format!("format {format} of it is not known"));
    }
    let count = reader.number()?;
    if count > MAX_ENTRIES {
        return Err(format!("it says it has {count} entries"));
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
            4 | 5 => Kept::Number(i64::from_be_bytes(reader.eight()?)),
            6 => Kept::Real(f64::from_be_bytes(reader.eight()?)),
            10 => Kept::Text(reader.text()?),
            11 => {
                for _ in 0..reader.number()? {
                    reader.run()?;
                }
                Kept::Other
            }
            12 => Kept::Bytes(reader.run()?),
            _ => {
                return Err(format!(
                    "`{name}` in it is of kind {kind}, which is not known"
                ));
            }
        };
        entries.insert(name, value);
    }
    Ok(entries)
}

/// The rest of a table.
struct Reader<'a>(&'a [u8]);

/// Why a table that ends too early does not read.
fn short() -> String {
    "it is cut short".to_owned()
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8], String> {
        let (bytes, rest) = self.0.split_at_checked(count).ok_or_else(short)?;
        self.0 = rest;
        Ok(bytes)
    }

    fn number(&mut self) -> Result<u32, String> {
        let (bytes, rest) = self.0.split_first_chunk::<4>().ok_or_else(short)?;
        self.0 = rest;
        Ok(u32::from_be_bytes(*bytes))
    }

    fn eight(&mut self) -> Result<[u8; 8], String> {
        let (bytes, rest) = self.0.split_first_chunk::<8>().ok_or_else(short)?;
        self.0 = rest;
        Ok(*bytes)
    }

    /// Bytes after their number.
    fn run(&mut self) -> Result<&'a [u8], String> {
        match self.number()? {
            NOTHING => Ok(&[]),
            count => self.bytes(usize::try_from(count).unwrap_or(usize::MAX)),
        }
    }

    fn text(&mut self) -> Result<String, String> {
        let units: Vec<u16> = self
            .run()?
            .chunks_exact(2)
            .map(|unit| u16::from_be_bytes([unit[0], unit[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/drp/table.rs"]
mod tests;
