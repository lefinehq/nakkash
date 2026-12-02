//! `nakkash-eval mutate` (design §9.2, Plan B Task 21): the dependence
//! rules against mechanical edits of the draw path.
//!
//! `nakkash-eval mutate --base R --base-tree TB --work WT --manifest M
//! --count N --seed S --out MUT [--builders 2]` plans `N` mutations of the
//! crates `[mutate]` names ([`super::generate`]) and the base's cover set
//! ([`cover_set::pick`]), then judges each mutation in one of `--builders`
//! clones of `TB` under `WT`, each with its own target folder:
//!
//! 1. the mutation is applied, and `nakkash-cli` built (`cargo build
//!    --release --locked`); a mutation that does not build is counted and
//!    skipped;
//! 2. its change is judged against `TB`, the binary prepares the
//!    manifest's samples, and the frames are selected as a selective run
//!    selects them ([`frames::select`], the whole-process policy);
//! 3. it draws, with `frames --hashes`: the cover-set frames the selection
//!    calls unaffected, the unaffected frames that ran a function sharing
//!    a name with an item the mutation edits (the cheapest, up to
//!    `--name-frames`), an audit sample of 1 % of the unaffected frames
//!    (at least 3), and the 3 cheapest affected frames, which tell a
//!    mutation that changes what the run shows from one that does not;
//! 4. each frame drawn is compared with the base record: identities,
//!    pixels, coverage and shown mask.
//!
//! An unaffected frame that draws otherwise, fails or runs past its time
//! limit is an escape: the run goes on, writes `MUT/escapes.json` naming
//! the mutation, the frame and the rules that let it through, and exits
//! 20. A stopped run resumes per mutation: a mutation whose result is
//! written is not judged again ([`super::results`]). Progress and an estimate of
//! the time left go to stderr every 10 s.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_engine::Manifest;
use nakkash_engine::record::{
    Build, DrawnFrame, FidelityRun, FrameHashes, FramePlan, FrameRecord, Hex128, Platform,
    SampleRecord,
};
use nakkash_format::{Diagnostic, Kind, Place, Result};

use super::cover_set::{self, Costs, FrameRef, cost_of};
use super::lab::{Ended, Lab};
use super::results::{
    Counts, Drawn, ESCAPES, Escape, Escapes, Field, FrameDrawn, Judged, Judgement, LOGS,
    MutatePlan, MutateReport, MutationResult, Outcome, PLAN, REPORT, RESULTS, Schema, Why,
    read_json, rules_of, write_json,
};
use super::{Draw, apply, generate};
use crate::change::{Change, Side};
use crate::compiled::Compiled;
use crate::cover::RUN;
use crate::cover::store::CoverageSource;
use crate::cover::store::FrameCoverage;
use crate::profile::table::{FnId, FunctionTable};
use crate::rules::Rules;
use crate::select::frames::{self, Policy, Reason};
use crate::select::{self, Affected, coverage_of, plans, spans};
use crate::source::ItemKind;
use crate::source::cfg::Known;
use crate::trees::{Tree, outside};

/// The share of the unaffected frames the audit sample draws.
pub const AUDIT_RATE: f64 = 0.01;

/// The fewest unaffected frames the audit sample draws, when there are as
/// many.
pub const AUDIT_MIN: usize = 3;

/// The most affected frames drawn per mutation, the cheapest.
pub const AFFECTED: usize = 3;

/// How many times its predicted time a draw may take, plus [`DRAW_FLOOR`].
const DRAW_FACTOR: f64 = 5.0;

/// The time any draw may take besides its predicted time's share.
const DRAW_FLOOR: Duration = Duration::from_secs(30);

/// The base a mutation run judges against: its tree, record and coverage.
pub struct Base {
    /// The base record's folder.
    pub record: PathBuf,
    /// Its coverage record's folder.
    pub coverage: PathBuf,
    /// The base tree: a clean checkout at the record's commit.
    pub tree: Tree,
    /// The base record's run.
    pub run: FidelityRun,
    /// The base tree's crates and items.
    pub side: Side,
    /// Each measured sample's record, by id.
    pub records: BTreeMap<String, SampleRecord>,
    /// The function table of the coverage record.
    pub table: FunctionTable,
    /// Each sample's frames' coverage, by id.
    pub covered: BTreeMap<String, Vec<FrameCoverage>>,
}

impl Base {
    /// The base of the record `record`, its coverage in `coverage`, and
    /// its tree at `tree`.
    ///
    /// # Errors
    /// An invalid diagnostic when the tree is not the record's clean
    /// checkout, or the coverage was taken of another build or platform;
    /// as the readers of the record, the coverage and the tree.
    pub fn read(record: &Path, coverage: &Path, tree: &Path) -> Result<Base> {
        let run = FidelityRun::read(&record.join(RUN))?;
        let tree = Tree::base(tree, &run.build)?;
        let taken = coverage_of(coverage, &run)?;
        if taken.source != CoverageSource::Counters {
            // Each mutation would need its own flag build; the harness
            // compiles by the recipe only.
            return Err(Diagnostic::new(
                Kind::Invalid,
                "mutations are judged against a counter coverage only",
            )
            .at(Place::other(coverage.display().to_string()))
            .expected("a coverage taken with counters (`cover` without `--flags`)"));
        }
        let records = (crate::cover::samples(record, &run)?)
            .into_iter()
            .map(|sample| (sample.id, sample.record))
            .collect();
        let mut covered = BTreeMap::new();
        for id in taken.samples.keys() {
            covered.insert(id.clone(), taken.frames(coverage, id)?);
        }
        let side = Side::of(tree.root())?;
        Ok(Base {
            record: record.to_path_buf(),
            coverage: coverage.to_path_buf(),
            tree,
            run,
            side,
            records,
            table: taken.table,
            covered,
        })
    }

    /// What each frame cost to draw in the base record, in seconds: its
    /// draw, coverage and shown mask.
    pub fn costs(&self) -> Costs {
        (self.records.iter())
            .map(|(id, record)| (id.clone(), record.frames.iter().map(frame_s).collect()))
            .collect()
    }
}

/// What `frame` cost to draw in its record, in seconds.
fn frame_s(frame: &FrameRecord) -> f64 {
    (frame.ms.draw + frame.ms.coverage + frame.ms.shown) / 1000.0
}

/// How a mutation run runs.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The run's folder, `MUT`.
    pub out: PathBuf,
    /// The builders' folder, `WT`: a clone of the base tree and a target
    /// folder for each.
    pub work: PathBuf,
    /// How many mutations are built and judged at once.
    pub builders: usize,
    /// The seed the mutations are drawn with.
    pub seed: u64,
    /// How many mutations.
    pub count: usize,
    /// The most unaffected frames drawn per mutation for the names it
    /// edits.
    pub name_frames: usize,
    /// The threads each prepare and draw runs on, which also scale a
    /// draw's time limit.
    pub draw_threads: usize,
    /// The memory each builder's children may use, in MiB: the budget each
    /// prepare and draw is given (`--mem-mib`) and the cap they run within.
    pub mem_mib: u64,
    /// How long a prepare of the manifest may take, in seconds.
    pub prepare_limit_s: u64,
    /// The manifest the base record was made of.
    pub manifest: PathBuf,
    /// The evaluator's own build.
    pub evaluator: Build,
    /// The rules, `[mutate]` among them.
    pub rules: Rules,
    /// When given, each mutation's tree is compiled by the comparison's
    /// recipe too, and the compiled code decides its selection, as `run
    /// --compiled` does (D106).
    pub compiled: Option<CompiledBase>,
}

/// The base tree's compiled code, for a run whose selections the compiled
/// code decides.
#[derive(Debug, Clone)]
pub struct CompiledBase {
    /// The base tree's compiled file (`compile`).
    pub file: PathBuf,
    /// A compiler cache each mutation's build compiles through.
    pub cache: Option<PathBuf>,
}

/// What a run reads and writes besides its children: when to stop, and
/// where and how often its progress goes.
pub struct Watch<'a> {
    /// Set when the run must stop.
    pub stop: &'a AtomicBool,
    /// How often progress is printed.
    pub every: Duration,
    /// Where progress goes.
    pub progress: &'a mut dyn Write,
}

/// What `nakkash-eval mutate` takes.
#[derive(Debug, Clone)]
pub struct MutateArgs {
    /// The base record's folder, `R`.
    pub base: PathBuf,
    /// Its coverage record; `R/coverage` when none.
    pub coverage: Option<PathBuf>,
    /// The base tree, `TB`.
    pub base_tree: PathBuf,
    /// The cargo program.
    pub cargo: std::ffi::OsString,
    /// The run's settings, the evaluator's compiled rules among them.
    pub settings: Settings,
}

/// Runs `nakkash-eval mutate`: the base read, the run planned, then each
/// mutation built with cargo and judged with the binary built, stopped by
/// the evaluator's own interrupt, its progress on stderr every 10 s.
///
/// # Errors
/// As [`Base::read`], [`plan`] and [`run`]; an I/O diagnostic when the
/// interrupt cannot be caught.
pub fn mutate(args: &MutateArgs) -> Result<MutateReport> {
    let coverage = (args.coverage.clone()).unwrap_or_else(|| args.base.join("coverage"));
    let base = Base::read(&args.base, &coverage, &args.base_tree)?;
    let settings = &args.settings;
    let planned = plan(&base, settings)?;
    let stops = nakkash_machine::process::catch_stops()
        .map_err(|e| Diagnostic::new(Kind::Io, format!("cannot catch interrupts: {e}")))?;
    let lab = super::lab::Processes {
        cargo: args.cargo.clone(),
        manifest: planned.manifest.clone(),
        threads: settings.draw_threads,
        mem_mib: settings.mem_mib,
        prepare_limit: Duration::from_secs(settings.prepare_limit_s),
        cache: (settings.compiled.as_ref()).and_then(|compiled| compiled.cache.clone()),
        stop: stops.flag(),
    };
    let mut stderr = std::io::stderr();
    let watch = Watch {
        stop: stops.flag(),
        every: Duration::from_secs(10),
        progress: &mut stderr,
    };
    run(&base, settings, &planned, &lab, watch)
}

/// The tag of a manifest's content hash in a plan.
const MANIFEST_PIN: &str = "nakkash.eval.mutate.manifest";

/// The plan of a run of `settings` against `base`: the mutations drawn,
/// the cover set, and everything else a resumed run must judge with.
///
/// # Errors
/// An I/O diagnostic when the manifest or the coverage folder cannot be
/// read or resolved; as [`generate`].
pub fn plan(base: &Base, settings: &Settings) -> Result<MutatePlan> {
    let manifest = fs::canonicalize(&settings.manifest)
        .map_err(|e| Diagnostic::io("resolve", &settings.manifest, &e))?;
    let bytes = fs::read(&manifest).map_err(|e| Diagnostic::io("read", &manifest, &e))?;
    let coverage = std::path::absolute(&base.coverage)
        .map_err(|e| Diagnostic::io("resolve", &base.coverage, &e))?;
    let side = &base.side;
    let mutations = generate(
        &side.root,
        &side.roots,
        &side.index,
        &settings.rules,
        settings.seed,
        settings.count,
    )?;
    Ok(MutatePlan {
        schema: Schema::Plan,
        base: base.run.build.clone(),
        evaluator: settings.evaluator.clone(),
        coverage,
        manifest,
        manifest_hash: Hex128(nakkash_hash::content_hash(MANIFEST_PIN, &bytes)),
        seed: settings.seed,
        count: settings.count,
        name_frames: settings.name_frames,
        draw_threads: settings.draw_threads,
        mem_mib: settings.mem_mib,
        prepare_limit_s: settings.prepare_limit_s,
        cover_set: cover_set::pick(&base.covered, &base.costs()),
        mutations,
    })
}

/// The exit code of a run that found an escape.
pub const ESCAPED: u8 = 20;

/// The exit code of a run that proved nothing: no mutation built, or no
/// frame the selection called unaffected was drawn.
pub const HOLLOW: u8 = 30;

/// Why a finished run proved nothing, if it did not.
pub fn hollow(report: &MutateReport) -> Option<&'static str> {
    match (report.total.built, report.total.unaffected_drawn) {
        (0, _) => Some("no mutation built, so the run proves nothing"),
        (_, 0) => {
            Some("no frame the selection called unaffected was drawn, so the run proves nothing")
        }
        _ => None,
    }
}

/// The code a finished run exits with: [`ESCAPED`] when a frame escaped,
/// else [`HOLLOW`] when it proved nothing, else 0.
pub fn exit_code(report: &MutateReport) -> u8 {
    match (report.escaped(), hollow(report)) {
        (true, _) => ESCAPED,
        (false, Some(_)) => HOLLOW,
        (false, None) => 0,
    }
}

/// Every sample of the manifest at `path` must be one the base record
/// ran, and every sample it measured one of the manifest's: a sample it
/// never ran has nothing to judge by, and one the manifest leaves out is
/// never prepared, which would read as a change.
///
/// # Errors
/// An invalid diagnostic naming the first sample either lacks; as
/// [`Manifest::read`].
pub fn check_manifest(path: &Path, base: &Base) -> Result<()> {
    let manifest = Manifest::read(path)?;
    let ids: BTreeSet<&str> = manifest.samples.iter().map(|s| s.id.as_str()).collect();
    let refuse = |message: String, at: &Path| {
        Diagnostic::invalid_file(at, message).expected("the manifest the base record was made of")
    };
    if let Some(absent) = ids.iter().find(|id| !base.run.samples.contains_key(**id)) {
        let message = format!("{absent}: the base record never ran the sample");
        return Err(refuse(message, &base.record.join(RUN)));
    }
    if let Some(left) = base.records.keys().find(|id| !ids.contains(id.as_str())) {
        return Err(refuse(
            format!("{left}: the manifest leaves out a sample the base record measured"),
            path,
        ));
    }
    Ok(())
}

/// Runs the mutations of `plan` against `base`, with `settings` and `lab`.
///
/// # Errors
/// An invalid diagnostic when the run's or builders' folder lies in the
/// base tree or record, the evaluator lies in a tree it builds, `MUT`
/// holds another run's plan or results, a builder's clone is not the base
/// tree's commit, or a binary prepared or drew as another tree's build;
/// one when the run was stopped (the same command resumes it); as the lab
/// and the readers and writers of the run's files.
pub fn run(
    base: &Base,
    settings: &Settings,
    planned: &MutatePlan,
    lab: &dyn Lab,
    watch: Watch<'_>,
) -> Result<MutateReport> {
    let out = folder(&settings.out)?;
    let work = folder(&settings.work)?;
    let record =
        fs::canonicalize(&base.record).map_err(|e| Diagnostic::io("resolve", &base.record, &e))?;
    let clones: Vec<PathBuf> = (0..settings.builders.max(1))
        .map(|at| Builder::tree_in(&work, at))
        .collect();
    for (named, dir) in [("run's", &out), ("builders'", &work)] {
        let inside = std::iter::once(base.tree.root())
            .chain([record.as_path()])
            .chain(clones.iter().map(PathBuf::as_path))
            .any(|tree| dir.starts_with(tree));
        if inside {
            return Err(Diagnostic::invalid_file(
                dir,
                format!(
                    "the {named} folder lies in the base tree, the record or a builder's clone"
                ),
            )
            .expected("folders apart from the base tree, the record and the builders' clones"));
        }
    }
    check_manifest(&settings.manifest, base)?;
    let plan_file = out.join(PLAN);
    match plan_file.exists() {
        true => {
            let found: MutatePlan = read_json(&plan_file, PLAN_FORM)?;
            if found != *planned {
                return Err(Diagnostic::invalid_file(
                    &plan_file,
                    "the folder holds the plan of another mutation run",
                )
                .expected("an empty folder, or this run's plan: the same base, evaluator build (its rules and operators), coverage, manifest and its bytes, seed, count, name frames, draw threads, memory and prepare limit, which give the same mutations and cover set"));
            }
        }
        false => write_json(&plan_file, planned)?,
    }
    let mut results = done(&out, planned)?;
    let pending: VecDeque<usize> = (0..planned.mutations.len())
        .filter(|at| !results.contains_key(at))
        .collect();
    let resumed = results.len();
    write_outputs(&out, planned, &results)?;
    if !pending.is_empty() {
        let count = settings.builders.clamp(1, pending.len());
        let builders = (0..count)
            .map(|at| Builder::new(base, &work, at))
            .collect::<Result<Vec<_>>>()?;
        let exe = std::env::current_exe().map_err(|e| {
            Diagnostic::new(Kind::Io, format!("cannot find the evaluator's binary: {e}"))
        })?;
        let trees: Vec<&Tree> = std::iter::once(&base.tree)
            .chain(builders.iter().map(|b| &b.checkout))
            .collect();
        outside(&exe, &trees)?;
        let judge = Judge {
            base,
            settings,
            plan: planned,
            costs: base.costs(),
            out: &out,
            lab,
        };
        judge.all(&builders, pending, &mut results, resumed, watch)?;
    }
    write_outputs(&out, planned, &results)?;
    Ok(MutateReport::of(planned, results.values()))
}

/// The accepted form of a plan.
const PLAN_FORM: &str = "a mutation run's plan, `nakkash.MutatePlan.1`";

/// The accepted form of a mutation's result.
const RESULT_FORM: &str = "a mutation's result, `nakkash.Mutation.1`";

/// `dir`, made if needed, with links resolved.
fn folder(dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))?;
    fs::canonicalize(dir).map_err(|e| Diagnostic::io("resolve", dir, &e))
}

/// The file of the result of the mutation `index`, in the run's folder.
fn result_file(out: &Path, index: usize) -> PathBuf {
    out.join(RESULTS).join(format!("{index:04}.json"))
}

/// The results already written in `out`, by index: a file that does not
/// read is judged again.
///
/// # Errors
/// An invalid diagnostic when a result names another mutation than the
/// plan's at its index.
fn done(out: &Path, plan: &MutatePlan) -> Result<BTreeMap<usize, MutationResult>> {
    let mut results = BTreeMap::new();
    for (index, mutation) in plan.mutations.iter().enumerate() {
        let path = result_file(out, index);
        let Ok(result) = read_json::<MutationResult>(&path, RESULT_FORM) else {
            continue;
        };
        if result.schema != Schema::Mutation {
            continue;
        }
        if result.index != index || result.mutation != *mutation {
            return Err(Diagnostic::invalid_file(
                &path,
                "the result is of another mutation than the plan's",
            )
            .expected("results this run's plan made"));
        }
        results.insert(index, result);
    }
    Ok(results)
}

/// Writes the report and the escapes of `results`.
fn write_outputs(
    out: &Path,
    plan: &MutatePlan,
    results: &BTreeMap<usize, MutationResult>,
) -> Result<()> {
    write_json(&out.join(REPORT), &MutateReport::of(plan, results.values()))?;
    let escapes = Escapes {
        schema: Schema::Escapes,
        escapes: results
            .values()
            .flat_map(|r| r.escapes().to_vec())
            .collect(),
    };
    write_json(&out.join(ESCAPES), &escapes)
}

/// A builder: a clone of the base tree and the folders of its build,
/// plans, hashes and logs.
struct Builder {
    /// The clone, clean at the base commit.
    checkout: Tree,
    /// Its target folder.
    target: PathBuf,
    /// The target folder of its builds by the comparison's recipe.
    compiled: PathBuf,
    /// Where the binary prepares the samples.
    plans: PathBuf,
    /// Where the draws write their hashes.
    hashes: PathBuf,
    /// Its children's logs, each mutation's over the one before.
    logs: PathBuf,
}

impl Builder {
    /// The builder `at` under `work`: a clone of the base tree, made when
    /// missing, then put at the base commit with every change of a run
    /// that stopped undone.
    fn new(base: &Base, work: &Path, at: usize) -> Result<Builder> {
        let tree = Builder::tree_in(work, at);
        let dir = work.join(format!("b{at}"));
        let commit = base.tree.commit();
        if !tree.join(".git").exists() {
            let _ = fs::remove_dir_all(&tree);
            fs::create_dir_all(&dir).map_err(|e| Diagnostic::io("create", &dir, &e))?;
            git(
                &dir,
                &["clone", "--quiet", "--shared", "--no-checkout"],
                &[base.tree.root().as_os_str(), tree.as_os_str()],
            )?;
        }
        git(
            &tree,
            &["checkout", "--quiet", "--force", "--detach", commit],
            &[],
        )?;
        git(&tree, &["clean", "-d", "-x", "--force", "--quiet"], &[])?;
        let checkout = Tree::base(&tree, &base.run.build)?;
        Ok(Builder {
            checkout,
            target: dir.join("target"),
            compiled: dir.join("compiled"),
            plans: dir.join("plans"),
            hashes: dir.join("hashes"),
            logs: dir.join("logs"),
        })
    }
}

impl Builder {
    /// The clone of the builder `at` under `work`.
    fn tree_in(work: &Path, at: usize) -> PathBuf {
        work.join(format!("b{at}")).join("tree")
    }
}

/// Runs `git args paths` in `dir`.
///
/// # Errors
/// An I/O diagnostic when git cannot be run or fails.
fn git(dir: &Path, args: &[&str], paths: &[&std::ffi::OsStr]) -> Result<()> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .args(paths)
        .output()
        .map_err(|e| Diagnostic::io("run git in", dir, &e))?;
    match output.status.success() {
        true => Ok(()),
        false => Err(Diagnostic::new(
            Kind::Io,
            format!(
                "`git {}` failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        )
        .at(Place::other(dir.display().to_string()))),
    }
}

/// What judging a mutation needs.
struct Judge<'a> {
    /// The base.
    base: &'a Base,
    /// The run's settings.
    settings: &'a Settings,
    /// The run's plan.
    plan: &'a MutatePlan,
    /// Each base frame's cost.
    costs: Costs,
    /// The run's folder.
    out: &'a Path,
    /// What builds, prepares and draws.
    lab: &'a dyn Lab,
}

/// What a builder sends when it has judged a mutation.
type Sent = (usize, Result<MutationResult>);

impl Judge<'_> {
    /// Judges the mutations `pending` with `builders`, each taking the next
    /// one when it is done, adding each result to `results` as it comes
    /// and writing the report again. A builder whose judging fails stops
    /// the others taking more; the first failure is returned once they
    /// are done.
    fn all(
        &self,
        builders: &[Builder],
        pending: VecDeque<usize>,
        results: &mut BTreeMap<usize, MutationResult>,
        resumed: usize,
        watch: Watch<'_>,
    ) -> Result<()> {
        let total = self.plan.mutations.len();
        let queue = Mutex::new(pending);
        let halt = AtomicBool::new(false);
        let (sender, judged) = mpsc::channel::<Sent>();
        let start = Instant::now();
        let mut failure = None;
        thread::scope(|scope| {
            for builder in builders {
                let (sender, queue, halt) = (sender.clone(), &queue, &halt);
                let stop = watch.stop;
                scope.spawn(move || {
                    loop {
                        if stop.load(Ordering::SeqCst) || halt.load(Ordering::SeqCst) {
                            break;
                        }
                        let next = queue
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .pop_front();
                        let Some(index) = next else {
                            break;
                        };
                        let result = self.one(builder, index).and_then(|result| {
                            write_json(&result_file(self.out, index), &result)?;
                            Ok(result)
                        });
                        let failed = result.is_err();
                        let _ = sender.send((index, result));
                        if failed {
                            break;
                        }
                    }
                });
            }
            drop(sender);
            let mut printed = Instant::now();
            let mut now_done = 0;
            loop {
                match judged.recv_timeout(Duration::from_millis(100)) {
                    Ok((_, Ok(result))) => {
                        now_done += 1;
                        results.insert(result.index, result);
                        if let Err(error) = write_outputs(self.out, self.plan, results) {
                            halt.store(true, Ordering::SeqCst);
                            failure.get_or_insert(error);
                        }
                    }
                    Ok((index, Err(error))) => {
                        halt.store(true, Ordering::SeqCst);
                        let _ = writeln!(watch.progress, "mutation {index} failed: {error}");
                        failure.get_or_insert(error);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if printed.elapsed() >= watch.every {
                    printed = Instant::now();
                    let line = progress(results, total, resumed, now_done, start.elapsed());
                    let _ = writeln!(watch.progress, "{line}");
                }
            }
            let line = progress(results, total, resumed, now_done, start.elapsed());
            let _ = writeln!(watch.progress, "{line}");
        });
        if watch.stop.load(Ordering::SeqCst) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("stopped: {} of {total} mutations judged", results.len()),
            )
            .expected("the same command again, which resumes where this run stopped"));
        }
        failure.map_or(Ok(()), Err)
    }

    /// Judges the mutation `index` in `builder`'s clone.
    /// The clone is checked clean at the base commit first, and the file
    /// is put back after, however the judging ended: a file that cannot be
    /// put back fails the mutation.
    fn one(&self, builder: &Builder, index: usize) -> Result<MutationResult> {
        let mutation = &self.plan.mutations[index];
        Tree::base(builder.checkout.root(), &self.base.run.build)?;
        let file = (mutation.edits.first())
            .map(|edit| edit.file.under(builder.checkout.root()))
            .ok_or_else(|| Diagnostic::new(Kind::Invalid, "a mutation with no edit"))?;
        let text = fs::read_to_string(&file).map_err(|e| Diagnostic::io("read", &file, &e))?;
        let mutated = apply(&text, &mutation.edits)?;
        fs::write(&file, mutated).map_err(|e| Diagnostic::io("write", &file, &e))?;
        let judged = self.mutated(builder, index);
        let restored = fs::write(&file, &text).map_err(|e| Diagnostic::io("put back", &file, &e));
        restored.and(judged)
    }

    /// Judges the mutation `index`, applied in `builder`'s clone.
    fn mutated(&self, builder: &Builder, index: usize) -> Result<MutationResult> {
        let mutation = &self.plan.mutations[index];
        let started = Instant::now();
        let log = builder.logs.join("build.log");
        let built = self
            .lab
            .build(builder.checkout.root(), &builder.target, &log)?;
        let build_s = started.elapsed().as_secs_f64();
        let outcome = match built {
            None => {
                let kept = self.out.join(LOGS).join(format!("{index:04}-build.log"));
                fs::create_dir_all(self.out.join(LOGS))
                    .and_then(|()| fs::copy(&log, &kept).map(|_| ()))
                    .map_err(|e| Diagnostic::io("keep", &log, &e))?;
                Outcome::Unbuilt
            }
            Some(binary) => Outcome::Built(Box::new(self.judge(builder, index, &binary)?)),
        };
        Ok(MutationResult {
            schema: Schema::Mutation,
            index,
            mutation: mutation.clone(),
            build_s,
            outcome,
        })
    }

    /// Judges the mutation `index`, built as `binary` in `builder`'s
    /// clone: its change, selection, draws and escapes.
    fn judge(&self, builder: &Builder, index: usize, binary: &Path) -> Result<Judgement> {
        let started = Instant::now();
        let mutation = &self.plan.mutations[index];
        let base = self.base;
        let candidate = Tree::candidate(builder.checkout.root())?;
        let side = Side::read(candidate.root(), base.side.roots.clone())?;
        let known = Known::of(&base.run.platform);
        let change = Change::of(&base.side, &side, &self.settings.rules, known)?;
        let affected = match &self.settings.compiled {
            None => Affected::of(&change.verdict, &base.side.index, &base.table),
            Some(compiled) => {
                let base_code = Compiled::read(&compiled.file)?;
                base_code.of_tree(&base.tree)?;
                let candidate_code = self.lab.compile(candidate.root(), &builder.compiled)?;
                let table = crate::compiled::Table::compiled()?;
                let rules = &self.settings.rules;
                let index = &base.side.index;
                let verdict = &change.verdict;
                (select::compiled::affected(
                    verdict,
                    &base_code,
                    &candidate_code,
                    index,
                    &base.table,
                    CoverageSource::Counters,
                    rules,
                    &table,
                ))
                .0
            }
        };
        empty_folder(&builder.plans)?;
        empty_folder(&builder.hashes)?;
        let prepare =
            (self.lab).prepare(binary, &builder.plans, &builder.logs.join("prepare.log"))?;
        let plans = plans(&builder.plans, &candidate)?;
        self.judged_by_base(&plans, &builder.plans)?;
        let selected = frames::select(
            &base.records,
            &base.covered,
            &plans,
            &affected,
            Policy::Whole,
        );
        let reasons: BTreeMap<FrameRef, &Reason> = (selected.iter())
            .flat_map(|(sample, frames)| {
                frames.iter().map(move |frame| {
                    let at = FrameRef {
                        sample: sample.clone(),
                        index: frame.index,
                    };
                    (at, &frame.reason)
                })
            })
            .collect();
        let names = names(&change);
        let audit_seed = Draw(self.plan.seed ^ (index as u64).wrapping_mul(GOLDEN)).next();
        let picked = self.pick(&reasons, &plans, &names, audit_seed);
        let drawn = self.draw(builder, binary, &candidate, &plans, &picked.frames)?;
        let rules = rules_of(&change.verdict);
        let mut killed = prepare == Ended::RanPast;
        let unprepared: Vec<String> = (base.records.keys())
            .filter(|id| !plans.contains_key(*id))
            .cloned()
            .collect();
        killed |= !unprepared.is_empty();
        let mut frames_drawn = Vec::with_capacity(picked.frames.len());
        let mut escapes = Vec::new();
        for (at, why) in &picked.frames {
            let reason = reasons.get(at).map_or(Reason::Sample, |r| (*r).clone());
            let outcome = drawn.get(at).cloned().unwrap_or(Drawn::Failed);
            let same = outcome == Drawn::Same;
            match reason.affected() {
                true => killed |= !same,
                false if !same => escapes.push(Escape {
                    mutation: index,
                    operator: mutation.operator,
                    package: mutation.package.clone(),
                    file: mutation.edits[0].file.clone(),
                    line: mutation.line,
                    frame: at.clone(),
                    rules: rules.clone(),
                    drawn: outcome.clone(),
                }),
                false => {}
            }
            frames_drawn.push(FrameDrawn {
                frame: at.clone(),
                why: why.iter().copied().collect(),
                reason,
                drawn: outcome,
            });
        }
        Ok(Judgement {
            verdict: Judged::of(&change.verdict),
            rules,
            prepare,
            unprepared,
            frames: reasons.len(),
            affected: reasons.values().filter(|r| r.affected()).count(),
            names: names.into_iter().collect(),
            name_frames_left_out: picked.names_left_out,
            audit_seed,
            drawn: frames_drawn,
            killed,
            escapes,
            judge_s: started.elapsed().as_secs_f64(),
        })
    }

    /// Whether the base judges every plan: each made on the base record's
    /// platform, of a sample the base record measured.
    ///
    /// # Errors
    /// An invalid diagnostic at the first plan that is not.
    fn judged_by_base(&self, plans: &BTreeMap<String, FramePlan>, dir: &Path) -> Result<()> {
        for (id, plan) in plans {
            let folder = dir.join(id);
            if !self.base.records.contains_key(id) {
                return Err(Diagnostic::invalid_file(
                    &folder,
                    format!("{id}: the base record failed the sample, and the mutated binary prepares it"),
                )
                .expected("a base record that measured every sample the binary prepares; record it again"));
            }
            if let Some(why) = self.base.run.platform.unlike(&plan.platform) {
                return Err(Diagnostic::invalid_file(
                    &folder,
                    format!("the plan was made on another platform than the base record's: {why}"),
                )
                .expected("plans made on the base record's platform"));
            }
        }
        Ok(())
    }

    /// The frames to draw for a mutation whose selection gave `reasons`,
    /// with the candidate's `plans`, editing items of `names`, with the
    /// audit sample drawn from `seed`.
    fn pick(
        &self,
        reasons: &BTreeMap<FrameRef, &Reason>,
        plans: &BTreeMap<String, FramePlan>,
        names: &BTreeSet<String>,
        seed: u64,
    ) -> Picked {
        let unaffected: Vec<&FrameRef> = (reasons.iter())
            .filter(|(_, reason)| !reason.affected())
            .map(|(at, _)| at)
            .collect();
        let mut frames: BTreeMap<FrameRef, BTreeSet<Why>> = BTreeMap::new();
        let mut add = |at: &FrameRef, why: Why| {
            frames.entry(at.clone()).or_default().insert(why);
        };
        let is_unaffected = |at: &FrameRef| reasons.get(at).is_some_and(|r| !r.affected());
        for at in (self.plan.cover_set.iter()).filter(|at| is_unaffected(at)) {
            add(at, Why::Cover);
        }
        let ids = self.named_functions(names);
        let mut named: Vec<&FrameRef> = (unaffected.iter().copied())
            .filter(|at| !ids.is_empty() && self.ran_any(at, &ids))
            .collect();
        self.cheapest_first(&mut named);
        let names_left_out = named.len().saturating_sub(self.settings.name_frames);
        for at in named.into_iter().take(self.settings.name_frames) {
            add(at, Why::Name);
        }
        let pool: Vec<&FrameRef> = (unaffected.iter().copied())
            .filter(|at| !frames.contains_key(*at))
            .collect();
        for at in audit(pool, unaffected.len(), seed) {
            frames.entry(at.clone()).or_default().insert(Why::Audit);
        }
        let mut affected: Vec<&FrameRef> = (reasons.iter())
            .filter(|(at, reason)| reason.affected() && self.drawable(at, plans))
            .map(|(at, _)| at)
            .collect();
        self.cheapest_first(&mut affected);
        for at in affected.into_iter().take(AFFECTED) {
            frames.entry(at.clone()).or_default().insert(Why::Affected);
        }
        Picked {
            frames,
            names_left_out,
        }
    }

    /// Whether the frame `at` can be drawn and compared: the candidate
    /// prepared its sample, and the base record has the frame.
    fn drawable(&self, at: &FrameRef, plans: &BTreeMap<String, FramePlan>) -> bool {
        let recorded = (self.base.records.get(&at.sample)).and_then(|r| r.frames.get(at.index));
        let planned = (plans.get(&at.sample)).and_then(|p| p.frames.get(at.index));
        recorded.is_some() && planned.is_some()
    }

    /// `frames` sorted by their base cost, then sample and index.
    fn cheapest_first(&self, frames: &mut [&FrameRef]) {
        frames.sort_by(|a, b| {
            (cost_of(&self.costs, a).total_cmp(&cost_of(&self.costs, b))).then_with(|| a.cmp(b))
        });
    }

    /// The base functions within the base's functions named `names`.
    fn named_functions(&self, names: &BTreeSet<String>) -> BTreeSet<FnId> {
        let index = &self.base.side.index;
        let places = (index.items.iter())
            .filter(|item| matches!(item.kind, ItemKind::Fn | ItemKind::ConstFn))
            .filter(|item| (item.key.path.name.as_ref()).is_some_and(|name| names.contains(name)))
            .map(|item| (&item.file, item.lines));
        spans::functions(places, &self.base.table)
    }

    /// Whether the frame `at` ran any of `ids`, under any condition or
    /// phase; a frame without coverage counts as having run them.
    fn ran_any(&self, at: &FrameRef, ids: &BTreeSet<FnId>) -> bool {
        let Some(frame) = (self.base.covered.get(&at.sample)).and_then(|f| f.get(at.index)) else {
            return true;
        };
        (frame.conditions.iter())
            .flat_map(|phases| [&phases.prepare, &phases.draw])
            .any(|ran| {
                ids.iter()
                    .any(|id| ran.0.binary_search_by_key(id, |(at, _)| *at).is_ok())
            })
    }

    /// Draws `frames` with `binary`, a build of `candidate`, from its
    /// `plans`: one process per sample, then each frame alone when that
    /// process did not end well, so a frame that fails or runs past its
    /// limit is told from those beside it.
    fn draw(
        &self,
        builder: &Builder,
        binary: &Path,
        candidate: &Tree,
        plans: &BTreeMap<String, FramePlan>,
        frames: &BTreeMap<FrameRef, BTreeSet<Why>>,
    ) -> Result<BTreeMap<FrameRef, Drawn>> {
        let mut by_sample: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for at in frames.keys() {
            by_sample.entry(&at.sample).or_default().push(at.index);
        }
        let mut drawn = BTreeMap::new();
        for (sample, indices) in by_sample {
            let (Some(plan), Some(record)) = (plans.get(sample), self.base.records.get(sample))
            else {
                for index in indices {
                    let at = FrameRef {
                        sample: sample.to_owned(),
                        index,
                    };
                    drawn.insert(at, Drawn::Failed);
                }
                continue;
            };
            let sample_draw = SampleDraw {
                lab: self.lab,
                builder,
                binary,
                candidate,
                plan,
                record,
                platform: &self.base.run.platform,
                scale: self.base.run.threads as f64 / self.settings.draw_threads.max(1) as f64,
            };
            let together = sample_draw.frames(&indices)?;
            for (index, outcome) in indices.iter().zip(together) {
                let outcome = match outcome {
                    Some(outcome) => outcome,
                    None => sample_draw
                        .frames(&[*index])?
                        .remove(0)
                        .unwrap_or(Drawn::Failed),
                };
                let at = FrameRef {
                    sample: sample.to_owned(),
                    index: *index,
                };
                drawn.insert(at, outcome);
            }
        }
        Ok(drawn)
    }
}

/// The multiplier that spreads a mutation's index over a seed.
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// The frames picked for a mutation.
struct Picked {
    /// Each frame, with why it is drawn.
    frames: BTreeMap<FrameRef, BTreeSet<Why>>,
    /// The unaffected frames of the names left out.
    names_left_out: usize,
}

/// The audit sample of a mutation with `unaffected` unaffected frames:
/// [`AUDIT_RATE`] of them, rounded up, at least [`AUDIT_MIN`], drawn from
/// `pool` (those not drawn already) by a generator seeded with `seed`;
/// all of `pool` when it holds fewer.
pub fn audit(mut pool: Vec<&FrameRef>, unaffected: usize, seed: u64) -> Vec<&FrameRef> {
    let share = (unaffected as f64 * AUDIT_RATE).ceil() as usize;
    let count = share.max(AUDIT_MIN).min(pool.len());
    Draw(seed).shuffle(&mut pool);
    pool.truncate(count);
    pool
}

/// The names of the items a change edits, adds or removes.
fn names(change: &Change) -> BTreeSet<String> {
    (change.items.items.iter())
        .flat_map(|item| item.sides())
        .filter_map(|item| item.key.path.name.clone())
        .collect()
}

/// `dir`, made empty.
fn empty_folder(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Diagnostic::io("remove", dir, &e)),
    }
    fs::create_dir_all(dir).map_err(|e| Diagnostic::io("create", dir, &e))
}

/// Drawing frames of one prepared sample.
struct SampleDraw<'a> {
    /// What draws.
    lab: &'a dyn Lab,
    /// The builder whose folders it uses.
    builder: &'a Builder,
    /// The binary.
    binary: &'a Path,
    /// The tree it was built from.
    candidate: &'a Tree,
    /// The sample's plan.
    plan: &'a FramePlan,
    /// Its base record.
    record: &'a SampleRecord,
    /// The base record's platform.
    platform: &'a Platform,
    /// The base record's threads over the draw's, which scales recorded
    /// times.
    scale: f64,
}

impl SampleDraw<'_> {
    /// Draws `indices` in one process: each frame's outcome, or none for
    /// all when the process did not end well.
    ///
    /// # Errors
    /// An invalid diagnostic when the hashes are another build's, sample's,
    /// scene's or replay's; as the lab and the hashes' reader.
    fn frames(&self, indices: &[usize]) -> Result<Vec<Option<Drawn>>> {
        let sample = &self.plan.sample;
        let file = self.builder.hashes.join(format!("{sample}.json"));
        let log = self.builder.logs.join(format!("draw-{sample}.log"));
        let predicted: f64 = (indices.iter())
            .filter_map(|index| self.record.frames.get(*index))
            .map(|frame| frame_s(frame) * self.scale)
            .sum();
        let limit = Duration::try_from_secs_f64(predicted * DRAW_FACTOR)
            .unwrap_or(Duration::ZERO)
            .saturating_add(DRAW_FLOOR);
        let dir = self.builder.plans.join(sample);
        let ended = self
            .lab
            .draw(self.binary, &dir, indices, &file, &log, limit)?;
        let single = indices.len() == 1;
        match (ended, single) {
            (Ended::Succeeded, _) => {}
            (Ended::Failed, true) => return Ok(vec![Some(Drawn::Failed)]),
            (Ended::RanPast, true) => return Ok(vec![Some(Drawn::RanPast)]),
            (_, false) => return Ok(vec![None; indices.len()]),
        }
        let hashes = FrameHashes::read(&file)?;
        self.candidate.binary_matches(&hashes.build)?;
        if let Some(why) = self.platform.unlike(&hashes.platform) {
            return Err(Diagnostic::invalid_file(
                &file,
                format!("the frames were drawn on another platform than the base record's: {why}"),
            )
            .expected("frames drawn on the base record's platform"));
        }
        if (hashes.sample.as_str(), hashes.scene, hashes.replay)
            != (sample.as_str(), self.plan.scene, self.plan.replay)
        {
            return Err(Diagnostic::invalid_file(
                &file,
                format!(
                    "the hashes are of the sample {} or another scene or replay",
                    hashes.sample
                ),
            )
            .expected("the hashes of the prepared sample drawn"));
        }
        let by_index: BTreeMap<usize, &DrawnFrame> = hashes
            .frames
            .iter()
            .map(|frame| (frame.index, frame))
            .collect();
        Ok((indices.iter())
            .map(|index| {
                let drew = by_index.get(index);
                let recorded = self.record.frames.get(*index);
                Some(match (drew, recorded) {
                    (Some(drew), Some(recorded)) => compare(drew, recorded),
                    _ => Drawn::Failed,
                })
            })
            .collect())
    }
}

/// How `drew` compares with `recorded`.
fn compare(drew: &DrawnFrame, recorded: &FrameRecord) -> Drawn {
    let ids = drew.identities;
    let fields = [
        (ids.ours != recorded.ours, Field::Ours),
        (ids.bare != recorded.bare, Field::Bare),
        (ids.shown != recorded.shown, Field::Shown),
        (drew.ours_pixels != recorded.ours_pixels, Field::OursPixels),
        (drew.coverage != recorded.coverage, Field::Coverage),
        (drew.shown_mask != recorded.shown_mask, Field::ShownMask),
    ];
    let differs: Vec<Field> = (fields.into_iter())
        .filter_map(|(differs, field)| differs.then_some(field))
        .collect();
    match differs.is_empty() {
        true => Drawn::Same,
        false => Drawn::Differs(differs),
    }
}

/// The progress line: mutations judged of `total` (`resumed` from before),
/// what came of them, the time so far and an estimate of the time left
/// from the `now_done` judged in `elapsed`.
fn progress(
    results: &BTreeMap<usize, MutationResult>,
    total: usize,
    resumed: usize,
    now_done: usize,
    elapsed: Duration,
) -> String {
    let mut counts = Counts::default();
    for result in results.values() {
        counts.add(result);
    }
    let left = total.saturating_sub(results.len());
    let eta = match now_done {
        0 => "eta unknown".to_owned(),
        n => {
            let per = elapsed.as_secs_f64() / n as f64;
            let eta = Duration::try_from_secs_f64(per * left as f64).unwrap_or(Duration::ZERO);
            format!("eta {}", clock(eta))
        }
    };
    let resumed = match resumed {
        0 => String::new(),
        n => format!(" ({n} resumed)"),
    };
    format!(
        "mutations {}/{total}{resumed}: built {}, unbuilt {}, killed {}, escapes {}; {}, {eta}",
        results.len(),
        counts.built,
        counts.unbuilt,
        counts.killed,
        counts.escapes,
        clock(elapsed)
    )
}

/// `time` as `1h 02m 03s`, `2m 03s` or `3s`.
fn clock(time: Duration) -> String {
    let s = time.as_secs();
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, s) => format!("{h}h {m:02}m {s:02}s"),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/mutate/harness.rs"]
mod tests;
