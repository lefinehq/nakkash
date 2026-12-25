//! Unit tests for `src/drp/table.rs`, on tables written by hand.

use pretty_assertions::assert_eq;
use proptest::prelude::*;

use super::super::tests::{Entry, table};
use super::*;

#[test]
fn every_kind_of_value_reads_or_is_passed_over() {
    let mut bytes = table(&[
        ("on", Entry::Bool(true)),
        ("words", Entry::Text("Çay")),
        ("run", Entry::Bytes(b"ab")),
        ("several", Entry::Texts(&["a", "b"])),
        ("count", Entry::Number(7)),
        ("long", Entry::Kind(4)),
    ]);
    bytes.extend((-3_i64).to_be_bytes());
    let mut real = table(&[("real", Entry::Kind(6))]);
    real.extend(2.5_f64.to_be_bytes());
    let read = entries(&bytes).expect("reads");
    assert_eq!(read["on"], Kept::Other);
    assert_eq!(read["words"], Kept::Text("Çay".to_owned()));
    assert_eq!(read["run"], Kept::Bytes(b"ab"));
    assert_eq!(read["several"], Kept::Other);
    assert_eq!(read["count"], Kept::Number(7));
    assert_eq!(read["long"], Kept::Number(-3));
    assert_eq!(entries(&real).expect("reads")["real"], Kept::Real(2.5));
}

#[test]
fn a_length_of_all_ones_is_nothing() {
    let mut bytes = table(&[("words", Entry::Kind(10))]);
    bytes.extend(u32::MAX.to_be_bytes());
    let read = entries(&bytes).expect("reads");
    assert_eq!(read["words"], Kept::Text(String::new()));
}

#[test]
fn a_length_past_the_end_is_cut_short() {
    for kind in [10, 11, 12] {
        let mut bytes = table(&[("x", Entry::Kind(kind))]);
        bytes.extend((u32::MAX - 1).to_be_bytes());
        assert_eq!(entries(&bytes), Err("it is cut short".to_owned()), "{kind}");
    }
}

proptest! {
    #[test]
    fn any_bytes_end(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = entries(&bytes);
        let _ = entries(&[&[0, 0, 0, 1, 0, 0, 0, 9][..], &bytes].concat());
    }
}
