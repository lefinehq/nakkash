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
use nakkash_eval::cover::store::{Coverage, CoverageSchema, CoverageSource, FrameCoverage, Phases};
use nakkash_eval::plan::history::Catches;
use nakkash_eval::plan::{self, FrameRef, Order};
use nakkash_eval::profile::table::{Executed, FnId, FunctionTable};
use nakkash_eval::rules::Rules;
use nakkash_eval::run::report::{Against, Cause, EvalReport, Failure, LimitPolicy, Mode, Verdict};
use nakkash_eval::run::selection::{ByCoverage, Inputs, Picked, Reason, Selector};
use nakkash_eval::run::time::{self, TimeArgs};
use nakkash_eval::run::{RunArgs, evaluate, exit_code};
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
threads=; mem=; only=; report=; prepare=; reuse=; ledger=; sample=; list=; out=; hashes=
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
    --hashes) hashes=$2; shift 2;;
    *) echo "unknown argument $1" >&2; exit 9;;
  esac
done
if [ -n "$only" ]; then mkdir -p "$(dirname "$report")"; cp "{at}/probe.json" "$report"; exit 0; fi
if [ -n "$prepare" ]; then
  echo "{who} prepare $threads" >> "{at}/calls.log"
  [ -e "{at}/edit-on-prepare" ] && echo "// edited" >> "$(cat "{at}/edit-on-prepare")"
  mkdir -p "$prepare"; cp -R "{at}/prepare/." "$prepare/"; exit 1
fi
if [ -n "$sample" ]; then
  id=$(basename "$sample")
  echo "{who} frames $id $list $threads" >> "{at}/calls.log"
  [ -e "{at}/sleep" ] && sleep "$(cat "{at}/sleep")"
  [ -e "{at}/fail-$id" ] && exit 3
  if [ -n "$hashes" ]; then
    [ -d "$(dirname "$hashes")" ] || exit 8
    echo "{who} hashes" >> "{at}/kinds.log"
  else
    mkdir -p "$out"; echo "{who} record" >> "{at}/kinds.log"
  fi
  frames=; for i in $(echo "$list" | tr , ' '); do
    f="{at}/draws/$id/$i.json"
    [ -e "{at}/{who}-draws/$id/$i.json" ] && f="{at}/{who}-draws/$id/$i.json"
    [ -e "{at}/{who}-$threads-draws/$id/$i.json" ] && f="{at}/{who}-$threads-draws/$id/$i.json"
    if [ -z "$frames" ]; then frames=$(cat "$f"); else frames="$frames,$(cat "$f")"; fi
  done
  body=$(printf '%s%s%s' "$(cat "{at}/draws/$id/head")" "$frames" "$(cat "{at}/draws/$id/tail")")
  if [ -n "$hashes" ]; then
    printf '%s' "$body" | sed 's/nakkash.FrameDraws.1/nakkash.FrameHashes.1/' > "$hashes"
  else
    printf '%s' "$body" > "$out/draws.json"
  fi
  exit 0
fi
if [ -n "$reuse" ]; then echo "{who} assemble $threads" >> "{at}/calls.log"; cp "$reuse" "{at}/seen-reuse.json"; cp "{at}/assembly.json" "$report"
else echo "{who} plain $threads" >> "{at}/calls.log"; cp "{at}/plain.json" "$report"; fi
[ -n "$ledger" ] && echo '{{"samples":{{}}}}' > "$ledger"
exit 1
"#
    )
}

/// What a fixture's trees hold and what its coverage says the frames ran.
struct Setup {
    /// The trees' files: each path and its text.
    files: Vec<(&'static str, &'static str)>,
    /// The functions the coverage counts (a [`FunctionTable`]).
    table: serde_json::Value,
    /// What frame `index` of sample `id` ran before drawing and while.
    ran: fn(&str, usize) -> Phases,
}

/// A frame that ran `functions` while drawing, nothing before.
fn drawing(functions: Vec<(FnId, u8)>) -> Phases {
    Phases {
        prepare: Executed::default(),
        draw: Executed(functions),
    }
}

impl Default for Setup {
    /// One file no binary is built from; two functions every frame runs,
    /// `draw` (bucket 3) and `blur` (bucket 1).
    fn default() -> Setup {
        Setup {
            files: vec![("a.txt", "one")],
            table: serde_json::json!({
                "functions": [
                    {"name": "_RNvCs0_3toy4draw", "file": "crates/toy/src/lib.rs", "first_line": 1, "last_line": 9},
                    {"name": "_RNvCs0_3toy4blur", "file": "crates/toy/src/blur.rs", "first_line": 1, "last_line": 9},
                ],
                "counted": {"count": 2, "hash": "00000000000000000000000000000003"},
            }),
            ran: |_, _| drawing(vec![(FnId(0), 3), (FnId(1), 1)]),
        }
    }
}

impl Fixture {
    /// A base record of `m001` (3 frames) and `m002` (2), `m003` failed,
    /// made by a clean tree's build, and a candidate built from a clean
    /// clone of it that draws the record's bits.
    fn new(name: &str, mode: Mode) -> Fixture {
        Fixture::of(name, mode, &Setup::default())
    }

    /// [`Fixture::new`] with the trees and coverage of `setup`.
    fn of(name: &str, mode: Mode, setup: &Setup) -> Fixture {
        let dir = scratch(name);
        let base_tree = dir.join("base-tree");
        fs::create_dir_all(&base_tree).unwrap();
        for (file, text) in &setup.files {
            let path = base_tree.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        if base_tree.join("Cargo.toml").exists() {
            let locked = Command::new("cargo")
                .args(["generate-lockfile", "--offline"])
                .current_dir(&base_tree)
                .output()
                .unwrap();
            assert!(locked.status.success(), "{locked:?}");
        }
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
        let table: FunctionTable = serde_json::from_value(setup.table.clone()).unwrap();
        let mut coverage = Coverage {
            schema: CoverageSchema::V1,
            base: build.clone(),
            platform: platform(),
            conditions: rules.condition.clone(),
            production_threads: 4,
            phases: false,
            table,
            source: CoverageSource::Counters,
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
            let covered: Vec<FrameCoverage> = (0..count)
                .map(|index| {
                    let ran = (setup.ran)(id, index);
                    FrameCoverage {
                        index,
                        conditions: vec![ran; rules.condition.len()],
                    }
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
            plain_above: 1.0,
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
            threads_cap: None,
            all_threads: 4,
            check_threads: Vec::new(),
            limits: LimitPolicy {
                time_factor: 5.0,
                time_floor_s: 30.0,
                memory_factor: 2.0,
            },
            process_limit_s: None,
            catches: None,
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

    /// Evaluates with the selection itself, under the whole-process policy.
    fn select(&self) -> EvalReport {
        let evaluator = Build {
            commit: Some("e0".to_owned()),
            tree: None,
            profile: "release".to_owned(),
        };
        evaluate(&self.args, &ByCoverage::default(), &evaluator, 42).unwrap()
    }

    /// Commits `text` as `file` in the candidate tree, and makes the stub
    /// the build of that commit.
    fn change_candidate(&self, file: &str, text: &str) {
        let tree = &self.args.candidate_tree;
        fs::write(tree.join(file), text).unwrap();
        git(tree, &["commit", "-q", "-am", "change"]);
        let commit = git(tree, &["rev-parse", "HEAD"]);
        rebuild(&self.stub, self.build.commit.as_deref().unwrap(), &commit);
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
        self.evaluate(Picked {
            plain,
            samples,
            ..Picked::default()
        })
        .unwrap()
    }

    /// Evaluates the candidate with the selection `picked`.
    fn evaluate(&self, picked: Picked) -> Result<EvalReport> {
        let selector = Fixed(picked);
        let evaluator = Build {
            commit: Some("e0".to_owned()),
            tree: None,
            profile: "release".to_owned(),
        };
        evaluate(&self.args, &selector, &evaluator, 42)
    }

    /// How the stub's frame jobs drew, in order: `C record` or `C hashes`.
    fn kinds(&self) -> Vec<String> {
        let log = fs::read_to_string(self.stub.join("kinds.log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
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
        change_run(&self.stub.join("assembly.json"), change);
    }

    /// Changes the plain run's report as `change` says.
    fn change_plain(&self, change: impl FnOnce(&mut FidelityRun)) {
        change_run(&self.stub.join("plain.json"), change);
    }

    /// Changes the base record's run as `change` says.
    fn change_base(&self, change: impl FnOnce(&mut FidelityRun)) {
        change_run(&self.args.base.join("run.json"), change);
    }

    /// Makes the candidate plan and draw frame `index` of `id` with other
    /// lists and the record's pixels.
    fn draws_lists_otherwise(&self, id: &str, index: usize) {
        let path = self.stub.join("prepare").join(id).join("plan.json");
        let mut plan: FramePlan = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        plan.frames[index].identities.ours = Hex128(0xbeef);
        fs::write(&path, serde_json::to_vec(&plan).unwrap()).unwrap();
        let mut frame = drawn(&self.records[id].frames[index]);
        frame.identities.ours = Hex128(0xbeef);
        let folder = self.stub.join("C-draws").join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(format!("{index}.json")),
            serde_json::to_string(&frame).unwrap(),
        )
        .unwrap();
    }
}

/// Names `commit` for `old` in every file the stub writes as the
/// candidate's (its probe, plans, draws and runs), not in its script.
fn rebuild(dir: &Path, old: &str, commit: &str) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if !path.ends_with("bin") {
                rebuild(&path, old, commit);
            }
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace(old, commit)).unwrap();
    }
}

/// Changes the fidelity run at `path` as `change` says.
fn change_run(path: &Path, change: impl FnOnce(&mut FidelityRun)) {
    let mut run = FidelityRun::read(path).unwrap();
    change(&mut run);
    run.write(path).unwrap();
}

/// The place and expected form of a refusal, which must be of the
/// invalid kind.
fn refusal(verdict: &Verdict) -> (String, String) {
    match verdict {
        Verdict::Refused {
            problem: Kind::Invalid,
            path: Some(path),
            expected: Some(expected),
            ..
        } => (path.clone(), expected.clone()),
        other => panic!("not an invalid refusal with a place and expected form: {other:?}"),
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
    // A ledger run's jobs record their frames: the assembly reuses them.
    assert_eq!(fixture.kinds(), ["C record"; 4]);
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
        functions, cause, ..
    } = &report.verdict
    else {
        panic!("{:?}", report.verdict);
    };
    assert_eq!(*cause, Cause::AuditBits);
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
        matches!(&report.verdict, Verdict::Escape { sample, index: 1, cause: Cause::Lists, .. } if sample == "m002"),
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
    let (path, expected) = refusal(&report.verdict);
    assert!(path.ends_with("fidelity-run.json"), "{path}");
    assert_eq!(expected, "an assembly that draws nothing");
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
    let (path, expected) = refusal(&report.verdict);
    assert!(path.ends_with("fidelity-run.json"), "{path}");
    assert_eq!(expected, "as many frames per sample as a full run measures");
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
    let (path, expected) = refusal(&report.verdict);
    assert!(path.ends_with("fidelity-run.json"), "{path}");
    assert_eq!(
        expected,
        "the samples the candidate could not prepare failing, and only those"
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

/// `m001`'s frames run code; `m002`'s are unaffected: three frames to
/// draw and two to audit, five of five.
fn m001_runs_code(id: &str, _: usize) -> Reason {
    match id {
        "m001" => Reason::Code(vec![FnId(0)]),
        _ => Reason::Unaffected,
    }
}

#[rstest::rstest]
#[case::a_ledger(Mode::Ledger, Verdict::LedgerWritten)]
#[case::first_difference(Mode::FirstDifference, Verdict::PixelsIdentical)]
fn a_selection_past_the_share_is_drawn_whole_by_one_process(
    #[case] mode: Mode,
    #[case] verdict: Verdict,
) {
    let mut fixture = Fixture::new(&format!("whole-{mode:?}"), mode);
    fixture.args.plain_above = 0.5;
    let report = fixture.run(m001_runs_code);
    assert_eq!(report.verdict, verdict);
    assert_eq!(fixture.calls(), ["C prepare 4", "C plain 4"]);
    assert!(report.frames.drawn_whole);
    assert_eq!(report.frames.drawn, 5);
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("code".to_owned(), 3), ("unaffected".to_owned(), 2)])
    );
}

/// A ledger run reports the same counts however it draws: `m001`'s frame
/// 1, which the selection calls affected, draws other pixels than the base
/// record and is counted as differing, whether jobs draw it, one plain run
/// draws the selection whole, or the change is plain; the audit frames a
/// whole run draws are counted as audited, held at its thread count.
#[rstest::rstest]
#[case::by_jobs("jobs", 1.0, (1, 2, vec![2]))]
#[case::drawn_whole("whole", 0.5, (1, 2, vec![4]))]
#[case::plain("plain", 1.0, (1, 0, vec![]))]
fn a_ledger_run_counts_what_it_drew_however_it_draws(
    #[case] route: &str,
    #[case] plain_above: f64,
    #[case] counts: (usize, usize, Vec<usize>),
) {
    let mut fixture = Fixture::new(&format!("counts-{route}"), Mode::Ledger);
    fixture.args.plain_above = plain_above;
    fixture.draws_otherwise("C", "m001", 1);
    let differ = |run: &mut FidelityRun| {
        let Some(SampleRun::Measured { frames, .. }) = run.samples.get_mut("m001") else {
            panic!("m001 is measured");
        };
        frames[1].frame.ours_pixels = Hex128(0xdead);
    };
    fixture.change_plain(differ);
    fixture.change_assembly(differ);
    let report = match route {
        "plain" => fixture.run(|_, _| Reason::Plain),
        _ => fixture.run(m001_runs_code),
    };
    assert_eq!(
        report.verdict,
        Verdict::LedgerWritten,
        "{:?}",
        report.verdict
    );
    assert_eq!(report.frames.drawn_whole, route == "whole");
    assert_eq!(
        (
            report.frames.differing,
            report.frames.audited,
            report.checked_threads
        ),
        counts
    );
}

#[test]
fn a_selection_within_the_share_or_asking_for_jobs_draws_jobs() {
    // At the share, not past it: jobs.
    let mut fixture = Fixture::new("whole-at-share", Mode::Ledger);
    fixture.args.plain_above = 1.0;
    let report = fixture.run(m001_runs_code);
    assert_eq!(report.verdict, Verdict::LedgerWritten);
    assert!(!report.frames.drawn_whole);
    assert!(!fixture.calls().iter().any(|c| c.contains("plain")));
    // Thread checks ask for jobs at their counts, whatever the share.
    let mut fixture = Fixture::new("whole-checks", Mode::FirstDifference);
    fixture.args.plain_above = 0.5;
    fixture.args.check_threads = vec![1];
    let report = fixture.run(m001_runs_code);
    assert_eq!(report.verdict, Verdict::PixelsIdentical);
    assert!(!report.frames.drawn_whole);
    assert!(!fixture.calls().iter().any(|c| c.contains("plain")));
}

#[test]
fn an_unaffected_frame_that_differs_in_a_whole_run_is_an_escape() {
    let mut fixture = Fixture::new("whole-escape", Mode::Ledger);
    fixture.args.plain_above = 0.5;
    fixture.change_plain(|run| {
        let Some(SampleRun::Measured { frames, .. }) = run.samples.get_mut("m002") else {
            panic!("m002 is measured");
        };
        frames[1].frame.ours_pixels = Hex128(0xdead);
    });
    let report = fixture.run(m001_runs_code);
    let Verdict::Escape {
        sample,
        index,
        cause,
        ..
    } = &report.verdict
    else {
        panic!("{:?}", report.verdict);
    };
    assert_eq!(
        (sample.as_str(), *index, *cause),
        ("m002", 1, Cause::AuditBits)
    );
    assert_eq!(report.verdict.exit_code(), 20);
    assert!(report.ledger.is_none());
    assert!(!fixture.args.out.join("ledger.json").exists());
}

#[test]
fn first_difference_stops_at_the_first_differing_frame() {
    let mut fixture = Fixture::new("first-difference", Mode::FirstDifference);
    fixture.args.policy.slots = 1;
    fixture.args.policy.threads = 1;
    fixture.draws_otherwise("C", "m001", 1);
    let catches = fixture.stub.join("catches.json");
    fixture.args.catches = Some(catches.clone());
    let history = fs::read(fixture.args.base.join("history.json")).ok();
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
    // A first-difference job writes its hashes alone.
    assert_eq!(fixture.kinds(), ["C hashes"]);
    assert_eq!(report.ledger, None);
    assert!(!fixture.calls().iter().any(|c| c.contains("assemble")));
    // The frame that caught it is in the report, the run's folder and
    // the catches file, and is drawn earlier next time; the base record
    // is not written.
    let frame = FrameRef {
        sample: "m001".to_owned(),
        index: 1,
    };
    assert_eq!(report.caught, Some(frame.clone()));
    let run = Catches::read(&fixture.args.out.join("catches.json")).unwrap();
    assert_eq!(run.count(&frame), 1);
    assert_eq!(Catches::read(&catches).unwrap().count(&frame), 1);
    assert_eq!(
        fs::read(fixture.args.base.join("history.json")).ok(),
        history
    );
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
    let (path, expected) = refusal(&report.verdict);
    assert_eq!(Path::new(&path), fixture.args.candidate_tree);
    assert!(expected.starts_with("a binary built from this tree"));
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
    // Rounds 0 and 1, jobs longest first: m001/1, m002/0; each pair is
    // A C C A when job + round is even, C A A C when odd.
    let pair = |job: &str, a_first: bool| {
        let (a, c) = (format!("A frames {job} 2"), format!("C frames {job} 2"));
        match a_first {
            true => [a.clone(), c.clone(), c, a],
            false => [c.clone(), a.clone(), a, c],
        }
    };
    let expected: Vec<String> = [
        pair("m001 1", true),
        pair("m002 0", false),
        pair("m001 1", false),
        pair("m002 0", true),
    ]
    .concat();
    assert_eq!(timed, expected);
    // Every pass and timed draw writes hashes alone.
    assert!(fixture.kinds().iter().all(|k| k.ends_with(" hashes")));
    let Some(Against::Interleaved(interleaved)) = &report.time.against else {
        panic!("{:?}", report.time.against);
    };
    // The ratio sums frames' ms: the candidate's are the record's draw
    // halved, plus 1 ms of coverage.
    assert_eq!(
        (interleaved.rounds, interleaved.jobs, interleaved.frames),
        (2, 2, 2)
    );
    // Both draws of each side in a pair count.
    assert_eq!(interleaved.by_round[0].candidate_ms, 2.0 * (11.0 + 6.0));
    let jobs: Vec<(&str, &str, f64)> = (interleaved.by_job.iter())
        .map(|j| (j.job.as_str(), j.sample.as_str(), j.candidate_ms))
        .collect();
    assert_eq!(
        jobs,
        [
            ("m001/00001", "m001", 2.0 * 2.0 * 11.0),
            ("m002/00000", "m002", 2.0 * 2.0 * 6.0),
        ]
    );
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
    let (path, expected) = refusal(&report.verdict);
    assert!(path.contains("m001"), "{path}");
    assert_eq!(expected, time::BASE_DRAWS);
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
            commit: Some("other".to_owned()),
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
    let (path, expected) = refusal(&report.verdict);
    assert_eq!(Path::new(&path), against);
    assert_eq!(expected, time::BASE_BINARY);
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

#[test]
fn an_identity_frame_that_draws_the_records_pixels_passes() {
    let fixture = Fixture::new("identity-pixels", Mode::FirstDifference);
    fixture.draws_lists_otherwise("m001", 1);
    let report = fixture.run(|id, index| match (id, index) {
        ("m001", 1) => Reason::Identity,
        _ => Reason::Unaffected,
    });
    assert_eq!(
        report.verdict,
        Verdict::PixelsIdentical,
        "{:?}",
        report.verdict
    );
}

#[test]
fn a_sample_the_base_failed_and_the_candidate_prepares_is_refused() {
    let fixture = Fixture::new("base-failed", Mode::Ledger);
    fixture.change_base(|run| {
        run.samples.insert(
            "m002".to_owned(),
            SampleRun::Failed {
                kind: Kind::Invalid,
                message: "x".to_owned(),
            },
        );
    });
    let report = fixture.run(one_code_frame);
    assert_eq!(report.verdict.exit_code(), 30);
    let (path, expected) = refusal(&report.verdict);
    assert!(path.ends_with("fidelity/m002"), "{path}");
    assert!(expected.starts_with("a base record that measured every sample"));
    assert_eq!(fixture.calls(), ["C prepare 4"]);
}

#[test]
fn a_manifest_sample_the_base_never_ran_is_refused() {
    let fixture = Fixture::new("base-absent", Mode::Ledger);
    fixture.change_base(|run| {
        run.samples.remove("m002");
    });
    let report = fixture.run(one_code_frame);
    assert_eq!(report.verdict.exit_code(), 30);
    let (path, expected) = refusal(&report.verdict);
    assert!(path.ends_with("R/run.json"), "{path}");
    assert_eq!(expected, "a base record made of this manifest");
    assert!(fixture.calls().is_empty());
}

#[test]
fn a_plain_run_that_fails_a_prepared_sample_exits_40() {
    let fixture = Fixture::new("plain-fails", Mode::Ledger);
    fixture.change_plain(|run| {
        run.samples.insert(
            "m002".to_owned(),
            SampleRun::Failed {
                kind: Kind::Invalid,
                message: "x".to_owned(),
            },
        );
    });
    let report = fixture.run(|_, _| Reason::Plain);
    assert_eq!(
        report.verdict,
        Verdict::CandidateFailed {
            sample: Some("m002".to_owned()),
            index: None,
            reason: Failure::Output {
                message: "x".to_owned()
            },
        }
    );
    assert_eq!(report.verdict.exit_code(), 40);
    assert_eq!(report.ledger, None);
}

#[test]
fn a_plain_run_with_timing_or_thread_checks_is_refused() {
    let mut fixture = Fixture::new("plain-checks", Mode::FirstDifference);
    fixture.args.check_threads = vec![1];
    let report = fixture.run(|_, _| Reason::Plain);
    let Verdict::Refused {
        problem, expected, ..
    } = &report.verdict
    else {
        panic!("{:?}", report.verdict);
    };
    assert_eq!(*problem, Kind::Invalid);
    assert!(
        expected
            .as_deref()
            .unwrap()
            .starts_with("a change the selection can run selectively")
    );
    assert_eq!(report.verdict.exit_code(), 30);
    assert!(!fixture.calls().iter().any(|c| c.contains("plain")));
}

#[test]
fn a_selection_of_the_wrong_shape_is_the_evaluators_failure() {
    let fixture = Fixture::new("wrong-shape", Mode::Ledger);
    // One reason for `m001`'s three frames.
    let samples = BTreeMap::from([
        ("m001".to_owned(), vec![Reason::Unaffected]),
        ("m002".to_owned(), vec![Reason::Unaffected]),
    ]);
    let evaluated = fixture.evaluate(Picked {
        plain: false,
        samples,
        ..Picked::default()
    });
    assert!(evaluated.is_err());
    assert_eq!(exit_code(&evaluated), 1);
    assert!(!fixture.args.out.join("report.json").exists());
}

/// The engine of [`workspace`]: an even frame's function and an odd one's.
const ENGINE: &str = "//! The engine.

pub mod diff;

/// An even frame.
pub fn even(frame: u64) -> u64 {
    frame * 2 + 1
}

/// An odd frame.
pub fn odd(frame: u64) -> u64 {
    frame * 3 + 1
}
";

/// The measure of [`workspace`], a `[[metric]]` item.
const MEASURE: &str = "//! The measure.

/// The content error.
pub fn content(a: u64, b: u64) -> u64 {
    a.abs_diff(b)
}
";

/// A workspace the selection reads as `nakkash`'s, and coverage in which
/// even frames run `even`, odd ones `odd`, and every frame `content`;
/// `m002`'s odd frame runs `odd` before drawing, not while.
fn workspace() -> Setup {
    Setup {
        files: vec![
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/nakkash-engine\", \"crates/nakkash-cli\"]\nresolver = \"3\"\n",
            ),
            (
                "crates/nakkash-engine/Cargo.toml",
                "[package]\nname = \"nakkash-engine\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n",
            ),
            ("crates/nakkash-engine/src/lib.rs", ENGINE),
            ("crates/nakkash-engine/src/diff.rs", MEASURE),
            (
                "crates/nakkash-cli/Cargo.toml",
                "[package]\nname = \"nakkash-cli\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[[bin]]\nname = \"nakkash\"\npath = \"src/main.rs\"\n\n[dependencies]\nnakkash-engine = { path = \"../nakkash-engine\" }\n",
            ),
            (
                "crates/nakkash-cli/src/main.rs",
                "//! Draws a frame.\n\nfn main() {\n    let frame = std::env::args().count() as u64;\n    let drawn = match frame % 2 {\n        0 => nakkash_engine::even(frame),\n        _ => nakkash_engine::odd(frame),\n    };\n    println!(\"{}\", nakkash_engine::diff::content(drawn, frame));\n}\n",
            ),
        ],
        table: serde_json::json!({
            "functions": [
                {"name": "_RNvCs0_14nakkash_engine4even", "file": "crates/nakkash-engine/src/lib.rs", "first_line": 6, "last_line": 8},
                {"name": "_RNvCs0_14nakkash_engine3odd", "file": "crates/nakkash-engine/src/lib.rs", "first_line": 11, "last_line": 13},
                {"name": "_RNvNtCs0_14nakkash_engine4diff7content", "file": "crates/nakkash-engine/src/diff.rs", "first_line": 4, "last_line": 6},
            ],
            "counted": {"count": 3, "hash": "00000000000000000000000000000003"},
        }),
        ran: |id, index| match (id, index % 2) {
            (_, 0) => drawing(vec![(FnId(0), 3), (FnId(2), 1)]),
            ("m002", _) => Phases {
                prepare: Executed(vec![(FnId(1), 3)]),
                draw: Executed(vec![(FnId(2), 1)]),
            },
            _ => drawing(vec![(FnId(1), 3), (FnId(2), 1)]),
        },
    }
}

/// The frames the reuse list takes from jobs' draws, by sample.
fn from_draws(fixture: &Fixture) -> Vec<(String, Vec<usize>)> {
    let reuse: Reuse =
        serde_json::from_slice(&fs::read(fixture.stub.join("seen-reuse.json")).unwrap()).unwrap();
    (reuse.samples.iter())
        .flat_map(|(id, s)| {
            (s.sources.iter())
                .filter(|src| src.kind == SourceKind::Draws)
                .map(move |src| (id.clone(), src.frames.keys().copied().collect()))
        })
        .collect()
}

#[test]
fn the_selection_of_an_unchanged_candidate_assembles_without_drawing() {
    let fixture = Fixture::of("select-same", Mode::Ledger, &workspace());
    let report = fixture.select();
    // Nothing affected: the ledger is still assembled.
    assert_eq!(
        report.verdict,
        Verdict::AffectsNoFrame,
        "{:?}",
        report.verdict
    );
    assert!(report.ledger.is_some());
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("unaffected".to_owned(), 5)])
    );
    // Only the audit draws, and the record vouches for every frame.
    assert_eq!((report.frames.drawn, report.frames.audited), (3, 3));
    assert!(from_draws(&fixture).is_empty());
    assert_eq!(fixture.calls().last().unwrap(), "C assemble 4");
}

#[test]
fn the_selection_of_a_metric_only_change_draws_nothing() {
    let fixture = Fixture::of("select-metric", Mode::Ledger, &workspace());
    fixture.change_candidate(
        "crates/nakkash-engine/src/diff.rs",
        &MEASURE.replace("a.abs_diff(b)", "a.abs_diff(b) * 2"),
    );
    let report = fixture.select();
    // Nothing affected: the ledger is still assembled.
    assert_eq!(
        report.verdict,
        Verdict::AffectsNoFrame,
        "{:?}",
        report.verdict
    );
    assert!(report.ledger.is_some());
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("unaffected".to_owned(), 5)])
    );
    assert_eq!((report.frames.drawn, report.frames.audited), (3, 3));
    assert!(from_draws(&fixture).is_empty());
    assert!(!fixture.calls().iter().any(|c| c.contains("plain")));
}

#[test]
fn the_selection_of_a_function_change_draws_the_frames_that_ran_it() {
    let fixture = Fixture::of("select-odd", Mode::Ledger, &workspace());
    fixture.change_candidate(
        "crates/nakkash-engine/src/lib.rs",
        &ENGINE.replace("frame * 3 + 1", "frame * 3 + 2"),
    );
    let report = fixture.select();
    assert_eq!(
        report.verdict,
        Verdict::LedgerWritten,
        "{:?}",
        report.verdict
    );
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("code".to_owned(), 2), ("unaffected".to_owned(), 3)])
    );
    // Had only the draws counted, m002's odd frame would be unaffected:
    // reported, never drawn by.
    assert_eq!(
        report.frames.draw_phase_by_reason,
        BTreeMap::from([("code".to_owned(), 1), ("unaffected".to_owned(), 4)])
    );
    // The odd frames, and the audit's three of the three others.
    assert_eq!(
        from_draws(&fixture),
        [("m001".to_owned(), vec![1]), ("m002".to_owned(), vec![1])]
    );
    assert_eq!((report.frames.drawn, report.frames.audited), (5, 3));
}

/// A tree edited while the candidate prepares is refused: the selection
/// would read other source than the binaries were built from.
#[rstest::rstest]
#[case::base(true)]
#[case::candidate(false)]
fn a_tree_edited_while_the_run_reads_it_is_refused(#[case] base: bool) {
    let name = format!("select-edited-{}", if base { "base" } else { "candidate" });
    let fixture = Fixture::of(&name, Mode::Ledger, &workspace());
    let tree = match base {
        true => &fixture.args.base_tree,
        false => &fixture.args.candidate_tree,
    };
    let file = tree.join("crates/nakkash-cli/src/main.rs");
    fs::write(fixture.stub.join("edit-on-prepare"), file.to_str().unwrap()).unwrap();
    let report = fixture.select();
    assert_eq!(report.verdict.exit_code(), 30, "{:?}", report.verdict);
    let (path, expected) = refusal(&report.verdict);
    assert_eq!(Path::new(&path), tree.canonicalize().unwrap());
    assert_eq!(expected, nakkash_eval::trees::UNCHANGED);
    assert!(frame_calls(&fixture.calls()).is_empty());
}

#[test]
fn a_sample_the_candidate_could_not_prepare_is_a_change_in_a_ledger_run() {
    let fixture = Fixture::new("lost-sample", Mode::Ledger);
    let prepared = fixture.stub.join("prepare/m002");
    fs::remove_file(prepared.join("plan.json")).unwrap();
    let failed = SampleRun::Failed {
        kind: Kind::Invalid,
        message: "x".to_owned(),
    };
    fs::write(
        prepared.join("failed.json"),
        serde_json::to_vec(&failed).unwrap(),
    )
    .unwrap();
    fixture.change_assembly(|run| {
        run.samples.insert("m002".to_owned(), failed.clone());
    });
    let report = fixture
        .evaluate(Picked {
            plain: false,
            samples: BTreeMap::from([("m001".to_owned(), vec![Reason::Unaffected; 3])]),
            ..Picked::default()
        })
        .unwrap();
    assert_eq!(
        report.verdict,
        Verdict::LedgerWritten,
        "{:?}",
        report.verdict
    );
    // m002's two recorded frames changed with it.
    assert_eq!(
        report.frames.by_reason,
        BTreeMap::from([("sample".to_owned(), 2), ("unaffected".to_owned(), 3)])
    );
    assert!(report.ledger.is_some());
}
