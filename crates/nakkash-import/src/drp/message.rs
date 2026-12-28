//! What a project keeps of a clip's settings and of a file: a message of
//! numbered fields, packed.
//!
//! - It is a format number, 2, a size, both four bytes from the highest, and
//!   as many bytes: a mark and the message, as it is after `0x80`, packed as
//!   a Zstandard frame after `0x81`.
//! - A message is a row of fields, each its number and how it is written, in
//!   one number, and its value. Numbers have seven bits in a byte, the lowest
//!   first, and the eighth where more follow. A field may be there again.
//!
//! What a field means is for who reads it: the message does not say.

use std::io::Read;

use ruzstd::decoding::StreamingDecoder;

use super::kept::Left;

/// The format that is known.
const FORMAT: u32 = 2;
/// What stands before a message that is not packed, and before one that is.
const PLAIN: u8 = 0x80;
const PACKED: u8 = 0x81;
/// The most bytes of one message. The largest at hand has 60 thousand.
const MAX_BYTES: usize = 16 << 20;
/// The most a packed message may refer back.
const MAX_WINDOW: u64 = 16 << 20;

/// Why a message does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Unread {
    /// It is damaged, or in a form that is not known.
    Damaged(String),
    /// It unpacks to more than is left of the whole file.
    Spent,
}

/// The message `kept` holds, unpacked, counted against what is `left`.
pub(super) fn unpack(kept: &[u8], left: &mut Left) -> Result<Vec<u8>, Unread> {
    let damaged = |why: &str| Unread::Damaged(why.to_owned());
    let cut = || damaged("it is cut short");
    let (format, rest) = kept.split_first_chunk::<4>().ok_or_else(cut)?;
    let format = u32::from_be_bytes(*format);
    if format != FORMAT {
        return Err(Unread::Damaged(format!("format {format} is not known")));
    }
    let (size, rest) = rest.split_first_chunk::<4>().ok_or_else(cut)?;
    let size = usize::try_from(u32::from_be_bytes(*size)).unwrap_or(usize::MAX);
    let body = rest.get(..size).ok_or_else(cut)?;
    let bytes = match body.split_first() {
        None => Vec::new(),
        Some((&PLAIN, message)) => message.to_vec(),
        Some((&PACKED, packed)) => {
            let limit = left.bytes.min(MAX_BYTES);
            let mut frame = StreamingDecoder::new_with_max_window_size(packed, MAX_WINDOW)
                .map_err(|e| Unread::Damaged(format!("its compressed data does not read: {e}")))?
                .take(u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1));
            let mut bytes = Vec::new();
            frame
                .read_to_end(&mut bytes)
                .map_err(|e| Unread::Damaged(format!("its compressed data does not read: {e}")))?;
            bytes
        }
        Some((mark, _)) => return Err(Unread::Damaged(format!("its mark {mark} is not known"))),
    };
    if bytes.len() > MAX_BYTES {
        return Err(Unread::Spent);
    }
    left.bytes = left.bytes.checked_sub(bytes.len()).ok_or(Unread::Spent)?;
    Ok(bytes)
}

/// The value of a field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Field<'a> {
    Number(u64),
    Real(f64),
    Bytes(&'a [u8]),
    /// One of four bytes, which nothing here asks for.
    Other,
}

/// The fields of a message, in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Message<'a>(Vec<(u64, Field<'a>)>);

impl<'a> Message<'a> {
    /// The message `bytes` are, or `None` where they are none.
    pub(super) fn read(mut bytes: &'a [u8]) -> Option<Message<'a>> {
        let mut fields = Vec::new();
        while !bytes.is_empty() {
            let key = number(&mut bytes)?;
            let value = match key & 7 {
                0 => Field::Number(number(&mut bytes)?),
                1 => {
                    let (real, rest) = bytes.split_first_chunk::<8>()?;
                    bytes = rest;
                    Field::Real(f64::from_le_bytes(*real))
                }
                2 => {
                    let length = usize::try_from(number(&mut bytes)?).ok()?;
                    let (inner, rest) = bytes.split_at_checked(length)?;
                    bytes = rest;
                    Field::Bytes(inner)
                }
                5 => {
                    bytes = bytes.get(4..)?;
                    Field::Other
                }
                _ => return None,
            };
            fields.push((key >> 3, value));
        }
        Some(Message(fields))
    }

    /// The first field `number`.
    pub(super) fn field(&self, number: u64) -> Option<Field<'a>> {
        self.all(number).next()
    }

    /// Whether every field has one of `numbers`.
    pub(super) fn only(&self, numbers: &[u64]) -> bool {
        self.0.iter().all(|(own, _)| numbers.contains(own))
    }

    /// Every field `number`, in order.
    pub(super) fn all(&self, number: u64) -> impl Iterator<Item = Field<'a>> {
        let own = self.0.iter().filter(move |(own, _)| *own == number);
        own.map(|(_, field)| *field)
    }

    /// The whole number the field `number` holds.
    pub(super) fn number(&self, number: u64) -> Option<u64> {
        match self.field(number)? {
            Field::Number(n) => Some(n),
            _ => None,
        }
    }

    /// The text the field `number` holds.
    pub(super) fn text(&self, number: u64) -> Option<String> {
        match self.field(number)? {
            Field::Bytes(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        }
    }

    /// The message in the field `number`.
    pub(super) fn inside(&self, number: u64) -> Option<Message<'a>> {
        self.field(number)?.message()
    }
}

impl<'a> Field<'a> {
    /// The message the field holds.
    pub(super) fn message(self) -> Option<Message<'a>> {
        match self {
            Field::Bytes(bytes) => Message::read(bytes),
            _ => None,
        }
    }
}

/// The number `bytes` start with, taken off them.
fn number(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for at in 0..10 {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7F).checked_shl(at * 7)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
#[path = "../../tests/unit/drp/message.rs"]
mod tests;
