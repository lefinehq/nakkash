//! What a mutation run asks of the machine ([`Lab`]): build a mutated
//! tree, prepare the manifest's samples with the binary built, and draw
//! frames of a prepared sample into a hashes file. [`Processes`] does it
//! with cargo and the built `nakkash`; tests put a stub in its place.
//!
//! Each child is one job of the crate's runner ([`crate::jobs`]), run
//! alone ([`run_one`]): in a process group of its own, stopped by the
//! evaluator's interrupt, and, past its wall time, asked to stop, then
//! killed after the runner's grace. A build runs in its clone with the
//! flags of another build taken out of its environment.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};

use crate::compiled::Compiled;
use crate::compiled::recipe::{Build, CompileArgs};
use crate::jobs::{self, Job, Limits, Policy, Start, Stopped, Watch};
use crate::source::crates::BINARY;

/// How a child ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ended {
    /// It exited with success.
    Succeeded,
    /// It exited otherwise, or was killed by a signal it did not get from
    /// the evaluator.
    Failed,
    /// It ran past its time limit and was stopped.
    RanPast,
}

/// What a mutation run asks of the machine.
pub trait Lab: Sync {
    /// Builds the tree at `tree` into the target folder `target`, writing
    /// what the build prints to `log`: the binary, or none when the tree
    /// does not build.
    ///
    /// # Errors
    /// An I/O diagnostic when the build cannot be run; an invalid one when
    /// the run is stopped.
    fn build(&self, tree: &Path, target: &Path, log: &Path) -> Result<Option<PathBuf>>;

    /// Builds the tree at `tree` by the comparison's recipe into the target
    /// folder `target` and reads its compiled code
    /// ([`crate::compiled::recipe::compile`]); a lab that compiles nothing
    /// refuses.
    ///
    /// # Errors
    /// As [`crate::compiled::recipe::compile`]; an invalid diagnostic from
    /// a lab that compiles nothing.
    fn compile(&self, tree: &Path, target: &Path) -> Result<Compiled> {
        let _ = (tree, target);
        Err(Diagnostic::new(Kind::Invalid, "this lab compiles no tree")
            .expected("a run without compiled files"))
    }

    /// Prepares the manifest's samples with `bin` into `plans`, a folder
    /// per sample (`fidelity --prepare`). A sample that fails is a folder
    /// without a plan; how the process ended is returned, not an error.
    ///
    /// # Errors
    /// As [`Lab::build`].
    fn prepare(&self, bin: &Path, plans: &Path, log: &Path) -> Result<Ended>;

    /// Draws the frames `frames` of the prepared sample in `sample` with
    /// `bin`, writing their hashes to `file` (`frames --hashes`), within
    /// `limit`.
    ///
    /// # Errors
    /// As [`Lab::build`].
    fn draw(
        &self,
        bin: &Path,
        sample: &Path,
        frames: &[usize],
        file: &Path,
        log: &Path,
        limit: Duration,
    ) -> Result<Ended>;
}

/// The variables a plain build must not see: flags of another build, such
/// as coverage counters.
const UNSET: &[&str] = &[
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_BUILD_RUSTFLAGS",
];

/// The package the binary is built from.
const PACKAGE: &str = "nakkash-cli";

/// The [`Lab`] of this machine: cargo builds, the built binary prepares
/// and draws.
pub struct Processes<'a> {
    /// The cargo program.
    pub cargo: OsString,
    /// The manifest the base record was made of.
    pub manifest: PathBuf,
    /// The threads each prepare and draw runs on.
    pub threads: usize,
    /// The memory each child may use, in MiB: the budget a prepare or draw
    /// is given (`--mem-mib`), and the cap it runs within.
    pub mem_mib: u64,
    /// How long a prepare may take.
    pub prepare_limit: Duration,
    /// A compiler cache the recipe's builds compile through.
    pub cache: Option<PathBuf>,
    /// Set when the run must stop.
    pub stop: &'a AtomicBool,
}

impl Lab for Processes<'_> {
    fn compile(&self, tree: &Path, target: &Path) -> Result<Compiled> {
        crate::compiled::recipe::compile(&CompileArgs {
            tree: tree.to_path_buf(),
            target: target.to_path_buf(),
            cache: self.cache.clone(),
            jobs: self.threads,
            mem_mib: self.mem_mib,
            build: Build::Plain,
            binary: None,
        })
    }

    fn build(&self, tree: &Path, target: &Path, log: &Path) -> Result<Option<PathBuf>> {
        let argv: Vec<OsString> = [
            self.cargo.as_os_str(),
            OsStr::new("build"),
            OsStr::new("--release"),
            OsStr::new("--locked"),
            OsStr::new("-p"),
            OsStr::new(PACKAGE),
        ]
        .map(OsStr::to_owned)
        .to_vec();
        let build = Job {
            env: vec![(OsString::from("CARGO_TARGET_DIR"), target.into())],
            dir: Some(tree.to_path_buf()),
            unset: UNSET.iter().map(OsString::from).collect(),
            ..job("build", argv, log, None)
        };
        let binary = target.join("release").join(BINARY);
        match run_one(build, self.mem_mib, self.stop)? {
            Ended::Succeeded if binary.is_file() => Ok(Some(binary)),
            Ended::Succeeded => Err(Diagnostic::io(
                "find",
                &binary,
                &std::io::Error::from(std::io::ErrorKind::NotFound),
            )),
            Ended::Failed | Ended::RanPast => Ok(None),
        }
    }

    fn prepare(&self, bin: &Path, plans: &Path, log: &Path) -> Result<Ended> {
        let argv: Vec<OsString> = vec![
            bin.into(),
            "--threads".into(),
            self.threads.to_string().into(),
            "--mem-mib".into(),
            self.mem_mib.to_string().into(),
            "fidelity".into(),
            self.manifest.clone().into(),
            "--prepare".into(),
            plans.into(),
        ];
        let prepare = job("prepare", argv, log, Some(self.prepare_limit));
        run_one(prepare, self.mem_mib, self.stop)
    }

    fn draw(
        &self,
        bin: &Path,
        sample: &Path,
        frames: &[usize],
        file: &Path,
        log: &Path,
        limit: Duration,
    ) -> Result<Ended> {
        let listed: Vec<String> = frames.iter().map(usize::to_string).collect();
        let argv: Vec<OsString> = vec![
            bin.into(),
            "--threads".into(),
            self.threads.to_string().into(),
            "--mem-mib".into(),
            self.mem_mib.to_string().into(),
            "frames".into(),
            sample.into(),
            "--frames".into(),
            listed.join(",").into(),
            "--hashes".into(),
            file.into(),
        ];
        run_one(job("draw", argv, log, Some(limit)), self.mem_mib, self.stop)
    }
}

/// How long a child asked to stop may take before its group is killed:
/// within the 10 s the render machine's queue gives a stopped job before
/// it kills it.
const GRACE: Duration = Duration::from_secs(5);

/// Runs `job` alone through the crate's runner, within `mem_mib` MiB (its
/// predicted peak and the run's cap), stopped when `stop` is set: how it
/// ended. Its output is not read for a resume: each call runs
/// it again.
///
/// # Errors
/// An I/O diagnostic when its log cannot be made or it cannot be started
/// or waited for; an invalid one when `stop` was set, once its group has
/// exited.
pub fn run_one(job: Job, mem_mib: u64, stop: &AtomicBool) -> Result<Ended> {
    let job = Job {
        peak_mib: mem_mib,
        ..job
    };
    let policy = Policy {
        slots: 1,
        threads_cap: None,
        mem_cap_mib: mem_mib,
        floor_mib: 0,
        fail_fast: false,
        halt: false,
        start: Start::AsGiven,
    };
    let mut quiet = std::io::sink();
    let watch = Watch {
        stop,
        memory: &jobs::machine_memory,
        every: Duration::MAX,
        progress: &mut quiet,
        grace: GRACE,
        settle: Duration::ZERO,
        resident: &nakkash_machine::resident_of,
    };
    let id = job.id.clone();
    let outcomes = jobs::run_with(vec![job], &policy, |_| Ok(false), &jobs::no_finish(), watch)?;
    let outcome = (outcomes.into_iter().next())
        .ok_or_else(|| Diagnostic::new(Kind::Invalid, format!("the job {id} did not run")))?;
    Ok(match outcome.stopped {
        Some(Stopped::TimedOut) => Ended::RanPast,
        Some(Stopped::OverMemory | Stopped::Halted) => Ended::Failed,
        None if outcome.status.success() => Ended::Succeeded,
        None => Ended::Failed,
    })
}

/// A job of `argv` named `id`, its log `log`, within `limit`.
fn job(id: &str, argv: Vec<OsString>, log: &Path, limit: Option<Duration>) -> Job {
    Job {
        id: id.to_owned(),
        argv,
        env: Vec::new(),
        cost: 1.0,
        // Run alone (`run_one`): its threads hold no other job back.
        threads: 1,
        peak_mib: 0,
        output: log.to_path_buf(),
        log: log.to_path_buf(),
        limits: Limits {
            wall_s: limit.map(|limit| limit.as_secs_f64()),
            resident_mib: None,
        },
        dir: None,
        unset: Vec::new(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/mutate/lab.rs"]
mod tests;
