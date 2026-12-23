//! Unit tests for `src/prproj/flat.rs`, and the writer of the tables the
//! tests of what reads them use.

use pretty_assertions::assert_eq;
use proptest::prelude::*;

use super::*;

/// A field of a table being written.
#[derive(Clone)]
pub(crate) enum Field {
    Byte(u8),
    Whole(u32),
    Number(f32),
    Text(&'static str),
    Table(Vec<(usize, Field)>),
    Tables(Vec<Vec<(usize, Field)>>),
    Texts(Vec<&'static str>),
}

/// Writes `fields` as a table at the end of `buffer` and gives its place.
fn put(buffer: &mut Vec<u8>, fields: &[(usize, Field)]) -> usize {
    let slots = fields.iter().map(|(slot, _)| slot + 1).max().unwrap_or(0);
    let length = 4 + slots * 2;
    let list = buffer.len();
    buffer.extend((length as u16).to_le_bytes());
    buffer.extend(((4 + fields.len() * 4) as u16).to_le_bytes());
    buffer.resize(list + length, 0);
    let table = buffer.len();
    buffer.extend(((table - list) as i32).to_le_bytes());
    for (i, (slot, _)) in fields.iter().enumerate() {
        let entry = list + 4 + slot * 2;
        buffer[entry..entry + 2].copy_from_slice(&((4 + i * 4) as u16).to_le_bytes());
    }
    buffer.resize(table + 4 + fields.len() * 4, 0);
    for (i, (_, field)) in fields.iter().enumerate() {
        let at = table + 4 + i * 4;
        let word = match field {
            Field::Byte(byte) => u32::from(*byte),
            Field::Whole(whole) => *whole,
            Field::Number(number) => number.to_bits(),
            Field::Text(text) => (put_text(buffer, text) - at) as u32,
            Field::Table(fields) => (put(buffer, fields) - at) as u32,
            Field::Tables(tables) => {
                (put_list(buffer, tables, |buffer, table| put(buffer, table)) - at) as u32
            }
            Field::Texts(texts) => {
                (put_list(buffer, texts, |buffer, text| put_text(buffer, text)) - at) as u32
            }
        };
        buffer[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    table
}

fn put_text(buffer: &mut Vec<u8>, text: &str) -> usize {
    let at = buffer.len();
    buffer.extend((text.len() as u32).to_le_bytes());
    buffer.extend(text.as_bytes());
    at
}

fn put_list<T>(
    buffer: &mut Vec<u8>,
    entries: &[T],
    write: impl Fn(&mut Vec<u8>, &T) -> usize,
) -> usize {
    let at = buffer.len();
    buffer.extend((entries.len() as u32).to_le_bytes());
    buffer.resize(at + 4 + entries.len() * 4, 0);
    for (i, entry) in entries.iter().enumerate() {
        let link = at + 4 + i * 4;
        let to = write(buffer, entry);
        buffer[link..link + 4].copy_from_slice(&((to - link) as u32).to_le_bytes());
    }
    at
}

/// A packed value whose root table has `fields`.
pub(crate) fn blob(fields: &[(usize, Field)]) -> Vec<u8> {
    let mut buffer = vec![0; 4];
    let root = put(&mut buffer, fields);
    buffer[..4].copy_from_slice(&(root as u32).to_le_bytes());
    let mut blob = (buffer.len() as u64).to_le_bytes().to_vec();
    blob.extend(MARK.to_le_bytes());
    blob.extend(buffer);
    blob
}

/// A table with one field of each kind.
fn sample() -> Vec<u8> {
    blob(&[
        (0, Field::Byte(1)),
        (1, Field::Whole(70_000)),
        (2, Field::Number(1.5)),
        (4, Field::Text("words")),
        (5, Field::Table(vec![(1, Field::Byte(7))])),
        (
            6,
            Field::Tables(vec![vec![(0, Field::Number(0.25))], vec![]]),
        ),
        (7, Field::Texts(vec!["a", "bc"])),
    ])
}

#[test]
fn reads_each_kind_of_field() {
    let blob = sample();
    let table = Table::root(&blob).expect("a table");
    assert_eq!(table.byte(0), Some(1));
    assert!(table.on(0, false));
    assert_eq!(table.whole(1), Some(70_000));
    assert_eq!(table.number(2), Some(1.5));
    assert_eq!(table.text(4), Some("words"));
    assert_eq!(table.table(5).and_then(|inner| inner.byte(1)), Some(7));
    let listed: Vec<_> = table.tables(6).iter().map(|t| t.number(0)).collect();
    assert_eq!(listed, [Some(0.25), None]);
    assert_eq!(table.texts(7), ["a", "bc"]);
}

#[test]
fn a_field_left_out_has_its_default() {
    let blob = sample();
    let table = Table::root(&blob).expect("a table");
    for slot in [3, 99] {
        assert_eq!(table.byte(slot), None);
        assert!(table.on(slot, true));
        assert_eq!(table.text(slot), None);
        assert!(table.tables(slot).is_empty());
    }
    let slots: Vec<usize> = table.slots().collect();
    assert_eq!(slots, [0, 1, 2, 4, 5, 6, 7]);
}

#[test]
fn a_blob_without_the_mark_is_no_table() {
    let mut blob = sample();
    blob[8] ^= 1;
    assert!(Table::root(&blob).is_none());
    assert!(Table::root(&[]).is_none());
}

#[test]
fn a_list_longer_than_its_file_is_empty() {
    let mut blob = blob(&[(0, Field::Texts(vec!["a"]))]);
    let at = blob.len() - 4 - 1 - 4 - 4;
    assert_eq!(blob[at..at + 4], 1_u32.to_le_bytes());
    blob[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let table = Table::root(&blob).expect("a table");
    assert!(table.texts(0).is_empty());
}

proptest! {
    /// Whatever the bytes, every read stays inside them.
    #[test]
    fn damaged_tables_never_panic(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..6),
        cut in any::<prop::sample::Index>(),
    ) {
        let mut blob = sample();
        for (at, byte) in changes {
            let at = at.index(blob.len());
            blob[at] = byte;
        }
        blob.truncate(cut.index(blob.len()) + 1);
        if let Some(table) = Table::root(&blob) {
            for slot in 0..12 {
                let _ = (table.byte(slot), table.whole(slot), table.number(slot), table.text(slot));
                let _ = (table.table(slot).map(|t| t.slots().count()), table.tables(slot), table.texts(slot));
            }
        }
    }
}
