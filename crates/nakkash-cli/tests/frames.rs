//! End-to-end tests of `nakkash frames`: a recorded or prepared sample's
//! frames drawn again from its folder alone, each printed as one JSON line
//! with the content hashes its record names, and kept with `--record`,
//! `draws.json` last, with what the process cost; an index past the
//! sample, a folder that is not a recorded sample, a folder to keep frames
//! in that is the sample's or a record's, and drawing other than the
//! reference way are refused. With `--hashes FILE`, what `draws.json`
//! would name is written to FILE alone, at any thread count the same, and
//! never inside the sample's folder.

mod support;

use std::path::{Path, PathBuf};

use nakkash_engine::record::{DRAWS, FrameDraws, FrameHashes, RECORD, read_sample};
use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::Value;

use support::{arg, nakkash, scratch, star_manifest, stderr, stdout};

/// Records the star manifest under `dir`; the records' folder.
fn recorded(dir: &Path) -> PathBuf {
    let manifest = star_manifest(dir);
    let records = dir.join("records");
    let out = nakkash(&[
        "fidelity",
        arg(&manifest),
        "--work",
        arg(dir),
        "--record",
        arg(&records),
        "--record-cap",
        "1",
    ]);
    assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    records
}

#[test]
fn frames_prints_the_recorded_hashes() {
    let records = recorded(&scratch("frames-hashes"));
    for id in ["star", "hidden"] {
        let folder = records.join(id);
        let out = nakkash(&["frames", arg(&folder), "--frames", "2,0,1"]);
        assert!(out.status.success(), "{}", stderr(&out));
        let lines: Vec<Value> = stdout(&out)
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let record = read_sample(&folder).unwrap();
        assert_eq!(lines.len(), record.frames.len(), "{id}");
        for (line, frame) in lines.iter().zip(&record.frames) {
            let shown = frame.shown_mask.map(|hash| hash.to_string());
            assert_eq!(line["index"], frame.index, "{id}: in index order");
            assert_eq!(line["ours"], frame.ours_pixels.to_string(), "{id}");
            assert_eq!(line["coverage"], frame.coverage.to_string(), "{id}");
            assert_eq!(line["shown"], serde_json::json!(shown), "{id}");
            let ms = line["ms"].as_object().unwrap();
            let keys: Vec<&str> = ms.keys().map(String::as_str).collect();
            assert_eq!(keys, ["draw", "coverage", "shown"], "{id}");
            assert!(
                ms.values()
                    .all(|ms| ms.as_f64().is_some_and(|ms| ms >= 0.0))
            );
        }
    }
}

/// Every index is checked before any frame is drawn, so nothing is
/// printed for a list that names one past the sample.
#[test]
fn frames_refuses_an_index_past_the_sample() {
    let records = recorded(&scratch("frames-past"));
    let out = nakkash(&["frames", arg(&records.join("star")), "--frames", "0,3"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    insta::assert_snapshot!(stderr(&out));
    // An index named twice is drawn once.
    let out = nakkash(&["frames", arg(&records.join("star")), "--frames", "1,1"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out).lines().count(), 1);
}

/// A list that is not indices is a usage error, before anything is read.
#[rstest]
#[case::an_empty_item("0,,3")]
#[case::a_word("x")]
#[case::nothing("")]
#[case::negative("-1")]
fn frames_refuses_a_list_that_is_not_indices(#[case] list: &str) {
    let out = nakkash(&["frames", "no-such-sample", "--frames", list]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    let err = stderr(&out);
    assert!(
        err.starts_with("error: ") && err.contains("--frames"),
        "{err}"
    );
}

/// `text` with the first hash after each `marker` written as `name`.
fn redacted(text: &str, marker: &str, name: &str) -> String {
    match text.find(marker) {
        Some(at) => {
            let start = at + marker.len();
            format!("{}{name}{}", &text[..start], &text[start + 32..])
        }
        None => text.to_owned(),
    }
}

/// The folder's scene and replay are read only against its record: a
/// scene a later run wrote over the recorded one is refused, naming the
/// file, and so is a folder whose record is gone; nothing is drawn.
#[test]
fn frames_refuses_files_its_record_does_not_name() {
    let records = recorded(&scratch("frames-unnamed"));
    let folder = records.join("star");
    let scene = folder.join("scene.json");
    let text = std::fs::read_to_string(&scene).unwrap();
    std::fs::write(&scene, text.replacen('{', "{\"bg\":\"#000000\",", 1)).unwrap();
    let out = nakkash(&["frames", arg(&folder), "--frames", "0"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    let err = stderr(&out)
        .replace(&records.display().to_string(), "<records>")
        .replace(std::path::MAIN_SEPARATOR, "/");
    let err = redacted(
        &redacted(&err, "hashes to ", "<found>"),
        "not to the ",
        "<recorded>",
    );
    insta::assert_snapshot!(err);
    std::fs::write(&scene, text).unwrap();
    assert!(
        nakkash(&["frames", arg(&folder), "--frames", "0"])
            .status
            .success()
    );
    std::fs::remove_file(folder.join("record.json")).unwrap();
    let out = nakkash(&["frames", arg(&folder), "--frames", "0"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    let err = stderr(&out);
    assert!(
        err.starts_with("error: cannot read `") && err.contains("record.json"),
        "{err}"
    );
}

/// A frame is drawn as its fidelity run drew it: on the CPU, at precise
/// quality; asked otherwise, it refuses before reading the sample.
#[rstest]
#[case::on_the_gpu("gpu", &["--gpu"])]
#[case::at_fast_quality("fast", &["--quality", "fast"])]
fn frames_draws_only_as_the_reference_does(#[case] name: &str, #[case] extra: &[&str]) {
    let mut args = vec!["frames", "sample", "--frames", "0"];
    args.extend_from_slice(extra);
    let out = nakkash(&args);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    insta::assert_snapshot!(format!("frames_refuses_{name}"), stderr(&out));
}

/// A folder without a recorded sample's files is an I/O error naming the
/// record it lacks.
#[test]
fn frames_needs_a_recorded_sample() {
    let dir = scratch("frames-empty");
    let out = nakkash(&["frames", arg(&dir), "--frames", "0", "--quality", "precise"]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(err.starts_with("error: cannot read `"), "{err}");
    assert!(err.contains("record.json"), "{err}");
}

/// The hashes of each line `out` printed, without its times.
fn hashes(out: &std::process::Output) -> Vec<Value> {
    stdout(out)
        .lines()
        .map(|line| {
            let mut line: Value = serde_json::from_str(line).unwrap();
            line.as_object_mut().unwrap().remove("ms");
            line
        })
        .collect()
}

/// A prepared sample's frames are drawn from its plan folder as a recorded
/// one's are: the same lines, hash for hash.
#[test]
fn frames_draws_a_prepared_folder() {
    let dir = scratch("frames-prepared");
    let records = recorded(&dir);
    let plans = dir.join("plans");
    let manifest = star_manifest(&dir);
    let out = nakkash(&["fidelity", arg(&manifest), "--prepare", arg(&plans)]);
    assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    for id in ["star", "hidden"] {
        let planned = nakkash(&["frames", arg(&plans.join(id)), "--frames", "0,1,2"]);
        assert!(planned.status.success(), "{}", stderr(&planned));
        let full = nakkash(&["frames", arg(&records.join(id)), "--frames", "0,1,2"]);
        assert_eq!(hashes(&planned), hashes(&full), "{id}");
        assert_eq!(hashes(&planned).len(), 3);
    }
}

/// `--record` keeps the frames drawn and their draws, and prints the same
/// lines as a run that keeps none; `draws.json` names the record's hashes
/// and what the process cost, its threads and budget as the flags gave
/// them.
#[test]
fn the_cost_is_reported() {
    let dir = scratch("frames-cost");
    let records = recorded(&dir);
    let folder = records.join("hidden");
    let kept = dir.join("kept");
    let out = nakkash(&[
        "--threads",
        "2",
        "--mem-mib",
        "300",
        "frames",
        arg(&folder),
        "--frames",
        "2,0",
        "--record",
        arg(&kept),
        "--record-cap",
        "1",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let plain = nakkash(&["frames", arg(&folder), "--frames", "0,2"]);
    assert_eq!(hashes(&out), hashes(&plain));
    let draws = FrameDraws::read(&kept).unwrap();
    assert_eq!((draws.cost.threads, draws.cost.mem_mib), (2, 300));
    assert!(draws.cost.max_rss_mib > 0, "{:?}", draws.cost);
    // Windows counts a process's time in steps of 1/64 s.
    assert!(draws.cost.user_s > 0.0 || cfg!(windows), "{:?}", draws.cost);
    let record = read_sample(&folder).unwrap();
    assert_eq!(draws.sample, "hidden");
    assert_eq!((draws.scene, draws.replay), (record.scene, record.replay));
    let indices: Vec<usize> = draws.frames.iter().map(|f| f.index).collect();
    assert_eq!(indices, [0, 2]);
    for frame in &draws.frames {
        let recorded = &record.frames[frame.index];
        assert_eq!(frame.identities, recorded.identities());
        assert_eq!(frame.ours_pixels, recorded.ours_pixels);
        assert_eq!(frame.shown_mask, recorded.shown_mask);
        assert!(kept.join(format!("f{:04}.shown", frame.index)).exists());
    }
}

/// A run that stops at its cap part way, its first frame kept and printed
/// and its second over the cap, leaves no `draws.json`, not even the one
/// before it, and no frame file of the drawing before it.
#[test]
fn draws_json_is_written_last_and_whole() {
    let dir = scratch("frames-capped");
    let records = recorded(&dir);
    let folder = records.join("star");
    let kept = dir.join("kept");
    let keep = |cap: &str| {
        nakkash(&[
            "frames",
            arg(&folder),
            "--frames",
            "0,1,2",
            "--record",
            arg(&kept),
            "--record-cap",
            cap,
        ])
    };
    assert!(keep("1").status.success());
    assert!(kept.join(DRAWS).exists() && kept.join("f0002.cov").exists());
    let size = |index: usize| -> u64 {
        ["ours.lz4", "cov"]
            .iter()
            .map(|ending| {
                let file = kept.join(format!("f{index:04}.{ending}"));
                std::fs::metadata(file).unwrap().len()
            })
            .sum()
    };
    // Room for the first frame's files and half the second's.
    let cap = size(0) + size(1) / 2;
    let out = keep(&format!("{}", cap as f64 / f64::from(1u32 << 30)));
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    let printed = stdout(&out);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 1, "the first frame, kept, is printed");
    assert!(lines[0].starts_with("{\"index\":0,"), "{}", lines[0]);
    let err = stderr(&out);
    assert!(err.contains("cap"), "{err}");
    assert!(!kept.join(DRAWS).exists());
    assert!(!kept.join("draws.json.tmp").exists());
    assert!(kept.join("f0000.cov").exists(), "the first frame was kept");
    assert!(!kept.join("f0001.cov").exists() && !kept.join("f0002.cov").exists());
}

/// Frames are never kept in the sample's own folder, under any spelling,
/// nor in a record's; the record is left whole.
#[rstest]
#[case::the_sample("sample")]
#[case::another_spelling("spelling")]
#[case::a_record("record")]
fn frames_keeps_frames_apart_from_samples(#[case] name: &str) {
    let dir = scratch(&format!("frames-apart-{name}"));
    let records = recorded(&dir);
    let folder = records.join("star");
    let out_dir = match name {
        "sample" => folder.clone(),
        "spelling" => records.join("hidden/../star"),
        _ => records.join("hidden"),
    };
    let before = std::fs::read(folder.join(RECORD)).unwrap();
    let out = nakkash(&[
        "frames",
        arg(&folder),
        "--frames",
        "0",
        "--record",
        arg(&out_dir),
        "--record-cap",
        "1",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    let err = stderr(&out)
        .replace(&records.display().to_string(), "<records>")
        .replace(std::path::MAIN_SEPARATOR, "/");
    insta::assert_snapshot!(format!("frames_keeps_frames_apart_from_{name}"), err);
    assert_eq!(std::fs::read(folder.join(RECORD)).unwrap(), before);
    assert!(folder.join("f0000.ours.lz4").exists());
    assert!(records.join("hidden/f0000.ours.lz4").exists());
}

/// `--record` and `--record-cap` go together.
#[rstest]
#[case::record_alone(&["--record", "kept"])]
#[case::cap_alone(&["--record-cap", "1"])]
fn frames_record_needs_its_cap(#[case] extra: &[&str]) {
    let mut args = vec!["frames", "sample", "--frames", "0"];
    args.extend_from_slice(extra);
    let out = nakkash(&args);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).starts_with("error: "), "{}", stderr(&out));
}

/// `--phases` needs a binary with coverage counters: this one has none,
/// so it refuses before reading the sample, writing nothing.
#[test]
fn frames_splits_phases_only_with_counters() {
    let dir = scratch("frames-phases");
    let phases = dir.join("phases");
    let out = nakkash(&[
        "frames",
        "no-such-sample",
        "--frames",
        "0",
        "--phases",
        arg(&phases),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    insta::assert_snapshot!(stderr(&out));
    assert!(!phases.exists());
}

/// The names of the entries of the folder `dir`, sorted.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Draws `frames` of the sample in `folder` with `--hashes` into `file`,
/// on `threads` threads; the run's output.
fn hash(folder: &Path, frames: &str, file: &Path, threads: &str) -> std::process::Output {
    let out = nakkash(&[
        "--threads",
        threads,
        "frames",
        arg(folder),
        "--frames",
        frames,
        "--hashes",
        arg(file),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    out
}

/// `json` without the keys that say how a run went rather than what it
/// drew: the schema, the cost and each frame's times.
fn drawn_part(json: impl serde::Serialize) -> Value {
    let mut json = serde_json::to_value(json).unwrap();
    let object = json.as_object_mut().unwrap();
    object.remove("schema");
    object.remove("cost");
    for frame in object["frames"].as_array_mut().unwrap() {
        frame.as_object_mut().unwrap().remove("ms");
    }
    json
}

/// `--hashes` prints the lines a plain run prints and writes FILE alone,
/// naming what `--record`'s `draws.json` names for the same frames, the
/// record's lists and hashes among them; the sample's folder is left as
/// it was.
#[test]
fn hashes_equal_the_record_and_keep_no_frame_files() {
    let dir = scratch("frames-hashes-file");
    let records = recorded(&dir);
    for id in ["star", "hidden"] {
        let folder = records.join(id);
        let before = entries(&folder);
        let out = dir.join(format!("hashes-{id}"));
        std::fs::create_dir_all(&out).unwrap();
        let file = out.join("frames.json");
        let hashed = hash(&folder, "2,0", &file, "2");
        let plain = nakkash(&["frames", arg(&folder), "--frames", "0,2"]);
        assert_eq!(hashes(&hashed), hashes(&plain), "{id}");
        assert_eq!(entries(&out), ["frames.json"], "{id}: the one file");
        assert_eq!(entries(&folder), before, "{id}");
        let written = FrameHashes::read(&file).unwrap();
        let record = read_sample(&folder).unwrap();
        assert_eq!(written.sample, id);
        assert_eq!(
            (written.scene, written.replay),
            (record.scene, record.replay)
        );
        for frame in &written.frames {
            let recorded = &record.frames[frame.index];
            assert_eq!(frame.identities, recorded.identities(), "{id}");
            assert_eq!(frame.ours_pixels, recorded.ours_pixels, "{id}");
            assert_eq!(frame.coverage, recorded.coverage, "{id}");
            assert_eq!(frame.shown_mask, recorded.shown_mask, "{id}");
            assert!(frame.ms.draw > 0.0, "{id}");
        }
        assert_eq!((written.cost.threads, written.cost.mem_mib > 0), (2, true));
        assert!(written.cost.max_rss_mib > 0);
        // Windows counts a process's time in steps of 1/64 s.
        assert!(written.cost.user_s > 0.0 || cfg!(windows));
        let kept = dir.join(format!("kept-{id}"));
        let recording = nakkash(&[
            "--threads",
            "2",
            "frames",
            arg(&folder),
            "--frames",
            "0,2",
            "--record",
            arg(&kept),
            "--record-cap",
            "1",
        ]);
        assert!(recording.status.success(), "{}", stderr(&recording));
        let draws = FrameDraws::read(&kept).unwrap();
        assert_eq!(drawn_part(&written), drawn_part(&draws), "{id}");
        assert_eq!(written.cost.threads, draws.cost.threads);
        assert_eq!(written.cost.mem_mib, draws.cost.mem_mib);
    }
}

/// What a frame drew does not depend on the thread count: one thread and
/// four draw every frame to the same hashes, each run naming its own.
#[test]
fn hashes_at_one_and_four_threads_are_equal() {
    let dir = scratch("frames-hashes-threads");
    let records = recorded(&dir);
    for id in ["star", "hidden"] {
        let folder = records.join(id);
        let [one, four] = ["1", "4"].map(|threads| {
            let file = dir.join(format!("{id}-{threads}.json"));
            hash(&folder, "0,1,2", &file, threads);
            FrameHashes::read(&file).unwrap()
        });
        assert_eq!(drawn_part(&one), drawn_part(&four), "{id}");
        assert_eq!((one.cost.threads, four.cost.threads), (1, 4));
        assert_eq!(one.frames.len(), 3);
    }
}

/// `--hashes` keeps no frame and splits no phase: it is refused beside
/// `--record`, `--record-cap` or `--phases`, before anything is read or
/// written.
#[rstest]
#[case::record(&["--record", "kept", "--record-cap", "1"])]
#[case::record_cap(&["--record-cap", "1"])]
#[case::phases(&["--phases", "phases"])]
fn hashes_conflict_with_record_and_phases(#[case] extra: &[&str]) {
    let dir = scratch(&format!(
        "frames-hashes-conflict-{}",
        extra[0].trim_start_matches('-')
    ));
    let file = dir.join("hashes.json");
    let mut args = vec![
        "frames",
        "no-such-sample",
        "--frames",
        "0",
        "--hashes",
        arg(&file),
    ];
    args.extend_from_slice(extra);
    let out = nakkash(&args);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    let err = stderr(&out);
    assert!(
        err.starts_with("error: ") && err.contains("cannot be used with"),
        "{err}"
    );
    assert_eq!(entries(&dir), Vec::<String>::new(), "nothing written");
}

/// FILE never lies in the sample's folder or under it, under any spelling
/// of its path: refused before anything is drawn, the folder left as it
/// was.
#[rstest]
#[case::in_the_sample("in")]
#[case::under_the_sample("under")]
#[case::another_spelling("spelling")]
fn a_hashes_file_inside_the_sample_is_refused(#[case] name: &str) {
    let dir = scratch(&format!("frames-hashes-inside-{name}"));
    let records = recorded(&dir);
    let folder = records.join("star");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    let before = entries(&folder);
    let file = match name {
        "in" => folder.join("hashes.json"),
        "under" => folder.join("sub/hashes.json"),
        _ => records.join("hidden/../star/hashes.json"),
    };
    let out = nakkash(&[
        "frames",
        arg(&folder),
        "--frames",
        "0",
        "--hashes",
        arg(&file),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    let err = stderr(&out)
        .replace(&records.display().to_string(), "<records>")
        .replace(std::path::MAIN_SEPARATOR, "/");
    insta::assert_snapshot!(
        format!("a_hashes_file_inside_the_sample_is_refused_{name}"),
        err
    );
    assert_eq!(entries(&folder), before);
    assert!(!file.exists());
}

/// A run stopped by an index past the sample leaves no FILE, not even the
/// one before it, and prints nothing.
#[test]
fn a_stopped_hashes_run_leaves_no_file() {
    let dir = scratch("frames-hashes-stopped");
    let records = recorded(&dir);
    let folder = records.join("star");
    let out = dir.join("hashes");
    std::fs::create_dir_all(&out).unwrap();
    let file = out.join("star.json");
    hash(&folder, "0", &file, "1");
    assert!(FrameHashes::read(&file).is_ok());
    let stopped = nakkash(&[
        "frames",
        arg(&folder),
        "--frames",
        "0,3",
        "--hashes",
        arg(&file),
    ]);
    assert_eq!(stopped.status.code(), Some(2));
    assert_eq!(stdout(&stopped), "");
    assert_eq!(entries(&out), Vec::<String>::new(), "no FILE, no FILE.tmp");
}
