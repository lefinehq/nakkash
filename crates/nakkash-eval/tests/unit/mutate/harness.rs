//! Unit tests for `src/mutate/harness.rs`, with a stub lab: a mutation
//! that does not build is skipped and counted; an unaffected frame drawn
//! otherwise, failed or past its limit is an escape, named by its
//! mutation, frame and rule, and exits 20; a run that proves nothing exits
//! 30; a process that fails is drawn again frame by frame; hashes of
//! another build or platform are refused; a stopped run resumes per
//! mutation; a dirty clone is put back, and one a mutation leaves dirty is
//! refused; and folders, manifests and plans of another run are refused.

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
use rstest::rstest;

use super::*;
use crate::change::tests::{BASE, rules};
use crate::cover::FIDELITY;
use crate::cover::store::Phases;
use crate::cover::tests::{platform, recorded};
use crate::mutate::results::{Counts, Drawn, Rule};
use crate::mutate::{Edit, Mutation};
use crate::profile::table::Executed;
use crate::rules::Operator;
use crate::select::tests::table_of;
use crate::source::tests::{library, repo};
use crate::support::{git, scratch};

/// The functions each base frame ran, by sample: `m001` has four frames,
/// `m002` three; a frame's cost grows with its index. `m003` the base
/// record failed.
const RAN: &[(&str, &[&[&str]])] = &[
    (
        "m001",
        &[&["area"], &["grown"], &["measured", "area"], &["doubled"]],
    ),
    ("m002", &[&["notes"], &["area", "grown"], &["doubled"]]),
];

/// A base: a clean checkout of the fixture crate, a record of `RAN`'s
/// samples made by it, their coverage, and the manifest it was made of.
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

/// A manifest of the samples `ids`.
fn manifest(path: &Path, ids: &[&str]) {
    let samples: Vec<serde_json::Value> = (ids.iter())
        .map(|id| serde_json::json!({"id": id, "project": "a.aep", "reference": "frames/", "fps": 25}))
        .collect();
    fs::write(path, serde_json::json!({ "samples": samples }).to_string()).unwrap();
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
        manifest(&dir.join("manifest.json"), &["m001", "m002", "m003"]);
        let base = Base {
            coverage: record.join("coverage"),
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
            mem_mib: 1024,
            prepare_limit_s: 60,
            manifest: self.dir.join("manifest.json"),
            evaluator: crate::pin::evaluator(),
            rules: rules(),
            compiled: None,
        }
    }

    /// The plan of `mutations`, with the base's cover set.
    fn plan(&self, mutations: Vec<Mutation>) -> MutatePlan {
        let planned = plan(&self.base, &self.settings(1)).unwrap();
        MutatePlan {
            count: mutations.len(),
            mutations,
            ..planned
        }
    }

    /// Runs `plan` with `settings` and `lab`, stopped when `stop`.
    fn run_with(
        &self,
        plan: &MutatePlan,
        settings: &Settings,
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
        let report = run(&self.base, settings, plan, lab, watch);
        (report, String::from_utf8(progress).unwrap())
    }

    /// Runs `plan` with `builders` and `lab`, stopped when `stop`.
    fn run(
        &self,
        plan: &MutatePlan,
        builders: usize,
        lab: &Stub,
        stop: bool,
    ) -> (Result<MutateReport>, String) {
        self.run_with(plan, &self.settings(builders), lab, stop)
    }

    /// The result of the mutation `index`.
    fn result(&self, index: usize) -> MutationResult {
        let path = self
            .dir
            .join("MUT")
            .join(format!("mutations/{index:04}.json"));
        read_json(&path, RESULT_FORM).unwrap()
    }

    /// The judgement of the mutation `index`, which built.
    fn judged(&self, index: usize) -> Judgement {
        match self.result(index).outcome {
            Outcome::Built(judged) => *judged,
            Outcome::Unbuilt => panic!("mutation {index} did not build"),
        }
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

/// How a stub draw of a sample's frames goes wrong, if it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Misdraw {
    /// It draws.
    No,
    /// The process fails.
    Fails,
    /// The process runs past its limit.
    RunsPast,
    /// It writes hashes another build drew.
    OtherBuild,
    /// It writes hashes drawn on another platform.
    OtherPlatform,
}

/// How the stub draws the frames of a sample.
type Misdraws = fn(&str, &[usize]) -> Misdraw;

/// A stub that draws every frame.
fn draws(_: &str, _: &[usize]) -> Misdraw {
    Misdraw::No
}

/// A lab whose "binary" is a file in its target folder: it does not build
/// a tree holding `BROKEN`, prepares every base sample as the base record
/// has it, by a build of the tree, and draws each frame's base hashes but
/// for the frames `changes` names, whose pixels differ, and the draws
/// `misdraws` spoils.
struct Stub {
    /// The base records.
    records: BTreeMap<String, SampleRecord>,
    /// The frames drawn otherwise.
    changes: Changes,
    /// The draws that go wrong.
    misdraws: Misdraws,
    /// Whether a build leaves a file in the clone.
    litters: bool,
    /// Whether a prepare also prepares `m003`, which the base failed.
    prepares_failed: bool,
    /// The tree each target was built from.
    built: Mutex<BTreeMap<PathBuf, PathBuf>>,
    /// Every build, prepare and draw, as `(what, folder)`.
    calls: Mutex<Vec<(String, PathBuf)>>,
    /// The coverage's functions, which its compiled code is made of.
    functions: Vec<String>,
}

impl Stub {
    fn new(fixture: &Fixture, changes: Changes) -> Stub {
        Stub {
            records: fixture.base.records.clone(),
            changes,
            misdraws: draws,
            litters: false,
            prepares_failed: false,
            built: Mutex::new(BTreeMap::new()),
            calls: Mutex::new(Vec::new()),
            functions: (fixture.base.table.functions().iter())
                .map(|function| function.name.clone())
                .collect(),
        }
    }

    /// A build of `tree`'s code: an atom per function of the coverage, of
    /// one digest but `area`'s, which `area` gives another.
    fn compiled_of(&self, tree: &Tree) -> crate::compiled::Compiled {
        let mutated = holds(tree.root(), "self.side * 2");
        let atoms = (self.functions.iter())
            .map(|name| {
                let area = name.split(" in `").next().unwrap().ends_with("::area");
                crate::compiled::Atom {
                    names: vec![name.clone()],
                    class: crate::compiled::Class::Code,
                    digest: Hex128(1 + u128::from(area && mutated)),
                    refs: Vec::new(),
                }
            })
            .collect();
        crate::compiled::Compiled {
            schema: crate::compiled::CompiledSchema::V1,
            source: crate::compiled::Source {
                commit: tree.commit().to_owned(),
                changes: tree.changes(),
            },
            toolchain: "rustc".to_owned(),
            recipe: Hex128(1),
            link: Vec::new(),
            unreadable: Vec::new(),
            binary: None,
            atoms,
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

    /// The draws, as `draw <sample> <frames>`.
    fn draws(&self) -> Vec<String> {
        (self.calls.lock().unwrap().iter())
            .filter(|(kind, _)| kind.starts_with("draw"))
            .map(|(kind, _)| kind.clone())
            .collect()
    }

    /// The plan of `record`, prepared by a build of `tree`.
    fn plan_of(record: &SampleRecord, id: &str, tree: &Path) -> FramePlan {
        FramePlan {
            schema: PlanSchema::V1,
            sample: id.to_owned(),
            platform: record.platform.clone(),
            build: Stub::build_of(tree),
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
        }
    }
}

/// Whether the source tree `tree` holds `text` in its shapes.
fn holds(tree: &Path, text: &str) -> bool {
    fs::read_to_string(tree.join("src/shapes.rs"))
        .unwrap()
        .contains(text)
}

impl Lab for Stub {
    fn compile(&self, tree: &Path, _: &Path) -> Result<crate::compiled::Compiled> {
        self.calls
            .lock()
            .unwrap()
            .push(("compile".to_owned(), tree.to_path_buf()));
        Ok(self.compiled_of(&Tree::candidate(tree)?))
    }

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
        if self.litters {
            fs::write(tree.join("stray.txt"), "left by a build\n").unwrap();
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
        let mut samples: Vec<(&str, &SampleRecord)> = self
            .records
            .iter()
            .map(|(id, r)| (id.as_str(), r))
            .collect();
        if self.prepares_failed {
            samples.push(("m003", &self.records["m002"]));
        }
        for (id, record) in samples {
            let dir = plans.join(id);
            fs::create_dir_all(&dir).unwrap();
            Stub::plan_of(record, id, &tree).write(&dir).unwrap();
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
        let misdraw = (self.misdraws)(&plan.sample, frames);
        match misdraw {
            Misdraw::Fails => return Ok(Ended::Failed),
            Misdraw::RunsPast => return Ok(Ended::RanPast),
            _ => {}
        }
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
        let mut build = Stub::build_of(&tree);
        if misdraw == Misdraw::OtherBuild {
            build.commit = Some("0000000000000000000000000000000000000000".to_owned());
        }
        let mut drew_on = platform(1);
        if misdraw == Misdraw::OtherPlatform {
            drew_on.target = "x86_64-linux".to_owned();
        }
        let hashes = FrameHashes {
            schema: HashesSchema::V1,
            sample: plan.sample.clone(),
            platform: drew_on,
            build,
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
    assert_eq!(
        report.total,
        Counts {
            mutations: 2,
            built: 1,
            unbuilt: 1,
            killed: 1,
            escaped: 0,
            escapes: 0,
            unaffected_drawn: 4,
        }
    );
    assert_eq!(exit_code(&report), 0);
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
    assert_eq!(fixture.result(0).outcome, Outcome::Unbuilt);
    // The other: every unaffected frame drawn the same, the three cheapest
    // affected drawn otherwise; the two unaffected frames outside the
    // cover set are the audit sample.
    let judged = fixture.judged(1);
    assert_eq!(judged.rules, [Rule::Fn]);
    assert_eq!(judged.names, ["area"]);
    let unaffected: Vec<(&FrameRef, &[Why])> = (judged.drawn.iter())
        .filter(|f| !f.reason.affected())
        .map(|f| (&f.frame, f.why.as_slice()))
        .collect();
    assert_eq!(
        unaffected,
        [
            (&frame("m001", 1), &[Why::Audit][..]),
            (&frame("m001", 3), &[Why::Audit][..]),
            (&frame("m002", 0), &[Why::Cover][..]),
            (&frame("m002", 2), &[Why::Cover][..]),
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
    // One process per sample drew them.
    assert_eq!(
        stub.draws(),
        ["draw m001 [0, 1, 2, 3]", "draw m002 [0, 1, 2]"]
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
    // The code `main` exits with.
    assert_eq!(exit_code(&report), ESCAPED);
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
fn the_compiled_code_decides_each_mutation_s_selection_when_given() {
    let fixture = Fixture::new("mutate-compiled");
    let stub = Stub::new(&fixture, honest);
    let plan = fixture.plan(vec![area()]);
    let file = fixture.dir.join("base.compiled");
    stub.compiled_of(&fixture.base.tree).write(&file).unwrap();
    let settings = Settings {
        compiled: Some(CompiledBase {
            file: file.clone(),
            cache: None,
        }),
        ..fixture.settings(1)
    };
    let report = fixture.run_with(&plan, &settings, &stub, false).0.unwrap();
    assert_eq!((report.total.built, report.total.escapes), (1, 0));
    assert_eq!(stub.calls("compile").len(), 1);
    // The frames that ran `area` are the affected ones: drawn as such.
    let judged = fixture.judged(0);
    assert!(
        judged.affected > 0 && judged.affected < judged.frames,
        "{judged:?}"
    );
    // A base file of another tree is refused.
    let mut other = stub.compiled_of(&fixture.base.tree);
    other.source.commit = "0".repeat(40);
    other.write(&file).unwrap();
    let settings = Settings {
        out: fixture.dir.join("MUT-other"),
        ..settings
    };
    assert!(fixture.run_with(&plan, &settings, &stub, false).0.is_err());
}

#[test]
fn a_run_that_proves_nothing_exits_30() {
    let fixture = Fixture::new("mutate-hollow");
    let stub = Stub::new(&fixture, honest);
    let plan = fixture.plan(vec![broken()]);
    let report = fixture.run(&plan, 1, &stub, false).0.unwrap();
    assert_eq!(report.total.built, 0);
    assert_eq!(exit_code(&report), HOLLOW);
    assert_eq!(HOLLOW, 30);
    let mut drew_none = report.clone();
    drew_none.total.built = 1;
    assert_eq!(exit_code(&drew_none), HOLLOW);
    drew_none.total.unaffected_drawn = 1;
    assert_eq!(exit_code(&drew_none), 0);
    // An escape is said over a hollow run.
    drew_none.total = Counts {
        escapes: 1,
        ..Counts::default()
    };
    assert_eq!(exit_code(&drew_none), ESCAPED);
}

/// A stub whose draw of several `m001` frames fails when frame 1 is among
/// them, as it does alone; and whose draw of `m002`'s frame 0 runs past
/// its limit, alone or not.
fn spoiled(sample: &str, frames: &[usize]) -> Misdraw {
    match sample {
        "m001" if frames.contains(&1) => Misdraw::Fails,
        "m002" if frames.contains(&0) => Misdraw::RunsPast,
        _ => Misdraw::No,
    }
}

#[test]
fn a_draw_that_fails_is_drawn_again_frame_by_frame() {
    let fixture = Fixture::new("mutate-redraw");
    let mut stub = Stub::new(&fixture, honest);
    stub.misdraws = spoiled;
    let plan = fixture.plan(vec![area()]);
    let report = fixture.run(&plan, 1, &stub, false).0.unwrap();
    assert_eq!(
        stub.draws(),
        [
            "draw m001 [0, 1, 2, 3]",
            "draw m001 [0]",
            "draw m001 [1]",
            "draw m001 [2]",
            "draw m001 [3]",
            "draw m002 [0, 1, 2]",
            "draw m002 [0]",
            "draw m002 [1]",
            "draw m002 [2]",
        ]
    );
    let judged = fixture.judged(0);
    let drawn: BTreeMap<&FrameRef, &Drawn> = (judged.drawn.iter())
        .map(|f| (&f.frame, &f.drawn))
        .collect();
    assert_eq!(drawn[&frame("m001", 1)], &Drawn::Failed);
    assert_eq!(drawn[&frame("m002", 0)], &Drawn::RanPast);
    assert_eq!(drawn[&frame("m001", 3)], &Drawn::Same);
    // Both are unaffected: escapes, each with what it did.
    let escaped: Vec<(&FrameRef, &Drawn)> = (judged.escapes.iter())
        .map(|e| (&e.frame, &e.drawn))
        .collect();
    assert_eq!(
        escaped,
        [
            (&frame("m001", 1), &Drawn::Failed),
            (&frame("m002", 0), &Drawn::RanPast)
        ]
    );
    assert_eq!(exit_code(&report), ESCAPED);
}

/// A frame record and a drawn frame that drew what it records.
fn same_frame() -> (FrameRecord, DrawnFrame) {
    let recorded = recorded(1, 0);
    let drew = DrawnFrame {
        index: 0,
        time: recorded.time,
        identities: recorded.identities(),
        ours_pixels: recorded.ours_pixels,
        coverage: recorded.coverage,
        shown_mask: recorded.shown_mask,
        ms: recorded.ms,
    };
    (recorded, drew)
}

#[rstest]
#[case(Field::Ours, |d: &mut DrawnFrame| d.identities.ours = Hex128(1))]
#[case(Field::Bare, |d: &mut DrawnFrame| d.identities.bare = Hex128(1))]
#[case(Field::Shown, |d: &mut DrawnFrame| d.identities.shown = Some(Hex128(1)))]
#[case(Field::OursPixels, |d: &mut DrawnFrame| d.ours_pixels = Hex128(1))]
#[case(Field::Coverage, |d: &mut DrawnFrame| d.coverage = Hex128(1))]
#[case(Field::ShownMask, |d: &mut DrawnFrame| d.shown_mask = Some(Hex128(1)))]
fn every_field_a_frame_draws_is_compared(#[case] field: Field, #[case] spoil: fn(&mut DrawnFrame)) {
    let (recorded, mut drew) = same_frame();
    assert_eq!(compare(&drew, &recorded), Drawn::Same);
    spoil(&mut drew);
    assert_eq!(compare(&drew, &recorded), Drawn::Differs(vec![field]));
    // Times are not what a frame draws.
    let (recorded, mut drew) = same_frame();
    drew.ms.draw += 5.0;
    drew.time += 1.0;
    assert_eq!(compare(&drew, &recorded), Drawn::Same);
}

#[test]
fn the_audit_draws_a_share_of_the_unaffected_frames_by_its_seed() {
    let frames: Vec<FrameRef> = (0..1000).map(|i| frame("m001", i)).collect();
    let pool: Vec<&FrameRef> = frames.iter().collect();
    // 1 % of 1000, of a pool of the 900 not drawn already.
    let picked = audit(pool[100..].to_vec(), 1000, 7);
    assert_eq!(picked.len(), 10);
    assert!(picked.iter().all(|at| at.index >= 100));
    assert_eq!(picked, audit(pool[100..].to_vec(), 1000, 7));
    assert_ne!(picked, audit(pool[100..].to_vec(), 1000, 8));
    // At least 3, rounded up; all of a pool that holds fewer.
    assert_eq!(audit(pool.clone(), 120, 7).len(), 3);
    assert_eq!(audit(pool.clone(), 301, 7).len(), 4);
    assert_eq!(audit(pool[..2].to_vec(), 1000, 7).len(), 2);
}

#[rstest]
#[case(Misdraw::OtherBuild)]
#[case(Misdraw::OtherPlatform)]
fn hashes_another_build_or_platform_drew_are_refused(#[case] misdraw: Misdraw) {
    let fixture = Fixture::new("mutate-other-hashes");
    let mut stub = Stub::new(&fixture, honest);
    stub.misdraws = match misdraw {
        Misdraw::OtherBuild => |_, _| Misdraw::OtherBuild,
        _ => |_, _| Misdraw::OtherPlatform,
    };
    let plan = fixture.plan(vec![area()]);
    let error = fixture.run(&plan, 1, &stub, false).0.unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    // Nothing was judged, and the tree is the base's again.
    assert!(!fixture.dir.join("MUT/mutations/0000.json").exists());
    assert!(holds(
        &fixture.dir.join("WT/b0/tree"),
        "self.side * self.side"
    ));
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
    assert_eq!(fixture.result(2).mutation, grown());
    // A run with done results judges nothing.
    let none = Stub::new(&fixture, honest);
    assert_eq!(fixture.run(&plan, 2, &none, false).0.unwrap(), whole);
    assert!(none.calls("build").is_empty());
}

#[test]
fn a_dirty_clone_is_put_back_before_it_builds() {
    let fixture = Fixture::new("mutate-dirty");
    let stub = Stub::new(&fixture, honest);
    let plan = fixture.plan(vec![area()]);
    fixture.run(&plan, 1, &stub, false).0.unwrap();
    // A run that stopped mid-mutation: the file edited, files left beside
    // it, one of them ignored.
    let tree = fixture.dir.join("WT/b0/tree");
    fs::write(tree.join("src/shapes.rs"), "mutated\n").unwrap();
    fs::write(tree.join("stray.txt"), "left\n").unwrap();
    fs::write(tree.join(".git/info/exclude"), "ignored.txt\n").unwrap();
    fs::write(tree.join("ignored.txt"), "left\n").unwrap();
    fs::remove_file(fixture.dir.join("MUT/mutations/0000.json")).unwrap();
    let again = Stub::new(&fixture, honest);
    fixture.run(&plan, 1, &again, false).0.unwrap();
    assert_eq!(again.calls("build").len(), 1);
    assert!(holds(&tree, "self.side * self.side"));
    assert!(!tree.join("stray.txt").exists());
    assert!(!tree.join("ignored.txt").exists());
}

/// What spoils a stub for one case.
type Spoil = fn(&mut Stub);

/// The text of `error`, with the scratch folder `dir` named `<dir>` and
/// each commit or hash, which differ from run to run, named `<hash>`.
fn text(error: &Diagnostic, dir: &Path) -> String {
    let named = error
        .to_string()
        .replace(&dir.display().to_string(), "<dir>");
    let mut out = String::with_capacity(named.len());
    let mut run = String::new();
    for c in named.chars().chain(std::iter::once(' ')) {
        match c.is_ascii_hexdigit() {
            true => run.push(c),
            false => {
                out.push_str(match run.len() >= 32 {
                    true => "<hash>",
                    false => &run,
                });
                run.clear();
                out.push(c);
            }
        }
    }
    out.pop();
    out
}

#[test]
fn mutate_harness_error_messages() {
    let fixture = Fixture::new("mutate-errors");
    let stub = Stub::new(&fixture, honest);
    let plan = fixture.plan(vec![area()]);
    fixture.run(&plan, 1, &stub, false).0.unwrap();
    let mut errors = Vec::new();
    // Another plan in the same folder.
    let other = fixture.plan(vec![grown()]);
    errors.push(fixture.run(&other, 1, &stub, false).0.unwrap_err());
    // A result of another mutation at the plan's index.
    let out = fixture.dir.join("MUT");
    let mut result = fixture.result(0);
    result.mutation = grown();
    write_json(&out.join("mutations/0000.json"), &result).unwrap();
    errors.push(fixture.run(&plan, 1, &stub, false).0.unwrap_err());
    // The run's folder inside the base tree, and inside a builder's clone.
    for out in [
        fixture.base.tree.root().join("target/MUT"),
        fixture.dir.join("WT/b0/tree/MUT"),
    ] {
        let settings = Settings {
            out,
            ..fixture.settings(1)
        };
        errors.push(
            fixture
                .run_with(&plan, &settings, &stub, false)
                .0
                .unwrap_err(),
        );
    }
    // A manifest with a sample the base never ran, and one leaving out a
    // sample it measured.
    for (name, ids) in [
        ("absent", &["m001", "m002", "m004"][..]),
        ("short", &["m001"][..]),
    ] {
        let path = fixture.dir.join(format!("{name}.json"));
        manifest(&path, ids);
        let settings = Settings {
            manifest: path,
            out: fixture.dir.join(format!("MUT-{name}")),
            ..fixture.settings(1)
        };
        errors.push(
            fixture
                .run_with(&plan, &settings, &stub, false)
                .0
                .unwrap_err(),
        );
    }
    // Each in a run of its own: a binary that prepares a sample the base
    // failed, hashes of another build and platform, and a build that
    // leaves the clone dirty.
    let mut alone = Vec::new();
    let cases: [(&str, Spoil); 4] = [
        ("failed", |stub| stub.prepares_failed = true),
        ("build", |stub| stub.misdraws = |_, _| Misdraw::OtherBuild),
        ("platform", |stub| {
            stub.misdraws = |_, _| Misdraw::OtherPlatform
        }),
        ("litter", |stub| stub.litters = true),
    ];
    for (name, spoil) in cases {
        let fixture = Fixture::new(&format!("mutate-errors-{name}"));
        let mut stub = Stub::new(&fixture, honest);
        spoil(&mut stub);
        let plan = fixture.plan(vec![area(), grown()]);
        let error = fixture.run(&plan, 1, &stub, false).0.unwrap_err();
        alone.push(text(&error, &fixture.dir));
    }
    let hollow_run = Fixture::new("mutate-errors-hollow");
    let report = hollow_run
        .run(
            &hollow_run.plan(vec![broken()]),
            1,
            &Stub::new(&hollow_run, honest),
            false,
        )
        .0
        .unwrap();
    let mut lines: Vec<String> = errors
        .iter()
        .map(|error| text(error, &fixture.dir))
        .collect();
    lines.extend(alone);
    lines.push(hollow(&report).unwrap().to_owned());
    insta::assert_snapshot!(lines.join("\n"));
}
