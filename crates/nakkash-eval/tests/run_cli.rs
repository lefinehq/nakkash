//! `nakkash-eval run` end to end, with a stub `nakkash` that prepares,
//! draws and reports from fixtures, and fixed selections (Plan B Task 18):
//! the assembly draws nothing, the audit cannot be skipped, no run passes
//! hollow, and every verdict exits with its code.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use nakkash_engine::record::{
    Build, Cost, DrawnFrame, DrawsSchema, FidelityRun, FrameDraws, FramePlan, FrameRecord,
    FrameRun, Hex128, PlanSchema, PlannedFrame, Platform, Reuse, RunSchema, SampleRecord,
    SampleRun, Schema, Source, SourceKind, Times,
};
use nakkash_engine::{DiffError, FrameDiff};
use nakkash_eval::cover::store::{Coverage, CoverageSchema, FrameCoverage, Phases};
use nakkash_eval::history::History;
use nakkash_eval::plan::{self, FrameRef, Order};
use nakkash_eval::profile::table::{Executed, FnId, FunctionTable};
use nakkash_eval::rules::Rules;
use nakkash_eval::run::report::{Against, EvalReport, Failure, LimitPolicy, Mode, Verdict};
use nakkash_eval::run::selection::{Inputs, Picked, Reason, Selector};
use nakkash_eval::run::time::TimeArgs;
use nakkash_eval::run::{RunArgs, evaluate};
use nakkash_format::{Kind, Result};
use pretty_assertions::assert_eq;

/// The samples of the fixture: id, number, frames; `m003` failed in the
/// base record and fails to prepare.
const SAMPLES: [(&str, u8, usize); 2] = [("m001", 1, 3), ("m002", 2, 2)];

/// An empty scratch folder for the test `name`, under the workspace's
/// `target/`, with links resolved.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/nakkash-eval-tests")
        .join(format!("run-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Runs git in `dir`, with a fixed author and no signing.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// The machine both sides drew on.
fn platform() -> Platform {
    Platform {
        target: "aarch64-macos".to_owned(),
        simd: "neon".to_owned(),
        system: Some("macOS 26.3, build 25D125".to_owned()),
        codegen: Some(Hex128(1)),
    }
}

/// An error measure.
fn error() -> DiffError {
    DiffError {
        pixels: 4,
        mean: 0.25,
        psnr: Some(30.0),
        failing: 0.5,
    }
}

/// Frame `index` of sample `number`, as the base record names it.
fn recorded(number: u8, index: usize) -> FrameRecord {
    let file = format!("f{:04}.png", index + 1);
    let time = index as f64 / 10.0;
    let hash = |part: u128| Hex128(u128::from(number) << 64 | (index as u128) << 8 | part);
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

/// The candidate's draw of `frame`: the record's bits, at its own times.
fn drawn(frame: &FrameRecord) -> DrawnFrame {
    DrawnFrame {
        index: frame.index,
        time: frame.time,
        identities: frame.identities(),
        ours_pixels: frame.ours_pixels,
        coverage: frame.coverage,
        shown_mask: frame.shown_mask,
        ms: Times {
            draw: frame.ms.draw * 0.5,
            coverage: 1.0,
            shown: 0.0,
        },
    }
}

/// A selection given by the test.
struct Fixed(Picked);

impl Selector for Fixed {
    fn select(&self, _: &Inputs<'_>) -> Result<Picked> {
        Ok(self.0.clone())
    }
}

/// A base record, its trees, a candidate stub and the run's arguments.
struct Fixture {
    dir: PathBuf,
    stub: PathBuf,
    build: Build,
    records: BTreeMap<String, SampleRecord>,
    args: RunArgs,
}

/// Writes `body` as an executable script at `path`.
fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The stub `nakkash`, `who` naming it in the calls it logs.
fn stub_script(stub: &Path, who: &str) -> String {
    let at = stub.display();
    format!(
        r#"# {who}
threads=; mem=; only=; report=; prepare=; reuse=; ledger=; sample=; list=; out=
while [ $# -gt 0 ]; do
  case "$1" in
    --threads) threads=$2; shift 2;;
    --mem-mib) mem=$2; shift 2;;
    fidelity) shift 2;;
    --only) only=$2; shift 2;;
    --report) report=$2; shift 2;;
    --prepare) prepare=$2; shift 2;;
    --reuse) reuse=$2; shift 2;;
    --ledger) ledger=$2; shift 2;;
    --write) shift;;
    --work) shift 2;;
    frames) sample=$2; shift 2;;
    --frames) list=$2; shift 2;;
    --record) out=$2; shift 2;;
    --record-cap) shift 2;;
    *) echo "unknown argument $1" >&2; exit 9;;
  esac
done
if [ -n "$only" ]; then mkdir -p "$(dirname "$report")"; cp "{at}/probe.json" "$report"; exit 0; fi
if [ -n "$prepare" ]; then
  echo "{who} prepare $threads" >> "{at}/calls.log"
  mkdir -p "$prepare"; cp -R "{at}/prepare/." "$prepare/"; exit 1
fi
if [ -n "$sample" ]; then
  id=$(basename "$sample")
  echo "{who} frames $id $list $threads" >> "{at}/calls.log"
  [ -e "{at}/sleep" ] && sleep "$(cat "{at}/sleep")"
  [ -e "{at}/fail-$id" ] && exit 3
  mkdir -p "$out"
  frames=; for i in $(echo "$list" | tr , ' '); do
    f="{at}/draws/$id/$i.json"
    [ -e "{at}/{who}-draws/$id/$i.json" ] && f="{at}/{who}-draws/$id/$i.json"
    [ -e "{at}/{who}-$threads-draws/$id/$i.json" ] && f="{at}/{who}-$threads-draws/$id/$i.json"
    if [ -z "$frames" ]; then frames=$(cat "$f"); else frames="$frames,$(cat "$f")"; fi
  done
  printf '%s%s%s' "$(cat "{at}/draws/$id/head")" "$frames" "$(cat "{at}/draws/$id/tail")" > "$out/draws.json"
  exit 0
fi
if [ -n "$reuse" ]; then echo "{who} assemble $threads" >> "{at}/calls.log"; cp "$reuse" "{at}/seen-reuse.json"; cp "{at}/assembly.json" "$report"
else echo "{who} plain $threads" >> "{at}/calls.log"; cp "{at}/plain.json" "$report"; fi
[ -n "$ledger" ] && echo '{{"samples":{{}}}}' > "$ledger"
exit 1
"#
    )
}

impl Fixture {
    /// A base record of `m001` (3 frames) and `m002` (2), `m003` failed,
    /// made by a clean tree's build, and a candidate built from a clean
    /// clone of it that draws the record's bits.
    fn new(name: &str, mode: Mode) -> Fixture {
        let dir = scratch(name);
        let base_tree = dir.join("base-tree");
        fs::create_dir_all(&base_tree).unwrap();
        fs::write(base_tree.join("a.txt"), "one").unwrap();
        git(&base_tree, &["init", "-q"]);
        git(&base_tree, &["add", "."]);
        git(&base_tree, &["commit", "-q", "-m", "first"]);
        let commit = git(&base_tree, &["rev-parse", "HEAD"]);
        let candidate_tree = dir.join("candidate-tree");
        git(
            &dir,
            &["clone", "-q", base_tree.to_str().unwrap(), "candidate-tree"],
        );
        let build = Build {
            commit: Some(commit),
            tree: None,
            profile: "release".to_owned(),
        };
        let record = dir.join("R");
        let stub = dir.join("stub");
        let rules = Rules::compiled().unwrap();
        let table: FunctionTable = serde_json::from_value(serde_json::json!({
            "functions": [
                {"name": "_RNvCs0_3toy4draw", "file": "crates/toy/src/lib.rs", "first_line": 1, "last_line": 9},
                {"name": "_RNvCs0_3toy4blur", "file": "crates/toy/src/blur.rs", "first_line": 1, "last_line": 9},
            ],
            "counted": {"count": 2, "hash": "00000000000000000000000000000003"},
        }))
        .unwrap();
        let mut coverage = Coverage {
            schema: CoverageSchema::V1,
            base: build.clone(),
            platform: platform(),
            conditions: rules.condition.clone(),
            production_threads: 4,
            phases: false,
            table,
            samples: BTreeMap::new(),
        };
        let mut samples = BTreeMap::new();
        let mut records = BTreeMap::new();
        let mut entries = Vec::new();
        let mut assembled = BTreeMap::new();
        for (id, number, count) in SAMPLES {
            let frames: Vec<FrameRecord> = (0..count).map(|i| recorded(number, i)).collect();
            let sample = SampleRecord {
                schema: Schema::V1,
                sample: id.to_owned(),
                platform: platform(),
                build: build.clone(),
                entry: Hex128(7),
                scene: Hex128(8),
                replay: Hex128(9),
                frames: frames.clone(),
            };
            let folder = record.join("fidelity").join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join("record.json"),
                serde_json::to_vec_pretty(&sample).unwrap(),
            )
            .unwrap();
            let runs: Vec<FrameRun> = (frames.iter().cloned())
                .map(|frame| FrameRun {
                    frame,
                    source: Source::Drawn,
                })
                .collect();
            samples.insert(
                id.to_owned(),
                SampleRun::Measured {
                    entry: Hex128(7),
                    frames: runs.clone(),
                },
            );
            let reused = (runs.into_iter())
                .map(|run| FrameRun {
                    source: Source::Reused {
                        dir: folder.clone(),
                    },
                    ..run
                })
                .collect();
            assembled.insert(
                id.to_owned(),
                SampleRun::Measured {
                    entry: Hex128(7),
                    frames: reused,
                },
            );
            // Every frame runs `draw` (bucket 3), and `blur` (bucket 1).
            let ran = Phases {
                prepare: Executed::default(),
                draw: Executed(vec![(FnId(0), 3), (FnId(1), 1)]),
            };
            let covered: Vec<FrameCoverage> = (0..count)
                .map(|index| FrameCoverage {
                    index,
                    conditions: vec![ran.clone(); rules.condition.len()],
                })
                .collect();
            coverage
                .write_sample(&record.join("coverage"), id, &covered)
                .unwrap();
            // The candidate's plan names what the record drew.
            let plan = FramePlan {
                schema: PlanSchema::V1,
                sample: id.to_owned(),
                platform: platform(),
                build: build.clone(),
                entry: Hex128(7),
                scene: Hex128(8),
                replay: Hex128(9),
                frames: (frames.iter())
                    .map(|f| PlannedFrame {
                        index: f.index,
                        file: f.file.clone(),
                        time: f.time,
                        identities: f.identities(),
                    })
                    .collect(),
            };
            let planned = stub.join("prepare").join(id);
            fs::create_dir_all(&planned).unwrap();
            fs::write(
                planned.join("plan.json"),
                serde_json::to_vec_pretty(&plan).unwrap(),
            )
            .unwrap();
            // Its draws, frame by frame, and the file around them.
            let draws = FrameDraws {
                schema: DrawsSchema::V1,
                sample: id.to_owned(),
                platform: platform(),
                build: build.clone(),
                scene: Hex128(8),
                replay: Hex128(9),
                frames: Vec::new(),
                cost: Cost {
                    threads: 2,
                    mem_mib: 4096,
                    user_s: 1.5,
                    sys_s: 0.5,
                    max_rss_mib: 300,
                    budget_hits: 0,
                },
            };
            let text = serde_json::to_string(&draws).unwrap();
            let (head, tail) = text.split_once(r#""frames":[]"#).unwrap();
            let folder = stub.join("draws").join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("head"), format!(r#"{head}"frames":["#)).unwrap();
            fs::write(folder.join("tail"), format!("]{tail}")).unwrap();
            for frame in &frames {
                let path = folder.join(format!("{}.json", frame.index));
                fs::write(path, serde_json::to_string(&drawn(frame)).unwrap()).unwrap();
            }
            records.insert(id.to_owned(), sample);
            entries.push(serde_json::json!({"id": id, "project": "p.aep", "reference": format!("refs/{id}"), "fps": 25}));
        }
        let failed = SampleRun::Failed {
            kind: Kind::Io,
            message: "no project".to_owned(),
        };
        samples.insert("m003".to_owned(), failed.clone());
        assembled.insert("m003".to_owned(), failed.clone());
        entries.push(serde_json::json!({"id": "m003", "project": "p.aep", "reference": "refs/m003", "fps": 25}));
        let failed_dir = stub.join("prepare/m003");
        fs::create_dir_all(&failed_dir).unwrap();
        fs::write(
            failed_dir.join("failed.json"),
            serde_json::to_vec(&failed).unwrap(),
        )
        .unwrap();
        coverage.write(&record.join("coverage")).unwrap();
        let run = |samples: BTreeMap<String, SampleRun>| FidelityRun {
            schema: RunSchema::V1,
            platform: platform(),
            build: build.clone(),
            threads: 2,
            samples,
        };
        run(samples.clone())
            .write(&record.join("run.json"))
            .unwrap();
        run(BTreeMap::new())
            .write(&stub.join("probe.json"))
            .unwrap();
        run(assembled).write(&stub.join("assembly.json")).unwrap();
        run(samples).write(&stub.join("plain.json")).unwrap();
        let manifest = dir.join("manifest.json");
        fs::write(
            &manifest,
            serde_json::json!({"samples": entries}).to_string(),
        )
        .unwrap();
        let bin = stub.join("bin/nakkash");
        script(&bin, &stub_script(&stub, "C"));
        let args = RunArgs {
            base: record,
            base_tree,
            candidate_tree,
            candidate_bin: bin,
            manifest,
            out: dir.join("RUN"),
            mode,
            audit_rate: 0.01,
            audit_min: 3,
            policy: plan::Policy {
                slots: 1,
                threads: 2,
                heavy_threads: 4,
                heavy_cost_s: 60.0,
                quantum_s: 0.0,
                mem_cap_mib: 1 << 20,
                big_mem_mib: 8192,
                fixed_threads: None,
                order: Order::Longest,
            },
            all_threads: 4,
            check_threads: Vec::new(),
            limits: LimitPolicy {
                time_factor: 5.0,
                time_floor_s: 30.0,
                memory_factor: 2.0,
            },
            time: None,
        };
        Fixture {
            dir,
            stub,
            build,
            records,
            args,
        }
    }

    /// Evaluates with every frame's reason given by `reason`.
    fn run(&self, reason: impl Fn(&str, usize) -> Reason) -> EvalReport {
        let samples = SAMPLES
            .iter()
            .map(|&(id, _, count)| (id.to_owned(), (0..count).map(|i| reason(id, i)).collect()))
            .collect();
        let plain = SAMPLES
            .iter()
            .any(|&(id, ..)| reason(id, 0) == Reason::Plain);
        let selector = Fixed(Picked { plain, samples });
        let evaluator = Build {
            commit: Some("e0".to_owned()),
            tree: None,
            profile: "release".to_owned(),
        };
        evaluate(&self.args, &selector, &evaluator, 42).unwrap()
    }

    /// The stub's calls, in order.
    fn calls(&self) -> Vec<String> {
        let log = fs::read_to_string(self.stub.join("calls.log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }

    /// Makes the candidate draw frame `index` of `id` with other pixels.
    fn draws_otherwise(&self, who: &str, id: &str, index: usize) {
        let mut frame = drawn(&self.records[id].frames[index]);
        frame.ours_pixels = Hex128(0xdead);
        let folder = self.stub.join(format!("{who}-draws")).join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(format!("{index}.json")),
            serde_json::to_string(&frame).unwrap(),
        )
        .unwrap();
    }

    /// Changes the assembly's report as `change` says.
    fn change_assembly(&self, change: impl FnOnce(&mut FidelityRun)) {
        let path = self.stub.join("assembly.json");
        let mut run = FidelityRun::read(&path).unwrap();
        change(&mut run);
        run.write(&path).unwrap();
    }
}

/// Only `m001`'s frame 1 runs the change.
fn one_code_frame(id: &str, index: usize) -> Reason {
    match (id, index) {
        ("m001", 1) => Reason::Code(vec![FnId(0)]),
        _ => Reason::Unaffected,
    }
}

/// The frame calls of `calls`, without the binary's name.
fn frame_calls(calls: &[String]) -> Vec<String> {
    calls
        .iter()
        .filter(|c| c.contains(" frames "))
        .cloned()
        .collect()
}

#[test]
fn an_unaffected_run_assembles_without_drawing() {
    let fixture = Fixture::new("unaffected", Mode::Ledger);
    let report = fixture.run(one_code_frame);
    assert_eq!(report.verdict, Verdict::LedgerWritten);
    assert_eq!(report.verdict.exit_code(), 0);
    // The affected frame and three audit frames of the four unaffected.
    assert_eq!(
        (
            report.frames.total,
            report.frames.drawn,
            report.frames.audited
        ),
        (5, 4, 3)
    );
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("code".to_owned(), 1), ("unaffected".to_owned(), 4)])
    );
    assert_eq!(fixture.calls().last().unwrap(), "C assemble 4");
    // The reuse list vouches for every frame once: the drawn one from its
    // job, every other from the record, the audit frames among them.
    let reuse: Reuse =
        serde_json::from_slice(&fs::read(fixture.stub.join("seen-reuse.json")).unwrap()).unwrap();
    let vouched: Vec<(String, SourceKind, Vec<usize>)> = (reuse.samples.iter())
        .flat_map(|(id, s)| {
            (s.sources.iter())
                .map(move |src| (id.clone(), src.kind, src.frames.keys().copied().collect()))
        })
        .collect();
    assert_eq!(
        vouched,
        [
            ("m001".to_owned(), SourceKind::Record, vec![0, 2]),
            ("m001".to_owned(), SourceKind::Draws, vec![1]),
            ("m002".to_owned(), SourceKind::Record, vec![0, 1]),
        ]
    );
    let ledger = report.ledger.unwrap();
    assert!(ledger.path.is_file());
    let pass = &report.time.passes[0];
    assert_eq!(
        (pass.frames, pass.candidate_ms, pass.base_ms),
        (1, 11.0, 21.0)
    );
    assert_eq!(
        EvalReport::read(&fixture.args.out).unwrap().verdict,
        Verdict::LedgerWritten
    );
}

#[test]
fn a_metric_only_change_draws_nothing_and_writes_the_ledger() {
    let fixture = Fixture::new("metric", Mode::Ledger);
    let report = fixture.run(|_, _| Reason::Unaffected);
    assert_eq!(report.verdict, Verdict::AffectsNoFrame);
    assert!(report.ledger.is_some());
    // Only the audit draws: three frames, each the record's bits.
    assert_eq!(frame_calls(&fixture.calls()).len(), 3);
    assert_eq!(
        (
            report.frames.drawn,
            report.frames.audited,
            report.frames.audit_picked
        ),
        (3, 3, 3)
    );
    assert_eq!(report.frames.audit_seed, 42);
}

#[test]
fn an_audit_mismatch_exits_20_and_writes_no_ledger() {
    let fixture = Fixture::new("audit", Mode::Ledger);
    for (id, _, count) in SAMPLES {
        (0..count).for_each(|i| fixture.draws_otherwise("C", id, i));
    }
    let report = fixture.run(one_code_frame);
    let Verdict::Escape {
        functions, reason, ..
    } = &report.verdict
    else {
        panic!("{:?}", report.verdict);
    };
    assert!(reason.starts_with("P4"), "{reason}");
    assert_eq!(functions, &["_RNvCs0_3toy4draw (crates/toy/src/lib.rs)"]);
    assert_eq!(report.verdict.exit_code(), 20);
    assert_eq!(report.ledger, None);
    assert!(!fixture.args.out.join("ledger.json").exists());
    assert!(!fixture.calls().iter().any(|c| c.contains("assemble")));
}

#[test]
fn an_unaffected_frame_whose_lists_differ_is_an_escape_before_any_draw() {
    let fixture = Fixture::new("guard", Mode::Ledger);
    let path = fixture.stub.join("prepare/m002/plan.json");
    let mut plan: FramePlan = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    plan.frames[1].identities.ours = Hex128(5);
    fs::write(&path, serde_json::to_vec(&plan).unwrap()).unwrap();
    let report = fixture.run(|_, _| Reason::Unaffected);
    assert!(
        matches!(&report.verdict, Verdict::Escape { sample, index: 1, reason, .. } if sample == "m002" && reason.contains("lists")),
        "{:?}",
        report.verdict
    );
    assert!(frame_calls(&fixture.calls()).is_empty());
}

#[test]
fn a_frame_drawn_in_the_assembly_is_refused() {
    let fixture = Fixture::new("assembly-drew", Mode::Ledger);
    fixture.change_assembly(|run| {
        if let Some(SampleRun::Measured { frames, .. }) = run.samples.get_mut("m002") {
            frames[0].source = Source::Drawn;
        }
    });
    let report = fixture.run(one_code_frame);
    assert!(
        matches!(&report.verdict, Verdict::Refused { reason } if reason.contains("drew frame 0")),
        "{:?}",
        report.verdict
    );
    assert_eq!(report.verdict.exit_code(), 30);
    assert_eq!(report.ledger, None);
    assert!(!fixture.args.out.join("ledger.json").exists());
}

#[test]
fn a_sample_with_fewer_frames_is_refused() {
    let fixture = Fixture::new("hollow", Mode::Ledger);
    fixture.change_assembly(|run| {
        if let Some(SampleRun::Measured { frames, .. }) = run.samples.get_mut("m001") {
            frames.pop();
        }
    });
    let report = fixture.run(one_code_frame);
    assert!(
        matches!(&report.verdict, Verdict::Refused { reason } if reason.contains("measured 2 frames")),
        "{:?}",
        report.verdict
    );
}

#[test]
fn a_failing_sample_the_candidate_prepared_is_refused() {
    let fixture = Fixture::new("failing", Mode::Ledger);
    fixture.change_assembly(|run| {
        run.samples.insert(
            "m002".to_owned(),
            SampleRun::Failed {
                kind: Kind::Invalid,
                message: "x".to_owned(),
            },
        );
    });
    let report = fixture.run(one_code_frame);
    assert!(
        matches!(&report.verdict, Verdict::Refused { reason } if reason.contains("m002")),
        "{:?}",
        report.verdict
    );
}

#[test]
fn a_plain_change_runs_the_plain_fidelity() {
    let fixture = Fixture::new("plain", Mode::Ledger);
    let report = fixture.run(|_, _| Reason::Plain);
    assert_eq!(report.verdict, Verdict::LedgerWritten);
    assert_eq!(fixture.calls(), ["C prepare 4", "C plain 4"]);
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("plain".to_owned(), 5)])
    );
    assert_eq!(report.frames.drawn, 5);
    assert!(report.ledger.is_some());
}

#[test]
fn first_difference_stops_at_the_first_differing_frame() {
    let mut fixture = Fixture::new("first-difference", Mode::FirstDifference);
    fixture.args.policy.slots = 1;
    fixture.args.policy.threads = 1;
    fixture.draws_otherwise("C", "m001", 1);
    // `m001`'s frame 1 runs `draw` (bucket 3) in 21 ms; `m002`'s frame 0
    // runs `blur` (bucket 1) in 11 ms: the first has more evidence a
    // second, and is drawn first; the run stops there.
    let report = fixture.run(|id, index| match (id, index) {
        ("m001", 1) => Reason::Code(vec![FnId(0)]),
        ("m002", 0) => Reason::Code(vec![FnId(1)]),
        _ => Reason::Unaffected,
    });
    assert_eq!(
        report.verdict,
        Verdict::PixelsDiffer {
            sample: "m001".to_owned(),
            index: Some(1),
            threads: Some(1),
        }
    );
    assert_eq!(report.verdict.exit_code(), 10);
    assert_eq!(frame_calls(&fixture.calls()), ["C frames m001 1 1"]);
    assert_eq!(report.ledger, None);
    assert!(!fixture.calls().iter().any(|c| c.contains("assemble")));
    // The frame that caught it is drawn earlier next time.
    let history = History::read(&fixture.args.base).unwrap();
    let frame = FrameRef {
        sample: "m001".to_owned(),
        index: 1,
    };
    assert_eq!(history.catches(&frame), 1);
}

#[test]
fn each_thread_count_is_a_full_pass() {
    let mut fixture = Fixture::new("passes", Mode::FirstDifference);
    fixture.args.check_threads = vec![1, 2];
    // One core: one job at a time in either pass, so the calls are in order.
    fixture.args.policy.threads = 1;
    let report = fixture.run(one_code_frame);
    assert_eq!(report.verdict, Verdict::PixelsIdentical);
    assert_eq!(report.checked_threads, [1, 2]);
    let calls = frame_calls(&fixture.calls());
    // The affected frame first, then the three audit frames, per pass.
    assert_eq!(calls.len(), 8, "{calls:?}");
    assert_eq!(calls[0], "C frames m001 1 1");
    assert_eq!(calls[4], "C frames m001 1 2");
    assert_eq!(report.time.passes.len(), 2);
}

#[test]
fn no_affected_frame_reports_affects_no_frame() {
    let fixture = Fixture::new("no-affected", Mode::FirstDifference);
    let report = fixture.run(|_, _| Reason::Unaffected);
    assert_eq!(report.verdict, Verdict::AffectsNoFrame);
    assert_eq!(report.ledger, None);
    // The audit still draws.
    assert_eq!(report.frames.audited, 3);
}

#[test]
fn a_candidate_that_fails_a_draw_exits_40() {
    let fixture = Fixture::new("draw-fails", Mode::FirstDifference);
    fs::write(fixture.stub.join("fail-m001"), "").unwrap();
    let report = fixture.run(one_code_frame);
    assert_eq!(
        report.verdict,
        Verdict::CandidateFailed {
            sample: Some("m001".to_owned()),
            index: Some(1),
            reason: Failure::Exited { code: Some(3) },
        }
    );
    assert_eq!(report.verdict.exit_code(), 40);
}

#[test]
fn a_job_past_its_limit_is_stopped_and_fails_the_candidate() {
    let mut fixture = Fixture::new("limit", Mode::FirstDifference);
    fixture.args.limits.time_floor_s = 0.3;
    fixture.args.limits.time_factor = 0.01;
    fs::write(fixture.stub.join("sleep"), "20").unwrap();
    let started = std::time::Instant::now();
    let report = fixture.run(one_code_frame);
    assert_eq!(
        report.verdict,
        Verdict::CandidateFailed {
            sample: Some("m001".to_owned()),
            index: Some(1),
            reason: Failure::TimedOut,
        }
    );
    assert!(started.elapsed().as_secs() < 15);
}

#[test]
fn a_candidate_of_another_tree_is_refused() {
    let fixture = Fixture::new("other-tree", Mode::Ledger);
    fs::write(fixture.args.candidate_tree.join("b.txt"), "changed").unwrap();
    let report = fixture.run(one_code_frame);
    assert!(
        matches!(&report.verdict, Verdict::Refused { reason } if reason.contains("not from this tree")),
        "{:?}",
        report.verdict
    );
    assert!(fixture.calls().is_empty());
}

#[test]
fn a_dirty_base_tree_is_refused() {
    let fixture = Fixture::new("dirty-base", Mode::Ledger);
    fs::write(fixture.args.base_tree.join("b.txt"), "changed").unwrap();
    let report = fixture.run(one_code_frame);
    assert_eq!(report.verdict.exit_code(), 30, "{:?}", report.verdict);
}

#[test]
fn a_run_folder_in_use_is_refused() {
    let fixture = Fixture::new("in-use", Mode::Ledger);
    fs::create_dir_all(&fixture.args.out).unwrap();
    fs::write(fixture.args.out.join("old"), "").unwrap();
    fs::write(fixture.args.out.join("ledger.json"), "theirs").unwrap();
    let report = fixture.run(one_code_frame);
    assert_eq!(report.verdict.exit_code(), 30);
    // Another run's folder is left as it was.
    assert_eq!(
        fs::read_to_string(fixture.args.out.join("ledger.json")).unwrap(),
        "theirs"
    );
    assert!(!fixture.args.out.join("report.json").exists());
}

/// A fixture timing against a base binary, the stub again under another
/// name.
fn timed(name: &str, rounds: usize) -> Fixture {
    let mut fixture = Fixture::new(name, Mode::FirstDifference);
    let against = fixture.stub.join("bin/nakkash-base");
    script(&against, &stub_script(&fixture.stub, "A"));
    // The check pass at 1 thread, the timing at 2.
    fixture.args.check_threads = vec![1];
    fixture.args.time = Some(TimeArgs {
        against,
        threads: 2,
        rounds,
        slots: 1,
    });
    fixture
}

/// Two affected frames, one a job each.
fn two_code_frames(id: &str, index: usize) -> Reason {
    match (id, index) {
        ("m001", 1) | ("m002", 0) => Reason::Code(vec![FnId(0)]),
        _ => Reason::Unaffected,
    }
}

#[test]
fn a_and_c_alternate_by_job_and_round() {
    let fixture = timed("time-order", 2);
    let report = fixture.run(two_code_frames);
    assert_eq!(
        report.verdict,
        Verdict::PixelsIdentical,
        "{:?}",
        report.verdict
    );
    let timed: Vec<String> = frame_calls(&fixture.calls())
        .into_iter()
        .filter(|c| c.ends_with(" 2"))
        .collect();
    // Rounds 0 and 1, jobs longest first: m001/1, m002/0; the base binary
    // first when job + round is even.
    assert_eq!(
        timed,
        [
            "A frames m001 1 2",
            "C frames m001 1 2",
            "C frames m002 0 2",
            "A frames m002 0 2",
            "C frames m001 1 2",
            "A frames m001 1 2",
            "A frames m002 0 2",
            "C frames m002 0 2",
        ]
    );
    let Some(Against::Interleaved(interleaved)) = &report.time.against else {
        panic!("{:?}", report.time.against);
    };
    // The ratio sums frames' ms: the candidate's are the record's draw
    // halved, plus 1 ms of coverage.
    assert_eq!(
        (interleaved.rounds, interleaved.jobs, interleaved.frames),
        (2, 2, 2)
    );
    assert_eq!(interleaved.by_round[0].candidate_ms, 11.0 + 6.0);
    assert_eq!(report.checked_threads, [1, 2]);
}

#[test]
fn a_c_draw_that_differs_while_timed_exits_10() {
    let fixture = timed("time-differs", 1);
    // The candidate draws the record's bits at 1 thread, other bits at 2.
    fixture.draws_otherwise("C-2", "m002", 0);
    let report = fixture.run(two_code_frames);
    assert_eq!(
        report.verdict,
        Verdict::PixelsDiffer {
            sample: "m002".to_owned(),
            index: Some(0),
            threads: Some(2),
        }
    );
}

#[test]
fn an_a_whose_hashes_differ_from_the_record_is_refused() {
    let fixture = timed("time-a-differs", 1);
    fixture.draws_otherwise("A", "m001", 1);
    let report = fixture.run(two_code_frames);
    assert!(
        matches!(&report.verdict, Verdict::Refused { reason } if reason.contains("base binary drew")),
        "{:?}",
        report.verdict
    );
}

#[test]
fn the_same_binary_is_reported_and_not_timed() {
    let mut fixture = timed("time-same", 1);
    let same = fixture.stub.join("bin/nakkash-same");
    fs::copy(&fixture.args.candidate_bin, &same).unwrap();
    fixture.args.time.as_mut().unwrap().against = same;
    let report = fixture.run(two_code_frames);
    assert_eq!(report.time.against, Some(Against::SameBinary));
    assert!(!fixture.calls().iter().any(|c| c.starts_with('A')));
}

#[test]
fn an_a_that_is_not_the_records_build_is_refused() {
    let fixture = timed("time-other-a", 1);
    let other = FidelityRun {
        build: Build {
            commit: Some("0ther".to_owned()),
            ..fixture.build.clone()
        },
        ..FidelityRun::read(&fixture.stub.join("probe.json")).unwrap()
    };
    // The base binary reads its probe from a copy of the stub's folder.
    let stub_a = fixture.dir.join("stub-a");
    fs::create_dir_all(&stub_a).unwrap();
    other.write(&stub_a.join("probe.json")).unwrap();
    let against = fixture.args.time.as_ref().unwrap().against.clone();
    let body = stub_script(&fixture.stub, "A").replace(
        &format!("{}/probe.json", fixture.stub.display()),
        &format!("{}/probe.json", stub_a.display()),
    );
    script(&against, &body);
    let report = fixture.run(two_code_frames);
    assert!(
        matches!(&report.verdict, Verdict::Refused { reason } if reason.contains("base record's clean commit")),
        "{:?}",
        report.verdict
    );
}

#[test]
fn timing_runs_only_after_every_check_pass() {
    let fixture = timed("time-after", 1);
    fixture.draws_otherwise("C", "m002", 0);
    let report = fixture.run(two_code_frames);
    assert_eq!(report.verdict.exit_code(), 10);
    assert_eq!(report.time.against, None);
    assert!(!fixture.calls().iter().any(|c| c.starts_with('A')));
}

#[test]
fn the_exit_codes_and_report_are_the_boundary() {
    let fixture = Fixture::new("boundary", Mode::Ledger);
    let report = fixture.run(one_code_frame);
    let json = serde_json::to_value(&report).unwrap();
    let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
    insta::assert_snapshot!(format!(
        "{keys:?}\n{}",
        serde_json::to_string(&report.verdict).unwrap()
    ));
}
