//! Unit tests for `src/record/plan.rs`: a prepared sample names the
//! identities a run of it draws, without drawing or opening a reference; a
//! plan round-trips and refuses keys it does not know; a sample that fails
//! is written as failed; and a folder is a record's or a plan's, never
//! both.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::diff::tests::renders;
use crate::fidelity::tests::{scratch, star_sample};
use crate::record::draws::tests::drawn;
use crate::record::tests::{as_json, room};
use crate::record::{
    Build, FrameRun, RECORD, REPLAY, ReplaySource, SCENE, SampleRun, open_replay, read_sample,
};
use crate::{MeasureOptions, Recording, Sample, measure, prepare};
use nakkash_format::Kind;

/// An identified build, as a binary built in its checkout names itself.
fn build() -> Build {
    Build {
        commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: None,
        profile: "test".to_owned(),
    }
}

/// The star sample in `dir`, its one layer ignored when `ignored`.
fn star(dir: &Path, ignored: bool) -> Sample {
    let sample = star_sample(dir);
    match ignored {
        true => Sample {
            id: "hidden".to_owned(),
            ignore: vec!["shape-layer-1".parse().unwrap()],
            ..sample
        },
        false => sample,
    }
}

/// Measures `sample`, recording it under `records` and reporting it; its
/// reported frames.
fn reported(sample: &Sample, work: &Path, records: &Path) -> (Hex128, Vec<FrameRun>) {
    let options = MeasureOptions {
        record: Some(Recording {
            dir: records.to_path_buf(),
            build: build(),
            quota: Arc::new(room()),
        }),
        report: true,
        ..MeasureOptions::default()
    };
    match measure(sample, work, &options).unwrap().run {
        Some(SampleRun::Measured { entry, frames }) => (entry, frames),
        other => panic!("a measured report, not {other:?}"),
    }
}

#[rstest]
#[case::plain(false)]
#[case::with_an_ignored_layer(true)]
fn a_plan_names_the_identities_a_run_draws(#[case] ignored: bool) {
    let dir = scratch(&format!("plan-names-{ignored}"));
    let sample = star(&dir, ignored);
    let records = dir.join("records");
    let (entry, frames) = reported(&sample, &dir.join("work"), &records);
    let plans = dir.join("plans");
    let plan = prepare(&sample, &plans, &build()).unwrap();
    let folder = plans.join(&sample.id);
    assert_eq!(as_json(&FramePlan::read(&folder).unwrap()), as_json(&plan));
    assert_eq!(plan.sample, sample.id);
    assert_eq!(plan.entry, entry);
    assert_eq!(plan.build, build());
    assert_eq!(plan.platform.unlike(&Platform::current()), None);
    // The scene and replay are the ones a recording of the sample writes.
    let record = read_sample(&records.join(&sample.id)).unwrap();
    assert_eq!((plan.scene, plan.replay), (record.scene, record.replay));
    for name in [SCENE, REPLAY] {
        let ours = fs::read(folder.join(name)).unwrap();
        assert_eq!(ours, fs::read(records.join(&sample.id).join(name)).unwrap());
    }
    let planned: Vec<PlannedFrame> = (frames.iter())
        .map(|run| PlannedFrame {
            index: run.frame.index,
            file: run.frame.file.clone(),
            time: run.frame.time,
            identities: run.frame.identities(),
        })
        .collect();
    assert_eq!(plan.frames, planned);
    assert_eq!(plan.frames.len(), 3);
    assert!(
        plan.frames
            .iter()
            .all(|f| f.identities.shown.is_some() == ignored)
    );
}

/// Writes over every reference frame of `sample` bytes no PNG reader
/// takes, and takes away the right to read them, so a run that opened one
/// would fail.
fn unreadable(sample: &Sample) -> Vec<PathBuf> {
    let frames = crate::DiffOptions::frames_in(&sample.reference).unwrap();
    for frame in &frames {
        fs::write(frame, b"not a PNG").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(frame, fs::Permissions::from_mode(0o000)).unwrap();
        }
    }
    frames
}

#[test]
fn preparing_draws_nothing() {
    let dir = scratch("plan-draws-nothing");
    let sample = star(&dir, true);
    let frames = unreadable(&sample);
    let mut plan = None;
    let n = renders(|| plan = Some(prepare(&sample, &dir.join("plans"), &build()).unwrap()));
    assert_eq!(n, 0, "no frame is drawn");
    // Its frames are the reference's, by name, none of them opened.
    let files: Vec<String> = (frames.iter())
        .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let planned: Vec<String> = plan.unwrap().frames.into_iter().map(|f| f.file).collect();
    assert_eq!(planned, files);
}

/// A prepared sample's frames drawn from its folder hash and identify as a
/// full run of it draws them, frame by frame.
#[rstest]
#[case::plain(false)]
#[case::with_an_ignored_layer(true)]
fn frames_draws_a_prepared_sample_as_a_recorded_one(#[case] ignored: bool) {
    let dir = scratch(&format!("plan-frames-{ignored}"));
    let sample = star(&dir, ignored);
    let (_, runs) = reported(&sample, &dir.join("work"), &dir.join("records"));
    let plans = dir.join("plans");
    let plan = prepare(&sample, &plans, &build()).unwrap();
    let every: Vec<usize> = (0..plan.frames.len()).collect();
    let draws = drawn(&plans.join(&sample.id), &every, None);
    assert_eq!(draws.sample, sample.id);
    assert_eq!((draws.scene, draws.replay), (plan.scene, plan.replay));
    assert_eq!(draws.frames.len(), runs.len());
    for ((drawn, run), planned) in draws.frames.iter().zip(&runs).zip(&plan.frames) {
        let full = &run.frame;
        assert_eq!(drawn.index, full.index);
        assert_eq!(drawn.time.to_bits(), full.time.to_bits());
        assert_eq!(drawn.identities, full.identities());
        assert_eq!(drawn.identities, planned.identities);
        let hashes = (drawn.ours_pixels, drawn.coverage, drawn.shown_mask);
        assert_eq!(hashes, (full.ours_pixels, full.coverage, full.shown_mask));
    }
}

#[test]
fn a_folder_with_a_plan_and_a_record_is_refused() {
    let dir = scratch("plan-and-record");
    let sample = star(&dir, false);
    let records = dir.join("records");
    reported(&sample, &dir.join("work"), &records);
    let folder = records.join(&sample.id);
    // Preparing into a record's folder is refused, the record left whole.
    let before = fs::read(folder.join(RECORD)).unwrap();
    let error = prepare(&sample, &records, &build()).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(fs::read(folder.join(RECORD)).unwrap(), before);
    assert!(!folder.join(PLAN).exists() && !folder.join(FAILED).exists());
    // A folder that holds both is neither.
    let plans = dir.join("plans");
    prepare(&sample, &plans, &build()).unwrap();
    fs::copy(folder.join(RECORD), plans.join(&sample.id).join(RECORD)).unwrap();
    let error = open_replay(&plans.join(&sample.id)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(&sample.id), "{place}");
}

/// Recording into a prepared sample's folder, planned or failed, is
/// refused, its plan or failure left whole: a recording would leave a plan
/// beside its record, which no reader opens.
#[rstest]
#[case::planned(PLAN)]
#[case::failed(FAILED)]
fn a_recording_into_a_prepared_folder_is_refused(#[case] holds: &str) {
    let dir = scratch(&format!("record-into-{holds}"));
    let sample = match holds == FAILED {
        true => Sample {
            project: dir.join("missing.aep"),
            ..star(&dir, false)
        },
        false => star(&dir, false),
    };
    let plans = dir.join("plans");
    let _ = prepare(&sample, &plans, &build());
    let folder = plans.join(&sample.id);
    let before = fs::read(folder.join(holds)).unwrap();
    let options = MeasureOptions {
        record: Some(Recording {
            dir: plans.clone(),
            build: build(),
            quota: Arc::new(room()),
        }),
        ..MeasureOptions::default()
    };
    let error = measure(&star(&dir, false), &dir.join("work"), &options).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(&sample.id), "{place}");
    assert_eq!(fs::read(folder.join(holds)).unwrap(), before);
    assert!(!folder.join(RECORD).exists());
}

#[test]
fn a_prepared_sample_opens_to_draw_again() {
    let dir = scratch("plan-opens");
    let sample = star(&dir, true);
    let plans = dir.join("plans");
    let plan = prepare(&sample, &plans, &build()).unwrap();
    let opened = open_replay(&plans.join(&sample.id)).unwrap();
    assert_eq!(
        as_json(&opened.source),
        as_json(&ReplaySource::Plan(plan.clone()))
    );
    assert_eq!(opened.replay.times.len(), plan.frames.len());
    assert_eq!(opened.replay.ignore, sample.ignore);
    // A scene written over is refused, as a record's is.
    fs::write(plans.join(&sample.id).join(SCENE), "{}").unwrap();
    assert_eq!(
        open_replay(&plans.join(&sample.id)).unwrap_err().kind,
        Kind::Invalid
    );
}

/// A sample that cannot be prepared is written as failed, with the kind and
/// text a run measuring it fails with, and no plan.
#[test]
fn a_sample_that_fails_is_written_failed() {
    let dir = scratch("plan-failed");
    let sample = Sample {
        project: dir.join("missing.aep"),
        ..star(&dir, false)
    };
    let plans = dir.join("plans");
    let error = prepare(&sample, &plans, &build()).unwrap_err();
    let measured = measure(&sample, &dir.join("work"), &MeasureOptions::default()).unwrap_err();
    assert_eq!(error, measured);
    let folder = plans.join(&sample.id);
    assert_eq!(read_failed(&folder).unwrap(), SampleRun::failed(&error));
    assert!(!folder.join(PLAN).exists());
    // ReplaySource again, once it can be, it leaves no failure behind.
    prepare(&star(&dir, false), &plans, &build()).unwrap();
    assert!(!folder.join(FAILED).exists() && folder.join(PLAN).exists());
}

/// A plan of two frames on a platform and build given here.
pub(crate) fn plan() -> FramePlan {
    let frame = |index: usize| PlannedFrame {
        index,
        file: format!("f{index:04}.png"),
        time: 0.1 + 0.2 * index as f64,
        identities: Identities {
            ours: Hex128(0x1111 + index as u128),
            bare: Hex128(0x2222),
            shown: (index == 0).then_some(Hex128(0x3333)),
        },
    };
    FramePlan {
        schema: PlanSchema::V1,
        sample: "m001".to_owned(),
        platform: Platform {
            target: "aarch64-macos".to_owned(),
            simd: "neon".to_owned(),
            system: None,
            codegen: Some(Hex128(0xc0de)),
        },
        build: build(),
        entry: Hex128(0xfeed),
        scene: Hex128(0x5ce),
        replay: Hex128(0x7e9),
        frames: vec![frame(0), frame(1)],
    }
}

#[rstest]
#[case::top("\"schema\"", "\"extra\":1,\"schema\"")]
#[case::frame("\"index\"", "\"extra\":1,\"index\"")]
#[case::identities("\"bare\"", "\"extra\":1,\"bare\"")]
fn a_plan_round_trips_and_refuses_unknown_fields(#[case] key: &str, #[case] with_extra: &str) {
    let dir = scratch(&format!("plan-{}", key.trim_matches('"')));
    plan().write(&dir).unwrap();
    let path = dir.join(PLAN);
    assert!(!dir.join("plan.json.tmp").exists(), "written whole");
    let json = fs::read_to_string(&path).unwrap();
    insta::assert_snapshot!("plan", json);
    assert_eq!(as_json(&FramePlan::read(&dir).unwrap()), as_json(&plan()));

    let compact: serde_json::Value = serde_json::from_str(&json).unwrap();
    let compact = serde_json::to_string(&compact).unwrap();
    assert!(compact.contains(key), "{compact}");
    fs::write(&path, compact.replacen(key, with_extra, 1)).unwrap();
    let error = FramePlan::read(&dir).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(PLAN), "{place}");
    assert!(error.expected.is_some());
}

/// A plan is refused unless it is of this form and its frames are in
/// order.
#[rstest]
#[case::schema("\"nakkash.FramePlan.1\"", "\"nakkash.FramePlan.2\"")]
#[case::missing_shown("\"shown\":null", "\"x\":null")]
#[case::index("\"index\":1", "\"index\":0")]
fn a_plan_of_another_form_is_invalid(#[case] from: &str, #[case] to: &str) {
    let dir = scratch(&format!("plan-form-{}", from.len()));
    plan().write(&dir).unwrap();
    let path = dir.join(PLAN);
    let compact: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let compact = serde_json::to_string(&compact).unwrap();
    assert!(compact.contains(from), "{compact}");
    fs::write(&path, compact.replacen(from, to, 1)).unwrap();
    let error = FramePlan::read(&dir).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(error.path.is_some());
}

proptest! {
    /// Reading a plan or a failure never panics, whatever its file holds.
    #[test]
    fn reading_any_bytes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let dir = scratch("plan-any");
        fs::write(dir.join(PLAN), &bytes).unwrap();
        fs::write(dir.join(FAILED), &bytes).unwrap();
        let _ = FramePlan::read(&dir);
        let _ = read_failed(&dir);
    }
}
