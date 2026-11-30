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
    }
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
