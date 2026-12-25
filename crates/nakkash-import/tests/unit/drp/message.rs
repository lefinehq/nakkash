//! Unit tests for `src/drp/message.rs`, on messages written by hand.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;
use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use super::super::test_support::{self as kept, Value};
use super::*;

const LEFT: Left = Left {
    bytes: 1 << 20,
    values: 0,
};

fn damaged(bytes: &[u8]) -> String {
    match unpack(bytes, &mut { LEFT }) {
        Err(Unread::Damaged(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_message_reads_packed_or_not_and_counts() {
    let bytes = kept::message(&[(1, Value::Number(300)), (2, Value::Real(0.5))]);
    for kept in [kept::plain(&bytes), kept::packed(&bytes)] {
        let mut left = LEFT;
        assert_eq!(unpack(&kept, &mut left), Ok(bytes.clone()));
        assert_eq!(left.bytes, LEFT.bytes - bytes.len());
        // More after it is not its own.
        let more = [&kept[..], b"more"].concat();
        assert_eq!(unpack(&more, &mut { LEFT }), Ok(bytes.clone()));
    }
    assert_eq!(
        unpack(&[0, 0, 0, 2, 0, 0, 0, 0], &mut { LEFT }),
        Ok(Vec::new())
    );
}

#[test]
fn a_damaged_one_says_what_is_wrong() {
    let whole = kept::packed(b"\x08\x01");
    for end in 0..whole.len() {
        assert_eq!(damaged(&whole[..end]), "it is cut short", "{end}");
    }
    assert_eq!(damaged(&[0, 0, 0, 7, 0]), "format 7 is not known");
    assert_eq!(
        damaged(&[0, 0, 0, 2, 0, 0, 0, 1, 0x82]),
        "its mark 130 is not known"
    );
    let mut noise = whole;
    noise[9] ^= 0xFF;
    assert!(damaged(&noise).starts_with("its compressed data does not read: "));
}

#[rstest]
#[case::plain(kept::plain(&[0; 2000]))]
#[case::packed(kept::packed(&[0; 2000]))]
fn it_unpacks_no_further_than_what_is_left(#[case] kept: Vec<u8>) {
    let mut left = Left {
        bytes: 1999,
        ..LEFT
    };
    assert_eq!(unpack(&kept, &mut left), Err(Unread::Spent));
    assert_eq!(left.bytes, 1999);
    left.bytes = 2000;
    assert!(unpack(&kept, &mut left).is_ok());
}

#[test]
fn a_small_one_that_grows_is_held_to_the_bound() {
    let zeros = vec![0; MAX_BYTES + 1];
    let small = compress_to_vec(&zeros[..], CompressionLevel::Fastest);
    assert!(small.len() < zeros.len() / 100, "{}", small.len());
    let size = u32::try_from(small.len() + 1).expect("short");
    let kept = [
        &2_u32.to_be_bytes()[..],
        &size.to_be_bytes(),
        &[0x81],
        &small,
    ]
    .concat();
    let mut left = Left {
        bytes: usize::MAX,
        ..LEFT
    };
    assert_eq!(unpack(&kept, &mut left), Err(Unread::Spent));
}

#[test]
fn a_frame_that_asks_for_a_large_window_is_refused() {
    // Its header alone: a window of 2^41 bytes.
    let header = [0x28, 0xB5, 0x2F, 0xFD, 0x00, 0xF8, 0x01, 0x00, 0x00];
    let kept = [&[0, 0, 0, 2, 0, 0, 0, 10, 0x81][..], &header].concat();
    assert!(damaged(&kept).starts_with("its compressed data does not read: "));
}

#[test]
fn fields_are_found_by_number() {
    let inner = kept::message(&[(3, Value::Bytes(b"in".to_vec()))]);
    let bytes = kept::message(&[
        (1, Value::Number(u64::MAX)),
        (2, Value::Bytes(inner)),
        (2, Value::Number(5)),
        (20, Value::Real(1.5)),
    ]);
    let message = Message::read(&bytes).expect("reads");
    assert_eq!(message.number(1), Some(u64::MAX));
    assert_eq!(
        message.inside(2).and_then(|m| m.text(3)).as_deref(),
        Some("in")
    );
    assert_eq!(message.all(2).count(), 2);
    assert_eq!(message.field(20), Some(Field::Real(1.5)));
    assert_eq!(message.number(20), None);
    assert_eq!(message.text(1), None);
    assert_eq!(message.field(4), None);
    // Four bytes, which are passed over.
    let four = Message::read(&[0x0D, 1, 2, 3, 4, 0x10, 9]).expect("reads");
    assert_eq!(four.number(2), Some(9));
}

#[rstest]
#[case::a_number_that_goes_on(&[0x08, 0x80])]
#[case::a_number_without_end(&[0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 1])]
#[case::bytes_past_the_end(&[0x0A, 9, 1])]
#[case::a_real_cut_short(&[0x09, 1])]
#[case::a_way_that_is_not_known(&[0x0B])]
fn what_is_no_message_reads_as_none(#[case] bytes: &[u8]) {
    assert_eq!(Message::read(bytes), None);
}

proptest! {
    #[test]
    fn any_bytes_end(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = unpack(&bytes, &mut { LEFT });
        let _ = Message::read(&bytes);
        let _ = unpack(&kept::plain(&bytes), &mut { LEFT });
        let size = (bytes.len() + 5) as u32;
        let frame = [&2_u32.to_be_bytes()[..], &size.to_be_bytes(), &[0x81, 0x28, 0xB5, 0x2F, 0xFD], &bytes].concat();
        let _ = unpack(&frame, &mut { LEFT });
    }
}
