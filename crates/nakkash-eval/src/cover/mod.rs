//! `nakkash-eval cover`: which functions each frame of a base record runs,
//! under every run condition (design §4 P4).
//!
//! `nakkash-eval cover --bin COV_BIN --record R --tree T --out R/coverage
//! --profile-tools DIR --slots N --mem-cap-gib G [--production-threads P]
//! [--phases]`:
//!
//! 1. **Provenance.** `R/run.json` names the base build; `T` must be a
//!    clean checkout at its commit, every sample's record must be that
//!    build's, and the evaluator must lie outside `T`.
//! 2. **Table.** The coverage tool exports `COV_BIN`'s coverage map with
//!    an empty profile; its functions under `T` are the table every frame
//!    is matched against.
//! 3. **Jobs.** One fresh process per (sample, frame, condition), the run
//!    conditions of the compiled rules, longest first by the record's draw
//!    times ([`crate::jobs`]): `COV_BIN` draws the frame from its record
//!    with its counters on, into a work folder of its own. Each job's
//!    finish step ([`frame`]) checks the frame's identities and hashes
//!    against the record's: a frame the instrumented build draws otherwise
//!    refuses the coverage record, naming the frame. A job whose result is
//!    written is not run again.
//! 4. **Record.** Each sample's frames are written to `<id>.lz4`, the
//!    history of what they cost to `R/history.json`, then `coverage.json`
//!    last ([`store`]); the job results are removed.

pub mod frame;
pub mod store;

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use nakkash_engine::record::{Build, FidelityRun, SampleRecord, SampleRun, read_sample};
use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::Serialize;

use self::frame::{DRAW, DRAWS, Finisher, FrameJob, PHASES, check_frame};
use self::store::{Coverage, CoverageSchema, FrameCoverage, JobResult};
use crate::history::{History, SampleHistory};
use crate::jobs::{self, Finish, Job, Outcome, Policy};
use crate::profile::export;
use crate::profile::table::FunctionTable;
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
    /// The production thread count; the machine's default when none.
    pub production_threads: Option<NonZero<usize>>,
    /// Whether each frame's counters are split at its lists (`frames
    /// --phases`, a binary built with `--cfg nakkash_coverage`).
    pub phases: bool,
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
}

/// One sample of the base record: its id and record.
struct Sample {
    id: String,
    record: SampleRecord,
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
    if let Ok(done) = Coverage::read(&args.out) {
        if !same_code(&done.base, &run.build) || done.conditions != rules.condition {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the folder holds the coverage of another base record or other run conditions",
            )
            .at(Place::other(args.out.display().to_string()))
            .expected("an empty coverage folder, or this record's"));
        }
        return Ok(CoverReport {
            out: args.out.clone(),
            samples: done.samples.len(),
            frames,
            jobs: jobs_count,
            drawn: 0,
            functions: done.table.functions().len(),
        });
    }
    let table = Arc::new(table(args, tree.root())?);
    let functions = table.functions().len();
    let planned = plan(args, &samples, &rules.condition, production);
    let finisher = Arc::new(Finisher {
        table: Arc::clone(&table),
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
        mem_cap_mib: args.mem_cap_gib.saturating_mul(1024),
        floor_mib: FLOOR_MIB,
        fail_fast: true,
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
    })
}

/// The measured samples of `run`, each with its record from `dir`, which
/// must be the run's build's.
fn samples(dir: &Path, run: &FidelityRun) -> Result<Vec<Sample>> {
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

/// The function table of `args.bin`, built from the tree at `root`: its
/// coverage map exported with an empty profile. A table left by a run
/// that stopped must be the same, or its job results are another
/// binary's.
fn table(args: &CoverArgs, root: &Path) -> Result<FunctionTable> {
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
    let table = FunctionTable::from_export(&exported, root)?;
    let kept = args.out.join(TABLE);
    match fs::read(&kept) {
        Ok(bytes) => match serde_json::from_slice::<FunctionTable>(&bytes) {
            Ok(before) if before == table => Ok(table),
            _ => Err(Diagnostic::new(
                Kind::Invalid,
                "the coverage under way was taken with another binary",
            )
            .at(Place::other(kept.display().to_string()))
            .expected("the binary the stopped run began with, or an empty coverage folder")),
        },
        Err(_) => {
            let bytes = serde_json::to_vec(&table)
                .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
            store::write_whole(&kept, &bytes)?;
            Ok(table)
        }
    }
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
                    env: vec![("LLVM_PROFILE_FILE".into(), work.join(DRAW).into())],
                    cost: ms / 1000.0,
                    peak_mib: peak_mib(condition, threads),
                    output: output.clone(),
                    log: work.join("log.txt"),
                };
                let frame_job = FrameJob {
                    sample: sample.id.clone(),
                    record: folder.clone(),
                    index: frame.index,
                    condition,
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
                if result.frame.index != recorded.index
                    || result.condition != condition
                    || result.sample != sample.id
                {
                    return Err(Diagnostic::new(
                        Kind::Invalid,
                        "the job result is of another frame or condition",
                    )
                    .at(Place::other(path.display().to_string())));
                }
                if condition.mem_mib == MemMib::Default {
                    let threads = condition.thread_count(production).get();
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
    for leftover in [JOBS, WORK, TABLE] {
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
mod tests;
