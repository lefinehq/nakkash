//! Unit tests for `src/unpack.rs`: gzip streams whole, cut short, damaged
//! and larger than they may be.

use std::io::Write as _;

use flate2::Compression;
use flate2::write::GzEncoder;
use pretty_assertions::assert_eq;

use super::*;

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes).expect("memory");
    encoder.finish().expect("memory")
}

#[test]
fn unpacks_what_fits_and_no_more() {
    let file = gzip(b"twelve bytes");
    assert_eq!(gunzip(&file, 12).expect("it fits"), b"twelve bytes");
    let error = gunzip(&file, 11).expect_err("one byte too many");
    assert_eq!(error.message, "the file unpacks past 11 bytes");
}

#[test]
fn a_bomb_stops_at_the_limit() {
    // 64 MiB of zeros in some 64 KiB.
    let bomb = gzip(&vec![0; 64 << 20]);
    assert!(bomb.len() < 100 << 10);
    let error = gunzip(&bomb, 1 << 20).expect_err("past the limit");
    assert_eq!(error.message, "the file unpacks past 1048576 bytes");
}

#[test]
fn a_stream_cut_short_or_damaged_is_an_error() {
    let file = gzip(b"a project, long enough to have a middle");
    for cut in [2, 12, file.len() - 1] {
        let error = gunzip(&file[..cut], 1024).expect_err("cut short");
        assert_eq!(error.kind, Kind::Invalid);
        assert!(
            error
                .message
                .starts_with("the file's compressed data does not read"),
            "{}",
            error.message
        );
    }
    let mut damaged = file.clone();
    let checksum = file.len() - 8;
    damaged[checksum] ^= 0xFF;
    gunzip(&damaged, 1024).expect_err("another checksum");
}

#[test]
fn several_streams_in_one_file_are_one() {
    let file = [gzip(b"one "), gzip(b"two")].concat();
    assert_eq!(gunzip(&file, 64).expect("both"), b"one two");
}

#[test]
fn a_peek_takes_what_there_is() {
    let file = gzip(b"0123456789");
    assert_eq!(peek(&file, 4), b"0123");
    assert_eq!(peek(&file, 64), b"0123456789");
    assert_eq!(peek(&file[..5], 4), b"");
    assert_eq!(peek(b"no gzip", 4), b"");
}

#[test]
fn bytes_are_two_digits_each_in_any_case() {
    assert_eq!(hex("00fFa1"), Ok(vec![0, 255, 161]));
    assert_eq!(hex(""), Ok(Vec::new()));
    for damaged in ["0", "0g", "é", "+1"] {
        let error = hex(damaged).expect_err(damaged);
        assert_eq!(error.message, "its bytes are not in hexadecimal digits");
    }
}
