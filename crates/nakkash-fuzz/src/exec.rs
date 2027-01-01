//! Where a probe runs: in this process, or in a child process of any
//! nakkash binary, alone, within a wall time and a resident memory.
//!
//! A child is `BIN [--threads N] [--mem-mib M] probe`, the request on its
//! stdin and its answer on its stdout, in a process group of its own. It
//! is watched while it runs: past its wall time, or holding more resident
//! memory than its limit, its group is killed, with whatever it started,
//! and the run says which limit stopped it. A child that exits
//! without an answer crashed: a signal, or an exit code with what it wrote
//! on stderr. Its stdout and stderr are read while it runs, so neither
//! pipe fills.
//!
//! In this process, [`crate::probe::observe`] runs directly: no limit can
//! hold it, and a crash that does not unwind ends the caller too. It is for
//! tests and for predicates that only read (a check's findings).

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_machine::process::{self, Signal};
use serde::{Deserialize, Serialize};

use crate::probe::{Observed, Request, observe};

/// The longest a watch sleeps between looks at a child.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// How a child process is bounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// The longest it may run, in milliseconds.
    pub wall_ms: u64,
    /// The most resident memory it may hold, in MiB.
    pub resident_mib: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            wall_ms: 60_000,
            resident_mib: 4096,
        }
    }
}

/// A nakkash binary and how its children are started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    /// The binary.
    pub bin: PathBuf,
    /// `--threads`, when given.
    pub threads: Option<usize>,
    /// `--mem-mib`, when given: the budget it draws within.
    pub mem_mib: Option<u64>,
    /// Variables set in its environment, besides this process's.
    pub env: Vec<(OsString, OsString)>,
    /// Its bounds.
    pub limits: Limits,
}

/// Where probes run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runner {
    /// In this process.
    InProcess,
    /// In a child of a binary.
    Child(Child),
}

/// Which limit stopped a child.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum Limit {
    /// Its wall time.
    Time,
    /// Its resident memory.
    Memory,
}

/// What became of a probe.
#[derive(Debug, Clone, PartialEq)]
pub enum Run {
    /// It answered.
    Observed(Observed),
    /// It ended without an answer.
    Crashed {
        /// Its exit code, when it exited.
        code: Option<i32>,
        /// The signal that ended it, when one did.
        signal: Option<i32>,
        /// The end of what it wrote on stderr.
        stderr: String,
    },
    /// A limit stopped it.
    Stopped(Limit),
    /// It could not be started, or its answer did not read.
    Failed(String),
}

/// What a child left: how it ended, and what it wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    /// How it ended, or the limit that stopped it.
    pub status: Result<ExitStatus, Limit>,
    /// What it wrote on stdout.
    pub stdout: Vec<u8>,
    /// What it wrote on stderr.
    pub stderr: Vec<u8>,
    /// How long it ran.
    pub elapsed: Duration,
    /// The most resident memory it was seen to hold, in bytes.
    pub peak: u64,
}

impl Runner {
    /// Runs a probe of `request`.
    pub fn probe(&self, request: &Request) -> Run {
        match self {
            Runner::InProcess => Run::Observed(observe(request)),
            Runner::Child(child) => child.probe(request),
        }
    }
}

impl Child {
    /// A child of `bin` with the default limits.
    pub fn of(bin: impl Into<PathBuf>) -> Child {
        Child {
            bin: bin.into(),
            threads: None,
            mem_mib: None,
            env: Vec::new(),
            limits: Limits::default(),
        }
    }

    /// The global options a child starts with.
    pub fn globals(&self) -> Vec<OsString> {
        let threads = self
            .threads
            .map(|t| ["--threads".into(), t.to_string().into()]);
        let mem = self
            .mem_mib
            .map(|m| ["--mem-mib".into(), m.to_string().into()]);
        threads.into_iter().chain(mem).flatten().collect()
    }

    /// Runs a probe of `request` in a child.
    pub fn probe(&self, request: &Request) -> Run {
        let input = match serde_json::to_vec(request) {
            Ok(input) => input,
            Err(e) => return Run::Failed(e.to_string()),
        };
        let args: Vec<OsString> = self.globals().into_iter().chain(["probe".into()]).collect();
        let exit = match self.run(&args, &input) {
            Ok(exit) => exit,
            Err(e) => return Run::Failed(e),
        };
        let status = match exit.status {
            Err(limit) => return Run::Stopped(limit),
            Ok(status) => status,
        };
        match (
            status.success(),
            serde_json::from_slice::<Observed>(&exit.stdout),
        ) {
            (true, Ok(observed)) => Run::Observed(observed),
            (true, Err(e)) => Run::Failed(format!("the probe's answer does not read: {e}")),
            (false, _) => Run::Crashed {
                code: status.code(),
                signal: signal(status),
                stderr: tail(&exit.stderr),
            },
        }
    }

    /// Runs `bin` with the global options then `args`, `input` on its
    /// stdin, within the limits.
    ///
    /// # Errors
    /// The reason, when it cannot be started.
    pub fn run(&self, args: &[OsString], input: &[u8]) -> Result<Exit, String> {
        let started = Instant::now();
        let mut command = Command::new(&self.bin);
        command
            .args(args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // A group of its own, which a limit stops whole: a process the
        // child started would otherwise outlive it holding its pipes, and
        // the run would wait for it, past the limit.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .spawn()
            .map_err(|e| format!("{}: {e}", self.bin.display()))?;
        let stdin = child.stdin.take();
        let feed = input.to_vec();
        let writer = thread::spawn(move || {
            if let Some(mut stdin) = stdin {
                // A child that exits before reading closes the pipe; what
                // it did is in its status.
                let _ = stdin.write_all(&feed);
            }
        });
        let readers = [
            child.stdout.take().map(drain),
            child.stderr.take().map(drain),
        ];
        let (status, peak) = watch(&mut child, self.limits, started);
        let _ = writer.join();
        let [stdout, stderr] =
            readers.map(|reader| reader.and_then(|r| r.join().ok()).unwrap_or_default());
        Ok(Exit {
            status,
            stdout,
            stderr,
            elapsed: started.elapsed(),
            peak,
        })
    }
}

/// Reads all of a pipe on a thread of its own.
fn drain(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let _ = pipe.read_to_end(&mut out);
        out
    })
}

/// Waits for `child`, looking at it ever less often up to [`LOOK_EVERY`],
/// and kills it past a limit; its status or the limit, and the most
/// resident memory seen.
fn watch(
    child: &mut std::process::Child,
    limits: Limits,
    started: Instant,
) -> (Result<ExitStatus, Limit>, u64) {
    let mut peak = 0;
    let mut pause = Duration::from_millis(1);
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return (Ok(status), peak);
        }
        let resident = nakkash_machine::resident_of(child.id()).unwrap_or(0);
        peak = peak.max(resident);
        let over = [
            (
                Limit::Time,
                started.elapsed() > Duration::from_millis(limits.wall_ms),
            ),
            (Limit::Memory, resident > limits.resident_mib << 20),
        ]
        .into_iter()
        .find_map(|(limit, past)| past.then_some(limit));
        if let Some(limit) = over {
            // The child is not reaped yet, so its group's id is still its
            // own; where groups cannot be signalled, the child alone stops.
            if process::signal_group(child.id(), Signal::Kill).is_err() {
                let _ = child.kill();
            }
            let _ = child.wait();
            return (Err(limit), peak);
        }
        thread::sleep(pause);
        pause = (pause * 2).min(LOOK_EVERY);
    }
}

/// The signal that ended a process, on systems that have them.
fn signal(status: ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    return std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

/// The last 2 KiB of what a process wrote, as text.
fn tail(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(2048);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/exec.rs"]
mod tests;
