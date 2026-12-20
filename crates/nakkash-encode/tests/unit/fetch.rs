//! Unit tests for `src/fetch.rs`.

use std::io::Write;

use pretty_assertions::assert_eq;

use super::*;

fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::best());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn an_archive_unpacks_to_its_one_file() {
    let library = b"\x7fELF and the rest".repeat(50);
    assert_eq!(
        unpack(&packed(&library), library.len() as u64).unwrap(),
        library
    );
}

#[test]
fn an_archive_is_read_no_further_than_one_byte_past_the_pinned_size() {
    let library = vec![7u8; 4096];
    assert_eq!(unpack(&packed(&library), 100).unwrap().len(), 101);
}

#[test]
fn bytes_of_another_hash_are_refused() {
    let err = check(b"abc", &"0".repeat(64), "the library").unwrap_err();
    assert_eq!(err.kind, Kind::Invalid);
    assert!(
        err.message
            .contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        "{}",
        err.message
    );
    check(
        b"abc",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "the library",
    )
    .unwrap();
}
