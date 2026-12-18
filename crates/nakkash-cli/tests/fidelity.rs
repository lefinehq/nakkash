//! End-to-end tests of `nakkash fidelity --record` and `--reuse`: a run
//! that records, then a run that reuses every frame of that record, write
//! the same ledger byte for byte, and the second draws no frame; a record
//! is capped, and the cap is checked against free space before anything
//! is written; `--report` writes every frame's identities, hashes and
//! errors and each failed sample, and changes no ledger byte; `--prepare`
//! writes each sample's plan, drawing nothing.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nakkash_engine::record::{
    DRAWS, FAILED, FidelityRun, FrameDraws, FramePlan, FrameSource, PLAN, Platform, RECORD, Reuse,
    ReuseSchema, SampleReuse, SampleRun, Source, SourceKind, read_failed, read_sample,
};
use nakkash_engine::{Image, Kind};
use pretty_assertions::assert_eq;
use rstest::rstest;

use support::{arg, nakkash, scratch, star_manifest, stderr, stdout};

/// The ids of the star manifest's samples.
const SAMPLES: [&str; 2] = ["star", "hidden"];

/// The line `--stats` prints of how many frames a fidelity run drew and
/// how many it reused from a record or drawn frames.
fn frames_line(err: &str) -> &str {
    err.lines()
        .find(|line| line.starts_with("stats: compared frames:"))
        .unwrap_or_else(|| panic!("no frames line in {err}"))
}

/// Writes into `dir` a reuse list vouching for every frame of each sample
/// recorded under `records`, as a runner writes it for an unchanged build.
/// A binary built without git (a checkout synced without `.git`) cannot
/// name its commit, so its records are never reused; such a record is
/// marked with a commit here, so the reuse path is still run.
fn reuse_list(dir: &Path, records: &Path) -> std::path::PathBuf {
    let samples: BTreeMap<String, SampleReuse> = SAMPLES
        .iter()
        .map(|id| {
            let folder = records.join(id);
            if !read_sample(&folder).unwrap().build.identified() {
                let path = folder.join(RECORD);
                let mut record: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                record["build"]["commit"] = serde_json::json!("0".repeat(40));
                fs::write(&path, serde_json::to_string_pretty(&record).unwrap()).unwrap();
            }
            ((*id).to_owned(), SampleReuse::every_frame(folder).unwrap())
        })
        .collect();
    let reuse = Reuse {
        schema: ReuseSchema::V2,
        platform: Platform::current(),
        samples,
    };
    let path = dir.join("reuse.json");
    fs::write(&path, serde_json::to_string_pretty(&reuse).unwrap()).unwrap();
    path
}

#[test]
fn fidelity_records_then_reuses_with_the_same_ledger() {
    let dir = scratch("fidelity-record-reuse");
    let manifest = star_manifest(&dir);
    let records = dir.join("records");
    let ledger = |name: &str| dir.join(name);
    let run = |name: &str, extra: &[&str]| {
        let mut args = vec![
            "--stats",
            "fidelity",
            arg(&manifest),
            "--work",
            arg(&dir),
            "--ledger",
        ];
        let path = ledger(name);
        args.push(arg(&path));
        args.push("--write");
        args.extend_from_slice(extra);
        let out = nakkash(&args);
        assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
        (fs::read(path).unwrap(), stderr(&out))
    };
    let (full, err) = run(
        "full.json",
        &["--record", arg(&records), "--record-cap", "1"],
    );
    assert_eq!(
        frames_line(&err),
        "stats: compared frames: drawn 6, reused 0"
    );
    for id in SAMPLES {
        let folder = records.join(id);
        for file in [
            RECORD,
            "scene.json",
            "sample.json",
            "f0002.ours.lz4",
            "f0002.cov",
        ] {
            assert!(folder.join(file).is_file(), "{id}: {file}");
        }
        assert_eq!(read_sample(&folder).unwrap().frames.len(), 3);
    }
    assert!(records.join("hidden/f0000.shown").is_file());
    assert!(!records.join("star/f0000.shown").exists());
    // A record a build that cannot name its commit wrote is never reused,
    // and the run says so once.
    let identified = read_sample(&records.join("star"))
        .unwrap()
        .build
        .identified();
    let warned = err
        .lines()
        .filter(|l| l.contains("cannot be reused"))
        .count();
    assert_eq!(warned, usize::from(!identified), "{err}");
    let list = reuse_list(&dir, &records);
    let (reused, err) = run("reused.json", &["--reuse", arg(&list)]);
    assert_eq!(
        frames_line(&err),
        "stats: compared frames: drawn 0, reused 6"
    );
    assert_eq!(
        String::from_utf8(reused).unwrap(),
        String::from_utf8(full.clone()).unwrap()
    );
    // A run without either flag writes the same ledger, drawing every frame.
    let (plain, err) = run("plain.json", &[]);
    assert_eq!(
        frames_line(&err),
        "stats: compared frames: drawn 6, reused 0"
    );
    assert_eq!(plain, full);
}

/// Marks the build that wrote `file`, a record or drawn frames, with a
/// commit when it could not name one (a checkout synced without `.git`),
/// so the reuse path is still run.
fn identified(file: &Path) {
    let mut written: serde_json::Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    if written["build"]["commit"].is_null() {
        written["build"]["commit"] = serde_json::json!("0".repeat(40));
        fs::write(file, serde_json::to_string_pretty(&written).unwrap()).unwrap();
    }
}

/// A run takes each sample's first two frames from its record and its last
/// from frames drawn from the sample as `--prepare` wrote it, draws none
/// and writes the full run's ledger, byte for byte.
#[test]
fn fidelity_takes_frames_from_a_record_and_from_drawn_frames() {
    let dir = scratch("fidelity-two-sources");
    let manifest = star_manifest(&dir);
    let (records, plans, drawn) = (dir.join("records"), dir.join("plans"), dir.join("drawn"));
    let run = |extra: &[&str]| {
        let mut args = vec!["--stats", "fidelity", arg(&manifest), "--work", arg(&dir)];
        args.extend_from_slice(extra);
        let out = nakkash(&args);
        assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
        out
    };
    let full = dir.join("full.json");
    run(&[
        "--ledger",
        arg(&full),
        "--write",
        "--record",
        arg(&records),
        "--record-cap",
        "1",
    ]);
    let out = nakkash(&["fidelity", arg(&manifest), "--prepare", arg(&plans)]);
    assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    let mut samples = BTreeMap::new();
    for id in SAMPLES {
        let out = nakkash(&[
            "frames",
            arg(&plans.join(id)),
            "--frames",
            "2",
            "--record",
            arg(&drawn.join(id)),
            "--record-cap",
            "1",
        ]);
        assert!(out.status.success(), "{}", stderr(&out));
        identified(&records.join(id).join(RECORD));
        identified(&drawn.join(id).join(DRAWS));
        let mut reuse = SampleReuse::every_frame(records.join(id)).unwrap();
        reuse.sources[0].frames.remove(&2);
        let (draws, pin) = FrameDraws::read_pinned(&drawn.join(id)).unwrap();
        reuse.sources.push(FrameSource {
            dir: drawn.join(id),
            kind: SourceKind::Draws,
            pin,
            frames: draws
                .frames
                .iter()
                .map(|f| (f.index, f.identities))
                .collect(),
        });
        samples.insert(id.to_owned(), reuse);
    }
    let list = dir.join("reuse.json");
    let reuse = Reuse {
        schema: ReuseSchema::V2,
        platform: Platform::current(),
        samples,
    };
    fs::write(&list, serde_json::to_string_pretty(&reuse).unwrap()).unwrap();
    let assembled = dir.join("assembled.json");
    let out = run(&[
        "--ledger",
        arg(&assembled),
        "--write",
        "--reuse",
        arg(&list),
    ]);
    assert_eq!(
        frames_line(&stderr(&out)),
        "stats: compared frames: drawn 0, reused 6"
    );
    assert_eq!(
        String::from_utf8(fs::read(&assembled).unwrap()).unwrap(),
        String::from_utf8(fs::read(&full).unwrap()).unwrap()
    );
}

/// The cap is checked against the free space of the folder's file system
/// before anything is written.
#[test]
fn fidelity_refuses_a_cap_that_does_not_fit() {
    let dir = scratch("fidelity-cap-too-big");
    let manifest = star_manifest(&dir);
    let records = dir.join("records");
    let out = nakkash(&[
        "fidelity",
        arg(&manifest),
        "--work",
        arg(&dir),
        "--record",
        arg(&records),
        "--record-cap",
        "1000000000",
    ]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    let err = stderr(&out);
    assert!(err.starts_with("error: ") && err.contains("free"), "{err}");
    assert_eq!(stdout(&out), "");
    assert!(!records.exists(), "nothing written");
}

/// A run whose records reach the cap stops writing them: every sample left
/// is refused, and none leaves a record.
#[test]
fn fidelity_stops_recording_at_its_cap() {
    let dir = scratch("fidelity-cap-reached");
    let manifest = star_manifest(&dir);
    let records = dir.join("records");
    let out = nakkash(&[
        "fidelity",
        arg(&manifest),
        "--work",
        arg(&dir),
        "--record",
        arg(&records),
        "--record-cap",
        "0.000001",
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let text = stdout(&out);
    for id in SAMPLES {
        assert!(
            text.contains(&format!("{id}: not measured: sample `{id}`: ")),
            "{text}"
        );
        assert!(!records.join(id).join(RECORD).exists(), "{id}");
    }
    assert!(text.contains("cap"), "{text}");
}

/// Recording is opt-in and always capped, and draws on the CPU at precise
/// quality alone: what else is asked is a usage error, which names what it
/// refuses.
#[rstest]
#[case::record_without_a_cap(&["--record", "r"], "--record-cap <GIB>")]
#[case::cap_without_a_record(&["--record-cap", "1"], "--record <DIR>")]
#[case::a_cap_of_nothing(
    &["--record", "r", "--record-cap", "0"],
    "`0` is not a positive number of gibibytes"
)]
#[case::a_cap_that_rounds_to_nothing(
    &["--record", "r", "--record-cap", "1e-12"],
    "`1e-12` is not a positive number of gibibytes"
)]
#[case::a_cap_that_is_not_a_size(
    &["--record", "r", "--record-cap", "big"],
    "`big` is not a positive number of gibibytes"
)]
#[case::recording_on_the_gpu(&["--record", "r", "--record-cap", "1", "--gpu"], "'--gpu'")]
#[case::reusing_on_the_gpu(&["--reuse", "reuse.json", "--gpu"], "'--gpu'")]
#[case::reporting_on_the_gpu(&["--report", "run.json", "--gpu"], "'--gpu'")]
#[case::preparing_on_the_gpu(&["--prepare", "p", "--gpu"], "'--gpu'")]
#[case::prepare_with_a_ledger(&["--prepare", "p", "--ledger", "l.json"], "--ledger <FILE>")]
#[case::prepare_while_recording(
    &["--prepare", "p", "--record", "r", "--record-cap", "1"],
    "--record <DIR>"
)]
#[case::prepare_while_reusing(&["--prepare", "p", "--reuse", "reuse.json"], "--reuse <FILE>")]
#[case::prepare_and_report(&["--prepare", "p", "--report", "run.json"], "--report <FILE>")]
#[case::reuse_at_fast_quality(
    &["--reuse", "reuse.json", "--quality", "fast"],
    "unexpected argument '--quality'"
)]
fn fidelity_refuses_what_it_cannot_record(#[case] extra: &[&str], #[case] names: &str) {
    let mut args = vec!["fidelity", "samples.json"];
    args.extend_from_slice(extra);
    let out = nakkash(&args);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.starts_with("error: ") && err.contains(names), "{err}");
}

/// A record is never kept in the work folder, which every run writes its
/// scene into: each sample is refused before anything is written.
#[test]
fn fidelity_refuses_to_record_into_its_work_folder() {
    let dir = scratch("fidelity-into-work");
    let manifest = star_manifest(&dir);
    let out = nakkash(&[
        "fidelity",
        arg(&manifest),
        "--work",
        arg(&dir),
        "--record",
        arg(&dir),
        "--record-cap",
        "1",
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let text = stdout(&out);
    for id in SAMPLES {
        assert!(
            text.contains(&format!(
                "{id}: not measured: sample `{id}`: the run would record into "
            )),
            "{text}"
        );
        assert!(!dir.join(id).exists(), "{id}: nothing written");
    }
}

/// Adds to the star manifest at `manifest` a sample, `small`, whose
/// reference frames are 2x2, not the scene's size.
fn with_a_small_reference(manifest: &Path) {
    let dir = manifest.parent().unwrap();
    let small = dir.join("small");
    fs::create_dir_all(&small).unwrap();
    let png = Image::new(2, 2, vec![0; 16]).unwrap().to_png().unwrap();
    for i in 0..3 {
        fs::write(small.join(format!("f{i}.png")), &png).unwrap();
    }
    let mut samples: serde_json::Value =
        serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
    let star = samples["samples"][0]["project"].clone();
    samples["samples"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(
            {"id": "small", "project": star, "reference": "small", "fps": 1.0}
        ));
    fs::write(manifest, samples.to_string()).unwrap();
}

#[test]
fn a_failing_sample_is_reported_failed() {
    let dir = scratch("fidelity-report-failed");
    let manifest = star_manifest(&dir);
    with_a_small_reference(&manifest);
    let report = dir.join("run.json");
    let out = nakkash(&[
        "fidelity",
        arg(&manifest),
        "--work",
        arg(&dir.join("work")),
        "--report",
        arg(&report),
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let run = FidelityRun::read(&report).unwrap();
    assert_eq!(run.platform.unlike(&Platform::current()), None);
    assert!(run.threads > 0);
    let ids: Vec<&str> = run.samples.keys().map(String::as_str).collect();
    assert_eq!(ids, ["hidden", "small", "star"]);
    for id in SAMPLES {
        let SampleRun::Measured { frames, .. } = &run.samples[id] else {
            panic!("{id} is measured: {:?}", run.samples[id]);
        };
        assert_eq!(frames.len(), 3, "{id}");
        assert!(frames.iter().all(|f| f.source == Source::Drawn), "{id}");
        assert_eq!(frames[0].frame.shown.is_some(), id == "hidden", "{id}");
    }
    let SampleRun::Failed { kind, message } = &run.samples["small"] else {
        panic!("small fails: {:?}", run.samples["small"]);
    };
    assert_eq!(*kind, Kind::Invalid);
    assert!(stdout(&out).contains(&format!("small: not measured: {message}")));
}

#[test]
fn the_report_changes_no_ledger_byte() {
    let dir = scratch("fidelity-report-ledger");
    let manifest = star_manifest(&dir);
    with_a_small_reference(&manifest);
    let run = |name: &str, extra: &[&str]| {
        let ledger = dir.join(name);
        let mut args = vec![
            "fidelity",
            arg(&manifest),
            "--work",
            arg(&dir),
            "--ledger",
            arg(&ledger),
            "--write",
        ];
        args.extend_from_slice(extra);
        let out = nakkash(&args);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        let printed = stdout(&out).replace(arg(&ledger), "<ledger>");
        (fs::read(&ledger).unwrap(), printed, stderr(&out))
    };
    let report = dir.join("run.json");
    let plain = run("plain.json", &[]);
    let reported = run("reported.json", &["--report", arg(&report)]);
    assert_eq!(reported, plain, "the same ledger, lines and warnings");
    assert!(FidelityRun::read(&report).is_ok());
}

/// `--prepare` writes each sample's plan, scene and replay, draws no frame
/// and prints nothing else; a sample that cannot be imported is written as
/// failed, and the run exits 1.
#[test]
fn fidelity_prepares_each_sample_drawing_nothing() {
    let dir = scratch("fidelity-prepare");
    let manifest = star_manifest(&dir);
    let mut samples: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    samples["samples"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(
            {"id": "gone", "project": "gone.aep", "reference": "reference", "fps": 1.0}
        ));
    fs::write(&manifest, samples.to_string()).unwrap();
    let plans = dir.join("plans");
    let out = nakkash(&[
        "--stats",
        "fidelity",
        arg(&manifest),
        "--prepare",
        arg(&plans),
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    // Only a command that compared frames counts them: this one drew none.
    let err = stderr(&out);
    assert!(err.contains("stats: time:"), "{err}");
    assert!(!err.contains("stats: compared frames:"), "{err}");
    let text = stdout(&out);
    for id in SAMPLES {
        assert!(text.contains(&format!("{id}: prepared 3 frames")), "{text}");
        let folder = plans.join(id);
        let plan = FramePlan::read(&folder).unwrap();
        assert_eq!(plan.frames.len(), 3);
        for file in ["scene.json", "sample.json"] {
            assert!(folder.join(file).is_file(), "{id}: {file}");
        }
        assert!(!folder.join(FAILED).exists() && !folder.join(RECORD).exists());
    }
    assert!(
        text.contains("gone: not prepared: sample `gone`: "),
        "{text}"
    );
    let failed = read_failed(&plans.join("gone")).unwrap();
    assert!(matches!(failed, SampleRun::Failed { .. }), "{failed:?}");
    assert!(!plans.join("gone").join(PLAN).exists());
}

/// A report is written last, so a path no report can be written at is
/// refused before any sample is measured.
#[rstest]
#[case::under_a_file("samples.json/run.json")]
#[case::a_folder("reference")]
fn a_report_path_that_cannot_be_written_fails_first(#[case] path: &str) {
    let dir = scratch(&format!("fidelity-report-path-{}", path.len()));
    let manifest = star_manifest(&dir);
    let work = dir.join("work");
    let report = dir.join(path);
    let out = nakkash(&[
        "fidelity",
        arg(&manifest),
        "--work",
        arg(&work),
        "--report",
        arg(&report),
    ]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert_eq!(stdout(&out), "", "nothing measured");
    assert!(!work.exists(), "nothing written");
}
