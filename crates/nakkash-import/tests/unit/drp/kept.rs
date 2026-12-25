//! Unit tests for `src/drp/kept.rs`, on tables written by hand.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::super::tests::{Entry, packed, stored, table};
use super::*;

const LEFT: Left = Left {
    bytes: 1 << 20,
    values: 1000,
};

/// Why `packed` does not read.
fn refused(packed: &[u8]) -> String {
    let error = versions(packed, &mut { LEFT }).expect_err("refused");
    assert_eq!(error.kind, Kind::Invalid);
    error.message
}

/// Why the table `bytes` does not read.
fn damage(bytes: &[u8]) -> String {
    let message = refused(&stored(bytes, u32::to_be_bytes));
    let start = "the table of compositions does not read: ";
    message.strip_prefix(start).expect("its start").to_owned()
}

#[test]
fn the_compositions_are_in_the_order_of_their_numbers() {
    let table = table(&[
        ("1_data", Entry::Bytes(b"two")),
        ("1_name", Entry::Text("Second")),
        ("0_mediaIdList", Entry::Texts(&["a", "b"])),
        ("0_locked", Entry::Bool(true)),
        ("0_data", Entry::Bytes(b"one")),
        ("count", Entry::Number(2)),
    ]);
    let read = versions(&stored(&table, u32::to_be_bytes), &mut { LEFT }).expect("reads");
    assert_eq!(
        read,
        [
            (String::new(), b"one".to_vec()),
            ("Second".to_owned(), b"two".to_vec())
        ]
    );
}

#[test]
fn a_number_larger_than_the_table_ends() {
    let table = table(&[("count", Entry::Number(u32::MAX - 1))]);
    let read = versions(&stored(&table, u32::to_be_bytes), &mut { LEFT });
    assert_eq!(read, Ok(Vec::new()));
}

#[test]
fn a_damaged_table_says_what_is_wrong() {
    assert_eq!(
        refused(b"\0\0"),
        "the table of compositions does not read: it is cut short"
    );
    assert_eq!(damage(&[]), "it is cut short");
    assert_eq!(damage(&[0, 0, 0, 9]), "format 9 of it is not known");
    let whole = table(&[("count", Entry::Number(1)), ("0_data", Entry::Bytes(b"x"))]);
    for end in 0..whole.len() {
        assert_eq!(damage(&whole[..end]), "it is cut short", "{end}");
    }
    let many = [1_u32.to_be_bytes(), 200_000_u32.to_be_bytes()].concat();
    assert_eq!(damage(&many), "it says it has 200000 entries");
    assert_eq!(
        damage(&table(&[("0_data", Entry::Bytes(b"x"))])),
        "it does not say how many it holds"
    );
    assert_eq!(
        damage(&table(&[("odd", Entry::Kind(77))])),
        "`odd` in it is of kind 77, which is not known"
    );
}

#[test]
fn what_unpacks_is_held_to_what_it_says_and_to_what_is_left() {
    let mut wrong = stored(b"four", u32::to_be_bytes);
    wrong[3] = 9;
    assert_eq!(
        refused(&wrong),
        "the table of compositions does not read: it unpacks to 4 bytes and says 9"
    );
    wrong[3] = 1;
    assert_eq!(
        refused(&wrong),
        "the table of compositions does not read: it unpacks to 2 bytes and says 1"
    );
    wrong[0] = 0x7F;
    assert_eq!(
        refused(&wrong),
        "the project's compositions unpack past 256 MiB"
    );
    let mut cut = stored(&[7; 500], u32::to_be_bytes);
    cut.truncate(8);
    assert!(refused(&cut).starts_with("its compressed data does not read: "));
}

#[rstest]
#[case::packed(packed(
    "Composition { GlobalRange = { 0, 9 }, Compressed = true, }",
    "{ A = Background { } }"
))]
#[case::plain(b"Composition { GlobalRange = { 0, 9 }, Tools = { A = Background { } } }\0".to_vec())]
#[case::bare(b"Composition { GlobalRange = { 0, 9 }, Tools = { A = Background { } } }".to_vec())]
fn a_composition_reads_with_its_tools_packed_or_not(#[case] data: Vec<u8>) {
    let mut left = LEFT;
    let read = composition(&data, &mut left).expect("reads");
    assert_eq!(read.global_range, Some([0.0, 9.0]));
    assert_eq!(read.tools[0].name, "A");
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    assert!(left.values < LEFT.values);
}

#[test]
fn compositions_share_how_many_values_they_hold() {
    let data = packed(
        "Composition { }",
        "{ A = Background { }, B = Background { } }",
    );
    let mut left = Left { values: 7, ..LEFT };
    composition(&data, &mut left).expect("the first reads");
    let error = composition(&data, &mut left).expect_err("no more");
    assert!(error.message.contains("values"), "{}", error.message);
}

proptest! {
    #[test]
    fn any_bytes_end(bytes in prop::collection::vec(any::<u8>(), 0..200), at in 0_usize..60, byte: u8) {
        let _ = super::super::table::entries(&bytes);
        let _ = versions(&bytes, &mut { LEFT });
        let _ = composition(&bytes, &mut { LEFT });
        let mut table = table(&[("count", Entry::Number(1)), ("0_name", Entry::Text("A")), ("0_data", Entry::Bytes(b"{ }"))]);
        if let Some(place) = table.get_mut(at) {
            *place = byte;
        }
        let _ = versions(&stored(&table, u32::to_be_bytes), &mut { LEFT });
    }
}
