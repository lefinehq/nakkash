//! Bounded unpacking of compressed files, for the formats that are one: a
//! crafted file cannot fill memory, and a damaged one says so.

use std::io::{Cursor, Read, Seek};

use flate2::read::{MultiGzDecoder, ZlibDecoder};
use nakkash_format::{Diagnostic, Kind, Result};
use zip::ZipArchive;
use zip::result::ZipError;

/// The first bytes of a gzip stream.
pub(crate) const GZIP: &[u8] = &[0x1F, 0x8B];
/// The first bytes of a zip archive.
pub(crate) const ZIP: &[u8] = b"PK\x03\x04";

/// The zip archive `file` is, by the list of its files alone; `None` when it
/// is none, or damaged.
pub(crate) fn archive(file: &[u8]) -> Option<ZipArchive<Cursor<&[u8]>>> {
    file.starts_with(ZIP)
        .then(|| ZipArchive::new(Cursor::new(file)).ok())?
}

/// What the gzip stream `file` holds, at most `limit` bytes of it.
///
/// # Errors
/// An invalid diagnostic when the stream is cut short or damaged, or holds
/// more than `limit` bytes. Nothing past the limit is unpacked.
pub(crate) fn gunzip(file: &[u8], limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    MultiGzDecoder::new(file)
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| {
            Diagnostic::new(
                Kind::Invalid,
                format!("the file's compressed data does not read: {e}"),
            )
            .expected("a whole file, not one cut short")
        })?;
    match u64::try_from(bytes.len()) {
        Ok(length) if length <= limit => Ok(bytes),
        _ => Err(Diagnostic::new(
            Kind::Invalid,
            format!("the file unpacks past {limit} bytes"),
        )
        .expected("a smaller project")),
    }
}

/// The first bytes of what the gzip stream `file` holds, at most `length`;
/// fewer, or none, when it is shorter or damaged.
pub(crate) fn peek(file: &[u8], length: usize) -> Vec<u8> {
    let mut head = vec![0; length];
    let mut reader = MultiGzDecoder::new(file);
    let mut read = 0;
    while let Some(rest) = head.get_mut(read..).filter(|rest| !rest.is_empty()) {
        match reader.read(rest) {
            Ok(0) | Err(_) => break,
            Ok(n) => read += n,
        }
    }
    head.truncate(read);
    head
}

/// What the zlib stream `packed` holds, at most one byte more than `size`,
/// the size it is said to have.
///
/// # Errors
/// An invalid diagnostic when the stream is cut short or damaged.
pub(crate) fn inflate(packed: &[u8], size: usize) -> Result<Vec<u8>> {
    let limit = u64::try_from(size).unwrap_or(u64::MAX).saturating_add(1);
    let mut bytes = Vec::new();
    ZlibDecoder::new(packed)
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            Diagnostic::new(
                Kind::Invalid,
                format!("its compressed data does not read: {e}"),
            )
            .expected("a whole file, not one cut short")
        })?;
    Ok(bytes)
}

/// The bytes `digits` write, two hexadecimal digits each.
///
/// # Errors
/// An invalid diagnostic when it has another character or an odd number.
pub(crate) fn hex(digits: &str) -> Result<Vec<u8>> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    for pair in digits.as_bytes().chunks(2) {
        let byte = match pair {
            [high, low] => digit(*high)
                .zip(digit(*low))
                .and_then(|(high, low)| u8::try_from(high * 16 + low).ok()),
            _ => None,
        };
        bytes.push(byte.ok_or_else(|| {
            Diagnostic::new(Kind::Invalid, "its bytes are not in hexadecimal digits")
                .expected("two digits for each byte")
        })?);
    }
    Ok(bytes)
}

/// The bytes of the entry called `name`, at most `limit` of them, or
/// `None` when there is none. `within` says what the archive is of.
///
/// # Errors
/// An invalid diagnostic when the entry is damaged or inflates past `limit`,
/// by the size the archive claims or by what it gives.
pub(crate) fn entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
    within: &str,
) -> Result<Option<Vec<u8>>> {
    let mut file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(unreadable(name, &e, within)),
    };
    let too_large = || {
        Diagnostic::new(
            Kind::Invalid,
            format!("`{name}` in the {within} inflates past {limit} bytes"),
        )
        .expected(format!("a smaller {within}"))
    };
    if file.size() > limit {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| unreadable(name, &e, within))?;
    match u64::try_from(bytes.len()) {
        Ok(len) if len <= limit => Ok(Some(bytes)),
        _ => Err(too_large()),
    }
}

/// The names of an archive's entries. `within` says what it is of.
///
/// # Errors
/// An invalid diagnostic when a name does not read.
pub(crate) fn names<R: Read + Seek>(archive: &ZipArchive<R>, within: &str) -> Result<Vec<String>> {
    archive
        .file_names()
        .map(|name| {
            name.map(|n| n.into_owned())
                .map_err(|e| unreadable("an entry's name", &e, within))
        })
        .collect()
}

/// Whether `name` ends with `ending`, in any case.
pub(crate) fn ends_with(name: &str, ending: &str) -> bool {
    name.len() >= ending.len()
        && name
            .get(name.len() - ending.len()..)
            .is_some_and(|end| end.eq_ignore_ascii_case(ending))
}

/// The error for the entry `name` that does not read.
pub(crate) fn unreadable(name: &str, error: &dyn std::fmt::Display, within: &str) -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        format!("`{name}` in the {within} does not read: {error}"),
    )
}

#[cfg(test)]
#[path = "../tests/unit/unpack.rs"]
mod tests;
