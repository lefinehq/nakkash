//! Unit tests for `src/cover/store.rs`: a coverage record reads back as
//! written, and a sample's file is read only as the record names it.

use nakkash_engine::record::Hex128;
use nakkash_profile::export::read;
use nakkash_profile::text::parse;

use super::*;
use crate::profile::table::FnId;
use crate::profile::table::tests::{roots, toy};
use crate::rules::{MemMib, Threads};
use crate::support::{export_fixture as fixture, profile_fixture as profile, scratch};

/// A coverage record of the toy, with no sample yet.
fn coverage() -> Coverage {
    let table = FunctionTable::from_export(
        &read(fixture("macos").as_bytes()).unwrap(),
        &roots("/build/toy"),
        &parse(&profile("macos")).unwrap(),
        &toy(),
    )
    .unwrap();
    Coverage {
        schema: CoverageSchema::V1,
        base: Build {
            commit: Some("c0ffee".to_owned()),
            tree: None,
            profile: "release".to_owned(),
        },
        platform: Platform {
            target: "aarch64-macos".to_owned(),
            simd: "neon".to_owned(),
            system: None,
            codegen: None,
        },
        conditions: vec![Condition {
            threads: Threads::One,
            mem_mib: MemMib::Default,
        }],
        production_threads: 10,
        phases: false,
        table,
        source: CoverageSource::Counters,
        samples: BTreeMap::new(),
    }
}

/// `count` frames, each having run function `index`.
fn frames(count: usize) -> Vec<FrameCoverage> {
    (0..count)
        .map(|index| FrameCoverage {
            index,
            conditions: vec![Phases {
                prepare: Executed::default(),
                draw: Executed(vec![(FnId(u32::try_from(index).unwrap()), 1)]),
            }],
        })
        .collect()
}

#[test]
fn a_coverage_record_reads_back_as_written() {
    let dir = scratch("store-roundtrip");
    let mut written = coverage();
    written.write_sample(&dir, "m001", &frames(3)).unwrap();
    written.write(&dir).unwrap();
    let read = Coverage::read(&dir).unwrap();
    assert_eq!(read.samples, written.samples);
    assert_eq!(read.table, written.table);
    assert_eq!(read.frames(&dir, "m001").unwrap(), frames(3));
    assert!(!dir.join("m001.lz4.tmp").exists() && !dir.join("coverage.json.tmp").exists());
}

#[test]
fn a_sample_file_of_other_frames_is_refused() {
    let dir = scratch("store-order");
    let mut written = coverage();
    let mut shuffled = frames(2);
    shuffled.swap(0, 1);
    written.write_sample(&dir, "m001", &shuffled).unwrap();
    let error = written.frames(&dir, "m001").unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.path_text(),
        Some(dir.join("m001.lz4").display().to_string())
    );
    let error = written.frames(&dir, "m009").unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.expected.as_deref(),
        Some("a sample of the base record")
    );
}

/// A sample file naming a function past the table is refused.
#[test]
fn a_sample_file_of_functions_past_the_table_is_refused() {
    let dir = scratch("store-past");
    let mut written = coverage();
    let functions = u32::try_from(written.table.functions().len()).unwrap();
    let mut frames = frames(1);
    frames[0].conditions[0].prepare = Executed(vec![(FnId(functions), 1)]);
    written.write_sample(&dir, "m001", &frames).unwrap();
    let error = written.frames(&dir, "m001").unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.expected.as_deref(),
        Some("functions of the coverage record's table")
    );
}

/// A packed file whose size prefix is more than LZ4 can expand its bytes
/// to is refused before anything of that size is made.
#[test]
fn a_size_past_what_lz4_can_make_is_refused() {
    let dir = scratch("store-size");
    let path = dir.join("job.lz4");
    let mut bytes = u32::MAX.to_le_bytes().to_vec();
    bytes.extend_from_slice(b"\x10a");
    std::fs::write(&path, &bytes).unwrap();
    let error = JobResult::read(&path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(error.message.contains("more than LZ4 can make"), "{error}");
}

/// Each error text a coverage record's files are refused with, pinned once.
#[test]
fn store_error_messages() {
    let dir = scratch("store-messages");
    let mut written = coverage();
    written.write_sample(&dir, "m001", &frames(1)).unwrap();
    std::fs::write(dir.join("m001.lz4"), b"not lz4").unwrap();
    written.samples.get_mut("m001").unwrap().hash = Hex128(nakkash_hash::content_hash(
        "nakkash.eval.coverage",
        b"not lz4",
    ));
    // Too short to say its size.
    let short = dir.join("short.lz4");
    std::fs::write(&short, b"ab").unwrap();
    let lines = [
        written.frames(&dir, "m009").unwrap_err(),
        written.frames(&dir, "m001").unwrap_err(),
        JobResult::read(&dir.join("m001.lz4")).unwrap_err(),
        JobResult::read(&short).unwrap_err(),
        Coverage::read(&dir).unwrap_err(),
    ]
    .map(|e| e.to_string().replace(&dir.display().to_string(), "<dir>"));
    insta::assert_snapshot!(lines.join("\n"));
}

proptest::proptest! {
    /// Any bytes, as a job's result or as a sample's file its record
    /// names, read or are refused; the readers never panic.
    #[test]
    fn never_panicking_coverage_readers(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..256)) {
        let dir = scratch("store-fuzz");
        let path = dir.join("m001.lz4");
        std::fs::write(&path, &bytes).unwrap();
        let _ = JobResult::read(&path);
        let mut record = coverage();
        record.samples.insert("m001".to_owned(), CoverageFile {
            file: "m001.lz4".to_owned(),
            hash: Hex128(nakkash_hash::content_hash(PIN, &bytes)),
        });
        let _ = record.frames(&dir, "m001");
    }

    /// Text near the form, packed: the readers go past LZ4 into JSON.
    #[test]
    fn never_panicking_coverage_readers_near_the_form(text in r#"\[?\{?("index"|"conditions"|"prepare"|"draw"|[0-9]{1,3}|[\[\]{}:,])*"#) {
        let dir = scratch("store-fuzz-text");
        let path = dir.join("m001.lz4");
        let bytes = lz4_flex::compress_prepend_size(text.as_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let _ = JobResult::read(&path);
        let mut record = coverage();
        record.samples.insert("m001".to_owned(), CoverageFile {
            file: "m001.lz4".to_owned(),
            hash: Hex128(nakkash_hash::content_hash(PIN, &bytes)),
        });
        let _ = record.frames(&dir, "m001");
    }
}
