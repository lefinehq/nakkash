//! Unit tests for `src/compiled/mod.rs`: a compiled file reads back as it
//! was written, and anything else is refused with what is expected.

use pretty_assertions::assert_eq;

use super::*;
use crate::support::scratch;

/// A small build.
fn build() -> Compiled {
    Compiled {
        schema: CompiledSchema::V1,
        source: Source {
            commit: "c0ffee".to_owned(),
            changes: Some(Hex128(7)),
        },
        toolchain: "rustc 1.92.0".to_owned(),
        recipe: Hex128(1),
        link: vec!["-arch".to_owned(), "arm64".to_owned()],
        unreadable: vec!["x.o: a relocation".to_owned()],
        atoms: vec![Atom {
            names: vec!["_RNvCs1_1x1f".to_owned()],
            class: Class::Code,
            digest: Hex128(3),
            refs: vec![0],
        }],
        binary: Some(Hex128(5)),
    }
}

/// A compiled file written before it kept the binary's hash reads as one
/// that names no binary.
#[test]
fn a_compiled_file_without_a_binary_reads_as_naming_none() {
    let path = scratch("compiled-file-no-binary").join("base.compiled");
    let without = Compiled {
        binary: None,
        ..build()
    };
    without.write(&path).unwrap();
    let json = String::from_utf8(
        lz4_flex::decompress_size_prepended(&std::fs::read(&path).unwrap()).unwrap(),
    )
    .unwrap();
    assert!(!json.contains("binary"), "{json}");
    assert_eq!(Compiled::read(&path).unwrap().binary, None);
}

/// A binary's hash is read a chunk at a time: the same bytes give the
/// same hash, one changed byte past the first chunk another.
#[test]
fn a_binary_hash_reads_the_whole_file() {
    let dir = scratch("compiled-binary-hash");
    let bytes: Vec<u8> = (0..(3 << 20) + 17).map(|i: u32| (i % 251) as u8).collect();
    let (one, two) = (dir.join("one"), dir.join("two"));
    std::fs::write(&one, &bytes).unwrap();
    std::fs::write(&two, &bytes).unwrap();
    assert_eq!(binary_hash(&one).unwrap(), binary_hash(&two).unwrap());
    let mut changed = bytes;
    changed[(2 << 20) + 5] ^= 1;
    std::fs::write(&two, changed).unwrap();
    assert_ne!(binary_hash(&one).unwrap(), binary_hash(&two).unwrap());
}

#[test]
fn a_compiled_file_reads_back_as_written() {
    let path = scratch("compiled-file").join("base.compiled");
    build().write(&path).unwrap();
    assert_eq!(Compiled::read(&path).unwrap(), build());
}

#[test]
fn another_file_is_refused() {
    let dir = scratch("compiled-file-refused");
    let junk = dir.join("junk");
    fs::write(&junk, b"not lz4 at all").unwrap();
    let error = Compiled::read(&junk).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(error.expected.as_deref(), Some(EXPECTED));
    // Well compressed, of another form.
    let other = dir.join("other");
    fs::write(
        &other,
        lz4_flex::compress_prepend_size(br#"{"schema":"other"}"#),
    )
    .unwrap();
    assert_eq!(Compiled::read(&other).unwrap_err().kind, Kind::Invalid);
    let missing = Compiled::read(&dir.join("missing")).unwrap_err();
    assert_eq!(missing.kind, Kind::Io);
}
