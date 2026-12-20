//! `nakkash-eval cover`: which functions each frame of a base record runs,
//! under every run condition (design §4 P4).
//!
//! `nakkash-eval cover --bin COV_BIN --record R --tree T --out R/coverage
//! --profile-tools DIR --slots N --mem-cap-gib G [--threads-cap N]
//! [--production-threads P] [--phases]`:
//!
//! 1. **Provenance.** `R/run.json` names the base build; `T` must be a
//!    clean checkout at its commit, every sample's record must be that
//!    build's, and the evaluator must lie outside `T`.
//! 2. **Table.** The coverage tool exports `COV_BIN`'s coverage map with
//!    an empty profile; its functions under `T` are the table every frame
//!    is matched against, pinned to what a run of `COV_BIN --version`
//!    counts. A counted symbol the map does not name must be of a crate
//!    outside the tree's (`cargo metadata`'s closure of the binary): such
//!    symbols are counted and reported ([`crate::profile::table`]).
//! 3. **Jobs.** One fresh process per (sample, frame, condition), the run
//!    conditions of the compiled rules, longest first by the record's draw
//!    times, each counting its condition's threads against the threads
//!    cap ([`crate::jobs`]): `COV_BIN` draws the frame from its record
//!    with its counters on, into a work folder of its own. Each job's
//!    finish step ([`frame`]) checks the frame's identities and hashes
//!    against the record's: a frame the instrumented build draws otherwise
//!    refuses the coverage record, naming the frame. A job whose result is
//!    written is not run again.
//!
//! 4. **Record.** Each sample's frames are written to `<id>.lz4`, the
//!    history of what they cost to `R/history.json`, then `coverage.json`
//!    last ([`store`]); the job results are removed.
//!
//! With `--flags` (D109) `COV_BIN` is a flag build (`compile --flags
//! --binary`): the table is its symbols that hold flags, read from the PC
//! table a run of `COV_BIN --version` writes; each job's runtime writes its
//! set flags in place of a profile, and no profile tools are read. Such a
//! binary names no commit of its own (the recipe's wrapper gives the
//! variables naming the build one value), so `--compiled`, the compiled
//! file of the same build, ties it to `T` ([`tied`]): a flag build of the
//! record's commit with no changes, whose linked binary has `COV_BIN`'s
//! content hash. Its frames then name that unidentified build, and are
//! still checked against the record bit for bit.

pub mod frame;
pub mod store;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::num::NonZero;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use nakkash_engine::record::{Build, FidelityRun, Hex128, SampleRecord, SampleRun, read_sample};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use nakkash_profile::export;
use nakkash_profile::text::Counted;
use serde::{Deserialize, Serialize};

use self::frame::{DRAW, DRAWS, Finisher, FrameJob, PHASES, check_frame};
use self::store::{Coverage, CoverageSchema, CoverageSource, FrameCoverage, JobResult};
use crate::compiled::flags::{self, FlagTable};
use crate::compiled::{Compiled, binary_hash, recipe};
use crate::history::{History, SampleHistory};
use crate::jobs::{self, Finish, Job, Outcome, Policy};
use crate::profile::table::{Function, FunctionTable, Roots, Unmapped};
use crate::rules::{Condition, MemMib, Rules};
use crate::trees::{Tree, outside};

/// The run report of a base record, in the record's folder.
pub const RUN: &str = "run.json";

/// The folder of the samples' records, in the record's folder.
pub const FIDELITY: &str = "fidelity";

/// The coverage tool, in the tools folder.
const COV: &str = "llvm-cov";

/// The least memory the system must still be able to give once a frame
/// job has its peak: 1 GiB.
const FLOOR_MIB: u64 = 1024;

/// The most a frame job writes into its drawn frames: 1 GiB, far above
/// one frame's files.
const FRAME_CAP_GIB: &str = "1";

/// What `cover` takes.
#[derive(Debug, Clone)]
pub struct CoverArgs {
    /// The binary built from the base tree with coverage counters.
    pub bin: PathBuf,
    /// The base record's folder: `run.json`, `fidelity/<id>/`.
    pub record: PathBuf,
    /// The base tree.
    pub tree: PathBuf,
    /// Where the coverage record goes.
    pub out: PathBuf,
    /// The folder holding the profile and coverage tools.
    pub profile_tools: PathBuf,
    /// The most frame jobs at once.
    pub slots: usize,
    /// The most the running jobs' predicted peaks may sum to, in GiB.
    pub mem_cap_gib: u64,
    /// The most threads the running jobs may draw on together; the slots
    /// times the widest job's threads when none.
    pub threads_cap: Option<NonZero<usize>>,
    /// The production thread count; the machine's default when none.
    pub production_threads: Option<NonZero<usize>>,
    /// Whether each frame's counters are split at its lists (`frames
    /// --phases`, a binary built with `--cfg nakkash_coverage`).
    pub phases: bool,
    /// Cargo's home the binary's dependencies were built from; `CARGO_HOME`,
    /// else `~/.cargo`, when none.
    pub cargo_home: Option<PathBuf>,
    /// Whether `bin` is a flag build (D109, `compile --flags --binary`)
    /// rather than a counter build: each frame's atoms are read from its
    /// set flags, and the profile tools are not used.
    pub flags: bool,
    /// The flag build's compiled file (`compile --flags --binary --out`),
    /// which ties `bin` to the base tree ([`tied`]); required with
    /// `flags`.
    pub compiled: Option<PathBuf>,
}

/// The settings a coverage record is taken with: a run that resumes, or
/// finds a record already taken, must have the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The base record's build.
    pub base: Build,
    /// The run conditions.
    pub conditions: Vec<Condition>,
    /// The production thread count.
    pub production_threads: usize,
    /// Whether the counters are split at the lists.
    pub phases: bool,
    /// The samples covered, by id.
    pub samples: Vec<String>,
    /// What the binary keeps of what ran.
    #[serde(default, skip_serializing_if = "CoverageSource::is_counters")]
    pub source: CoverageSource,
}

/// What a coverage run under way keeps beside its job results: its
/// settings and its table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnderWay {
    /// The run's settings.
    settings: Settings,
    /// The binary's table.
    table: FunctionTable,
}

/// What a `cover` run did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CoverReport {
    /// The coverage record's folder.
    pub out: PathBuf,
    /// The samples covered.
    pub samples: usize,
    /// Their frames.
    pub frames: usize,
    /// The frame jobs: frames times conditions.
    pub jobs: usize,
    /// The jobs this run drew; the others a run before it had.
    pub drawn: usize,
    /// The functions of the binary's table.
    pub functions: usize,
    /// The symbols a run of the binary counts of crates outside the tree
    /// that its coverage map does not name.
    pub unmapped: Unmapped,
}

/// One sample of the base record: its id and record.
pub(crate) struct Sample {
    /// The sample's id.
    pub(crate) id: String,
    /// Its record.
    pub(crate) record: SampleRecord,
}

/// Takes the coverage record of `args.record`.
///
/// # Errors
/// An invalid diagnostic when the base tree, a sample's record or the
/// binary is not the base record's, or a frame draws other bits than its
/// record (named); as the job runner, the tools and the readers. Nothing
/// is written into `coverage.json` then, and the job results already
/// written are kept for a run that resumes.
pub fn cover(args: &CoverArgs) -> Result<CoverReport> {
    let run = FidelityRun::read(&args.record.join(RUN))?;
    let tree = Tree::base(&args.tree, &run.build)?;
    let exe = std::env::current_exe().map_err(|e| {
        Diagnostic::new(Kind::Io, format!("cannot find the evaluator's binary: {e}"))
    })?;
    outside(&exe, &[&tree])?;
    let rules = Rules::compiled()?;
    let production = args
        .production_threads
        .map_or_else(nakkash_machine::default_threads, NonZero::get);
    let samples = samples(&args.record, &run)?;
    let frames = samples.iter().map(|s| s.record.frames.len()).sum();
    let jobs_count = frames * rules.condition.len();
    let settings = Settings {
        base: run.build.clone(),
        conditions: rules.condition.clone(),
        production_threads: production,
        phases: args.phases,
        samples: samples.iter().map(|s| s.id.clone()).collect(),
        source: source_of(args),
    };
    if let Ok(done) = Coverage::read(&args.out) {
        let taken = Settings {
            base: done.base.clone(),
            conditions: done.conditions.clone(),
            production_threads: done.production_threads,
            phases: done.phases,
            samples: done.samples.keys().cloned().collect(),
            source: done.source,
        };
        if taken != settings || done.platform.unlike(&run.platform).is_some() {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the folder holds a coverage record taken of another base record, platform or sample set, or with other conditions, production threads or phases",
            )
            .at(Place::other(args.out.display().to_string()))
            .expected("an empty coverage folder, or this record's, taken with these settings"));
        }
        return Ok(CoverReport {
            out: args.out.clone(),
            samples: done.samples.len(),
            frames,
            jobs: jobs_count,
            drawn: 0,
            functions: done.table.functions().len(),
            unmapped: done.table.unmapped().clone(),
        });
    }
    let drawn_by = match args.flags {
        true => flag_build(args, &run.build)?,
        false => run.build.clone(),
    };
    let flags = match args.flags {
        true => Some(Arc::new(flag_table(args)?)),
        false => None,
    };
    let table = Arc::new(table(args, tree.root(), &settings, flags.as_deref())?);
    let functions = table.functions().len();
    let planned = plan(args, &samples, &rules.condition, production);
    let finisher = Arc::new(Finisher {
        drawn_by,
        table: Arc::clone(&table),
        flags,
        tools: args.profile_tools.clone(),
        phases: args.phases,
    });
    let by_id: Arc<BTreeMap<String, FrameJob>> = Arc::new(
        planned
            .iter()
            .map(|(job, frame)| (job.id.clone(), frame.clone()))
            .collect(),
    );
    let finish: Finish = Arc::new(move |job: &Job| match by_id.get(&job.id) {
        Some(frame) => frame::finish(&finisher, frame),
        None => Err(Diagnostic::new(
            Kind::Invalid,
            format!("no frame job {}", job.id),
        )),
    });
    let policy = Policy {
        slots: args.slots,
        threads_cap: args.threads_cap,
        mem_cap_mib: args.mem_cap_gib.saturating_mul(1024),
        floor_mib: FLOOR_MIB,
        fail_fast: true,
        halt: false,
        start: jobs::Start::LongestFirst,
    };
    let jobs: Vec<Job> = planned.into_iter().map(|(job, _)| job).collect();
    let outcomes = jobs::run(
        jobs,
        &policy,
        |job| Ok(JobResult::read(&job.output).is_ok()),
        &finish,
    )?;
    if let Some(failed) = outcomes.iter().find(|o| !o.succeeded()) {
        return Err(job_failed(args, failed));
    }
    assemble(args, &run, &samples, &rules.condition, production, &table)?;
    Ok(CoverReport {
        out: args.out.clone(),
        samples: samples.len(),
        frames,
        jobs: jobs_count,
        drawn: outcomes.len(),
        functions,
        unmapped: table.unmapped().clone(),
    })
}

/// The measured samples of `run`, each with its record from `dir`, which
/// must be the run's build's.
pub(crate) fn samples(dir: &Path, run: &FidelityRun) -> Result<Vec<Sample>> {
    let measured =
        (run.samples.iter()).filter(|(_, sample)| matches!(sample, SampleRun::Measured { .. }));
    measured
        .map(|(id, _)| {
            let folder = dir.join(FIDELITY).join(id);
            let record = read_sample(&folder)?;
            let refuse = |message: String| {
                Diagnostic::new(Kind::Invalid, message)
                    .at(Place::other(folder.display().to_string()))
                    .expected("the record the base run made of the sample")
            };
            if record.sample != *id {
                return Err(refuse(format!(
                    "the record is of the sample {}, not {id}",
                    record.sample
                )));
            }
            if !same_code(&record.build, &run.build) {
                return Err(refuse(format!(
                    "the record was made by another build than the run's of {id}"
                )));
            }
            Ok(Sample {
                id: id.clone(),
                record,
            })
        })
        .collect()
}

/// Whether two builds name the same code: commit and changes.
fn same_code(one: &Build, other: &Build) -> bool {
    (one.commit.as_ref(), one.tree) == (other.commit.as_ref(), other.tree)
}

/// The layout of a toolchain's tool folder below its sysroot, `<host>`
/// being any one folder.
const TOOLS_LAYOUT: [Option<&str>; 4] = [Some("lib"), Some("rustlib"), None, Some("bin")];

/// The roots the files of `args.bin`'s coverage map may lie in: the base
/// tree at `root` (with links resolved, and as `args.tree` gave it); the
/// toolchain whose tools `args.profile_tools` holds and the folder its own
/// sources are named under (`/rustc`); and cargo's home.
///
/// # Errors
/// An I/O diagnostic when the tools' folder cannot be resolved; an invalid
/// one, at it, when it is not a toolchain's `lib/rustlib/<host>/bin`, whose
/// sysroot is four folders up; an invalid one when cargo's home is not
/// known.
fn roots(args: &CoverArgs, root: &Path) -> Result<Roots> {
    let tools = fs::canonicalize(&args.profile_tools)
        .map_err(|e| Diagnostic::io("resolve", &args.profile_tools, &e))?;
    let sysroot = sysroot(&tools)?;
    let cargo_home = (args.cargo_home.clone())
        .or_else(|| std::env::var_os("CARGO_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cargo")))
        .ok_or_else(|| {
            Diagnostic::new(Kind::Invalid, "cargo's home is not known")
                .expected("`--cargo-home DIR`, or `CARGO_HOME` or `HOME` set")
        })?;
    let toolchain = vec![PathBuf::from("/rustc"), sysroot];
    let given =
        std::path::absolute(&args.tree).map_err(|e| Diagnostic::io("resolve", &args.tree, &e))?;
    Ok(Roots {
        tree: root.to_path_buf(),
        given,
        toolchain,
        cargo_home,
    })
}

/// The sysroot of the toolchain whose tool folder is `tools`, with links
/// resolved: four folders up from `lib/rustlib/<host>/bin`.
///
/// # Errors
/// An invalid diagnostic at `tools` when it is not laid out so.
fn sysroot(tools: &Path) -> Result<PathBuf> {
    let mut parts: Vec<Option<&str>> = tools
        .components()
        .rev()
        .take(TOOLS_LAYOUT.len())
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    parts.reverse();
    let laid_out = parts.len() == TOOLS_LAYOUT.len()
        && (parts.iter().zip(TOOLS_LAYOUT)).all(|(part, layout)| match (part, layout) {
            (Some(part), Some(layout)) => *part == layout,
            (Some(_), None) => true,
            (None, _) => false,
        });
    match (laid_out, tools.ancestors().nth(TOOLS_LAYOUT.len())) {
        (true, Some(sysroot)) => Ok(sysroot.to_path_buf()),
        _ => Err(Diagnostic::new(
            Kind::Invalid,
            "the profile tools are not in a toolchain's tool folder",
        )
        .at(Place::other(tools.display().to_string()))
        .expected(
            "the toolchain's `lib/rustlib/<host>/bin` folder, below the sysroot `rustc --print sysroot` names",
        )),
    }
}

/// The profile `args.bin` writes when it does no work (`--version`): every
/// function compiled into it, each counted, which pins the table.
fn baseline(args: &CoverArgs) -> Result<Vec<Counted>> {
    let path = args.out.join(BASELINE);
    fs::create_dir_all(&args.out).map_err(|e| Diagnostic::io("create", &args.out, &e))?;
    let _ = fs::remove_file(&path);
    let status = Command::new(&args.bin)
        .arg("--version")
        .env("LLVM_PROFILE_FILE", &path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(|e| Diagnostic::io("run", &args.bin, &e))?;
    if !status.success() {
        let message = format!("`{} --version` exited with {status}", args.bin.display());
        return Err(Diagnostic::new(Kind::Io, message));
    }
    let counted = nakkash_profile::merge::merged(
        &args.profile_tools,
        &path,
        nakkash_profile::merge::Functions::All,
    )?;
    fs::remove_file(&path).map_err(|e| Diagnostic::io("remove", &path, &e))?;
    Ok(counted)
}

/// The function table of `args.bin`, built from the tree at `root`: its
/// coverage map exported with an empty profile, pinned to what a run of it
/// counts, the tree's crates named by the closure of its `nakkash` binary.
/// The table must hold functions of the workspace's crates (any function
/// of the tree, for a tree without `crates/`). A table left by a
/// run that stopped must be the same, with the same `settings`, or its job
/// results are another binary's or other settings'.
/// The counter build's table: its coverage map's functions of the tree.
///
/// # Errors
/// As [`table`].
fn counter_table(args: &CoverArgs, root: &Path) -> Result<FunctionTable> {
    let tool = args.profile_tools.join(COV);
    let mut child = Command::new(&tool)
        .args(["export", "-format=text", "-empty-profile"])
        .arg(&args.bin)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| Diagnostic::io("run", &tool, &e))?;
    let read = child.stdout.take().map(export::read).transpose();
    let status = child.wait().map_err(|e| Diagnostic::io("run", &tool, &e))?;
    let exported = match (read?, status.success()) {
        (Some(exported), true) => exported,
        _ => {
            let message = format!(
                "cannot export the coverage map of `{}`: {status}",
                args.bin.display()
            );
            return Err(Diagnostic::new(Kind::Io, message));
        }
    };
    let roots = roots(args, root)?;
    let crates: BTreeSet<String> = (crate::source::crates::closure(root)?.into_iter())
        .map(|root| root.krate)
        .collect();
    let table = FunctionTable::from_export(&exported, &roots, &baseline(args)?, &crates)?;
    let crates = root.join("crates").is_dir();
    let in_crates = |f: &Function| !crates || f.file.as_str().starts_with("crates/");
    if !table.functions().iter().any(in_crates) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "the coverage map of `{}` names no function of the tree's crates",
                args.bin.display()
            ),
        )
        .at(Place::other(root.display().to_string()))
        .expected("a binary built from this tree with coverage counters"));
    }
    Ok(table)
}

fn table(
    args: &CoverArgs,
    root: &Path,
    settings: &Settings,
    flags: Option<&FlagTable>,
) -> Result<FunctionTable> {
    let table = match flags {
        Some(flags) => FunctionTable::of_flags(&flags.names)?,
        None => counter_table(args, root)?,
    };
    let under_way = UnderWay {
        settings: settings.clone(),
        table,
    };
    let kept = args.out.join(TABLE);
    match fs::read(&kept) {
        Ok(bytes) => match serde_json::from_slice::<UnderWay>(&bytes) {
            Ok(before) if before == under_way => Ok(under_way.table),
            _ => Err(Diagnostic::new(
                Kind::Invalid,
                "the coverage under way was taken with another binary or other settings",
            )
            .at(Place::other(kept.display().to_string()))
            .expected(
                "the binary and settings the stopped run began with, or an empty coverage folder",
            )),
        },
        Err(_) => {
            let bytes = serde_json::to_vec(&under_way)
                .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
            store::write_whole(&kept, &bytes)?;
            Ok(under_way.table)
        }
    }
}

/// The profile of a run that does no work, in the coverage folder while it
/// is read.
const BASELINE: &str = "baseline.profraw";

/// The variable that names the file a flag build's runtime writes its set
/// flags to at exit.
const FLAGS_VARIABLE: &str = "NAKKASH_FLAGCOV_FILE";

/// The variable that names the file a flag build's runtime writes its PC
/// table to at exit.
const PCS_VARIABLE: &str = "NAKKASH_FLAGCOV_TABLE";

/// The PC table of the flag build, in the coverage folder while it is read.
const PCS: &str = "flags-pcs.bin";

/// What `args` covers with.
fn source_of(args: &CoverArgs) -> CoverageSource {
    match args.flags {
        true => CoverageSource::Flags,
        false => CoverageSource::Counters,
    }
}

/// The build a flag build's frames name, once its compiled file
/// (`args.compiled`) ties `args.bin` to the base record's tree
/// ([`tied`]).
///
/// # Errors
/// An invalid diagnostic when no compiled file is given; as
/// [`Compiled::read`], [`binary_hash`] and [`tied`].
fn flag_build(args: &CoverArgs, base: &Build) -> Result<Build> {
    let Some(path) = &args.compiled else {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "a flag coverage needs the flag build's compiled file",
        )
        .expected("`--compiled`, the file `compile --flags --binary` wrote with the binary"));
    };
    let compiled = Compiled::read(path)?;
    tied(&compiled, binary_hash(&args.bin)?, base)
        .map_err(|e| e.at(Place::other(path.display().to_string())))
}

/// The build the frames of a flag build name, once `compiled` ties the
/// binary whose content hash is `binary` to the tree of the base record
/// made by `base` (D109).
///
/// A flag build is compiled through the recipe's wrapper, which gives
/// every compilation one value for the variables naming the build (the
/// recipe's `same_env`), so that two trees' compiled code differs only
/// where their code does. That value names no commit, so the binary
/// reports none of its own: its frames name an unidentified build of the
/// release profile. What ties it to the base tree is its compiled file,
/// written by the same build: a flag build (its recipe), of the base
/// record's commit with no changes (its source), whose linked binary is
/// this one (its content hash). Each frame is still checked against the
/// record bit for bit.
///
/// # Errors
/// An invalid diagnostic when the compiled file is not of a flag build,
/// was compiled from another commit or a tree with changes, or linked
/// another binary, or none.
pub fn tied(compiled: &Compiled, binary: Hex128, base: &Build) -> Result<Build> {
    let refuse = |message: &str, expected: &str| {
        Err(Diagnostic::new(Kind::Invalid, message.to_owned()).expected(expected.to_owned()))
    };
    if compiled.recipe != recipe::recipe_hash(recipe::Build::Flags) {
        return refuse(
            "the compiled file is not of a flag build",
            "the compiled file of `compile --flags`",
        );
    }
    let source = &compiled.source;
    if base.tree.is_some()
        || source.changes.is_some()
        || base.commit.as_ref() != Some(&source.commit)
    {
        return refuse(
            "the flag build was compiled from another tree than the base record's",
            "a flag build of the base record's commit, with no changes",
        );
    }
    if compiled.binary != Some(binary) {
        return refuse(
            "the binary is not the one the flag build linked",
            "the binary `compile --flags --binary` wrote beside this compiled file",
        );
    }
    Ok(Build {
        commit: None,
        tree: None,
        profile: base.profile.clone(),
    })
}

/// The flag table of `args.bin`, a flag build (D109): its runtime writes
/// the PC table at the exit of a run that does no work (`--version`), and
/// each flag is named by the symbol of the binary that holds its block.
///
/// # Errors
/// An I/O diagnostic when the binary cannot run or its files be read; an
/// invalid one when it writes no table (not a flag build) or one that is
/// not its own ([`flags::table`]).
fn flag_table(args: &CoverArgs) -> Result<FlagTable> {
    fs::create_dir_all(&args.out).map_err(|e| Diagnostic::io("create", &args.out, &e))?;
    let path = args.out.join(PCS);
    let status = Command::new(&args.bin)
        .arg("--version")
        .env(PCS_VARIABLE, &path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(|e| Diagnostic::io("run", &args.bin, &e))?;
    let pcs = match (status.success(), fs::read(&path)) {
        (true, Ok(bytes)) => flags::read_pcs(&bytes)?,
        _ => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("`{} --version` wrote no PC table", args.bin.display()),
            )
            .expected("a flag build (`nakkash-eval compile --flags --binary`)"));
        }
    };
    fs::remove_file(&path).map_err(|e| Diagnostic::io("remove", &path, &e))?;
    let binary = fs::read(&args.bin).map_err(|e| Diagnostic::io("read", &args.bin, &e))?;
    flags::table(&binary, &pcs)
}

/// The table a coverage run under way keeps, in the coverage folder.
const TABLE: &str = "table.json";

/// The folder of the job results, in the coverage folder.
const JOBS: &str = "jobs";

/// The folder of the jobs' work folders, in the coverage folder.
const WORK: &str = "work";

/// The memory a frame job is predicted to peak at, in MiB: its budget.
fn peak_mib(condition: Condition, threads: usize) -> u64 {
    match condition.mem_mib {
        MemMib::Mib(mib) => mib.get(),
        MemMib::Default => nakkash_machine::default_budget(threads) / nakkash_machine::MIB,
    }
}

/// One job per frame of each sample and condition, with what its finish
/// step needs.
fn plan(
    args: &CoverArgs,
    samples: &[Sample],
    conditions: &[Condition],
    production: usize,
) -> Vec<(Job, FrameJob)> {
    let production = NonZero::new(production).unwrap_or(NonZero::<usize>::MIN);
    let mut planned = Vec::new();
    for sample in samples {
        let folder = args.record.join(FIDELITY).join(&sample.id);
        for frame in &sample.record.frames {
            let ms = frame.ms.draw + frame.ms.coverage + frame.ms.shown;
            for (at, &condition) in conditions.iter().enumerate() {
                let threads = condition.thread_count(production).get();
                let name = format!("{:05}-{at}", frame.index);
                let work = args.out.join(WORK).join(&sample.id).join(&name);
                let output = args
                    .out
                    .join(JOBS)
                    .join(&sample.id)
                    .join(format!("{name}.json.lz4"));
                let mut argv: Vec<std::ffi::OsString> = vec![
                    args.bin.clone().into(),
                    "--threads".into(),
                    threads.to_string().into(),
                ];
                if let MemMib::Mib(mib) = condition.mem_mib {
                    argv.extend(["--mem-mib".into(), mib.to_string().into()]);
                }
                argv.extend([
                    "frames".into(),
                    folder.clone().into(),
                    "--frames".into(),
                    frame.index.to_string().into(),
                    "--record".into(),
                    work.join(DRAWS).into(),
                    "--record-cap".into(),
                    FRAME_CAP_GIB.into(),
                ]);
                if args.phases {
                    argv.extend(["--phases".into(), work.join(PHASES).into()]);
                }
                let job = Job {
                    id: format!("{}/{}/{condition}", sample.id, frame.index),
                    argv,
                    env: vec![match args.flags {
                        true => (FLAGS_VARIABLE.into(), work.join(DRAW).into()),
                        false => ("LLVM_PROFILE_FILE".into(), work.join(DRAW).into()),
                    }],
                    cost: ms / 1000.0,
                    threads,
                    peak_mib: peak_mib(condition, threads),
                    output: output.clone(),
                    log: work.join("log.txt"),
                    limits: jobs::Limits::default(),
                    dir: None,
                    unset: Vec::new(),
                };
                let frame_job = FrameJob {
                    sample: sample.id.clone(),
                    record: folder.clone(),
                    index: frame.index,
                    condition,
                    threads,
                    mem_mib: match condition.mem_mib {
                        MemMib::Mib(mib) => Some(mib.get()),
                        MemMib::Default => None,
                    },
                    work,
                    output,
                };
                planned.push((job, frame_job));
            }
        }
    }
    planned
}

/// Why the frame job of `outcome` failed: its finish step's diagnostic,
/// or its exit, with its log.
fn job_failed(args: &CoverArgs, outcome: &Outcome) -> Diagnostic {
    match &outcome.error {
        Some(error) => error.clone(),
        None => Diagnostic::new(
            Kind::Invalid,
            format!(
                "the frame job {} exited with {}",
                outcome.job, outcome.status
            ),
        )
        .expected(format!(
            "a frame drawn by the instrumented binary; its output is in the job's log under `{}`",
            args.out.join(WORK).display()
        )),
    }
}

/// Writes each sample's coverage, the history and `coverage.json`, from
/// the job results, each checked against its record again; then removes
/// the job results.
fn assemble(
    args: &CoverArgs,
    run: &FidelityRun,
    samples: &[Sample],
    conditions: &[Condition],
    production: usize,
    table: &FunctionTable,
) -> Result<()> {
    let mut coverage = Coverage {
        schema: CoverageSchema::V1,
        base: run.build.clone(),
        platform: run.platform.clone(),
        conditions: conditions.to_vec(),
        production_threads: production,
        phases: args.phases,
        table: table.clone(),
        source: source_of(args),
        samples: BTreeMap::new(),
    };
    let mut history = History {
        instrumented: true,
        ..History::default()
    };
    let production = NonZero::new(production).unwrap_or(NonZero::<usize>::MIN);
    for sample in samples {
        let mut frames = Vec::with_capacity(sample.record.frames.len());
        let mut costs = SampleHistory::default();
        for recorded in &sample.record.frames {
            let mut phases = Vec::with_capacity(conditions.len());
            for (at, &condition) in conditions.iter().enumerate() {
                let path = args
                    .out
                    .join(JOBS)
                    .join(&sample.id)
                    .join(format!("{:05}-{at}.json.lz4", recorded.index));
                let result = JobResult::read(&path)?;
                check_frame(&sample.id, &sample.record, &result.frame, condition)?;
                let threads = condition.thread_count(production).get();
                let mem_mib = match condition.mem_mib {
                    MemMib::Mib(mib) => Some(mib.get()),
                    MemMib::Default => None,
                };
                let planned = (
                    sample.id.as_str(),
                    recorded.index,
                    condition,
                    threads,
                    mem_mib,
                    args.phases,
                );
                let found = (
                    result.sample.as_str(),
                    result.frame.index,
                    result.condition,
                    result.threads,
                    result.mem_mib,
                    result.phases_split,
                );
                if found != planned {
                    return Err(Diagnostic::new(Kind::Invalid, "the job result is of another frame, condition, thread count, budget or phase split than this run's")
                        .at(Place::other(path.display().to_string()))
                        .expected("job results of this run's settings, or an empty coverage folder"));
                }
                for phase in [&result.phases.prepare, &result.phases.draw] {
                    phase
                        .check(table.functions().len())
                        .map_err(|e| e.at(Place::other(path.display().to_string())))?;
                }
                if condition.mem_mib == MemMib::Default {
                    let peak = costs.peak_rss_mib.entry(threads).or_default();
                    *peak = (*peak).max(result.cost.max_rss_mib);
                    let core = costs.frame_core_s.entry(threads).or_default();
                    core.push(result.cost.user_s + result.cost.sys_s);
                    costs.budget_hit |= result.cost.budget_hits > 0;
                }
                phases.push(result.phases);
            }
            frames.push(FrameCoverage {
                index: recorded.index,
                conditions: phases,
            });
        }
        coverage.write_sample(&args.out, &sample.id, &frames)?;
        history.samples.insert(sample.id.clone(), costs);
    }
    history.write(&args.record)?;
    coverage.write(&args.out)?;
    for leftover in [JOBS, WORK, TABLE, BASELINE] {
        let path = args.out.join(leftover);
        let removed = match path.is_dir() {
            true => fs::remove_dir_all(&path),
            false => fs::remove_file(&path),
        };
        removed.or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(Diagnostic::io("remove", &path, &e)),
        })?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/cover/mod.rs"]
pub(crate) mod tests;
