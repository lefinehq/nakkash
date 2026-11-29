//! Unit tests for `src/mutate/harness.rs`, with a stub lab: a mutation
//! that does not build is skipped and counted; an unaffected frame drawn
//! otherwise is an escape, named by its mutation, frame and rule, and
//! exits 20; a stopped run resumes per mutation; builders build in clones
//! and targets of their own; and a folder of another run is refused.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use nakkash_engine::record::{
    Build, Cost, DrawnFrame, FidelityRun, FrameHashes, FramePlan, FrameRun, HashesSchema, Hex128,
    PlanSchema, PlannedFrame, RunSchema, SampleRecord, SampleRun, Schema as RecordSchema, Source,
};
use pretty_assertions::assert_eq;

use super::*;
use crate::change::tests::{BASE, rules};
use crate::cover::FIDELITY;
use crate::cover::store::Phases;
use crate::cover::tests::{platform, recorded};
use crate::mutate::results::{Drawn, Rule};
use crate::mutate::{Edit, Mutation};
use crate::profile::table::Executed;
use crate::rules::Operator;
use crate::select::tests::table_of;
use crate::source::tests::{library, repo};
use crate::support::{git, scratch};

/// The functions each base frame ran, by sample: `m001` has four frames,
/// `m002` three; a frame's cost grows with its index.
const RAN: &[(&str, &[&[&str]])] = &[
    (
        "m001",
        &[&["area"], &["grown"], &["measured", "area"], &["doubled"]],
    ),
    ("m002", &[&["notes"], &["area", "grown"], &["doubled"]]),
];

/// A base: a clean checkout of the fixture crate, a record of `RAN`'s
/// samples made by it, and their coverage.
struct Fixture {
    /// The scratch folder.
    dir: PathBuf,
    /// The base.
    base: Base,
}

/// The id in `table` of the fixture's function `name`.
fn id_of(table: &FunctionTable, name: &str) -> FnId {
    let at = (table.functions().iter())
        .position(|f| f.name.split(" in `").next().unwrap().rsplit("::").next() == Some(name))
        .unwrap_or_else(|| panic!("no function {name}"));
    FnId(u32::try_from(at).unwrap())
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let dir = scratch(name);
        let tree = dir.join("base");
        for (path, text) in BASE {
            let path = tree.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        git(&tree, &["init", "-q"]);
        git(&tree, &["add", "."]);
        git(&tree, &["commit", "-q", "-m", "base"]);
        let commit = git(&tree, &["rev-parse", "HEAD"]);
        let build = Build {
            commit: Some(commit),
            tree: None,
            profile: "release".to_owned(),
        };
        let side = Side::read(&tree, vec![library()]).unwrap();
        let table = table_of(&side.index);
        let record = dir.join("R");
        let mut records = BTreeMap::new();
        let mut covered = BTreeMap::new();
        let mut samples = BTreeMap::new();
        for (number, (id, frames)) in RAN.iter().enumerate() {
            let number = u8::try_from(number + 1).unwrap();
            let sample = SampleRecord {
                schema: RecordSchema::V1,
                sample: (*id).to_owned(),
                platform: platform(1),
                build: build.clone(),
                entry: Hex128(7),
                scene: Hex128(8),
                replay: Hex128(9),
                frames: (0..frames.len()).map(|i| recorded(number, i)).collect(),
            };
            let folder = record.join(FIDELITY).join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join("record.json"),
                serde_json::to_vec_pretty(&sample).unwrap(),
            )
            .unwrap();
            let coverage = (frames.iter().enumerate())
                .map(|(index, ran)| {
                    let mut ids: Vec<(FnId, u8)> =
                        ran.iter().map(|name| (id_of(&table, name), 1)).collect();
                    ids.sort_unstable();
                    FrameCoverage {
                        index,
                        conditions: vec![Phases {
                            prepare: Executed::default(),
                            draw: Executed(ids),
                        }],
                    }
                })
                .collect();
            covered.insert((*id).to_owned(), coverage);
            let runs = (sample.frames.iter().cloned())
                .map(|frame| FrameRun {
                    frame,
                    source: Source::Drawn,
                })
                .collect();
            samples.insert(
                (*id).to_owned(),
                SampleRun::Measured {
                    entry: Hex128(7),
                    frames: runs,
                },
            );
            records.insert((*id).to_owned(), sample);
        }
        let run = FidelityRun {
            schema: RunSchema::V1,
            platform: platform(1),
            build,
            threads: 2,
            samples,
        };
        run.write(&record.join(RUN)).unwrap();
        let base = Base {
            record,
            tree: Tree::base(&tree, &run.build).unwrap(),
            run,
            side,
            records,
            table,
            covered,
        };
        Fixture { dir, base }
    }

    /// The settings of a run with `builders`.
    fn settings(&self, builders: usize) -> Settings {
        Settings {
            out: self.dir.join("MUT"),
            work: self.dir.join("WT"),
            builders,
            seed: 5,
            count: 3,
            name_frames: 64,
            draw_threads: 2,
            rules: rules(),
        }
    }

    /// The plan of `mutations`, with the base's cover set.
    fn plan(&self, mutations: Vec<Mutation>) -> MutatePlan {
        MutatePlan {
            schema: Schema::Plan,
            base: self.base.run.build.clone(),
            seed: 5,
            count: mutations.len(),
            cover_set: cover_set::pick(&self.base.covered, &self.base.costs()),
            mutations,
        }
    }

    /// Runs `plan` with `builders` and `lab`, stopped when `stop`.
    fn run(
        &self,
        plan: &MutatePlan,
        builders: usize,
        lab: &Stub,
        stop: bool,
    ) -> (Result<MutateReport>, String) {
        let stop = AtomicBool::new(stop);
        let mut progress = Vec::new();
        let watch = Watch {
            stop: &stop,
            every: Duration::from_secs(3600),
            progress: &mut progress,
        };
        let report = run(&self.base, &self.settings(builders), plan, lab, watch);
        (report, String::from_utf8(progress).unwrap())
    }
}

/// The mutation of `operator` replacing the first `from` in the fixture's
/// `file` by `to`.
fn mutation(operator: Operator, file: &str, from: &str, to: &str) -> Mutation {
    let text = BASE.iter().find(|(p, _)| *p == file).unwrap().1;
    let start = text.find(from).unwrap();
    Mutation {
        operator,
        package: "fx".to_owned(),
        line: u32::try_from(text[..start].matches('\n').count() + 1).unwrap(),
        edits: vec![Edit {
            file: repo(file),
            byte_range: start..start + from.len(),
            text: to.to_owned(),
        }],
    }
}

/// `area` multiplies by 2: frames that ran `area` draw otherwise.
fn area() -> Mutation {
    mutation(
        Operator::Arith,
        "src/shapes.rs",
        "self.side * self.side",
        "self.side * 2",
    )
}

/// `grown` subtracts: frames that ran `grown` draw otherwise.
fn grown() -> Mutation {
    mutation(
        Operator::Arith,
        "src/shapes.rs",
        "self.side + TABLE[0]",
        "self.side - TABLE[0]",
    )
}

/// A mutation the stub cannot build.
fn broken() -> Mutation {
    mutation(Operator::Literal, "src/lib.rs", "x * 3", "x * BROKEN")
}

/// Which frames a stub binary built from a tree draws otherwise.
type Changes = fn(&Path, &FrameRef) -> bool;

/// A lab whose "binary" is a file in its target folder: it does not build
/// a tree holding `BROKEN`, prepares every base sample as the base record
/// has it, by a build of the tree, and draws each frame's base hashes but
/// for the frames `changes` names, whose pixels differ.
struct Stub {
    /// The base records.
    records: BTreeMap<String, SampleRecord>,
    /// The frames drawn otherwise.
    changes: Changes,
    /// The tree each target was built from.
    built: Mutex<BTreeMap<PathBuf, PathBuf>>,
    /// Every build, prepare and draw, as `(what, folder)`.
    calls: Mutex<Vec<(String, PathBuf)>>,
}

impl Stub {
    fn new(fixture: &Fixture, changes: Changes) -> Stub {
        Stub {
            records: fixture.base.records.clone(),
            changes,
            built: Mutex::new(BTreeMap::new()),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// The tree `bin` was built from.
    fn tree_of(&self, bin: &Path) -> PathBuf {
        let target = bin.parent().unwrap().parent().unwrap();
        self.built.lock().unwrap()[target].clone()
    }

    /// The build a binary of `tree` names.
    fn build_of(tree: &Path) -> Build {
        let tree = Tree::candidate(tree).unwrap();
        Build {
            commit: Some(tree.commit().to_owned()),
            tree: tree.changes(),
            profile: "release".to_owned(),
        }
    }

    /// The calls of the kind `what`.
    fn calls(&self, what: &str) -> Vec<PathBuf> {
        (self.calls.lock().unwrap().iter())
            .filter(|(kind, _)| kind == what)
            .map(|(_, dir)| dir.clone())
            .collect()
    }
}

/// Whether the source tree `tree` holds `text` in its shapes.
fn holds(tree: &Path, text: &str) -> bool {
    fs::read_to_string(tree.join("src/shapes.rs"))
        .unwrap()
        .contains(text)
}

impl Lab for Stub {
    fn build(&self, tree: &Path, target: &Path, log: &Path) -> Result<Option<PathBuf>> {
        self.calls
            .lock()
            .unwrap()
            .push(("build".to_owned(), tree.to_path_buf()));
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let lib = fs::read_to_string(tree.join("src/lib.rs")).unwrap();
        if lib.contains("BROKEN") {
            fs::write(log, "error: cannot find value `BROKEN`\n").unwrap();
            return Ok(None);
        }
        fs::write(log, "built\n").unwrap();
        let binary = target.join("release/nakkash");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::write(&binary, "").unwrap();
        (self.built.lock().unwrap()).insert(target.to_path_buf(), tree.to_path_buf());
        Ok(Some(binary))
    }

    fn prepare(&self, bin: &Path, plans: &Path, _: &Path) -> Result<Ended> {
        let tree = self.tree_of(bin);
        self.calls
            .lock()
            .unwrap()
            .push(("prepare".to_owned(), tree.clone()));
        for (id, record) in &self.records {
            let plan = FramePlan {
                schema: PlanSchema::V1,
                sample: id.clone(),
                platform: record.platform.clone(),
                build: Stub::build_of(&tree),
                entry: record.entry,
                scene: record.scene,
                replay: record.replay,
                frames: (record.frames.iter())
                    .map(|frame| PlannedFrame {
                        index: frame.index,
                        file: frame.file.clone(),
                        time: frame.time,
                        identities: frame.identities(),
                    })
                    .collect(),
            };
            let dir = plans.join(id);
            fs::create_dir_all(&dir).unwrap();
            plan.write(&dir).unwrap();
        }
        Ok(Ended::Succeeded)
    }

    fn draw(
        &self,
        bin: &Path,
        sample: &Path,
        frames: &[usize],
        file: &Path,
        _: &Path,
        _: Duration,
    ) -> Result<Ended> {
        let tree = self.tree_of(bin);
        let plan = FramePlan::read(sample).unwrap();
        self.calls
            .lock()
            .unwrap()
            .push((format!("draw {} {frames:?}", plan.sample), tree.clone()));
        let record = &self.records[&plan.sample];
        let drawn = (frames.iter())
            .map(|index| {
                let frame = &record.frames[*index];
                let at = FrameRef {
                    sample: plan.sample.clone(),
                    index: *index,
                };
                let otherwise = (self.changes)(&tree, &at);
                DrawnFrame {
                    index: *index,
                    time: frame.time,
                    identities: frame.identities(),
                    ours_pixels: match otherwise {
                        true => Hex128(0xbad),
                        false => frame.ours_pixels,
                    },
                    coverage: frame.coverage,
                    shown_mask: frame.shown_mask,
                    ms: frame.ms,
                }
            })
            .collect();
        let hashes = FrameHashes {
            schema: HashesSchema::V1,
            sample: plan.sample.clone(),
            platform: platform(1),
            build: Stub::build_of(&tree),
            scene: plan.scene,
            replay: plan.replay,
            frames: drawn,
            cost: Cost {
                threads: 2,
                mem_mib: 4096,
                user_s: 0.1,
                sys_s: 0.0,
                max_rss_mib: 100,
                budget_hits: 0,
            },
        };
        hashes.write(file).unwrap();
        Ok(Ended::Succeeded)
    }
}

/// An honest stub: the frames that ran a mutated function draw otherwise.
fn honest(tree: &Path, at: &FrameRef) -> bool {
    let ran = RAN.iter().find(|(id, _)| *id == at.sample).unwrap().1[at.index];
    (holds(tree, "self.side * 2") && ran.contains(&"area"))
        || (holds(tree, "self.side - TABLE") && ran.contains(&"grown"))
}

/// A stub that also draws `m002`'s frame 2, which runs `doubled` alone,
/// otherwise when `area` is mutated: a dependence the rules do not see.
fn lying(tree: &Path, at: &FrameRef) -> bool {
    honest(tree, at) || (holds(tree, "self.side * 2") && at.sample == "m002" && at.index == 2)
}

/// The frame `index` of `sample`.
fn frame(sample: &str, index: usize) -> FrameRef {
    FrameRef {
        sample: sample.to_owned(),
        index,
    }
}

#[test]
fn a_mutation_that_does_not_build_is_skipped_and_counted() {
    let fixture = Fixture::new("mutate-unbuilt");
    let stub = Stub::new(&fixture, honest);
    let plan = fixture.plan(vec![broken(), area()]);
    let (report, progress) = fixture.run(&plan, 1, &stub, false);
    let report = report.unwrap();
    assert_eq!(report.total.mutations, 2);
    assert_eq!(report.total.built, 1);
    assert_eq!(report.total.unbuilt, 1);
    assert_eq!(report.total.killed, 1);
    assert_eq!(report.total.escapes, 0);
    assert!(!report.escaped());
    assert_eq!(report.by_operator[&Operator::Literal].unbuilt, 1);
    assert_eq!(report.by_operator[&Operator::Arith].killed, 1);
    assert_eq!(report.by_crate["fx"].mutations, 2);
    // The broken mutation was built, then neither prepared nor drawn; its
    // build log is kept.
    assert_eq!(stub.calls("build").len(), 2);
    assert_eq!(stub.calls("prepare").len(), 1);
    let out = fixture.dir.join("MUT");
    let log = fs::read_to_string(out.join("logs/0000-build.log")).unwrap();
    assert!(log.contains("BROKEN"));
    let first: MutationResult = read_json(&out.join("mutations/0000.json"), RESULT_FORM).unwrap();
    assert_eq!(first.outcome, Outcome::Unbuilt);
    // The other: every unaffected frame drawn the same, the three cheapest
    // affected drawn otherwise.
    let second: MutationResult = read_json(&out.join("mutations/0001.json"), RESULT_FORM).unwrap();
    let Outcome::Built(judged) = &second.outcome else {
        panic!("not built: {second:?}");
    };
    assert_eq!(judged.rules, [Rule::Fn]);
    assert_eq!(judged.names, ["area"]);
    let unaffected: Vec<&FrameRef> = (judged.drawn.iter())
        .filter(|f| !f.reason.affected())
        .map(|f| &f.frame)
        .collect();
    assert_eq!(
        unaffected,
        [
            &frame("m001", 1),
            &frame("m001", 3),
            &frame("m002", 0),
            &frame("m002", 2)
        ]
    );
    assert!((judged.drawn.iter()).all(|f| f.reason.affected() || f.drawn == Drawn::Same));
    let affected: Vec<(&FrameRef, &Drawn)> = (judged.drawn.iter())
        .filter(|f| f.reason.affected())
        .map(|f| (&f.frame, &f.drawn))
        .collect();
    let otherwise = Drawn::Differs(vec![Field::OursPixels]);
    assert_eq!(
        affected,
        [
            (&frame("m001", 0), &otherwise),
            (&frame("m001", 2), &otherwise),
            (&frame("m002", 1), &otherwise)
        ]
    );
    // The working tree is the base's again.
    let tree = fixture.dir.join("WT/b0/tree");
    assert!(holds(&tree, "self.side * self.side"));
    assert!(progress.contains("mutations 2/2: built 1, unbuilt 1, killed 1, escapes 0"));
    let escapes: Escapes = read_json(&out.join(ESCAPES), "escapes").unwrap();
    assert_eq!(escapes.escapes, []);
}

#[test]
fn an_escape_exits_20_and_names_its_rule() {
    let fixture = Fixture::new("mutate-escape");
    let stub = Stub::new(&fixture, lying);
    let plan = fixture.plan(vec![area()]);
    // m002's frame 2 is the cover set's only frame for `doubled`.
    assert!(plan.cover_set.contains(&frame("m002", 2)));
    let report = fixture.run(&plan, 1, &stub, false).0.unwrap();
    assert!(report.escaped());
    assert_eq!(report.total.escaped, 1);
    assert_eq!(report.total.escapes, 1);
    assert_eq!(ESCAPED, 20);
    let escapes: Escapes = read_json(&fixture.dir.join("MUT").join(ESCAPES), "escapes").unwrap();
    let mutation = area();
    assert_eq!(
        escapes.escapes,
        [Escape {
            mutation: 0,
            operator: Operator::Arith,
            package: "fx".to_owned(),
            file: repo("src/shapes.rs"),
            line: mutation.line,
            frame: frame("m002", 2),
            rules: vec![Rule::Fn],
            drawn: Drawn::Differs(vec![Field::OursPixels]),
        }]
    );
}

#[test]
fn an_interrupted_run_resumes_per_mutation() {
    let fixture = Fixture::new("mutate-resume");
    let plan = fixture.plan(vec![area(), broken(), grown()]);
    // Stopped before it starts: nothing judged, the plan written.
    let stub = Stub::new(&fixture, honest);
    let stopped = fixture.run(&plan, 2, &stub, true).0.unwrap_err();
    assert_eq!(stopped.kind, Kind::Invalid);
    assert!(stub.calls("build").is_empty());
    let whole = fixture.run(&plan, 2, &stub, false).0.unwrap();
    assert_eq!(stub.calls("build").len(), 3);
    // Two builders, each in its own clone and target folder.
    let trees: BTreeSet<PathBuf> = stub.calls("build").into_iter().collect();
    assert_eq!(trees.len(), 2);
    let targets: BTreeSet<PathBuf> = stub.built.lock().unwrap().keys().cloned().collect();
    assert_eq!(targets.len(), 2);
    // A run stopped after two: only the third is judged again.
    let out = fixture.dir.join("MUT");
    fs::remove_file(out.join("mutations/0002.json")).unwrap();
    let again = Stub::new(&fixture, honest);
    let resumed = fixture.run(&plan, 2, &again, false);
    assert_eq!(resumed.0.unwrap(), whole);
    assert!(resumed.1.contains("(2 resumed)"));
    assert_eq!(again.calls("build").len(), 1);
    let third: MutationResult = read_json(&out.join("mutations/0002.json"), RESULT_FORM).unwrap();
    assert_eq!(third.mutation, grown());
    // A run with done results judges nothing.
    let none = Stub::new(&fixture, honest);
    assert_eq!(fixture.run(&plan, 2, &none, false).0.unwrap(), whole);
    assert!(none.calls("build").is_empty());
}

/// The text of `error`, with the scratch folder `dir` named `<dir>`.
fn text(error: &Diagnostic, dir: &Path) -> String {
    error
        .to_string()
        .replace(&dir.display().to_string(), "<dir>")
}

#[test]
fn mutate_harness_error_messages() {
    let fixture = Fixture::new("mutate-errors");
    let stub = Stub::new(&fixture, honest);
    let plan = fixture.plan(vec![area()]);
    fixture.run(&plan, 1, &stub, false).0.unwrap();
    // Another plan in the same folder.
    let other = fixture.plan(vec![grown()]);
    let another_plan = fixture.run(&other, 1, &stub, false).0.unwrap_err();
    // A result of another mutation at the plan's index.
    let out = fixture.dir.join("MUT");
    let mut result: MutationResult = read_json(&out.join("mutations/0000.json"), "r").unwrap();
    result.mutation = grown();
    write_json(&out.join("mutations/0000.json"), &result).unwrap();
    let another_result = fixture.run(&plan, 1, &stub, false).0.unwrap_err();
    // The run's folder inside the base tree.
    let mut inside = fixture.settings(1);
    inside.out = fixture.base.tree.root().join("target/MUT");
    let stop = AtomicBool::new(false);
    let mut sink = Vec::new();
    let watch = Watch {
        stop: &stop,
        every: Duration::from_secs(3600),
        progress: &mut sink,
    };
    let in_tree = run(&fixture.base, &inside, &plan, &stub, watch).unwrap_err();
    let lines: Vec<String> = [another_plan, another_result, in_tree]
        .iter()
        .map(|error| text(error, &fixture.dir))
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}
