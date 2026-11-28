//! Unit tests for `src/record/run.rs`: a diff that reports names every
//! frame with the identities, hashes and unrounded errors a recording
//! writes for it, and where it came from; a report round-trips and is
//! refused, with its path, when it holds a key it does not know.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::DiffOptions;
use crate::diff::tests::{SCENE, options, references, renders, session};
use crate::diff::{Error, FrameDiff};
use crate::record::tests::{as_json, room, scratch};
use crate::record::{
    Build, FrameRecord, Hex128, Platform, SampleRecord, SampleReuse, Schema, Target, Times,
    begin_recording, write_sample,
};

/// `opts` ignoring the layers `ignore`.
fn ignoring(opts: DiffOptions, ignore: &[&str]) -> DiffOptions {
    DiffOptions {
        ignore: ignore.iter().map(|a| a.parse().unwrap()).collect(),
        ..opts
    }
}

/// An identified build, as a binary built in its checkout names itself.
fn build() -> Build {
    Build {
        commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: None,
        profile: "test".to_owned(),
    }
}

/// Records SCENE diffed with `opts` into `dir`, as a fidelity run does, and
/// writes its record; the frames' records.
fn record(opts: &DiffOptions, dir: &Path) -> Vec<FrameRecord> {
    begin_recording(dir, None).unwrap();
    let recorded = session(SCENE)
        .diff_recorded(&DiffOptions {
            record: Some(Target {
                dir: dir.to_path_buf(),
                quota: Arc::new(room()),
            }),
            ..opts.clone()
        })
        .unwrap();
    assert_eq!(recorded.runs, None, "a recording alone reports nothing");
    let frames = recorded.frames.expect("a recording has its frames");
    let sample = SampleRecord {
        schema: Schema::V1,
        sample: "m001".to_owned(),
        platform: Platform::current(),
        build: build(),
        entry: Hex128(0),
        scene: Hex128(0x5ce),
        replay: Hex128(0x7e9),
        frames: frames.clone(),
    };
    write_sample(dir, &sample, &room()).unwrap();
    frames
}

/// `frame` with its draw times zeroed: what two runs of one frame share.
fn timeless(frame: &FrameRecord) -> FrameRecord {
    FrameRecord {
        ms: Times::default(),
        ..frame.clone()
    }
}

#[rstest]
#[case::plain(&[])]
#[case::with_an_ignored_layer(&["bar"])]
fn a_report_names_every_frame_with_its_identities_hashes_and_errors(#[case] ignore: &[&str]) {
    let scene = session(SCENE);
    let name = format!("report{}", ignore.join("-"));
    let frames = references(&format!("{name}-ref"), &scene, &[0.0, 3.0, 5.0, 9.0]);
    let opts = ignoring(options(frames, 10.0 / 3.0), ignore);
    let records = record(&opts, &scratch(&name));
    let reporting = DiffOptions {
        report: true,
        ..opts.clone()
    };
    let mut reported = None;
    let drawn = renders(|| reported = Some(scene.diff_recorded(&reporting).unwrap()));
    let reported = reported.unwrap();
    let plain = renders(|| assert_eq!(scene.diff(&opts).unwrap(), reported.diff));
    assert_eq!(drawn, plain, "reporting draws what a plain run draws");
    assert_eq!(reported.frames, None, "a report records nothing");
    let runs = reported.runs.expect("a report has its frames");
    assert_eq!(runs.len(), records.len());
    for (i, (run, recorded)) in runs.iter().zip(&records).enumerate() {
        assert_eq!(run.source, Source::Drawn);
        assert_eq!(run.frame.index, i, "in frame order");
        assert_eq!(timeless(&run.frame), timeless(recorded));
        assert_eq!(run.frame.diff, reported.diff.frames[i]);
        assert!(run.frame.ms.draw > 0.0 && run.frame.ms.coverage > 0.0);
    }
}

#[rstest]
#[case::plain(&[])]
#[case::with_an_ignored_layer(&["bar"])]
fn a_reused_frame_is_reported_as_reused(#[case] ignore: &[&str]) {
    let scene = session(SCENE);
    let name = format!("reused-report{}", ignore.join("-"));
    let frames = references(&format!("{name}-ref"), &scene, &[0.0, 5.0, 9.0]);
    let opts = ignoring(options(frames, 10.0 / 3.0), ignore);
    let dir = scratch(&name);
    let records = record(&opts, &dir);
    let reuse = SampleReuse::every_frame(dir.clone()).unwrap();
    let reusing = DiffOptions {
        reuse: Some(Arc::new(crate::diff::tests::opened_for(&opts, &reuse))),
        report: true,
        ..opts.clone()
    };
    let mut reported = None;
    let n = renders(|| reported = Some(scene.diff_recorded(&reusing).unwrap()));
    assert_eq!(n, 0, "every frame is read");
    let runs = reported.unwrap().runs.expect("a report has its frames");
    let expected: Vec<FrameRun> = (records.iter())
        .map(|frame| FrameRun {
            frame: frame.clone(),
            source: Source::Reused { dir: dir.clone() },
        })
        .collect();
    // A reused frame keeps its record's draw times too.
    assert_eq!(runs, expected);
}

/// The errors over `pixels` pixels, `mean` from 0 to 1.
fn error(pixels: u64, mean: f64) -> Error {
    Error {
        pixels,
        mean,
        psnr: (mean > 0.0).then(|| 20.0 * (1.0 / mean).log10()),
        failing: mean / 2.0,
    }
}

/// Frame `index` of a report, every number given.
fn frame(index: usize, shown: bool) -> FrameRecord {
    let file = format!("f{:04}.png", index + 1);
    FrameRecord {
        index,
        file: file.clone(),
        time: index as f64 / 25.0,
        ours: Hex128(0x1111 + index as u128),
        bare: Hex128(0x2222 + index as u128),
        shown: shown.then_some(Hex128(0x3333)),
        ours_pixels: Hex128(u128::MAX - index as u128),
        coverage: Hex128(0x4444),
        shown_mask: shown.then_some(Hex128(0x5555)),
        diff: FrameDiff {
            file,
            time: index as f64 / 25.0,
            content: error(6, 0.1 + 0.2),
            drawn: error(4, 0.0123456789012345),
            union: error(5, 0.0),
        },
        ms: Times {
            draw: 12.5,
            coverage: 3.25,
            shown: if shown { 2.0 } else { 0.0 },
        },
    }
}

/// A report of two measured samples, one drawn and one read from a
/// record, and one failed, on a platform and build given here.
pub(crate) fn report() -> FidelityRun {
    let measured = |source: Source, shown: bool| SampleRun::Measured {
        entry: Hex128(0xfeed),
        frames: (0..2)
            .map(|i| FrameRun {
                frame: frame(i, shown),
                source: source.clone(),
            })
            .collect(),
    };
    FidelityRun {
        schema: RunSchema::V1,
        platform: Platform {
            target: "aarch64-macos".to_owned(),
            simd: "neon".to_owned(),
            system: Some("macOS 26.3, build 25D125".to_owned()),
            codegen: Some(Hex128(0xc0de)),
        },
        build: build(),
        threads: 10,
        samples: [
            ("m001".to_owned(), measured(Source::Drawn, true)),
            (
                "m002".to_owned(),
                measured(
                    Source::Reused {
                        dir: "records/m002".into(),
                    },
                    false,
                ),
            ),
            (
                "m003".to_owned(),
                SampleRun::Failed {
                    kind: Kind::Invalid,
                    message: "sample `m003`: reference frame f0.png is 2x2, the scene 40x20"
                        .to_owned(),
                },
            ),
        ]
        .into(),
    }
}

/// The name of a run's report in its scratch folder.
pub(crate) const REPORT: &str = "run.json";

#[rstest]
#[case::top("\"schema\"", "\"extra\":1,\"schema\"")]
#[case::measured("\"entry\"", "\"extra\":1,\"entry\"")]
#[case::frame_run("\"source\"", "\"extra\":1,\"source\"")]
#[case::frame("\"index\"", "\"extra\":1,\"index\"")]
#[case::reused("\"dir\"", "\"extra\":1,\"dir\"")]
#[case::failed("\"kind\"", "\"extra\":1,\"kind\"")]
fn a_report_round_trips_and_refuses_unknown_fields(#[case] key: &str, #[case] with_extra: &str) {
    let dir = scratch(&format!("run-{}", key.trim_matches('"')));
    let path = dir.join(REPORT);
    report().write(&path).unwrap();
    assert!(!dir.join("run.json.tmp").exists(), "written whole");
    let json = fs::read_to_string(&path).unwrap();
    insta::assert_snapshot!("run", json);
    assert_eq!(
        as_json(&FidelityRun::read(&path).unwrap()),
        as_json(&report())
    );

    let compact: serde_json::Value = serde_json::from_str(&json).unwrap();
    let compact = serde_json::to_string(&compact).unwrap();
    assert!(compact.contains(key), "{compact}");
    fs::write(&path, compact.replacen(key, with_extra, 1)).unwrap();
    let error = FidelityRun::read(&path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(REPORT), "{place}");
    assert!(error.expected.is_some());
}

/// A report is refused unless it is of this form, and a sample whose
/// frames disagree with their errors is refused as a record's would be.
#[rstest]
#[case::schema("\"nakkash.FidelityRun.1\"", "\"nakkash.FidelityRun.2\"")]
#[case::kind("\"Invalid\"", "\"Wrong\"")]
#[case::source("\"Drawn\"", "\"Painted\"")]
#[case::missing_threads("\"threads\":10,", "")]
#[case::index("\"index\":1", "\"index\":0")]
fn a_report_of_another_form_is_invalid(#[case] from: &str, #[case] to: &str) {
    let dir = scratch(&format!("run-form-{}", from.len()));
    let path = dir.join(REPORT);
    report().write(&path).unwrap();
    let compact: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let compact = serde_json::to_string(&compact).unwrap();
    assert!(compact.contains(from), "{compact}");
    fs::write(&path, compact.replacen(from, to, 1)).unwrap();
    let error = FidelityRun::read(&path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(REPORT), "{place}");
}

#[test]
fn a_missing_report_is_an_io_error() {
    let dir = scratch("run-missing");
    assert_eq!(
        FidelityRun::read(&dir.join(REPORT)).unwrap_err().kind,
        Kind::Io
    );
}

#[test]
fn a_failed_sample_keeps_its_kind_and_text() {
    let error = Diagnostic::invalid_file(Path::new("f0.png"), "2x2").expected("40x20");
    assert_eq!(
        SampleRun::failed(&error),
        SampleRun::Failed {
            kind: Kind::Invalid,
            message: error.to_string(),
        }
    );
}

proptest! {
    /// Reading a report never panics, whatever its file holds.
    #[test]
    fn reading_any_bytes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let dir = scratch("run-any");
        let path = dir.join(REPORT);
        fs::write(&path, &bytes).unwrap();
        let _ = FidelityRun::read(&path);
    }

    /// Reading a report never panics on a JSON text near its form.
    #[test]
    fn reading_any_text_never_panics(text in r#"\{"schema":"nakkash\.FidelityRun\.1"[ -~]{0,64}\}"#) {
        let dir = scratch("run-text");
        let path = dir.join(REPORT);
        fs::write(&path, text).unwrap();
        let _ = FidelityRun::read(&path);
    }
}
