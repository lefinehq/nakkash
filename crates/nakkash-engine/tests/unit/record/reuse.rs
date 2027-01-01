//! Unit tests for `src/record/reuse.rs`: a reuse list read only on its own
//! platform, a record opened only when its build and platform allow it, and
//! each branch of the rule that decides whether a frame is read, drawn or
//! refused.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use rstest::rstest;

use super::*;
use crate::DiffOptions;
use crate::diff::tests::{SCENE, options, references, renders, session};
use crate::diff::{Error, FrameDiff};
use crate::record::draws::tests::draws;
use crate::record::replay::replay_hash;
use crate::record::tests::{as_json, room, scratch, scratch_path};
use crate::record::{
    Build, Draw, FramePlan, PlanSchema, PlannedFrame, Schema, Source, Stored, Target, Times,
    begin_plan, draw_frames, read_pinned, write_prepared, write_sample,
};

/// An identified build, as a binary built in its checkout names itself.
fn build() -> Build {
    Build {
        commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: None,
        profile: "test".to_owned(),
    }
}

/// The identities of frame `index` in [`record`].
fn identities(index: usize) -> Identities {
    let index = index as u128;
    Identities {
        ours: Hex128(0x100 + index),
        bare: Hex128(0x200 + index),
        shown: (index == 1).then_some(Hex128(0x300)),
    }
}

/// The time of frame `index` in [`record`].
fn time(index: usize) -> f64 {
    index as f64 / 10.0
}

/// Frame `index` of [`record`].
fn frame(index: usize) -> FrameRecord {
    let file = format!("f{index:04}.png");
    let Identities { ours, bare, shown } = identities(index);
    FrameRecord {
        index,
        file: file.clone(),
        time: time(index),
        ours,
        bare,
        shown,
        ours_pixels: Hex128(0xa),
        coverage: Hex128(0xb),
        shown_mask: shown.map(|_| Hex128(0xc)),
        diff: FrameDiff {
            file,
            time: time(index),
            content: Error::default(),
            drawn: Error::default(),
            union: Error::default(),
        },
        ms: Times::default(),
    }
}

/// A record of three frames, made on this machine by an identified build.
fn record() -> SampleRecord {
    SampleRecord {
        schema: Schema::V1,
        sample: "m001".to_owned(),
        platform: Platform::current(),
        build: build(),
        entry: Hex128(0xe),
        scene: Hex128(0x5ce),
        replay: Hex128(0x7e9),
        frames: (0..3).map(frame).collect(),
    }
}

/// [`record`] changed by `change`, written into a scratch folder for
/// `name`, and a runner's list pinned to what was written, vouching for
/// every frame of [`record`] as it was before the change.
fn written(name: &str, change: impl FnOnce(&mut SampleRecord)) -> (PathBuf, SampleReuse) {
    let dir = scratch(&format!("reuse-{name}"));
    let mut changed = record();
    change(&mut changed);
    write_sample(&dir, &changed, &room()).unwrap();
    let mut reuse = SampleReuse::every_frame(dir.clone()).unwrap();
    only(&mut reuse).frames = (0..3).map(|i| (i, identities(i))).collect();
    (dir, reuse)
}

/// What the runs of these tests draw from: [`record`]'s sample, scene and
/// replay.
fn from() -> DrawnFrom {
    DrawnFrom {
        sample: "m001".to_owned(),
        scene: Hex128(0x5ce),
        replay: Hex128(0x7e9),
    }
}

/// `reuse`'s sources opened for a run that draws from [`from`].
fn open(reuse: &SampleReuse) -> Result<Reusing> {
    Reusing::open(reuse, &from())
}

/// The one source of `reuse`.
fn only(reuse: &mut SampleReuse) -> &mut FrameSource {
    &mut reuse.sources[0]
}

/// [`draws`]: frames 1 and 3, made on this machine, drawn from [`from`],
/// changed by `change` and written into a scratch folder for `name`; and a
/// source taking every frame from them, pinned to what was written.
fn drawn(name: &str, change: impl FnOnce(&mut FrameDraws)) -> (PathBuf, FrameSource) {
    let dir = scratch(&format!("reuse-{name}"));
    let mut written = draws();
    written.platform = Platform::current();
    (written.scene, written.replay) = (from().scene, from().replay);
    change(&mut written);
    written.write(&dir, &room()).unwrap();
    let (written, pin) = FrameDraws::read_pinned(&dir).unwrap();
    let frames = (written.frames.iter())
        .map(|frame| (frame.index, frame.identities))
        .collect();
    let source = FrameSource {
        dir: dir.clone(),
        kind: SourceKind::Draws,
        pin,
        frames,
    };
    (dir, source)
}

/// The error of opening [`drawn`] frames changed by `change`, alone.
fn open_drawn(name: &str, change: fn(&mut FrameDraws)) -> String {
    let (_, source) = drawn(name, change);
    let reuse = SampleReuse {
        sources: vec![source],
    };
    open(&reuse).unwrap_err().to_string()
}

/// A replay of one frame on a 40 by 20 canvas: not [`from`]'s.
fn forty_by_twenty() -> Replay {
    Replay {
        times: vec![0.0],
        ignore: Vec::new(),
        width: 40,
        height: 20,
    }
}

/// [`record`], written and opened for reuse.
fn opened(name: &str) -> Reusing {
    open(&written(name, |_| {}).1).unwrap()
}

/// A reuse list for this machine with one sample, as JSON.
fn reuse_json(platform: &Platform, dir: &str) -> String {
    serde_json::json!({
        "schema": "nakkash.FidelityReuse.2",
        "platform": platform,
        "samples": {"m001": {"sources": [
            {"dir": dir, "kind": "Record", "pin": Hex128(0xf), "frames": {"1": identities(1)}},
            {"dir": format!("{dir}-draws"), "kind": "Draws", "pin": Hex128(0xd), "frames": {"2": identities(2)}},
        ]}},
    })
    .to_string()
}

#[test]
fn the_runner_may_vouch_for_every_frame_of_a_record() {
    let dir = scratch("reuse-every");
    write_sample(&dir, &record(), &room()).unwrap();
    let reuse = SampleReuse::every_frame(dir.clone()).unwrap();
    let [source] = &reuse.sources[..] else {
        panic!("one source: {reuse:?}");
    };
    assert_eq!((&source.dir, source.kind), (&dir, SourceKind::Record));
    assert_eq!(source.pin, read_pinned(&dir).unwrap().1);
    assert_eq!(
        source.frames,
        BTreeMap::from([(0, identities(0)), (1, identities(1)), (2, identities(2))])
    );
    assert_eq!(frame(1).identities(), identities(1));
    let missing = scratch("reuse-every-missing");
    assert_eq!(
        SampleReuse::every_frame(missing).unwrap_err().kind,
        Kind::Io
    );
}

/// The list pins the record its runner judged: one written over it since,
/// by another build that draws the same lists, is refused, though every
/// identity still agrees.
#[test]
fn a_record_recorded_again_after_the_list_was_made_is_refused() {
    let (dir, reuse) = written("again", |_| {});
    let mut again = record();
    again.build.commit = Some("fedcba9876543210fedcba9876543210fedcba98".to_owned());
    write_sample(&dir, &again, &room()).unwrap();
    let error = open(&reuse).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.as_ref().expect("a path").to_string();
    assert_eq!(place, dir.join(RECORD).display().to_string());
    // A list made from the record as it is now opens it.
    let fresh = SampleReuse::every_frame(dir).unwrap();
    assert_eq!(
        as_json(open(&fresh).unwrap().records().next().unwrap()),
        as_json(&again)
    );
}

#[test]
fn a_reuse_list_reads_its_folders_from_its_own_folder() {
    let dir = scratch("reuse-list");
    let path = dir.join("reuse.json");
    fs::write(&path, reuse_json(&Platform::current(), "records/m001")).unwrap();
    let reuse = Reuse::read(&path).unwrap();
    assert_eq!(reuse.schema, ReuseSchema::V2);
    assert_eq!(reuse.platform.unlike(&Platform::current()), None);
    let sources = &reuse.samples["m001"].sources;
    let kinds: Vec<SourceKind> = sources.iter().map(|source| source.kind).collect();
    assert_eq!(kinds, [SourceKind::Record, SourceKind::Draws]);
    assert_eq!(sources[0].dir, dir.join("records/m001"));
    assert_eq!(sources[1].dir, dir.join("records/m001-draws"));
    assert_eq!(sources[0].frames, BTreeMap::from([(1, identities(1))]));
    assert_eq!(sources[1].frames, BTreeMap::from([(2, identities(2))]));
    assert_eq!((sources[0].pin, sources[1].pin), (Hex128(0xf), Hex128(0xd)));
    // An absolute folder stays as it is.
    fs::write(&path, reuse_json(&Platform::current(), "/records/m001")).unwrap();
    let reuse = Reuse::read(&path).unwrap();
    let sources = &reuse.samples["m001"].sources;
    let root = dir.ancestors().last().unwrap();
    assert_eq!(sources[0].dir, root.join("records/m001"));
}

/// A list made for another platform, or one that does not know its
/// system or code generation, is refused, whichever part differs.
#[rstest]
#[case::simd("simd", |p: &mut Platform| p.simd = "other".to_owned())]
#[case::system("system", |p: &mut Platform| p.system = Some("other 1.0, build 1".to_owned()))]
#[case::unknown_system("unknown-system", |p: &mut Platform| p.system = None)]
#[case::codegen("codegen", |p: &mut Platform| p.codegen = Some(Hex128(0xbad)))]
#[case::unknown_codegen("unknown-codegen", |p: &mut Platform| p.codegen = None)]
fn a_reuse_list_from_another_platform_is_refused(
    #[case] name: &str,
    #[case] change: fn(&mut Platform),
) {
    let dir = scratch(&format!("reuse-platform-{name}"));
    let path = dir.join("reuse.json");
    let mut other = Platform::current();
    change(&mut other);
    fs::write(&path, reuse_json(&other, "m001")).unwrap();
    let error = Reuse::read(&path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(
        error
            .message
            .starts_with("the reuse list was made for another platform: "),
        "{error}"
    );
    assert_eq!(
        error.expected.as_deref(),
        Some("a reuse list made on this platform")
    );
    assert_eq!(error.path_text(), Some(path.display().to_string()));
}

/// The form a reuse list's error shows names every key the list requires,
/// so a list written after it is read.
#[test]
fn the_reuse_form_names_every_required_key() {
    for key in [
        "schema", "platform", "samples", "sources", "dir", "kind", "pin", "frames", "ours", "bare",
        "shown",
    ] {
        assert!(REUSE.contains(&format!("\"{key}\"")), "{key}: {REUSE}");
    }
    for key in ["target", "simd", "system", "codegen"] {
        assert!(REUSE.contains(&format!("\"{key}\"")), "{key}: {REUSE}");
    }
}

#[rstest]
#[case::unknown_key("\"samples\"", "\"extra\":1,\"samples\"")]
#[case::other_schema("FidelityReuse.2", "FidelityReuse.3")]
#[case::other_kind("\"Record\"", "\"Plan\"")]
#[case::missing_shown(",\"shown\":null", "")]
#[case::not_an_index("{\"0\":", "{\"zero\":")]
#[case::missing_pin(",\"pin\":\"0000000000000000000000000000000f\"", "")]
#[case::missing_kind("\"kind\":\"Record\",", "")]
#[case::not_json("\"samples\"", "\"samples")]
fn a_reuse_list_of_another_form_is_invalid(#[case] from: &str, #[case] to: &str) {
    let dir = scratch(&format!("reuse-form-{}", from.len() + to.len()));
    let path = dir.join("reuse.json");
    let json = serde_json::json!({
        "schema": "nakkash.FidelityReuse.2",
        "platform": Platform::current(),
        "samples": {"m001": {"sources": [
            {"dir": "m001", "kind": "Record", "pin": Hex128(0xf), "frames": {"0": identities(0)}},
        ]}},
    })
    .to_string();
    assert!(json.contains(from), "{json}");
    fs::write(&path, json.replacen(from, to, 1)).unwrap();
    let error = Reuse::read(&path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(error.expected.is_some());
}

#[test]
fn a_missing_reuse_list_is_an_io_error() {
    let dir = scratch("reuse-missing");
    let error = Reuse::read(&dir.join("reuse.json")).unwrap_err();
    assert_eq!(error.kind, Kind::Io);
}

#[test]
fn a_record_opened_for_reuse_holds_what_its_folder_holds() {
    let reusing = opened("open");
    let records: Vec<_> = reusing.records().map(as_json).collect();
    assert_eq!(records, [as_json(&record())]);
    let dirs: Vec<&Path> = reusing.dirs().collect();
    assert_eq!(dirs, [scratch_path("reuse-open")]);
    assert_eq!(reusing.drawn_from(), &from());
}

/// A record whose build does not know its code, or that was drawn on
/// another machine, system or code generation, or on one that did not know
/// its system or code generation, is never opened for reuse.
#[rstest]
#[case::unidentified("unidentified", |r: &mut SampleRecord| r.build.commit = None)]
#[case::other_simd("other-simd", |r: &mut SampleRecord| r.platform.simd = "other".to_owned())]
#[case::other_target("other-target", |r: &mut SampleRecord| r.platform.target = "other".to_owned())]
#[case::other_system(
    "other-system",
    |r: &mut SampleRecord| r.platform.system = Some("other 1.0, build 1".to_owned())
)]
#[case::unknown_system("unknown-system", |r: &mut SampleRecord| r.platform.system = None)]
#[case::other_codegen(
    "other-codegen",
    |r: &mut SampleRecord| r.platform.codegen = Some(Hex128(0xbad))
)]
#[case::unknown_codegen("unknown-codegen", |r: &mut SampleRecord| r.platform.codegen = None)]
fn a_record_that_cannot_vouch_for_its_pixels_is_refused(
    #[case] name: &str,
    #[case] change: fn(&mut SampleRecord),
) {
    let (dir, reuse) = written(name, change);
    let error = open(&reuse).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.as_ref().expect("a path").to_string();
    assert_eq!(place, dir.join(RECORD).display().to_string());
    assert_eq!(error.expected.as_deref(), Some(REUSABLE));
}

#[test]
fn a_folder_without_a_record_is_an_io_error() {
    let (dir, reuse) = written("no-record", |_| {});
    fs::remove_file(dir.join(RECORD)).unwrap();
    assert_eq!(open(&reuse).unwrap_err().kind, Kind::Io);
}

#[test]
fn a_frame_vouched_for_with_its_own_lists_is_read() {
    let reusing = opened("read");
    for index in 0..3 {
        let found = reusing.frame(index, &identities(index), time(index));
        let expected = Vouched {
            dir: &scratch_path("reuse-read"),
            stored: Stored::from(&frame(index)),
            ms: frame(index).ms,
        };
        assert_eq!(found.unwrap(), Some(expected));
    }
}

#[test]
fn a_frame_the_runner_does_not_list_is_drawn() {
    let (_, mut reuse) = written("unlisted", |_| {});
    only(&mut reuse).frames.remove(&1);
    let reusing = open(&reuse).unwrap();
    assert_eq!(reusing.frame(1, &identities(1), time(1)).unwrap(), None);
    // Past the record too: nobody vouched for it.
    assert_eq!(reusing.frame(7, &identities(1), time(7)).unwrap(), None);
}

/// The runner vouched for other lists than the frame draws now: its code
/// or data changed, so the frame is drawn, whatever the record holds.
#[rstest]
#[case::ours(|i: &mut Identities| i.ours = Hex128(1))]
#[case::bare(|i: &mut Identities| i.bare = Hex128(1))]
#[case::shown(|i: &mut Identities| i.shown = Some(Hex128(1)))]
fn a_frame_whose_lists_changed_since_the_runner_vouched_is_drawn(
    #[case] change: fn(&mut Identities),
) {
    let reusing = opened("changed");
    for index in [0, 1] {
        let mut fresh = identities(index);
        change(&mut fresh);
        assert_eq!(reusing.frame(index, &fresh, time(index)).unwrap(), None);
    }
}

#[test]
fn a_frame_whose_shown_list_went_away_is_drawn() {
    let reusing = opened("shown-gone");
    let fresh = Identities {
        shown: None,
        ..identities(1)
    };
    assert_eq!(reusing.frame(1, &fresh, time(1)).unwrap(), None);
}

/// The runner vouched for what the frame draws now, and the record holds
/// something else: the record cannot stand in for the draw, and saying so
/// is the only safe answer.
#[rstest]
#[case::ours("ours", |f: &mut FrameRecord| f.ours = Hex128(1))]
#[case::bare("bare", |f: &mut FrameRecord| f.bare = Hex128(1))]
#[case::shown("shown", |f: &mut FrameRecord| { f.shown = None; f.shown_mask = None; })]
#[case::time("time", |f: &mut FrameRecord| { f.time += 0.05; f.diff.time = f.time; })]
fn a_vouched_frame_the_record_disagrees_with_is_invalid(
    #[case] name: &str,
    #[case] change: fn(&mut FrameRecord),
) {
    let (dir, reuse) = written(&format!("disagrees-{name}"), |r| change(&mut r.frames[1]));
    let reusing = open(&reuse).unwrap();
    let error = reusing.frame(1, &identities(1), time(1)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(error.message.starts_with("frame 1 "), "{error}");
    let place = error.path.as_ref().expect("a path").to_string();
    assert_eq!(place, dir.join(RECORD).display().to_string());
    // The frames it does not disagree on are still read.
    assert!(reusing.frame(0, &identities(0), time(0)).unwrap().is_some());
}

#[test]
fn a_vouched_frame_the_record_does_not_hold_is_invalid() {
    let (_, mut reuse) = written("short", |r| {
        r.frames.pop();
    });
    only(&mut reuse).frames.insert(5, identities(5));
    let reusing = open(&reuse).unwrap();
    for index in [2, 5] {
        let error = reusing
            .frame(index, &identities(index), time(index))
            .unwrap_err();
        assert_eq!(error.kind, Kind::Invalid, "{error}");
    }
}

#[test]
fn a_recording_begins_anywhere_but_in_the_folder_it_reuses() {
    let reusing = opened("begin");
    let reused = reusing.dirs().next();
    let other = scratch("reuse-begin-other");
    fs::write(other.join("f0000.cov"), b"stale").unwrap();
    begin_recording(&other, reused).unwrap();
    assert!(!other.join("f0000.cov").exists());
    begin_recording(&other.join("new"), reused).unwrap();
    begin_recording(&other, None).unwrap();
    // The same folder, by another spelling of its path.
    let dir = reused.unwrap();
    let same = dir.join("..").join(dir.file_name().unwrap());
    let error = begin_recording(&same, reused).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(dir.join(RECORD).exists(), "its record is kept");
}

/// Frames are written only into a folder whose recording has begun, and
/// never into the folder the run reuses.
#[test]
fn a_recording_is_checked_to_have_begun() {
    let reusing = opened("check");
    let reused = reusing.dirs().next();
    let other = scratch("reuse-check-other");
    check_recording(&other, reused).unwrap();
    // A folder not made yet has not begun: begin_recording makes it.
    let error = check_recording(&other.join("not-made-yet"), None).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    begin_recording(&other.join("not-made-yet"), None).unwrap();
    check_recording(&other.join("not-made-yet"), None).unwrap();
    write_sample(&other, &record(), &room()).unwrap();
    let error = check_recording(&other, None).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    begin_recording(&other, reused).unwrap();
    check_recording(&other, reused).unwrap();
    let error = check_recording(reused.unwrap(), reused).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
}

/// The wording of every reuse error, pinned.
#[test]
fn every_reuse_error_message() {
    let dir = scratch("reuse-errors");
    let list = dir.join("reuse.json");
    let other = Platform {
        target: "other-os".to_owned(),
        ..Platform::current()
    };
    fs::write(&list, reuse_json(&other, "m001")).unwrap();
    let opened_error = |name: &str, change: fn(&mut SampleRecord)| {
        open(&written(name, change).1).unwrap_err().to_string()
    };
    let frame_error = |name: &str, index: usize, change: fn(&mut SampleRecord)| {
        let (_, mut reuse) = written(name, change);
        only(&mut reuse).frames.insert(index, identities(index));
        let reusing = open(&reuse).unwrap();
        reusing
            .frame(index, &identities(index), time(index))
            .unwrap_err()
            .to_string()
    };
    let reusing = opened("errors-same");
    let (again, pinned) = written("errors-pin", |_| {});
    write_sample(
        &again,
        &SampleRecord {
            entry: Hex128(0xee),
            ..record()
        },
        &room(),
    )
    .unwrap();
    let not_begun = scratch("reuse-errors-not-begun");
    write_sample(&not_begun, &record(), &room()).unwrap();
    let errors = [
        (
            "other platform",
            Reuse::read(&list).unwrap_err().to_string(),
        ),
        (
            "unidentified build",
            opened_error("errors-build", |r| r.build.commit = None),
        ),
        (
            "record of another system",
            opened_error("errors-platform", |r| {
                r.platform.system = Some("other 1.0, build 1".to_owned());
            }),
        ),
        (
            "record of an unknown code generation",
            opened_error("errors-codegen", |r| r.platform.codegen = None),
        ),
        ("not in the record", frame_error("errors-short", 4, |_| {})),
        (
            "other lists",
            frame_error("errors-lists", 1, |r| {
                r.frames[1].ours = Hex128(1);
                r.frames[1].shown = None;
                r.frames[1].shown_mask = None;
            }),
        ),
        (
            "other time",
            frame_error("errors-time", 1, |r| {
                r.frames[1].time = 0.25;
                r.frames[1].diff.time = 0.25;
            }),
        ),
        (
            "same folder",
            begin_recording(reusing.dirs().next().unwrap(), reusing.dirs())
                .unwrap_err()
                .to_string(),
        ),
        ("recorded again", open(&pinned).unwrap_err().to_string()),
        (
            "not begun",
            check_recording(&not_begun, None).unwrap_err().to_string(),
        ),
        (
            "not made",
            check_recording(&not_begun.join("never-made"), None)
                .unwrap_err()
                .to_string(),
        ),
        ("overlap", {
            let (_, mut reuse) = written("errors-overlap", |_| {});
            reuse.sources.push(drawn("errors-overlap-draws", |_| {}).1);
            open(&reuse).unwrap_err().to_string()
        }),
        (
            "drawn from another scene",
            open_drawn("errors-scene", |d| d.scene = Hex128(0x5c1)),
        ),
        (
            "drawn of another sample",
            open_drawn("errors-sample", |d| d.sample = "m002".to_owned()),
        ),
        (
            "drawn with another replay",
            open_drawn("errors-replay", |d| d.replay = Hex128(0x7e1)),
        ),
        (
            "drawn by an unidentified build",
            open_drawn("errors-draws-build", |d| d.build.commit = None),
        ),
        (
            "drawn on another system",
            open_drawn("errors-draws-platform", |d| {
                d.platform.system = Some("other 1.0, build 1".to_owned());
            }),
        ),
        ("drawn again", {
            let (dir, source) = drawn("errors-draws-pin", |_| {});
            let mut again = draws();
            again.platform = Platform::current();
            again.cost.threads = 1;
            again.write(&dir, &room()).unwrap();
            let error = open(&SampleReuse {
                sources: vec![source.clone()],
            });
            let pin = FrameDraws::read_pinned(&dir).unwrap().1;
            (error.unwrap_err().to_string())
                .replace(&pin.to_string(), "<hash now>")
                .replace(&source.pin.to_string(), "<hash judged>")
        }),
        ("not among the drawn frames", {
            let (_, mut source) = drawn("errors-draws-short", |_| {});
            source.frames.insert(2, identities(2));
            let reusing = open(&SampleReuse {
                sources: vec![source],
            })
            .unwrap();
            (reusing.frame(2, &identities(2), time(2)).unwrap_err()).to_string()
        }),
        ("other drawn lists", {
            let (_, source) = drawn("errors-draws-lists", |d| {
                d.frames[0].identities.bare = Hex128(1)
            });
            let mut source = source;
            source.frames.insert(1, draws().frames[0].identities);
            let reusing = open(&SampleReuse {
                sources: vec![source],
            })
            .unwrap();
            let frame = &draws().frames[0];
            (reusing.frame(1, &frame.identities, frame.time).unwrap_err()).to_string()
        }),
        ("other drawn time", {
            let (_, source) = drawn("errors-draws-time", |_| {});
            let reusing = open(&SampleReuse {
                sources: vec![source],
            })
            .unwrap();
            let frame = &draws().frames[1];
            (reusing.frame(3, &frame.identities, 0.25).unwrap_err()).to_string()
        }),
        ("another replay", {
            let reusing = opened("errors-check-replay");
            (reusing.check_replay(&forty_by_twenty()).unwrap_err()).to_string()
        }),
    ];
    let platform = Platform::current();
    let text = errors
        .iter()
        .map(|(what, error)| format!("{what}: {error}"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace(&scratch_path("").display().to_string(), "<scratch>/")
        .replace(
            &replay_hash(&forty_by_twenty()).unwrap().to_string(),
            "<replay>",
        )
        .replace(&platform.target, "<this target>")
        .replace(
            platform
                .system
                .as_deref()
                .expect("this system names itself"),
            "<this system>",
        )
        // A record's hash covers its platform, which differs by machine.
        .replace(&read_pinned(&again).unwrap().1.to_string(), "<hash now>")
        .replace(&pinned.sources[0].pin.to_string(), "<hash judged>")
        .replace(std::path::MAIN_SEPARATOR, "/");
    insta::assert_snapshot!(text);
}

/// A sample's record folder is never its work folder, under any spelling,
/// made or not; any other folder is.
#[test]
fn a_record_is_never_kept_in_the_work_folder() {
    let dir = scratch("reuse-work");
    let work = dir.join("work").join("m001");
    let refused = [
        work.clone(),
        dir.join("work/../work/m001"),
        dir.join("work/./m001"),
    ];
    for spelling in &refused {
        let error = refuse_work_folder(spelling, &work).unwrap_err();
        assert_eq!(error.kind, Kind::Invalid, "{error}");
    }
    fs::create_dir_all(&work).unwrap();
    for spelling in &refused {
        assert!(
            refuse_work_folder(spelling, &work).is_err(),
            "{}",
            spelling.display()
        );
    }
    #[cfg(unix)]
    {
        let link = dir.join("link");
        std::os::unix::fs::symlink(dir.join("work"), &link).unwrap();
        assert!(refuse_work_folder(&link.join("m001"), &work).is_err());
    }
    refuse_work_folder(&dir.join("records/m001"), &work).unwrap();
    refuse_work_folder(&dir.join("work/m002"), &work).unwrap();
    refuse_work_folder(&dir.join("records/../m001"), &work).unwrap();
}

/// A sample takes each frame from the one source that vouches for it, a
/// record's or drawn frames', each read against its own file.
#[test]
fn each_frame_is_read_from_the_source_that_vouches_for_it() {
    let (record_dir, mut reuse) = written("two-sources", |_| {});
    only(&mut reuse)
        .frames
        .retain(|index, _| [0, 2].contains(index));
    let (draws_dir, source) = drawn("two-sources-draws", |_| {});
    reuse.sources.push(source);
    let reusing = open(&reuse).unwrap();
    let dirs: Vec<&Path> = reusing.dirs().collect();
    assert_eq!(dirs, [record_dir.as_path(), draws_dir.as_path()]);
    assert_eq!(reusing.records().count(), 1);
    for index in [0, 2] {
        let found = reusing.frame(index, &identities(index), time(index));
        let found = found.unwrap().expect("read from the record");
        assert_eq!(
            (found.dir, found.stored),
            (record_dir.as_path(), Stored::from(&frame(index)))
        );
    }
    for frame in &draws().frames {
        let found = reusing.frame(frame.index, &frame.identities, frame.time);
        let found = found.unwrap().expect("read from the drawn frames");
        assert_eq!(found.dir, draws_dir);
        assert_eq!((found.stored, found.ms), (Stored::from(frame), frame.ms));
    }
    // A frame neither vouches for is drawn.
    assert_eq!(reusing.frame(4, &identities(4), time(4)).unwrap(), None);
}

/// Two sources that vouch for one frame are refused, naming both folders,
/// before either is read.
#[test]
fn overlapping_sources_are_refused() {
    let (record_dir, mut reuse) = written("overlap", |_| {});
    let (draws_dir, source) = drawn("overlap-draws", |_| {});
    reuse.sources.push(source);
    fs::remove_file(draws_dir.join("draws.json")).unwrap();
    let error = open(&reuse).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(record_dir.display().to_string()));
    assert!(
        error.message.contains(&draws_dir.display().to_string()),
        "{error}"
    );
    assert!(error.message.starts_with("frame 1 "), "{error}");
    // The same source twice overlaps too.
    let (_, mut twice) = written("overlap-twice", |_| {});
    twice.sources.push(twice.sources[0].clone());
    assert_eq!(open(&twice).unwrap_err().kind, Kind::Invalid);
}

/// Drawn frames stand in only for draws of the scene and replay this run
/// draws: frames drawn from another are refused, though every identity
/// may agree.
#[rstest]
#[case::scene("scene", |d: &mut FrameDraws| d.scene = Hex128(0x5c1))]
#[case::replay("replay", |d: &mut FrameDraws| d.replay = Hex128(0x7e1))]
#[case::sample("sample", |d: &mut FrameDraws| d.sample = "m002".to_owned())]
fn draws_of_another_scene_are_refused(#[case] name: &str, #[case] change: fn(&mut FrameDraws)) {
    let (dir, source) = drawn(&format!("other-{name}"), change);
    let error = open(&SampleReuse {
        sources: vec![source],
    })
    .unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.path_text(),
        Some(dir.join("draws.json").display().to_string())
    );
    let expected = match name {
        "sample" => SAME_SAMPLE,
        _ => SAME_SCENE,
    };
    assert_eq!(error.expected.as_deref(), Some(expected));
}

/// Drawn frames whose build does not know its commit, or drawn on another
/// platform, are refused as such a record is.
#[rstest]
#[case::unidentified(|d: &mut FrameDraws| d.build.commit = None)]
#[case::other_simd(|d: &mut FrameDraws| d.platform.simd = "other".to_owned())]
#[case::unknown_codegen(|d: &mut FrameDraws| d.platform.codegen = None)]
fn draws_that_cannot_vouch_for_their_pixels_are_refused(#[case] change: fn(&mut FrameDraws)) {
    let name = format!(
        "draws-unreusable-{}",
        std::thread::current().name().unwrap_or("x").len()
    );
    let (_, source) = drawn(&name, change);
    let error = open(&SampleReuse {
        sources: vec![source],
    })
    .unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.expected.as_deref(), Some(REDRAWN));
}

/// A list of the first form, one record per sample, is refused, naming
/// the form it expects.
#[test]
fn a_version_1_list_is_refused() {
    let dir = scratch("reuse-v1");
    let path = dir.join("reuse.json");
    let v1 = serde_json::json!({
        "schema": "nakkash.FidelityReuse.1",
        "platform": Platform::current(),
        "samples": {"m001": {"dir": "m001", "record": Hex128(0xf), "frames": {"0": identities(0)}}},
    });
    fs::write(&path, serde_json::to_string_pretty(&v1).unwrap()).unwrap();
    let error = Reuse::read(&path).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(path.display().to_string()));
    assert!(
        error
            .expected
            .as_deref()
            .is_some_and(|e| e.contains("\"nakkash.FidelityReuse.2\""))
    );
    insta::assert_snapshot!(
        error
            .to_string()
            .replace(&path.display().to_string(), "<list>")
    );
}

/// SCENE with its box drawn only in its first five frames, so a change to
/// the box changes only those.
fn spanned() -> String {
    SCENE.replace(r#""id":"box","#, r#""id":"box","span":"0f-5f","#)
}

/// The scene edited and prepared: some of its frames draw what the
/// recorded scene drew, and are taken from its record; the others are
/// drawn from the prepared folder with `frames --record`'s draws and taken
/// from those. Nothing is drawn, and the diff is a fresh diff's, bit for
/// bit, with or without an ignored layer.
#[rstest]
#[case::plain(&[])]
#[case::with_an_ignored_layer(&["bar"])]
fn frames_from_a_record_and_from_draws_assemble_the_full_diff(#[case] ignore: &[&str]) {
    let dir = scratch(&format!("reuse-assemble-{}", ignore.join("-")));
    let (base_text, edited_text) = (spanned(), spanned().replace("#FFFFFF", "#FF4000"));
    let (base, edited) = (session(&base_text), session(&edited_text));
    let name = format!("assemble-{}", ignore.join("-"));
    let references = references(&format!("{name}-ref"), &edited, &[0.0, 3.0, 6.0, 9.0]);
    let opts = DiffOptions {
        ignore: ignore.iter().map(|a| a.parse().unwrap()).collect(),
        ..options(references, 10.0 / 3.0)
    };
    // The record of the scene before the edit.
    let records = dir.join("record");
    begin_recording(&records, None).unwrap();
    let target = Target {
        dir: records.clone(),
        quota: Arc::new(room()),
    };
    let recorded = (base.diff_recorded(&DiffOptions {
        record: Some(target),
        ..opts.clone()
    }))
    .unwrap();
    let record = SampleRecord {
        frames: recorded.frames.unwrap(),
        ..record()
    };
    write_sample(&records, &record, &room()).unwrap();
    // The edited scene prepared, as `fidelity --prepare` writes it.
    let prepared = dir.join("prepared");
    begin_plan(&prepared).unwrap();
    let replay = opts.replay(&edited).unwrap();
    let (scene, replay_bytes) = write_prepared(&prepared, &edited_text, &replay).unwrap();
    let lists = edited.replayer(&replay).unwrap().identities().unwrap();
    let plan = FramePlan {
        schema: PlanSchema::V1,
        sample: "m001".to_owned(),
        platform: Platform::current(),
        build: build(),
        entry: Hex128(0),
        scene,
        replay: replay_bytes,
        frames: (lists.iter().enumerate())
            .map(|(index, identities)| PlannedFrame {
                index,
                file: format!("f{index:03}.png"),
                time: replay.times[index],
                identities: *identities,
            })
            .collect(),
    };
    plan.write(&prepared).unwrap();
    let drawn_from = DrawnFrom::of("m001", &edited_text, &replay).unwrap();
    let named = DrawnFrom {
        sample: plan.sample.clone(),
        scene,
        replay: replay_bytes,
    };
    assert_eq!(drawn_from, named);
    // The frames whose lists changed, drawn from the prepared folder.
    let (changed, same): (BTreeSet<usize>, BTreeSet<usize>) =
        (0..lists.len()).partition(|&index| record.frames[index].identities() != lists[index]);
    assert_eq!(
        changed,
        BTreeSet::from([0, 1]),
        "the box draws in frames 0 and 3"
    );
    let draws_dir = dir.join("draws");
    let draw = Draw {
        frames: &changed,
        record: Some(Target {
            dir: draws_dir.clone(),
            quota: Arc::new(room()),
        }),
        build: build(),
        listed: None,
    };
    draw_frames(&prepared, &draw, &mut |_| Ok(())).unwrap();
    let source = |dir: &Path, kind, frames: &BTreeSet<usize>| FrameSource {
        dir: dir.to_path_buf(),
        kind,
        pin: match kind {
            SourceKind::Record => read_pinned(dir).unwrap().1,
            SourceKind::Draws => FrameDraws::read_pinned(dir).unwrap().1,
        },
        frames: frames.iter().map(|&index| (index, lists[index])).collect(),
    };
    let reuse = SampleReuse {
        sources: vec![
            source(&records, SourceKind::Record, &same),
            source(&draws_dir, SourceKind::Draws, &changed),
        ],
    };
    let assembling = DiffOptions {
        reuse: Some(Arc::new(Reusing::open(&reuse, &drawn_from).unwrap())),
        report: true,
        ..opts.clone()
    };
    let mut assembled = None;
    let n = renders(|| assembled = Some(edited.diff_recorded(&assembling).unwrap()));
    assert_eq!(n, 0, "every frame read, none drawn");
    let assembled = assembled.unwrap();
    assert_eq!(assembled.diff, edited.diff(&opts).unwrap());
    assert_ne!(assembled.diff, recorded.diff, "the edit shows");
    let sources: Vec<Source> = (assembled.runs.unwrap().into_iter())
        .map(|run| run.source)
        .collect();
    let from = |dir: &Path| Source::Reused {
        dir: dir.to_path_buf(),
    };
    assert_eq!(
        sources,
        [
            from(&draws_dir),
            from(&draws_dir),
            from(&records),
            from(&records)
        ]
    );
}

proptest::proptest! {
    /// Reading a reuse list never panics, whatever its file holds.
    #[test]
    fn reading_any_list_never_panics(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..256)) {
        let dir = scratch("reuse-any");
        let path = dir.join("reuse.json");
        fs::write(&path, &bytes).unwrap();
        let _ = Reuse::read(&path);
    }
}
