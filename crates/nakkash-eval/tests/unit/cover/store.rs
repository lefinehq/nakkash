//! Unit tests for `src/cover/store.rs`: a coverage record reads back as
//! written, and a sample's file is read only as the record names it.

use nakkash_engine::record::Hex128;

use super::*;
use crate::profile::export::{read, tests::fixture};
use crate::profile::table::FnId;
use crate::profile::table::tests::roots;
use crate::profile::text::{parse, tests::fixture as profile};
use crate::rules::{MemMib, Threads};
use crate::support::scratch;

/// A coverage record of the toy, with no sample yet.
fn coverage() -> Coverage {
    let table = FunctionTable::from_export(
        &read(fixture("macos").as_bytes()).unwrap(),
        &roots("/build/toy"),
        &parse(&profile("macos")).unwrap(),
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
    let lines = [
        written.frames(&dir, "m009").unwrap_err(),
        written.frames(&dir, "m001").unwrap_err(),
        JobResult::read(&dir.join("m001.lz4")).unwrap_err(),
        Coverage::read(&dir).unwrap_err(),
    ]
    .map(|e| e.to_string().replace(&dir.display().to_string(), "<dir>"));
    insta::assert_snapshot!(lines.join("\n"));
}
