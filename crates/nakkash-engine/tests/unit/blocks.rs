//! Unit tests for `src/blocks.rs`: the poison byte `NAKKASH_CLOBBER`
//! names, and what a value that names none is.

use rstest::rstest;

use super::*;

/// `1` is the byte of all ones; anything else is read as a hex byte.
#[rstest]
#[case::on("1", 0xFF)]
#[case::all_ones("ff", 0xFF)]
#[case::all_ones_upper("FF", 0xFF)]
#[case::below_half("7f", 0x7F)]
#[case::leading_zero("01", 0x01)]
#[case::spaces_around(" 7f\n", 0x7F)]
fn a_clobber_value_names_its_poison_byte(#[case] value: &str, #[case] byte: u8) {
    assert_eq!(poison_named(value), Ok(byte));
}

/// A value that names no byte is refused with the parser's reason.
#[rstest]
#[case::empty("", "cannot parse integer from empty string")]
#[case::past_a_byte("100", "number too large to fit in target type")]
#[case::not_hex("yes", "invalid digit found in string")]
#[case::negative("-1", "invalid digit found in string")]
#[case::prefixed("0xff", "invalid digit found in string")]
#[case::was_true_before("true", "invalid digit found in string")]
#[case::zero(
    "0",
    "zero is the byte zeroed memory holds, so poison of it shows nothing"
)]
#[case::zero_in_two_digits(
    "00",
    "zero is the byte zeroed memory holds, so poison of it shows nothing"
)]
fn a_clobber_value_that_names_no_byte_is_refused(#[case] value: &str, #[case] reason: &str) {
    let refused = poison_named(value).expect_err(value);
    assert_eq!(refused.to_string(), reason);
}

/// Twice the frames drawn at once, never none.
#[rstest]
#[case::one_thread(1, 2)]
#[case::ten(10, 20)]
#[case::none_known(0, 2)]
fn blocks_go_stale_after_two_rounds_of_frames(#[case] threads: usize, #[case] ticks: u64) {
    assert_eq!(stale_ticks(threads), ticks);
}
