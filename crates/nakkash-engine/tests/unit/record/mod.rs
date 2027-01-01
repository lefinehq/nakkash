//! Unit tests for `src/record/mod.rs`: the wording of every record error,
//! pinned once, and the scratch folders and records the record's tests use.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::Image;
use crate::diff::{Error, FrameDiff};

/// A record of frame `index` that names the hashes of `drawn`, its other
/// values zero.
pub(crate) fn named(index: usize, drawn: &Drawn) -> FrameRecord {
    let (width, height) = (drawn.ours.width(), drawn.ours.height());
    let file = format!("f{:04}.png", index + 1);
    FrameRecord {
        index,
        file: file.clone(),
        time: 0.0,
        ours: Hex128(0),
        bare: Hex128(0),
        shown: drawn.shown.as_ref().map(|_| Hex128(0)),
        ours_pixels: pixels_hash(&drawn.ours),
        coverage: mask_hash(&drawn.coverage, width, height),
        shown_mask: (drawn.shown.as_ref()).map(|mask| mask_hash(mask, width, height)),
        diff: FrameDiff {
            file,
            time: 0.0,
            content: Error::default(),
            drawn: Error::default(),
            union: Error::default(),
        },
        ms: Times::default(),
    }
}

/// The path of the scratch folder for `name` in the running test, made or
/// not. It holds the test's thread name, which the test harness sets to the
/// test's full name with its case, so two cases of one test that pass the
/// same `name` never share a folder when tests run as threads of one process.
pub(crate) fn scratch_path(name: &str) -> PathBuf {
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("main").replace("::", ".");
    std::env::temp_dir().join(format!(
        "nakkash-record-{}-{test}-{name}",
        std::process::id()
    ))
}

/// What `value` writes, as JSON: how the tests compare records and
/// platforms, which have no `==`, since an unknown system must never equal
/// another ([`Platform::unlike`]).
pub(crate) fn as_json<T: serde::Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).expect("a record writes as JSON")
}

/// A scratch folder for the record test `name`, empty.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = scratch_path(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create a scratch folder");
    dir
}

/// A quota with room for any record a test writes: a gibibyte, which the
/// scratch folder's file system holds.
pub(crate) fn room() -> Quota {
    Quota::within(&std::env::temp_dir(), 1 << 30).expect("a gibibyte free")
}

/// A 3 by 2 frame with a shown mask.
fn frame() -> Drawn {
    Drawn {
        ours: Image::new(3, 2, vec![7; 24]).unwrap(),
        coverage: vec![true; 6],
        shown: Some(vec![false; 6]),
    }
}

/// Writes [`frame`] as frame 0 of `dir`.
fn fresh(dir: &Path) {
    write_frame(dir, 0, &frame(), &room()).unwrap();
}

/// The error of reading frame 0 of `dir`, freshly written, then rewritten
/// by `damage`.
fn damaged(dir: &Path, file: &str, damage: impl FnOnce(&mut Vec<u8>)) -> String {
    fresh(dir);
    let path = dir.join(file);
    let mut bytes = fs::read(&path).unwrap();
    damage(&mut bytes);
    fs::write(&path, bytes).unwrap();
    read_frame(dir, &named(0, &frame()), 3, 2)
        .unwrap_err()
        .to_string()
}

/// The error of reading a record in `dir` whose one frame `change`
/// changes.
fn disagreeing(dir: &Path, change: impl FnOnce(&mut FrameRecord)) -> String {
    let mut frame = named(0, &frame());
    change(&mut frame);
    let record = SampleRecord {
        schema: Schema::V1,
        sample: "m001".to_owned(),
        platform: Platform::current(),
        build: Build {
            commit: None,
            tree: None,
            profile: "debug".to_owned(),
        },
        entry: Hex128(0),
        scene: Hex128(0x5ce),
        replay: Hex128(0x7e9),
        frames: vec![frame],
    };
    write_sample(dir, &record, &room()).unwrap();
    read_sample(dir).unwrap_err().to_string()
}

#[test]
fn every_error_message() {
    let dir = scratch("errors");
    let narrow = Drawn {
        ours: Image::new(3, 2, vec![0; 24]).unwrap(),
        coverage: vec![true; 5],
        shown: None,
    };
    let errors = [
        ("hash", "ABC".parse::<Hex128>().unwrap_err().to_string()),
        (
            "not a pixel file",
            damaged(&dir, "f0000.cov", |b| b[0] = b'N'),
        ),
        (
            "other kind",
            damaged(&dir, "f0000.ours.lz4", |b| {
                *b = fs::read(dir.join("f0000.cov")).unwrap()
            }),
        ),
        ("other size", {
            fresh(&dir);
            read_frame(&dir, &named(0, &frame()), 2, 3)
                .unwrap_err()
                .to_string()
        }),
        (
            "other run",
            damaged(&dir, "f0000.cov", |b| {
                let other = scratch("errors-other");
                let mut drawn = frame();
                drawn.coverage = vec![false; 6];
                write_frame(&other, 0, &drawn, &room()).unwrap();
                *b = fs::read(other.join("f0000.cov")).unwrap();
            }),
        ),
        (
            "payload hash",
            damaged(&dir, "f0000.shown", |b| *b.last_mut().unwrap() ^= 1),
        ),
        (
            "damaged payload",
            damaged(&dir, "f0000.ours.lz4", |b| {
                let hash = named(0, &frame()).ours_pixels;
                *b = pixels::tests::with_header(pixels::Content::Pixels, hash, &[1, 2, 3])
            }),
        ),
        (
            "decoded",
            damaged(&dir, "f0000.ours.lz4", |b| {
                let hash = named(0, &frame()).ours_pixels;
                let other = pixels::tests::compressed(&[0; 24]);
                *b = pixels::tests::with_header(pixels::Content::Pixels, hash, &other)
            }),
        ),
        (
            "mask of another size",
            write_frame(&dir, 1, &narrow, &room())
                .unwrap_err()
                .to_string(),
        ),
        ("record", {
            fs::write(dir.join(RECORD), "{}").unwrap();
            read_sample(&dir).unwrap_err().to_string()
        }),
        ("index", disagreeing(&dir, |f| f.index = 1)),
        ("file", disagreeing(&dir, |f| f.file = "x.png".to_owned())),
        ("time", disagreeing(&dir, |f| f.time = 0.04)),
        ("run", {
            fs::write(dir.join(run::tests::REPORT), "{}").unwrap();
            FidelityRun::read(&dir.join(run::tests::REPORT))
                .unwrap_err()
                .to_string()
        }),
        ("run frame", {
            let mut report = run::tests::report();
            if let Some(SampleRun::Measured { frames, .. }) = report.samples.get_mut("m001") {
                frames[1].frame.index = 0;
            }
            report.write(&dir.join(run::tests::REPORT)).unwrap();
            FidelityRun::read(&dir.join(run::tests::REPORT))
                .unwrap_err()
                .to_string()
        }),
        ("plan", {
            fs::write(dir.join(PLAN), "{}").unwrap();
            FramePlan::read(&dir).unwrap_err().to_string()
        }),
        ("plan frame", {
            let mut plan = plan::tests::plan();
            plan.frames[1].index = 0;
            plan.write(&dir).unwrap();
            FramePlan::read(&dir).unwrap_err().to_string()
        }),
        ("failed", {
            fs::write(
                dir.join(FAILED),
                r#"{"Measured":{"entry":"0000000000000000000000000000feed","frames":[]}}"#,
            )
            .unwrap();
            read_failed(&dir).unwrap_err().to_string()
        }),
        ("plan and record", {
            // The record written by the cases above, and the plan of the case
            // before.
            open_replay(&dir).unwrap_err().to_string()
        }),
        (
            "prepare into a record",
            begin_plan(&dir).unwrap_err().to_string(),
        ),
        ("plan names", {
            let planned = dir.join("planned");
            fs::create_dir_all(&planned).unwrap();
            plan::tests::plan().write(&planned).unwrap();
            replay::tests::replay().write(&planned, &room()).unwrap();
            open_replay(&planned).unwrap_err().to_string()
        }),
        ("record into a plan", {
            begin_recording(&dir.join("planned"), None)
                .unwrap_err()
                .to_string()
        }),
        ("draws", {
            fs::write(dir.join(DRAWS), "{}").unwrap();
            FrameDraws::read(&dir).unwrap_err().to_string()
        }),
        ("draws order", {
            let drawn = dir.join("drawn");
            fs::create_dir_all(&drawn).unwrap();
            let mut out_of_order = draws::tests::draws();
            out_of_order.frames.swap(0, 1);
            out_of_order.write(&drawn, &room()).unwrap();
            FrameDraws::read(&drawn).unwrap_err().to_string()
        }),
        ("draws shown", {
            let drawn = dir.join("drawn");
            let mut unmasked = draws::tests::draws();
            unmasked.frames[1].shown_mask = None;
            unmasked.write(&drawn, &room()).unwrap();
            FrameDraws::read(&drawn).unwrap_err().to_string()
        }),
        (
            "draws into the sample",
            begin_draws(&dir.join("x/../planned"), &dir.join("planned"))
                .unwrap_err()
                .to_string(),
        ),
        (
            "draws into a record",
            begin_draws(&dir, &dir.join("planned"))
                .unwrap_err()
                .to_string(),
        ),
        ("record into draws", {
            begin_recording(&dir.join("drawn"), None)
                .unwrap_err()
                .to_string()
        }),
        (
            "plan into draws",
            begin_plan(&dir.join("drawn")).unwrap_err().to_string(),
        ),
    ];
    let text = errors
        .iter()
        .map(|(what, error)| format!("{what}: {error}"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace(&dir.display().to_string(), "<dir>")
        .replace('\\', "/");
    insta::assert_snapshot!(text);
}
