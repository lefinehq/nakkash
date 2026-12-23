//! Bounded unpacking of compressed files, for the formats that are one: a
//! crafted file cannot fill memory, and a damaged one says so.

use std::io::Read;

use flate2::read::MultiGzDecoder;
use nakkash_format::{Diagnostic, Kind, Result};

/// The first bytes of a gzip stream.
pub(crate) const GZIP: &[u8] = &[0x1F, 0x8B];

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

#[cfg(test)]
#[path = "../tests/unit/unpack.rs"]
mod tests;
