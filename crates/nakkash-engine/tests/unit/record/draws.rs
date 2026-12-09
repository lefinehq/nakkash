//! Unit tests for `src/record/draws.rs`: frames of a recorded sample drawn
//! again and kept hash and identify as their record names them, and read
//! back whole; drawn frames of another form are refused; and a folder of
//! drawn frames is never a sample's, a record's or a plan's. Frame hashes
//! name what kept draws name, with no frame file, are read back whole,
//! refused in another form, never reused, and never written in a sample's
//! folder or beside a record's, a plan's or drawn frames' files.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::diff::tests::{Steps, counting};
use crate::fidelity::tests::{scratch, star_sample};
use crate::record::tests::{as_json, room};
use crate::record::{
    DrawnFrom, FrameSource, Replay, Reusing, SampleRecord, SampleReuse, SourceKind,
    begin_recording, open_replay, read_frame, read_sample,
};
use crate::{MeasureOptions, Recording, Sample, Session, measure, prepare};
use nakkash_format::Kind;

/// An identified build, as a binary built in its checkout names itself.
pub(crate) fn build() -> Build {
    Build {
        commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: None,
        profile: "test".to_owned(),
    }
}

/// The star sample in `dir`, its one layer ignored when `ignored`.
pub(crate) fn star(dir: &Path, ignored: bool) -> Sample {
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

/// Records `sample` under `dir/records`; its record's folder.
pub(crate) fn recorded(sample: &Sample, dir: &Path) -> PathBuf {
    let records = dir.join("records");
    let options = MeasureOptions {
        record: Some(Recording {
            dir: records.clone(),
            build: build(),
            quota: Arc::new(room()),
        }),
        ..MeasureOptions::default()
    };
    measure(sample, &dir.join("work"), &options).unwrap();
    records.join(&sample.id)
}

/// Draws `frames` of the sample in `folder`, keeping them in `out` when
/// given, with nothing done between the lists and the draws.
pub(crate) fn drawn(folder: &Path, frames: &[usize], out: Option<&Path>) -> FrameDraws {
    let frames: BTreeSet<usize> = frames.iter().copied().collect();
    let draw = Draw {
        frames: &frames,
        record: out.map(|dir| Target {
            dir: dir.to_path_buf(),
            quota: Arc::new(room()),
        }),
        build: build(),
        listed: None,
    };
    draw_frames(folder, &draw, &mut |_| Ok(())).unwrap()
}

/// `frame`'s record, as a drawn frame names it.
fn as_drawn(frame: &crate::record::FrameRecord) -> DrawnFrame {
    DrawnFrame {
        index: frame.index,
        time: frame.time,
        identities: frame.identities(),
        ours_pixels: frame.ours_pixels,
        coverage: frame.coverage,
        shown_mask: frame.shown_mask,
        ms: Times::default(),
    }
}

/// The drawn frames without their times, which differ run to run.
fn timeless(frames: &[DrawnFrame]) -> Vec<DrawnFrame> {
    (frames.iter())
        .map(|frame| DrawnFrame {
            ms: Times::default(),
            ..frame.clone()
        })
        .collect()
}

#[rstest]
#[case::plain(false)]
#[case::with_an_ignored_layer(true)]
fn drawn_frames_round_trip_and_match_the_record(#[case] ignored: bool) {
    let dir = scratch(&format!("draws-round-trip-{ignored}"));
    let sample = star(&dir, ignored);
    let folder = recorded(&sample, &dir);
    let record: SampleRecord = read_sample(&folder).unwrap();
    let out = dir.join("draws");
    let mut seen = Vec::new();
    let frames: BTreeSet<usize> = [2, 0].into();
    let draw = Draw {
        frames: &frames,
        record: Some(Target {
            dir: out.clone(),
            quota: Arc::new(room()),
        }),
        build: build(),
        listed: None,
    };
    let draws = draw_frames(&folder, &draw, &mut |frame| {
        seen.push(frame.index);
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, [0, 2], "each frame once, in index order");
    // What it names is the record's: the sample, its scene and replay, and
    // each frame's lists and hashes.
    assert_eq!(draws.schema, DrawsSchema::V1);
    assert_eq!(draws.sample, record.sample);
    assert_eq!((draws.scene, draws.replay), (record.scene, record.replay));
    assert_eq!(draws.build, build());
    assert_eq!(draws.platform.unlike(&Platform::current()), None);
    let expected: Vec<DrawnFrame> = [0, 2].map(|i| as_drawn(&record.frames[i])).into();
    assert_eq!(timeless(&draws.frames), expected);
    assert!(draws.frames.iter().all(|f| f.ms.draw > 0.0));
    // Read back whole, pinned, and its frames read against it.
    let (read, pin) = FrameDraws::read_pinned(&out).unwrap();
    assert_eq!(as_json(&read), as_json(&draws));
    assert_eq!(FrameDraws::read_pinned(&out).unwrap().1, pin);
    assert!(!out.join("draws.json.tmp").exists(), "written whole");
    let Replay { width, height, .. } = Replay::read(&folder).unwrap();
    for frame in &read.frames {
        let kept = read_frame(&out, frame, width, height);
        let recorded = read_frame(&folder, &record.frames[frame.index], width, height);
        assert_eq!(kept.unwrap(), recorded.unwrap(), "frame {}", frame.index);
    }
    assert!(
        !out.join("f0001.ours.lz4").exists(),
        "only the frames drawn"
    );
}

/// Drawing again into the same folder removes the frames before it, and
/// its draws first: what a drawing that stops part way leaves names
/// nothing.
#[test]
fn drawing_again_removes_the_frames_before() {
    let dir = scratch("draws-again");
    let folder = recorded(&star(&dir, false), &dir);
    let out = dir.join("draws");
    drawn(&folder, &[0, 1], Some(&out));
    fs::write(out.join("notes.txt"), "kept").unwrap();
    let past = Draw {
        frames: &[1, 7].into(),
        record: Some(Target {
            dir: out.clone(),
            quota: Arc::new(room()),
        }),
        build: build(),
        listed: None,
    };
    let error = draw_frames(&folder, &past, &mut |_| Ok(())).unwrap_err();
    assert_eq!(error.kind, Kind::OutOfRange, "{error}");
    assert!(!out.join(DRAWS).exists());
    assert!(!out.join("f0000.ours.lz4").exists());
    assert_eq!(fs::read_to_string(out.join("notes.txt")).unwrap(), "kept");
}

/// The lists of every frame are built before any is drawn, and the caller
/// acts between the two; what it refuses stops the drawing.
#[test]
fn the_lists_come_before_the_draws() {
    let dir = scratch("draws-listed");
    let folder = recorded(&star(&dir, false), &dir);
    let frames: BTreeSet<usize> = [0, 1].into();
    let listed = || {
        Err(Diagnostic::new(
            nakkash_format::Kind::Invalid,
            "stopped between the phases",
        ))
    };
    let draw = Draw {
        frames: &frames,
        record: None,
        build: build(),
        listed: Some(&listed),
    };
    let mut drawn = 0;
    let before = crate::frame_counts().drawn;
    let error = draw_frames(&folder, &draw, &mut |_| {
        drawn += 1;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(error.message, "stopped between the phases");
    assert_eq!(drawn, 0);
    assert_eq!(crate::frame_counts().drawn, before, "nothing drawn");
}

/// With a caller between the phases, every frame's lists are built before
/// it acts and none after: the draws draw the very lists identified, and
/// hash as a frame drawn alone and as the record names it.
#[rstest]
#[case::plain(false)]
#[case::with_an_ignored_layer(true)]
fn the_phased_path_draws_the_lists_it_built(#[case] ignored: bool) {
    let dir = scratch(&format!("draws-phased-{ignored}"));
    let folder = recorded(&star(&dir, ignored), &dir);
    let record = read_sample(&folder).unwrap();
    let frames: BTreeSet<usize> = [0, 1, 2].into();
    let lists = Steps::named("display");
    let renders = Steps::named("render");
    let at_split = std::sync::Mutex::new(None);
    let listed = || {
        *at_split.lock().unwrap() = Some((lists.count(), renders.count()));
        Ok(())
    };
    let draw = Draw {
        frames: &frames,
        record: None,
        build: build(),
        listed: Some(&listed),
    };
    let mut phased = None;
    counting(&[&lists, &renders], || {
        phased = Some(draw_frames(&folder, &draw, &mut |_| Ok(())).unwrap());
    });
    let (built, rendered) = at_split.into_inner().unwrap().expect("called once");
    assert!(
        built > 0 && rendered == 0,
        "{built} lists, {rendered} renders"
    );
    assert_eq!(lists.count(), built, "no list built after the split");
    assert!(renders.count() > 0);
    // The same hashes as a frame drawn alone, and as recorded.
    let replayed = open_replay(&folder).unwrap();
    let session = Session::open_text(folder.join(SCENE), replayed.scene).unwrap();
    let replayer = session.replayer(&replayed.replay).unwrap();
    let phased = phased.unwrap();
    for frame in &phased.frames {
        let (alone, _) = replayer.draw_frame(frame.index).unwrap();
        let (width, height) = (alone.ours.width(), alone.ours.height());
        assert_eq!(frame.ours_pixels, pixels_hash(&alone.ours));
        assert_eq!(frame.coverage, mask_hash(&alone.coverage, width, height));
        let shown = (alone.shown.as_ref()).map(|mask| mask_hash(mask, width, height));
        assert_eq!(frame.shown_mask, shown);
    }
    let plain = drawn(&folder, &[0, 1, 2], None);
    assert_eq!(timeless(&phased.frames), timeless(&plain.frames));
    let expected: Vec<DrawnFrame> = record.frames.iter().map(as_drawn).collect();
    assert_eq!(timeless(&phased.frames), expected);
}

/// A folder for drawn frames is never the sample's own, nor a record's or
/// a prepared sample's, and a record or plan is never begun in one; each
/// is left as it was.
#[test]
fn drawn_frames_keep_to_their_own_folder() {
    let dir = scratch("draws-folders");
    let sample = star(&dir, false);
    let folder = recorded(&sample, &dir);
    let before = fs::read(folder.join(RECORD)).unwrap();
    for out in [
        folder.clone(),
        folder.join("../star"),
        dir.join("records/star"),
    ] {
        let error = begin_draws(&out, &folder).unwrap_err();
        assert_eq!(error.kind, Kind::Invalid, "{error}");
    }
    let other = dir.join("other-record");
    fs::create_dir_all(&other).unwrap();
    fs::copy(folder.join(RECORD), other.join(RECORD)).unwrap();
    assert_eq!(
        begin_draws(&other, &folder).unwrap_err().kind,
        Kind::Invalid
    );
    let plans = dir.join("plans");
    prepare(&sample, &plans, &build()).unwrap();
    assert_eq!(
        begin_draws(&plans.join("star"), &folder).unwrap_err().kind,
        Kind::Invalid
    );
    assert_eq!(fs::read(folder.join(RECORD)).unwrap(), before);
    assert!(folder.join("f0000.ours.lz4").exists());
    // A record or a plan is never begun beside drawn frames.
    let out = dir.join("draws");
    drawn(&folder, &[0], Some(&out));
    let error = begin_recording(&out, None).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let draws = dir.join("plans-in-draws");
    fs::create_dir_all(draws.join("star")).unwrap();
    fs::copy(out.join(DRAWS), draws.join("star").join(DRAWS)).unwrap();
    assert_eq!(
        prepare(&sample, &draws, &build()).unwrap_err().kind,
        Kind::Invalid
    );
    assert!(out.join(DRAWS).exists() && out.join("f0000.ours.lz4").exists());
}

/// Two drawn frames on a platform and build given here.
pub(crate) fn draws() -> FrameDraws {
    let frame = |index: usize| DrawnFrame {
        index,
        time: 0.5 * index as f64,
        identities: Identities {
            ours: Hex128(0x1111 + index as u128),
            bare: Hex128(0x2222),
            shown: (index == 3).then_some(Hex128(0x3333)),
        },
        ours_pixels: Hex128(0xa),
        coverage: Hex128(0xb),
        shown_mask: (index == 3).then_some(Hex128(0xc)),
        ms: Times {
            draw: 1.5,
            coverage: 0.5,
            shown: 0.0,
        },
    };
    FrameDraws {
        schema: DrawsSchema::V1,
        sample: "m001".to_owned(),
        platform: Platform {
            target: "aarch64-macos".to_owned(),
            simd: "neon".to_owned(),
            system: None,
            codegen: Some(Hex128(0xc0de)),
        },
        build: build(),
        scene: Hex128(0x5ce),
        replay: Hex128(0x7e9),
        frames: vec![frame(1), frame(3)],
        cost: Cost {
            threads: 4,
            mem_mib: 512,
            user_s: 1.25,
            sys_s: 0.5,
            max_rss_mib: 64,
            budget_hits: 0,
        },
    }
}

#[test]
fn drawn_frames_are_written_as_pinned() {
    let dir = scratch("draws-form");
    draws().write(&dir, &room()).unwrap();
    let json = fs::read_to_string(dir.join(DRAWS)).unwrap();
    insta::assert_snapshot!("draws", json);
    assert_eq!(as_json(&FrameDraws::read(&dir).unwrap()), as_json(&draws()));
}

/// Drawn frames are refused unless of this form, each frame once, in
/// index order, naming a shown mask exactly when it names a shown list.
#[rstest]
#[case::unknown_key("\"cost\"", "\"extra\":1,\"cost\"")]
#[case::unknown_frame_key("\"index\":1", "\"extra\":1,\"index\":1")]
#[case::unknown_cost_key("\"threads\"", "\"extra\":1,\"threads\"")]
#[case::schema("\"nakkash.FrameDraws.1\"", "\"nakkash.FrameDraws.2\"")]
#[case::missing_shown_mask("\"shown_mask\":null", "\"x\":null")]
#[case::out_of_order("\"index\":3", "\"index\":0")]
#[case::twice("\"index\":3", "\"index\":1")]
#[case::shown_without_mask(
    "\"shown_mask\":\"0000000000000000000000000000000c\"",
    "\"shown_mask\":null"
)]
fn drawn_frames_of_another_form_are_invalid(#[case] from: &str, #[case] to: &str) {
    let dir = scratch(&format!("draws-form-{}-{}", from.len(), to.len()));
    draws().write(&dir, &room()).unwrap();
    let path = dir.join(DRAWS);
    let compact: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let compact = serde_json::to_string(&compact).unwrap();
    assert!(compact.contains(from), "{compact}");
    fs::write(&path, compact.replacen(from, to, 1)).unwrap();
    let error = FrameDraws::read(&dir).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(DRAWS), "{place}");
    assert!(error.expected.is_some_and(|e| e.contains("FrameDraws.1")));
}

#[test]
fn missing_drawn_frames_are_an_io_error() {
    let dir = scratch("draws-missing");
    assert_eq!(FrameDraws::read(&dir).unwrap_err().kind, Kind::Io);
}

/// The process's cost names its threads and budget, and some memory.
#[test]
fn the_cost_is_this_process() {
    // CPU time is counted in clock ticks, so a test that runs before the
    // process has used a whole tick reads 0 s; spend CPU until one is counted.
    let started = std::time::Instant::now();
    let mut spin = 0_u64;
    let cost = loop {
        let cost = Cost::now();
        if cost.user_s > 0.0 || started.elapsed() > std::time::Duration::from_secs(5) {
            break cost;
        }
        for i in 0..100_000_u64 {
            spin = std::hint::black_box(spin.wrapping_mul(31).wrapping_add(i));
        }
    };
    assert_eq!(cost.threads, crate::threads());
    assert_eq!(
        cost.mem_mib,
        crate::memory_stats().budget / nakkash_machine::MIB
    );
    assert!(cost.max_rss_mib > 0 && cost.user_s > 0.0, "{cost:?}");
}

proptest! {
    /// Reading drawn frames never panics, whatever the file holds.
    #[test]
    fn reading_any_bytes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let dir = scratch("draws-any");
        fs::write(dir.join(DRAWS), &bytes).unwrap();
        let _ = FrameDraws::read(&dir);
    }
}

/// The names of the entries of the folder `dir`, sorted.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Frame hashes name all that kept draws of the same frames name, the
/// record's lists and hashes among them, and write the one file named,
/// last and whole: no frame file, no temporary file.
#[rstest]
#[case::plain(false)]
#[case::with_an_ignored_layer(true)]
fn hashes_name_what_the_kept_draws_name(#[case] ignored: bool) {
    let dir = scratch(&format!("hashes-kept-{ignored}"));
    let folder = recorded(&star(&dir, ignored), &dir);
    let record = read_sample(&folder).unwrap();
    let kept = drawn(&folder, &[0, 2], Some(&dir.join("draws")));
    let out = dir.join("hashes");
    fs::create_dir_all(&out).unwrap();
    let file = out.join("star.json");
    let mut seen = Vec::new();
    let hashes = hash_frames(&folder, &[2, 0].into(), build(), &file, &mut |frame| {
        seen.push(frame.index);
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, [0, 2], "each frame once, in index order");
    assert_eq!(hashes.schema, HashesSchema::V1);
    assert_eq!(hashes.sample, kept.sample);
    assert_eq!(hashes.build, kept.build);
    assert_eq!((hashes.scene, hashes.replay), (kept.scene, kept.replay));
    assert_eq!(hashes.platform.unlike(&kept.platform), None);
    assert_eq!(timeless(&hashes.frames), timeless(&kept.frames));
    let expected: Vec<DrawnFrame> = [0, 2].map(|i| as_drawn(&record.frames[i])).into();
    assert_eq!(timeless(&hashes.frames), expected);
    assert!(hashes.frames.iter().all(|f| f.ms.draw > 0.0));
    assert_eq!(hashes.cost.threads, crate::threads());
    assert_eq!(
        as_json(&FrameHashes::read(&file).unwrap()),
        as_json(&hashes)
    );
    assert_eq!(
        entries(&out),
        ["star.json"],
        "the one file, and nothing else"
    );
}

/// Two frame hashes on a platform and build given here: [`draws`], as
/// hashes.
fn hashes() -> FrameHashes {
    FrameHashes::from(draws())
}

/// A hashes file carries every field drawn frames carry, each as they do,
/// under its own schema: nothing is lost in the conversion.
#[test]
fn frame_hashes_carry_all_that_drawn_frames_carry() {
    let mut drawn = as_json(&draws());
    let mut hashed = as_json(&hashes());
    let tag = |json: &mut serde_json::Value| json.as_object_mut().unwrap().remove("schema");
    assert_eq!(tag(&mut drawn), Some("nakkash.FrameDraws.1".into()));
    assert_eq!(tag(&mut hashed), Some("nakkash.FrameHashes.1".into()));
    assert_eq!(hashed, drawn);
}

#[test]
fn frame_hashes_are_written_as_pinned() {
    let dir = scratch("hashes-form");
    let file = dir.join("hashes.json");
    hashes().write(&file).unwrap();
    insta::assert_snapshot!("hashes", fs::read_to_string(&file).unwrap());
    assert_eq!(
        as_json(&FrameHashes::read(&file).unwrap()),
        as_json(&hashes())
    );
    assert_eq!(entries(&dir), ["hashes.json"], "written whole");
}

/// Frame hashes are refused unless of this form, drawn frames' schema
/// among the others, each frame once, in index order, naming a shown mask
/// exactly when they name a shown list.
#[rstest]
#[case::unknown_key("\"cost\"", "\"extra\":1,\"cost\"")]
#[case::unknown_frame_key("\"index\":1", "\"extra\":1,\"index\":1")]
#[case::unknown_cost_key("\"threads\"", "\"extra\":1,\"threads\"")]
#[case::drawn_frames("\"nakkash.FrameHashes.1\"", "\"nakkash.FrameDraws.1\"")]
#[case::schema("\"nakkash.FrameHashes.1\"", "\"nakkash.FrameHashes.2\"")]
#[case::missing_cost(",\"cost\":{", ",\"x\":{")]
#[case::missing_shown_mask("\"shown_mask\":null", "\"x\":null")]
#[case::out_of_order("\"index\":3", "\"index\":0")]
#[case::twice("\"index\":3", "\"index\":1")]
#[case::shown_without_mask(
    "\"shown_mask\":\"0000000000000000000000000000000c\"",
    "\"shown_mask\":null"
)]
fn frame_hashes_of_another_form_are_invalid(#[case] from: &str, #[case] to: &str) {
    let dir = scratch(&format!(
        "hashes-form-{}-{}-{}",
        from.len(),
        to.len(),
        to.as_bytes()[1]
    ));
    let file = dir.join("hashes.json");
    hashes().write(&file).unwrap();
    let compact: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let compact = serde_json::to_string(&compact).unwrap();
    assert!(compact.contains(from), "{compact}");
    fs::write(&file, compact.replacen(from, to, 1)).unwrap();
    let error = FrameHashes::read(&file).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with("hashes.json"), "{place}");
    assert!(error.expected.is_some_and(|e| e.contains("FrameHashes.1")));
}

#[test]
fn missing_frame_hashes_are_an_io_error() {
    let dir = scratch("hashes-missing");
    let error = FrameHashes::read(&dir.join("hashes.json")).unwrap_err();
    assert_eq!(error.kind, Kind::Io);
}

/// A hashes file, even one named as drawn frames are and pinned as the
/// runner would pin it, is never a source of frames to reuse: it keeps no
/// pixels, and its schema is not drawn frames'.
#[test]
fn a_hashes_file_is_refused_as_a_reuse_source() {
    let dir = scratch("hashes-reuse");
    let mut written = hashes();
    written.platform = Platform::current();
    written.write(&dir.join(DRAWS)).unwrap();
    let bytes = fs::read(dir.join(DRAWS)).unwrap();
    let source = FrameSource {
        dir: dir.clone(),
        kind: SourceKind::Draws,
        pin: Hex128(nakkash_hash::content_hash("nakkash.record.draws", &bytes)),
        frames: (written.frames.iter())
            .map(|frame| (frame.index, frame.identities))
            .collect(),
    };
    let reuse = SampleReuse {
        sources: vec![source],
    };
    let from = DrawnFrom {
        sample: written.sample.clone(),
        scene: written.scene,
        replay: written.replay,
    };
    let Err(error) = Reusing::open(&reuse, &from) else {
        panic!("a hashes file was opened as a reuse source");
    };
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    let place = error.path.expect("the error has a path").to_string();
    assert!(place.ends_with(DRAWS), "{place}");
    assert!(error.expected.is_some_and(|e| e.contains("FrameDraws.1")));
}

/// A hashes file is written only in a folder that exists, never over a
/// folder, never in the sample's folder or under it, under any spelling,
/// and never beside a record's, a plan's or drawn frames' files; each is
/// left as it was.
#[test]
fn a_hashes_file_keeps_to_its_own_folder() {
    let dir = scratch("hashes-folders");
    let sample = star(&dir, false);
    let folder = recorded(&sample, &dir);
    fs::create_dir_all(folder.join("sub")).unwrap();
    let plans = dir.join("plans");
    prepare(&sample, &plans, &build()).unwrap();
    let draws = dir.join("draws");
    drawn(&folder, &[0], Some(&draws));
    let other = dir.join("other-record");
    fs::create_dir_all(&other).unwrap();
    fs::copy(folder.join(RECORD), other.join(RECORD)).unwrap();
    fs::create_dir_all(dir.join("a-folder")).unwrap();
    let before = entries(&folder);
    for file in [
        dir.join("no-such-folder/h.json"),
        dir.join("a-folder"),
        folder.join("h.json"),
        folder.join("sub/h.json"),
        dir.join("records/../records/star/h.json"),
        other.join("h.json"),
        plans.join("star/h.json"),
        draws.join("h.json"),
    ] {
        let error = begin_hashes(&file, &folder).unwrap_err();
        assert_eq!(error.kind, Kind::Invalid, "{}: {error}", file.display());
        assert!(!file.is_file(), "{}", file.display());
    }
    assert_eq!(entries(&folder), before);
    assert!(dir.join("a-folder").is_dir());
    assert!(draws.join(DRAWS).exists() && draws.join("f0000.ours.lz4").exists());
}

/// Hashing again removes the file before it, and its temporary file,
/// before anything is read: a drawing that stops part way leaves no
/// hashes file, not even the one before it.
#[test]
fn hashing_again_removes_the_file_before() {
    let dir = scratch("hashes-again");
    let folder = recorded(&star(&dir, false), &dir);
    let out = dir.join("hashes");
    fs::create_dir_all(&out).unwrap();
    let file = out.join("star.json");
    hash_frames(&folder, &[0].into(), build(), &file, &mut |_| Ok(())).unwrap();
    fs::write(out.join("star.json.tmp"), "part").unwrap();
    fs::write(out.join("notes.txt"), "kept").unwrap();
    let error = hash_frames(&folder, &[1, 7].into(), build(), &file, &mut |_| Ok(())).unwrap_err();
    assert_eq!(error.kind, Kind::OutOfRange, "{error}");
    assert_eq!(entries(&out), ["notes.txt"]);
}

proptest! {
    /// Reading frame hashes never panics, whatever the file holds.
    #[test]
    fn reading_any_hashes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let dir = scratch("hashes-any");
        let file = dir.join("hashes.json");
        fs::write(&file, &bytes).unwrap();
        let _ = FrameHashes::read(&file);
    }

    /// Frame hashes with any frames read back as written, or are refused
    /// as invalid: never misread, never a panic.
    #[test]
    fn any_frame_hashes_read_back_or_are_refused(
        indices in proptest::collection::vec(0usize..6, 0..5),
        shown in proptest::collection::vec(any::<(bool, bool)>(), 5),
    ) {
        let dir = scratch("hashes-frames");
        let file = dir.join("hashes.json");
        let mut written = hashes();
        let model = written.frames[0].clone();
        written.frames = (indices.iter().zip(&shown))
            .map(|(&index, &(list, mask))| DrawnFrame {
                index,
                identities: Identities {
                    shown: list.then_some(Hex128(0x3333)),
                    ..model.identities
                },
                shown_mask: mask.then_some(Hex128(0xc)),
                ..model.clone()
            })
            .collect();
        written.write(&file).unwrap();
        let ordered = indices.windows(2).all(|pair| pair[0] < pair[1]);
        let masked = (shown.iter().take(indices.len())).all(|(list, mask)| list == mask);
        match FrameHashes::read(&file) {
            Ok(read) => {
                prop_assert!(ordered && masked);
                prop_assert_eq!(as_json(&read), as_json(&written));
            }
            Err(error) => {
                prop_assert!(!(ordered && masked), "{error}");
                prop_assert_eq!(error.kind, Kind::Invalid);
            }
        }
    }
}
