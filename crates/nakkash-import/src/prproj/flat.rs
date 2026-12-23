//! The tables newer files keep a text or a shape's paints in: a FlatBuffer
//! behind a byte count and a mark. Its schema is not published and the
//! official reader trusts what it is given, so this one checks every offset
//! against the buffer and reads what is asked for by slot, nothing else.

/// What stands between the byte count and the buffer.
const MARK: u32 = 0x1122_3344;

/// The most entries a list is read for, so a crafted length cannot make one
/// larger than its file.
const MOST: usize = 1 << 16;

/// A buffer whose offsets are checked as they are followed.
#[derive(Debug, Clone, Copy)]
struct Buffer<'b>(&'b [u8]);

impl<'b> Buffer<'b> {
    fn bytes<const N: usize>(self, at: usize) -> Option<[u8; N]> {
        self.0.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    fn word(self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    /// Where the offset stored at `at` leads.
    fn follow(self, at: usize) -> Option<usize> {
        at.checked_add(usize::try_from(self.word(at)?).ok()?)
    }
}

/// One table: its fields are found by slot, and one the file leaves out has
/// its default.
#[derive(Debug, Clone, Copy)]
pub(super) struct Table<'b> {
    buffer: Buffer<'b>,
    at: usize,
    /// Where its list of field offsets is, and how many bytes that is long.
    fields: usize,
    length: usize,
}

impl<'b> Table<'b> {
    /// The root table of `blob`, a packed value; `None` when it is none.
    pub(super) fn root(blob: &'b [u8]) -> Option<Table<'b>> {
        let (count, rest) = blob.split_first_chunk::<8>()?;
        let count = usize::try_from(u64::from_le_bytes(*count)).ok()?;
        // The count leaves the mark out.
        let (mark, buffer) = rest.split_first_chunk::<4>()?;
        if u32::from_le_bytes(*mark) != MARK {
            return None;
        }
        let buffer = Buffer(buffer.get(..count)?);
        Table::at(buffer, buffer.follow(0)?)
    }

    fn at(buffer: Buffer<'b>, at: usize) -> Option<Table<'b>> {
        let back = i32::from_le_bytes(buffer.bytes(at)?);
        let fields = usize::try_from(i64::try_from(at).ok()? - i64::from(back)).ok()?;
        let length = usize::from(u16::from_le_bytes(buffer.bytes(fields)?));
        buffer.0.get(fields..fields.checked_add(length)?)?;
        Some(Table {
            buffer,
            at,
            fields,
            length,
        })
    }

    /// Where the field in `slot` is, unless the file leaves it out.
    fn field(self, slot: usize) -> Option<usize> {
        let entry = 4 + slot * 2;
        if entry + 2 > self.length {
            return None;
        }
        match u16::from_le_bytes(self.buffer.bytes(self.fields + entry)?) {
            0 => None,
            offset => self.at.checked_add(usize::from(offset)),
        }
    }

    /// A switch, or a small whole number.
    pub(super) fn byte(self, slot: usize) -> Option<u8> {
        self.buffer.bytes::<1>(self.field(slot)?).map(|[byte]| byte)
    }

    /// Whether the switch in `slot` is on.
    pub(super) fn on(self, slot: usize, rest: bool) -> bool {
        self.byte(slot).map_or(rest, |byte| byte != 0)
    }

    /// A whole number.
    pub(super) fn whole(self, slot: usize) -> Option<u32> {
        self.buffer.word(self.field(slot)?)
    }

    /// A number, when it is finite.
    pub(super) fn number(self, slot: usize) -> Option<f64> {
        let number = f32::from_le_bytes(self.buffer.bytes(self.field(slot)?)?);
        number.is_finite().then_some(f64::from(number))
    }

    /// A table of its own.
    pub(super) fn table(self, slot: usize) -> Option<Table<'b>> {
        Table::at(self.buffer, self.buffer.follow(self.field(slot)?)?)
    }

    /// Where each entry of the list in `slot` is.
    fn list(self, slot: usize) -> Vec<usize> {
        let entries = || {
            let list = self.buffer.follow(self.field(slot)?)?;
            let count = usize::try_from(self.buffer.word(list)?).ok()?;
            let first = list.checked_add(4)?;
            self.buffer
                .0
                .get(first..first.checked_add(count.checked_mul(4)?)?)?;
            (count <= MOST).then(|| (0..count).map(|i| first + i * 4).collect())
        };
        entries().unwrap_or_default()
    }

    /// The tables in the list in `slot`.
    pub(super) fn tables(self, slot: usize) -> Vec<Table<'b>> {
        self.list(slot)
            .into_iter()
            .filter_map(|at| Table::at(self.buffer, self.buffer.follow(at)?))
            .collect()
    }

    /// The texts in the list in `slot`.
    pub(super) fn texts(self, slot: usize) -> Vec<&'b str> {
        self.list(slot)
            .into_iter()
            .filter_map(|at| self.string(self.buffer.follow(at)?))
            .collect()
    }

    /// A text.
    pub(super) fn text(self, slot: usize) -> Option<&'b str> {
        self.string(self.buffer.follow(self.field(slot)?)?)
    }

    fn string(self, at: usize) -> Option<&'b str> {
        let count = usize::try_from(self.buffer.word(at)?).ok()?;
        let first = at.checked_add(4)?;
        std::str::from_utf8(self.buffer.0.get(first..first.checked_add(count)?)?).ok()
    }

    /// The slots it has a field in.
    pub(super) fn slots(self) -> impl Iterator<Item = usize> {
        (0..self.length.saturating_sub(4) / 2).filter(move |slot| self.field(*slot).is_some())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/prproj/flat.rs"]
pub(crate) mod tests;
