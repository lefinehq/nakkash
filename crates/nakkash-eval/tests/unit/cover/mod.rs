//! Unit tests for `src/cover/mod.rs`, with a stub `nakkash` that "draws"
//! frames from fixture draws and "profiles" from fixture text profiles,
//! and stub profile tools: coverage is the union over the conditions, a
//! frame drawn otherwise refuses the record, a changed coverage file is
//! refused, a stopped run resumes without drawing a frame again, and the
//! trees and records must be the base's.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use nakkash_engine::record::{
    Cost, DrawnFrame, DrawsSchema, FrameDraws, FrameRecord, FrameRun, Hex128, Platform, RunSchema,
    Schema, Source, Times,
};
use nakkash_engine::{DiffError as Error, FrameDiff};
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::support::{checkout, scratch};

/// The toy's symbols, as the macOS export names them.
const MAIN: &str = "_RNvCs2ekxOozOPXJ_3toy4main";
const STEPS: &str = "_RNvNtCs2ekxOozOPXJ_3toy5local5steps";
const GENERIC: &str = "_RINvCs2ekxOozOPXJ_3toy7generichEB2_";
const NEVER: &str = "_RNvCs2ekxOozOPXJ_3toy12never_called";
const HELPER: &str = "_RNvNtCs2ekxOozOPXJ_3toy5local17file_local_helper";

/// A text profile in which `ran` ran once and every other toy function
/// did not.
fn profile(ran: &[&str]) -> String {
    let mut names = [MAIN, STEPS, GENERIC, NEVER, HELPER];
    names.sort_unstable();
    names
        .iter()
        .map(|name| {
            let count = u64::from(ran.contains(name));
            format!("{name}\n# Func Hash:\n1\n# Num Counters:\n1\n# Counter Values:\n{count}\n\n")
        })
        .collect()
}

/// The platform the base record was drawn on; the instrumented build's
/// differs only in its code generation.
fn platform(codegen: u128) -> Platform {
    Platform {
        target: "aarch64-macos".to_owned(),
        simd: "neon".to_owned(),
        system: Some("macOS 26.3, build 25D125".to_owned()),
        codegen: Some(Hex128(codegen)),
    }
}

/// An error measure.
fn error() -> Error {
    Error {
        pixels: 4,
        mean: 0.25,
        psnr: Some(30.0),
        failing: 0.5,
    }
}

/// Frame `index` of `sample`, as the base record names it.
fn recorded(sample: u8, index: usize) -> FrameRecord {
    let file = format!("f{:04}.png", index + 1);
    let time = index as f64 / 10.0;
    let hash = |part: u128| Hex128(u128::from(sample) << 64 | (index as u128) << 8 | part);
    FrameRecord {
        index,
        file: file.clone(),
        time,
        ours: hash(1),
        bare: hash(2),
        shown: None,
        ours_pixels: hash(3),
        coverage: hash(4),
        shown_mask: None,
        diff: FrameDiff {
            file,
            time,
            content: error(),
            drawn: error(),
            union: error(),
        },
        ms: Times {
            draw: 10.0 * (index + 1) as f64,
            coverage: 1.0,
            shown: 0.0,
        },
    }
}

/// A base record, its tree, a stub binary and stub tools.
struct Fixture {
    /// The base tree.
    tree: PathBuf,
    /// The base record's folder.
    record: PathBuf,
    /// The stub's data: draws, profiles, marks, its log.
    stub: PathBuf,
}

/// The samples of the fixture: id, number, frames.
const SAMPLES: [(&str, u8, usize); 2] = [("m001", 1, 2), ("m002", 2, 1)];

impl Fixture {
    /// A base record of two measured samples (3 frames) and a failed one,
    /// made by a build of a clean tree; the stub draws what it recorded.
    fn new(name: &str) -> Fixture {
        let (tree, commit) = checkout(&format!("{name}-tree"));
        let base = scratch(name);
        let record = base.join("R");
        let stub = base.join("stub");
        let build = Build {
            commit: Some(commit),
            tree: None,
            profile: "release".to_owned(),
        };
        let mut samples = BTreeMap::new();
        for (id, number, count) in SAMPLES {
            let frames: Vec<FrameRecord> = (0..count).map(|i| recorded(number, i)).collect();
            let sample = SampleRecord {
                schema: Schema::V1,
                sample: id.to_owned(),
                platform: platform(1),
                build: build.clone(),
                entry: Hex128(7),
                scene: Hex128(8),
                replay: Hex128(9),
                frames: frames.clone(),
            };
            let folder = record.join(FIDELITY).join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join("record.json"),
                serde_json::to_vec_pretty(&sample).unwrap(),
            )
            .unwrap();
            for frame in &frames {
                let draws = FrameDraws {
                    schema: DrawsSchema::V1,
                    sample: id.to_owned(),
                    platform: platform(2),
                    build: build.clone(),
                    scene: Hex128(8),
                    replay: Hex128(9),
                    frames: vec![DrawnFrame {
                        index: frame.index,
                        time: frame.time,
                        identities: frame.identities(),
                        ours_pixels: frame.ours_pixels,
                        coverage: frame.coverage,
                        shown_mask: None,
                        ms: frame.ms,
                    }],
                    cost: Cost {
                        threads: 1,
                        mem_mib: 4096,
                        user_s: 0.5 + frame.index as f64,
                        sys_s: 0.25,
                        max_rss_mib: 100 * u64::from(number),
                        budget_hits: 0,
                    },
                };
                let path = stub
                    .join("draws")
                    .join(format!("{id}-{}.json", frame.index));
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, serde_json::to_vec_pretty(&draws).unwrap()).unwrap();
            }
            let runs = frames
                .into_iter()
                .map(|frame| FrameRun {
                    frame,
                    source: Source::Drawn,
                })
                .collect();
            samples.insert(
                id.to_owned(),
                SampleRun::Measured {
                    entry: Hex128(7),
                    frames: runs,
                },
            );
        }
        samples.insert(
            "m003".to_owned(),
            SampleRun::Failed {
                kind: Kind::Io,
                message: "no project".to_owned(),
            },
        );
        let run = FidelityRun {
            schema: RunSchema::V1,
            platform: platform(1),
            build,
            threads: 2,
            samples,
        };
        run.write(&record.join(RUN)).unwrap();
        let profiles = stub.join("profiles");
        fs::create_dir_all(&profiles).unwrap();
        for (name, ran) in [
            ("1-default", vec![MAIN, STEPS]),
            ("4-default", vec![MAIN, GENERIC]),
            ("4-512", vec![MAIN, NEVER]),
            ("prepare", vec![HELPER]),
        ] {
            fs::write(profiles.join(format!("{name}.proftext")), profile(&ran)).unwrap();
        }
        let export = crate::profile::export::tests::fixture("macos")
            .replace("/build/toy", &tree.display().to_string());
        fs::write(stub.join("export.json"), export).unwrap();
        let script = |name: &str, body: String| {
            let path = stub.join("bin").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let at = stub.display();
        script(
            "nakkash",
            format!(
                r#"mem=default; phases=
while [ $# -gt 0 ]; do
  case "$1" in
    --threads) threads=$2; shift 2;;
    --mem-mib) mem=$2; shift 2;;
    frames) sample=$2; shift 2;;
    --frames) frame=$2; shift 2;;
    --record) record=$2; shift 2;;
    --record-cap) shift 2;;
    --phases) phases=$2; shift 2;;
    *) echo "unknown argument $1" >&2; exit 9;;
  esac
done
id=$(basename "$sample")
if [ -e "{at}/fail-$id-$frame" ]; then echo "failing as asked" >&2; exit 1; fi
mkdir -p "$record" "$(dirname "$LLVM_PROFILE_FILE")"
cp "{at}/draws/$id-$frame.json" "$record/draws.json"
cp "{at}/profiles/$threads-$mem.proftext" "$LLVM_PROFILE_FILE"
if [ -n "$phases" ]; then mkdir -p "$phases"; cp "{at}/profiles/prepare.proftext" "$phases/prepare.profraw"; fi
echo "$id $frame $threads $mem" >> "{at}/ran.log"
"#
            ),
        );
        script(
            "llvm-profdata",
            r#"[ "$1 $2 $3 $4" = "merge --text -o -" ] || exit 9; cat "$5""#.to_owned(),
        );
        script(
            "llvm-cov",
            format!(
                r#"[ "$1 $2 $3" = "export -format=text -empty-profile" ] || exit 9; cat "{at}/export.json""#
            ),
        );
        Fixture { tree, record, stub }
    }

    /// The arguments of a cover run of this fixture.
    fn args(&self, phases: bool) -> CoverArgs {
        CoverArgs {
            bin: self.stub.join("bin/nakkash"),
            record: self.record.clone(),
            tree: self.tree.clone(),
            out: self.record.join("coverage"),
            profile_tools: self.stub.join("bin"),
            slots: 2,
            mem_cap_gib: 64,
            production_threads: NonZero::new(4),
            phases,
        }
    }

    /// The stub's draws of frame `index` of `id`, changed by `change`.
    fn change_draws(&self, id: &str, index: usize, change: impl FnOnce(&mut FrameDraws)) {
        let path = self.stub.join("draws").join(format!("{id}-{index}.json"));
        let mut draws: FrameDraws = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        change(&mut draws);
        fs::write(path, serde_json::to_vec_pretty(&draws).unwrap()).unwrap();
    }

    /// What the stub drew, one line per frame and condition, sorted.
    fn ran(&self) -> Vec<String> {
        let log = fs::read_to_string(self.stub.join("ran.log")).unwrap_or_default();
        let mut lines: Vec<String> = log.lines().map(str::to_owned).collect();
        lines.sort();
        lines
    }
}

/// The ids, in the fixture's table, of `names`.
fn ids(coverage: &Coverage, names: &[&str]) -> Vec<FnId> {
    let mut ids: Vec<FnId> = names
        .iter()
        .map(|n| coverage.table.id(n).unwrap())
        .collect();
    ids.sort();
    ids
}

use crate::profile::table::{Executed, FnId};

#[rstest]
#[case::whole_process(false)]
#[case::phases(true)]
fn coverage_is_the_union_over_conditions(#[case] phases: bool) {
    let fixture = Fixture::new(&format!("cover-union-{phases}"));
    let args = fixture.args(phases);
    let report = cover(&args).unwrap();
    assert_eq!(
        report,
        CoverReport {
            out: args.out.clone(),
            samples: 2,
            frames: 3,
            jobs: 9,
            drawn: 9,
            functions: 6,
        }
    );
    let coverage = Coverage::read(&args.out).unwrap();
    let names: Vec<String> = coverage
        .conditions
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        names,
        ["one/default", "production/default", "production/512"]
    );
    assert_eq!((coverage.production_threads, coverage.phases), (4, phases));
    let frames = coverage.frames(&args.out, "m001").unwrap();
    assert_eq!(frames.len(), 2);
    let ran = |list: &Executed| list.0.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    let one = &frames[1].conditions;
    assert_eq!(ran(&one[0].draw), ids(&coverage, &[MAIN, STEPS]));
    assert_eq!(ran(&one[1].draw), ids(&coverage, &[MAIN, GENERIC]));
    assert_eq!(ran(&one[2].draw), ids(&coverage, &[MAIN, NEVER]));
    let prepared = match phases {
        true => ids(&coverage, &[HELPER]),
        false => Vec::new(),
    };
    assert!(one.iter().all(|c| ran(&c.prepare) == prepared));
    let mut all = vec![MAIN, STEPS, GENERIC, NEVER];
    all.extend(phases.then_some(HELPER));
    assert_eq!(ran(&frames[1].executed()), ids(&coverage, &all));
    assert_eq!(coverage.frames(&args.out, "m002").unwrap().len(), 1);
    // The job results, work folders and the table under way are gone.
    let left: Vec<String> = fs::read_dir(&args.out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let mut left = left;
    left.sort();
    assert_eq!(left, ["coverage.json", "m001.lz4", "m002.lz4"]);
    // The history holds the default-budget costs by thread count.
    let history = History::read(&fixture.record).unwrap();
    assert!(history.instrumented);
    let m001 = &history.samples["m001"];
    assert_eq!(m001.peak_rss_mib, BTreeMap::from([(1, 100), (4, 100)]));
    assert_eq!(m001.frame_core_s[&1], [0.75, 1.75]);
    // A complete record is not taken again, and is never another base's.
    assert_eq!(cover(&args).unwrap().drawn, 0);
    assert_eq!(fixture.ran().len(), 9);
    let other = CoverArgs {
        out: args.out.clone(),
        ..Fixture::new(&format!("cover-union-other-{phases}")).args(phases)
    };
    let error = cover(&other).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(args.out.display().to_string()));
}

#[test]
fn a_frame_whose_instrumented_hashes_differ_refuses_the_record() {
    let fixture = Fixture::new("cover-differs");
    fixture.change_draws("m001", 1, |draws| {
        draws.frames[0].ours_pixels = Hex128(0xbad)
    });
    let args = fixture.args(false);
    let error = cover(&args).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text().as_deref(), Some("m001/f0001"));
    assert_eq!(
        error.expected.as_deref(),
        Some("the base record's identities and hashes, bit for bit; no coverage record is written")
    );
    assert!(!args.out.join("coverage.json").exists());
}

/// Draws of another sample, scene, replay, build or platform are refused
/// at the frame; a platform differing only in its code generation is not.
#[rstest]
#[case::scene(|d: &mut FrameDraws| d.scene = Hex128(1))]
#[case::build(|d: &mut FrameDraws| d.build.tree = Some(Hex128(1)))]
#[case::system(|d: &mut FrameDraws| d.platform.system = Some("macOS 27".to_owned()))]
#[case::frames(|d: &mut FrameDraws| d.frames[0].index = 0)]
fn draws_of_other_code_refuse_the_record(#[case] change: fn(&mut FrameDraws)) {
    let fixture = Fixture::new("cover-other-draws");
    fixture.change_draws("m001", 1, change);
    let error = cover(&fixture.args(false)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text().as_deref(), Some("m001/f0001"));
    assert_eq!(
        error.expected.as_deref(),
        Some("frames drawn by the instrumented build of the base record's tree, from its record")
    );
}

#[test]
fn a_coverage_file_whose_hash_differs_is_refused() {
    let fixture = Fixture::new("cover-hash");
    let args = fixture.args(false);
    cover(&args).unwrap();
    let coverage = Coverage::read(&args.out).unwrap();
    let file = args.out.join("m002.lz4");
    let mut bytes = fs::read(&file).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&file, bytes).unwrap();
    let error = coverage.frames(&args.out, "m002").unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(file.display().to_string()));
    assert_eq!(
        error.expected.as_deref(),
        Some("the coverage file its record names; take the coverage again")
    );
}

/// The cheapest frame fails, so the longer ones are drawn first, and a
/// stopped run is taken up again.
#[test]
fn an_interrupted_cover_resumes_without_redoing_frames() {
    let fixture = Fixture::new("cover-resume");
    let args = fixture.args(false);
    fs::write(fixture.stub.join("fail-m002-0"), "").unwrap();
    let error = cover(&args).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(
        error.message.starts_with("the frame job m002/0/"),
        "{error}"
    );
    let first = fixture.ran();
    assert!(!first.is_empty() && first.len() < 9, "{first:?}");
    assert!(!args.out.join("coverage.json").exists());
    fs::remove_file(fixture.stub.join("fail-m002-0")).unwrap();
    let report = cover(&args).unwrap();
    assert_eq!(report.drawn, 9 - first.len());
    // Each frame drawn once under each condition, over both runs.
    let all = fixture.ran();
    let mut unique = all.clone();
    unique.dedup();
    assert_eq!((all.len(), unique.len()), (9, 9));
}

#[test]
fn a_base_tree_with_changes_is_refused() {
    let fixture = Fixture::new("cover-dirty");
    fs::write(fixture.tree.join("a.txt"), "two").unwrap();
    let error = cover(&fixture.args(false)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(fixture.tree.display().to_string()));
    assert!(fixture.ran().is_empty());
}

#[test]
fn a_record_of_another_build_is_refused() {
    let fixture = Fixture::new("cover-other-record");
    let folder = fixture.record.join(FIDELITY).join("m002");
    let path = folder.join("record.json");
    let mut sample: SampleRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    sample.build.commit = Some("c0ffee".to_owned());
    fs::write(&path, serde_json::to_vec_pretty(&sample).unwrap()).unwrap();
    let error = cover(&fixture.args(false)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(error.path_text(), Some(folder.display().to_string()));
    assert_eq!(
        error.expected.as_deref(),
        Some("the record the base run made of the sample")
    );
}

#[test]
fn a_stopped_cover_of_another_binary_is_refused() {
    let fixture = Fixture::new("cover-other-binary");
    let args = fixture.args(false);
    fs::write(fixture.stub.join("fail-m001-0"), "").unwrap();
    let _ = cover(&args).unwrap_err();
    let export = fs::read_to_string(fixture.stub.join("export.json")).unwrap();
    fs::write(
        fixture.stub.join("export.json"),
        export.replace("12never_called", "12never_calleX"),
    )
    .unwrap();
    let error = cover(&args).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.path_text(),
        Some(args.out.join("table.json").display().to_string())
    );
}

/// Each error text a cover run is refused with, pinned once.
#[test]
fn cover_error_messages() {
    let fixture = Fixture::new("cover-messages");
    fixture.change_draws("m001", 1, |d| d.frames[0].coverage = Hex128(0xbad));
    fixture.change_draws("m002", 0, |d| d.replay = Hex128(1));
    let args = CoverArgs {
        slots: 1,
        ..fixture.args(false)
    };
    let differs = cover(&args).unwrap_err();
    fixture.change_draws("m001", 1, |d| {
        d.frames[0].coverage = recorded(1, 1).coverage
    });
    let other = cover(&args).unwrap_err();
    let failed = {
        let fixture = Fixture::new("cover-messages-exit");
        fs::write(fixture.stub.join("fail-m002-0"), "").unwrap();
        let args = CoverArgs {
            slots: 1,
            ..fixture.args(false)
        };
        let error = cover(&args).unwrap_err();
        error
            .to_string()
            .replace(&args.out.display().to_string(), "<out>")
    };
    let lines = [differs.to_string(), other.to_string(), failed];
    insta::assert_snapshot!(lines.join("\n"));
}
