//! Unit tests for `src/compare.rs`: two runs, read from reports or record
//! folders, compare frame by frame and bit for bit; runs of two builds are
//! compared only when asked; ledgers compare byte for byte.

use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{
    FrameRun, Platform, Quota, RunSchema, SampleRecord, Schema, Source, Times, write_sample,
};
use nakkash_engine::{DiffError, FrameDiff};
use rstest::rstest;

use super::*;
use crate::support::scratch;

/// The build both sides come from, unless a test says otherwise.
fn build() -> Build {
    Build {
        commit: Some("c0ffee".to_owned()),
        tree: None,
        profile: "release".to_owned(),
    }
}

/// An error over 100 pixels, its values set by `seed`.
fn error(seed: f64) -> DiffError {
    DiffError {
        pixels: 100,
        mean: 0.01 * seed,
        psnr: Some(40.0 + seed),
        failing: 0.001 * seed,
    }
}

/// The frame `index` of a sample, with a shown list and mask.
fn frame(index: u8) -> FrameRecord {
    let file = format!("f{index:04}.png");
    let time = 0.04 * f64::from(index);
    let seed = 1.0 + f64::from(index);
    let hash = |n: u128| Hex128(u128::from(index) << 8 | n);
    FrameRecord {
        index: usize::from(index),
        file: file.clone(),
        time,
        ours: hash(1),
        bare: hash(2),
        shown: Some(hash(3)),
        ours_pixels: hash(4),
        coverage: hash(5),
        shown_mask: Some(hash(6)),
        diff: FrameDiff {
            file,
            time,
            content: error(seed),
            drawn: error(seed + 0.5),
            union: error(seed + 0.25),
        },
        ms: Times {
            draw: 10.0,
            coverage: 2.0,
            shown: 1.0,
        },
    }
}

/// The two samples both sides hold unless a test edits them: `m001` with
/// three frames, `m002` with two.
fn samples() -> Vec<(String, Vec<FrameRecord>)> {
    vec![
        ("m001".to_owned(), (0..3).map(frame).collect()),
        ("m002".to_owned(), (0..2).map(frame).collect()),
    ]
}

/// A report of `samples` by `build`.
fn report(build: &Build, samples: Vec<(String, Vec<FrameRecord>)>) -> FidelityRun {
    let measured = |frames: Vec<FrameRecord>| SampleRun::Measured {
        entry: Hex128(7),
        frames: frames
            .into_iter()
            .map(|frame| FrameRun {
                frame,
                source: Source::Drawn,
            })
            .collect(),
    };
    FidelityRun {
        schema: RunSchema::V1,
        platform: platform(),
        build: build.clone(),
        threads: 2,
        samples: (samples.into_iter())
            .map(|(id, frames)| (id, measured(frames)))
            .collect(),
    }
}

/// The machine both sides were drawn on.
fn platform() -> Platform {
    Platform {
        target: "aarch64-macos".to_owned(),
        simd: "neon".to_owned(),
        system: Some("macOS 26.3".to_owned()),
        codegen: Some(Hex128(1)),
    }
}

/// Writes `run` as `name` in `dir` and returns its path.
fn write_report(dir: &Path, name: &str, run: &FidelityRun) -> PathBuf {
    let path = dir.join(name);
    run.write(&path).unwrap();
    path
}

/// Writes `samples` by `build` as a record folder `name` in `dir`, one
/// sample folder each, through the engine's writer, and returns it.
fn write_records(
    dir: &Path,
    name: &str,
    build: &Build,
    samples: Vec<(String, Vec<FrameRecord>)>,
) -> PathBuf {
    let root = dir.join(name);
    fs::create_dir_all(&root).unwrap();
    let quota = Quota::within(&root, 1 << 30).unwrap();
    for (id, frames) in samples {
        let folder = root.join(&id);
        fs::create_dir_all(&folder).unwrap();
        let record = SampleRecord {
            schema: Schema::V1,
            sample: id,
            platform: platform(),
            build: build.clone(),
            entry: Hex128(7),
            scene: Hex128(8),
            replay: Hex128(9),
            frames,
        };
        write_sample(&folder, &record, &quota).unwrap();
    }
    root
}

/// What comparing `a` with `b` takes, with no ledgers.
fn args(a: PathBuf, b: PathBuf) -> CompareArgs {
    CompareArgs {
        a,
        b,
        ledgers: None,
        across_builds: false,
    }
}

/// Two reports of the samples, `a` written after `ours` changed them and
/// `b` after `theirs` did, compared.
fn edited_both(
    name: &str,
    ours: impl FnOnce(&mut Vec<(String, Vec<FrameRecord>)>),
    theirs: impl FnOnce(&mut Vec<(String, Vec<FrameRecord>)>),
) -> CompareReport {
    let dir = scratch(name);
    let [mut one, mut other] = [samples(), samples()];
    ours(&mut one);
    theirs(&mut other);
    let a = write_report(&dir, "a.json", &report(&build(), one));
    let b = write_report(&dir, "b.json", &report(&build(), other));
    compare(&args(a, b)).unwrap()
}

/// Two reports of the samples, `b` written after `edit` changed them,
/// compared.
fn edited(name: &str, edit: impl FnOnce(&mut Vec<(String, Vec<FrameRecord>)>)) -> CompareReport {
    edited_both(name, |_| {}, edit)
}

/// The fields of the differences of `report`.
fn fields(report: &CompareReport) -> Vec<&str> {
    report.first.iter().map(|d| d.field.as_str()).collect()
}

/// `value` moved by one unit in the last place.
fn ulp(value: f64) -> f64 {
    f64::from_bits(value.to_bits() + 1)
}

#[test]
fn equal_runs_are_identical() {
    let dir = scratch("compare-equal");
    let a = write_report(&dir, "a.json", &report(&build(), samples()));
    let b = write_report(&dir, "b.json", &report(&build(), samples()));
    for path in ["la", "lb"] {
        fs::write(dir.join(path), "m001 0.0123\n").unwrap();
    }
    let report = compare(&CompareArgs {
        ledgers: Some([dir.join("la"), dir.join("lb")]),
        ..args(a, b)
    })
    .unwrap();
    assert!(report.identical, "{}", report.text());
    assert_eq!(
        (report.differences, report.samples, report.frames),
        (0, 2, 5)
    );
    assert!(
        report.text().ends_with("RESULT: IDENTICAL"),
        "{}",
        report.text()
    );
}

/// One error moved by one unit in its last place is one difference,
/// named by its field, sample and frame.
#[rstest]
#[case::content_mean("diff.content.mean", |e: &mut FrameDiff| e.content.mean = ulp(e.content.mean))]
#[case::drawn_psnr("diff.drawn.psnr", |e: &mut FrameDiff| e.drawn.psnr = e.drawn.psnr.map(ulp))]
#[case::union_failing("diff.union.failing", |e: &mut FrameDiff| e.union.failing = ulp(e.union.failing))]
fn one_ulp_in_one_error_is_a_difference(#[case] field: &str, #[case] nudge: fn(&mut FrameDiff)) {
    let report = edited(&format!("compare-ulp-{field}"), |samples| {
        nudge(&mut samples[1].1[1].diff);
    });
    assert_eq!(report.differences, 1, "{}", report.text());
    let first = &report.first[0];
    assert_eq!(
        (first.sample.as_deref(), first.frame, first.field.as_str()),
        (Some("m002"), Some(1), field)
    );
    assert_ne!(first.a, first.b);
}

/// 0 and -0 are equal floats with other bits: a difference.
#[test]
fn zero_and_negative_zero_differ() {
    let report = edited_both(
        "compare-zero",
        |samples| samples[0].1[0].diff.drawn.failing = 0.0,
        |samples| samples[0].1[0].diff.drawn.failing = -0.0,
    );
    assert_eq!(fields(&report), ["diff.drawn.failing"], "{}", report.text());
}

/// Runs of two builds (another commit, profile or changes) are refused at
/// the second, and runs of a build that does not know its code at the
/// first, as nothing says two such builds are one; `--across-builds`
/// compares them all.
#[rstest]
#[case::other_commit("commit", Build { commit: Some("d00d".to_owned()), ..build() }, build())]
#[case::other_profile("profile", Build { profile: "debug".to_owned(), ..build() }, build())]
#[case::other_changes("changes", Build { tree: Some(Hex128(3)), ..build() }, build())]
#[case::unidentified("unidentified", Build { commit: None, ..build() }, Build { commit: None, ..build() })]
fn runs_of_two_builds_are_refused_unless_asked(
    #[case] name: &str,
    #[case] theirs: Build,
    #[case] ours: Build,
) {
    let dir = scratch(&format!("compare-builds-{name}"));
    let a = write_report(&dir, "a.json", &report(&ours, samples()));
    let b = write_report(&dir, "b.json", &report(&theirs, samples()));
    let error = compare(&args(a.clone(), b.clone())).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let refused = match ours.identified() {
        true => &b,
        false => &a,
    };
    assert_eq!(error.path_text(), Some(refused.display().to_string()));
    assert_eq!(error.expected.as_deref(), Some(ONE_BUILD));
    let report = compare(&CompareArgs {
        across_builds: true,
        ..args(a, b)
    })
    .unwrap();
    assert!(report.identical, "{}", report.text());
}

/// A record folder reads as the report of the run that wrote it: equal
/// when they hold the same frames, and one hash apart when one differs.
#[rstest]
#[case::equal(false)]
#[case::one_hash(true)]
fn a_record_folder_compares_with_a_report(#[case] differ: bool) {
    let dir = scratch(&format!("compare-folder-{differ}"));
    let mut recorded = samples();
    if differ {
        recorded[0].1[2].coverage = Hex128(0xdead);
    }
    let a = write_records(&dir, "records", &build(), recorded);
    let b = write_report(&dir, "b.json", &report(&build(), samples()));
    for (one, other) in [(a.clone(), b.clone()), (b, a)] {
        let report = compare(&args(one, other)).unwrap();
        assert_eq!(report.identical, !differ, "{}", report.text());
        assert_eq!(report.frames, 5);
        if differ {
            let first = &report.first[0];
            assert_eq!(report.differences, 1);
            assert_eq!(
                (first.sample.as_deref(), first.frame, first.field.as_str()),
                (Some("m001"), Some(2), "coverage")
            );
        }
    }
}

/// Every field a frame is compared by, each changed alone: one
/// difference, naming it. The destructuring fails to build when a frame
/// gains a field, so a new field cannot go uncompared unnoticed.
#[rstest]
#[case::file("file", |f: &mut FrameRecord| f.file.push('x'))]
#[case::time("time", |f: &mut FrameRecord| f.time = ulp(f.time))]
#[case::ours("ours", |f: &mut FrameRecord| f.ours.0 ^= 1)]
#[case::bare("bare", |f: &mut FrameRecord| f.bare.0 ^= 1)]
#[case::shown("shown", |f: &mut FrameRecord| f.shown = None)]
#[case::ours_pixels("ours_pixels", |f: &mut FrameRecord| f.ours_pixels.0 ^= 1)]
#[case::coverage("coverage", |f: &mut FrameRecord| f.coverage.0 ^= 1)]
#[case::shown_mask("shown_mask", |f: &mut FrameRecord| f.shown_mask = Some(Hex128(0)))]
#[case::diff_file("diff.file", |f: &mut FrameRecord| f.diff.file.push('x'))]
#[case::diff_time("diff.time", |f: &mut FrameRecord| f.diff.time = ulp(f.diff.time))]
#[case::content_pixels("diff.content.pixels", |f: &mut FrameRecord| f.diff.content.pixels += 1)]
#[case::content_mean("diff.content.mean", |f: &mut FrameRecord| f.diff.content.mean = ulp(f.diff.content.mean))]
#[case::content_psnr("diff.content.psnr", |f: &mut FrameRecord| f.diff.content.psnr = None)]
#[case::content_failing("diff.content.failing", |f: &mut FrameRecord| f.diff.content.failing = ulp(f.diff.content.failing))]
#[case::drawn_pixels("diff.drawn.pixels", |f: &mut FrameRecord| f.diff.drawn.pixels += 1)]
#[case::drawn_mean("diff.drawn.mean", |f: &mut FrameRecord| f.diff.drawn.mean = ulp(f.diff.drawn.mean))]
#[case::drawn_psnr("diff.drawn.psnr", |f: &mut FrameRecord| f.diff.drawn.psnr = f.diff.drawn.psnr.map(ulp))]
#[case::drawn_failing("diff.drawn.failing", |f: &mut FrameRecord| f.diff.drawn.failing = ulp(f.diff.drawn.failing))]
#[case::union_pixels("diff.union.pixels", |f: &mut FrameRecord| f.diff.union.pixels += 1)]
#[case::union_mean("diff.union.mean", |f: &mut FrameRecord| f.diff.union.mean = ulp(f.diff.union.mean))]
#[case::union_psnr("diff.union.psnr", |f: &mut FrameRecord| f.diff.union.psnr = f.diff.union.psnr.map(ulp))]
#[case::union_failing("diff.union.failing", |f: &mut FrameRecord| f.diff.union.failing = ulp(f.diff.union.failing))]
fn every_frame_field_is_compared(#[case] field: &str, #[case] edit: fn(&mut FrameRecord)) {
    let FrameRecord {
        index: _,
        file: _,
        time: _,
        ours: _,
        bare: _,
        shown: _,
        ours_pixels: _,
        coverage: _,
        shown_mask: _,
        diff:
            FrameDiff {
                file: _,
                time: _,
                content:
                    DiffError {
                        pixels: _,
                        mean: _,
                        psnr: _,
                        failing: _,
                    },
                drawn: _,
                union: _,
            },
        ms: _,
    } = frame(0);
    // The index is compared too, but it is its frame's place (the readers
    // check it), so it cannot differ between two runs read.
    let compared = FRAME.len() + ERRORS.len() * ERROR_FIELDS.len();
    assert_eq!(
        compared, 23,
        "a field was added to or dropped from the tables"
    );
    // The readers refuse a frame whose file or time is not its errors', so
    // those two pairs change together and give two differences.
    let report = edited(&format!("compare-field-{field}"), |samples| {
        let frame = &mut samples[0].1[1];
        edit(frame);
        match field {
            "file" => frame.diff.file.clone_from(&frame.file),
            "diff.file" => frame.file.clone_from(&frame.diff.file),
            "time" => frame.diff.time = frame.time,
            "diff.time" => frame.time = frame.diff.time,
            "shown" | "shown_mask" => {
                frame.shown_mask = frame.shown_mask.filter(|_| frame.shown.is_some())
            }
            _ => {}
        }
    });
    let found = fields(&report);
    assert!(found.contains(&field), "{field}: {}", report.text());
    for other in &found {
        let paired = [
            ("file", "diff.file"),
            ("time", "diff.time"),
            ("shown", "shown_mask"),
        ]
        .iter()
        .any(|(one, two)| [*one, *two].contains(other) && [*one, *two].contains(&field));
        assert!(*other == field || paired, "{field} also moved {other}");
    }
}

/// What differs about a sample as a whole: its frame count, its failure,
/// its entry, and whether each side holds it.
#[rstest]
#[case::frame_count("frames", |r: &mut FidelityRun| frames_of(r, "m001").truncate(2))]
#[case::measured_or_failed("state", |r: &mut FidelityRun| fail(r, "m001", Kind::Io))]
#[case::failure_kind("failure kind", |r: &mut FidelityRun| fail(r, "m002", Kind::Syntax))]
#[case::only_one_side("state", |r: &mut FidelityRun| { r.samples.remove("m002"); })]
#[case::entry("entry", |r: &mut FidelityRun| if let Some(SampleRun::Measured { entry, .. }) = r.samples.get_mut("m001") { entry.0 = 8; })]
fn a_sample_differs_as_a_whole(#[case] field: &str, #[case] edit: fn(&mut FidelityRun)) {
    let dir = scratch(&format!("compare-sample-{}", field.replace(' ', "-")));
    let mut ours = report(&build(), samples());
    fail(&mut ours, "m002", Kind::Invalid);
    let mut theirs = ours.clone();
    edit(&mut theirs);
    let a = write_report(&dir, "a.json", &ours);
    let b = write_report(&dir, "b.json", &theirs);
    let report = compare(&args(a, b)).unwrap();
    assert_eq!(fields(&report), [field], "{}", report.text());
    assert_eq!(report.first[0].frame, None);
}

/// The frames of `id` in `run`.
fn frames_of<'a>(run: &'a mut FidelityRun, id: &str) -> &'a mut Vec<FrameRun> {
    match run.samples.get_mut(id) {
        Some(SampleRun::Measured { frames, .. }) => frames,
        _ => panic!("{id} is not measured"),
    }
}

/// Makes `id` of `run` a sample that failed with `kind`.
fn fail(run: &mut FidelityRun, id: &str, kind: Kind) {
    let message = format!("{id} failed");
    run.samples
        .insert(id.to_owned(), SampleRun::Failed { kind, message });
}

/// Draw times, sources, platforms, thread counts and failure messages say
/// how a run went, not what it drew: none of them is a difference.
#[test]
fn how_a_run_went_is_not_a_difference() {
    let dir = scratch("compare-how");
    let mut ours = report(&build(), samples());
    fail(&mut ours, "m002", Kind::Invalid);
    let mut theirs = ours.clone();
    theirs.threads = 10;
    theirs.platform.simd = "sse4".to_owned();
    fail(&mut theirs, "m002", Kind::Invalid);
    if let Some(SampleRun::Failed { message, .. }) = theirs.samples.get_mut("m002") {
        message.push_str(" elsewhere");
    }
    for run in frames_of(&mut theirs, "m001") {
        run.frame.ms.draw += 1.0;
        run.source = Source::Reused {
            dir: PathBuf::from("records/m001"),
        };
    }
    let a = write_report(&dir, "a.json", &ours);
    let b = write_report(&dir, "b.json", &theirs);
    let report = compare(&args(a, b)).unwrap();
    assert!(report.identical, "{}", report.text());
}

/// A sample folder without a record (its sample failed, or never ran) is
/// a sample with no record, unlike a failed one in a report.
#[test]
fn a_folder_without_a_record_is_a_sample_with_none() {
    let dir = scratch("compare-unrecorded");
    let a = write_records(&dir, "ra", &build(), samples());
    let b = write_records(&dir, "rb", &build(), samples());
    for root in [&a, &b] {
        fs::create_dir_all(root.join("m003")).unwrap();
    }
    assert!(compare(&args(a.clone(), b)).unwrap().identical);
    let mut run = report(&build(), samples());
    fail(&mut run, "m003", Kind::Io);
    let c = write_report(&dir, "c.json", &run);
    let report = compare(&args(a, c)).unwrap();
    assert_eq!(fields(&report), ["state"], "{}", report.text());
}

#[test]
fn ledgers_are_compared_byte_for_byte() {
    let dir = scratch("compare-ledgers");
    let a = write_report(&dir, "a.json", &report(&build(), samples()));
    let b = write_report(&dir, "b.json", &report(&build(), samples()));
    fs::write(dir.join("la"), "m001 0.0123\nm002 0.5\n").unwrap();
    fs::write(dir.join("lb"), "m001 0.0123\nm002 0.6\n").unwrap();
    let report = compare(&CompareArgs {
        ledgers: Some([dir.join("la"), dir.join("lb")]),
        ..args(a, b)
    })
    .unwrap();
    assert_eq!(fields(&report), ["ledger"], "{}", report.text());
    let first = &report.first[0];
    assert_eq!((first.sample.as_ref(), first.frame), (None, None));
    assert_eq!(first.at, Some(Offset { byte: 19, line: 2 }));
}

#[test]
fn only_the_first_20_differences_are_kept() {
    let report = edited("compare-many", |samples| {
        for (_, frames) in samples.iter_mut() {
            for frame in frames {
                frame.ours.0 ^= 1;
                frame.bare.0 ^= 1;
                frame.coverage.0 ^= 1;
                frame.ours_pixels.0 ^= 1;
                frame.diff.content.pixels += 1;
            }
        }
    });
    assert_eq!((report.differences, report.first.len()), (25, 20));
    assert!(report.text().contains("and 5 more"), "{}", report.text());
}

/// What a comparison prints: each difference with both values, floats with
/// their bits, and the result.
#[test]
fn compare_text() {
    let report = edited("compare-text", |samples| {
        let frame = &mut samples[0].1[0];
        frame.diff.content.mean = ulp(frame.diff.content.mean);
        frame.shown_mask = Some(Hex128(0xbeef));
        samples[1].1.pop();
    });
    insta::assert_snapshot!(report.text());
}

/// A record folder that holds no record, or a record of another sample
/// than its folder's, is refused at the folder.
#[rstest]
#[case::no_record(false)]
#[case::other_sample(true)]
fn a_folder_that_is_not_records_is_refused(#[case] other_sample: bool) {
    let dir = scratch(&format!("compare-not-records-{other_sample}"));
    let (folder, refused) = match other_sample {
        true => {
            let root = write_records(&dir, "r", &build(), samples());
            fs::rename(root.join("m002"), root.join("m009")).unwrap();
            (root.clone(), root.join("m009"))
        }
        false => {
            fs::create_dir_all(dir.join("r/work")).unwrap();
            (dir.join("r"), dir.join("r"))
        }
    };
    let b = write_report(&dir, "b.json", &report(&build(), samples()));
    let error = compare(&args(folder, b)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(refused.display().to_string()));
}

/// Each error text `compare` refuses with, pinned once.
#[test]
fn compare_error_messages() {
    let dir = scratch("compare-messages");
    let redacted = |error: Diagnostic| {
        error
            .to_string()
            .replace(&dir.display().to_string(), "<dir>")
    };
    let a = write_report(&dir, "a.json", &report(&build(), samples()));
    let other = Build {
        commit: Some("d00d".to_owned()),
        tree: Some(Hex128(3)),
        ..build()
    };
    let b = write_report(&dir, "b.json", &report(&other, samples()));
    let unidentified = Build {
        commit: None,
        ..build()
    };
    let c = write_report(&dir, "c.json", &report(&unidentified, samples()));
    let root = write_records(&dir, "r", &build(), samples());
    fs::rename(root.join("m002"), root.join("m009")).unwrap();
    fs::create_dir_all(dir.join("empty/work")).unwrap();
    let messages = [
        compare(&args(a.clone(), b)).unwrap_err(),
        compare(&args(a.clone(), c)).unwrap_err(),
        compare(&args(root, a.clone())).unwrap_err(),
        compare(&args(dir.join("empty"), a)).unwrap_err(),
    ];
    insta::assert_snapshot!(messages.map(redacted).join("\n"));
}
