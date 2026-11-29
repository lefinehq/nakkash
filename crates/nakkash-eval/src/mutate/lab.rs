//! What a mutation run asks of the machine ([`Lab`]): build a mutated
//! tree, prepare the manifest's samples with the binary built, and draw
//! frames of a prepared sample into a hashes file. [`Processes`] does it
//! with cargo and the built `nakkash`; tests put a stub in its place.
//!
//! Each child runs in a process group of its own ([`run_child`]), waited
//! on by the thread that started it, so a signal reaches only a group
//! whose leader it has not reaped. A child past its time limit, or one
//! running when the evaluator is asked to stop, has its group asked to
//! stop, then killed after a grace period.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_machine::process::{Signal, signal_group};
use serde::{Deserialize, Serialize};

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
    /// How long a prepare may take.
    pub prepare_limit: Duration,
    /// Set when the run must stop.
    pub stop: &'a AtomicBool,
}

impl Lab for Processes<'_> {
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
        let child = Spawn {
            argv: &argv,
            dir: Some(tree),
            env: &[(OsString::from("CARGO_TARGET_DIR"), target.into())],
            unset: UNSET,
            log,
        };
        let binary = target.join("release").join(BINARY);
        match run_child(&child, None, self.stop)? {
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
            "fidelity".into(),
            self.manifest.clone().into(),
            "--prepare".into(),
            plans.into(),
        ];
        let child = Spawn {
            argv: &argv,
            dir: None,
            env: &[],
            unset: &[],
            log,
        };
        run_child(&child, Some(self.prepare_limit), self.stop)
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
            "frames".into(),
            sample.into(),
            "--frames".into(),
            listed.join(",").into(),
            "--hashes".into(),
            file.into(),
        ];
        let child = Spawn {
            argv: &argv,
            dir: None,
            env: &[],
            unset: &[],
            log,
        };
        run_child(&child, Some(limit), self.stop)
    }
}

/// A child to start.
pub struct Spawn<'a> {
    /// The program and its arguments.
    pub argv: &'a [OsString],
    /// The folder it runs in; the evaluator's when none.
    pub dir: Option<&'a Path>,
    /// Variables set in its environment.
    pub env: &'a [(OsString, OsString)],
    /// Variables taken out of its environment.
    pub unset: &'a [&'a str],
    /// Where what it prints, stdout and stderr, goes.
    pub log: &'a Path,
}

/// How often a running child is looked at.
const POLL: Duration = Duration::from_millis(50);

/// How long a child asked to stop may take before its group is killed.
const GRACE: Duration = Duration::from_secs(10);

/// Runs `spawn` in a process group of its own until it exits, runs past
/// `limit`, or `stop` is set.
///
/// # Errors
/// An I/O diagnostic when its log cannot be made or it cannot be started
/// or waited for; an invalid one when `stop` was set, once its group has
/// exited.
pub fn run_child(spawn: &Spawn<'_>, limit: Option<Duration>, stop: &AtomicBool) -> Result<Ended> {
    if let Some(folder) = spawn.log.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
    }
    let log = File::create(spawn.log).map_err(|e| Diagnostic::io("create", spawn.log, &e))?;
    let err = log
        .try_clone()
        .map_err(|e| Diagnostic::io("open", spawn.log, &e))?;
    let (program, args) = spawn
        .argv
        .split_first()
        .ok_or_else(|| Diagnostic::new(Kind::Invalid, "a child with no program"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(spawn.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .process_group(0);
    for name in spawn.unset {
        command.env_remove(name);
    }
    if let Some(dir) = spawn.dir {
        command.current_dir(dir);
    }
    let mut child = command
        .spawn()
        .map_err(|e| Diagnostic::io("start", Path::new(program), &e))?;
    let started = Instant::now();
    loop {
        let waited = child.try_wait();
        match waited.map_err(|e| Diagnostic::io("wait for", Path::new(program), &e))? {
            Some(status) if status.success() => return Ok(Ended::Succeeded),
            Some(_) => return Ok(Ended::Failed),
            None => {}
        }
        if stop.load(Ordering::SeqCst) {
            end(&mut child);
            return Err(Diagnostic::new(Kind::Invalid, "stopped")
                .expected("the same command again, which resumes where this run stopped"));
        }
        if limit.is_some_and(|limit| started.elapsed() > limit) {
            end(&mut child);
            return Ok(Ended::RanPast);
        }
        thread::sleep(POLL);
    }
}

/// Asks `child`'s group to stop, kills it after [`GRACE`], and reaps the
/// child. Its group is signalled only while the child is not reaped, from
/// the one thread that waits on it, so its id is still the child's.
fn end(child: &mut Child) {
    let group = child.id();
    let _ = signal_group(group, Signal::Terminate);
    let asked = Instant::now();
    while asked.elapsed() < GRACE {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(POLL);
    }
    let _ = signal_group(group, Signal::Kill);
    let _ = child.wait();
}

#[cfg(test)]
#[path = "../../tests/unit/mutate/lab.rs"]
mod tests;
