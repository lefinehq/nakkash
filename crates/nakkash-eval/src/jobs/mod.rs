//! The job runner: child processes, longest first by predicted cost, as
//! many at once as the slots and the memory allow ([`admission`]), each in
//! a process group of its own and waited on by its process id.
//!
//! - **Resume.** A job whose output a caller's check finds complete is not
//!   run again, so a run stopped midway picks up where it was.
//! - **Stop.** When the stop flag is set (the evaluator catches its own
//!   interrupt, [`nakkash_machine::process::catch_stops`]), the runner
//!   signals its own children's groups, never another process, waits for
//!   them, and reports the run as stopped; their outputs are left as they
//!   are, for the check to judge on resume.
//! - **Progress.** Every interval it prints jobs done, core-seconds done
//!   and an estimate of the time left to stderr ([`progress`]).
//! - **Finish.** Once a child exits with success, a step of the caller's
//!   runs in the thread that waited on it ([`Finish`]), so work on a job's
//!   output (reading, checking, compressing it) runs in parallel too; its
//!   failure is the job's.
//! - **Cost.** Children write what they cost into their own outputs, so
//!   the runner reads no resource use.

pub mod admission;
pub mod progress;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_machine::process::{Signal, catch_stops, signal_group};

use self::admission::{Reading, Running};
use self::progress::Progress;

/// One child process to run.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// What the job is called in progress and outcomes; unique in a run.
    pub id: String,
    /// The program and its arguments.
    pub argv: Vec<OsString>,
    /// Variables set in its environment, besides the runner's own.
    pub env: Vec<(OsString, OsString)>,
    /// Its predicted cost, in core-seconds: longer jobs start first.
    pub cost: f64,
    /// Its predicted peak memory, in MiB.
    pub peak_mib: u64,
    /// What it writes, which the resume check reads.
    pub output: PathBuf,
    /// Where what it prints, stdout and stderr, goes.
    pub log: PathBuf,
}

/// How many jobs run at once, and within what memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// The most jobs running at once.
    pub slots: usize,
    /// The most the running jobs' predicted peaks may sum to, in MiB.
    pub mem_cap_mib: u64,
    /// The least memory the system must still be able to give, in MiB,
    /// once a starting job has its peak.
    pub floor_mib: u64,
    /// Whether a failed job stops new jobs from starting; those running
    /// finish.
    pub fail_fast: bool,
}

/// A job that ran to its end.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The job's id.
    pub job: String,
    /// How it exited.
    pub status: ExitStatus,
    /// Its wall time, in seconds, its finish step's included.
    pub wall_s: f64,
    /// Why its finish step failed, after the child exited with success.
    pub error: Option<Diagnostic>,
}

impl Outcome {
    /// Whether the job and its finish step succeeded.
    pub fn succeeded(&self) -> bool {
        self.status.success() && self.error.is_none()
    }
}

/// The caller's step for a job whose child exited with success, run in
/// the thread that waited on it.
pub type Finish = Arc<dyn Fn(&Job) -> Result<()> + Send + Sync>;

/// A finish step that does nothing.
pub fn no_finish() -> Finish {
    Arc::new(|_| Ok(()))
}

/// What a run reads and writes besides its jobs: when to stop, the
/// machine's memory, and where and how often progress goes.
pub struct Watch<'a> {
    /// Set when the run must stop.
    pub stop: &'a AtomicBool,
    /// Reads the machine's memory.
    pub memory: &'a dyn Fn() -> Reading,
    /// How often progress is printed.
    pub every: Duration,
    /// Where progress goes.
    pub progress: &'a mut dyn Write,
    /// How long stopped children may take to exit before they are killed.
    pub grace: Duration,
}

/// The memory this machine reports: what a new process could have, and
/// whether the system is pressed.
pub fn machine_memory() -> Reading {
    Reading {
        available_mib: nakkash_machine::available().map(|bytes| bytes / nakkash_machine::MIB),
        pressed: nakkash_machine::pressure() != nakkash_machine::Pressure::Normal,
    }
}

/// Runs `jobs` on this machine: stopped by the evaluator's own interrupt,
/// with its memory, printing progress to stderr every 10 s.
///
/// # Errors
/// As [`run_with`]; an I/O diagnostic when the interrupt cannot be
/// caught.
pub fn run(
    jobs: Vec<Job>,
    policy: &Policy,
    done: impl Fn(&Job) -> Result<bool>,
    finish: &Finish,
) -> Result<Vec<Outcome>> {
    let stop = catch_stops()
        .map_err(|e| Diagnostic::new(Kind::Io, format!("cannot catch interrupts: {e}")))?;
    let mut stderr = std::io::stderr();
    let watch = Watch {
        stop,
        memory: &machine_memory,
        every: Duration::from_secs(10),
        progress: &mut stderr,
        grace: Duration::from_secs(10),
    };
    run_with(jobs, policy, done, finish, watch)
}

/// A running child: its job and when it started.
struct Child {
    job: Job,
    group: u32,
    started: Instant,
}

/// What a waiting thread sends when its child exits: its group, how it
/// exited, and why its finish step failed.
type Exit = (u32, std::io::Result<ExitStatus>, Option<Diagnostic>);

/// Runs `jobs`: those `done` does not find complete, longest first, as
/// [`admission::next`] admits them, each in a process group of its own,
/// its stdout and stderr in its log, then `finish` for each that exited
/// with success. Returns how each job run ended, in the order they ended.
///
/// # Errors
/// What `done` returns; an I/O diagnostic when a log cannot be made or a
/// job cannot be started (the running ones are stopped first); an invalid
/// one, once every child has exited, when the stop flag was set.
pub fn run_with(
    jobs: Vec<Job>,
    policy: &Policy,
    done: impl Fn(&Job) -> Result<bool>,
    finish: &Finish,
    watch: Watch<'_>,
) -> Result<Vec<Outcome>> {
    let total = jobs.len();
    let mut pending = Vec::with_capacity(total);
    for job in jobs {
        if !done(&job)? {
            pending.push(job);
        }
    }
    admission::longest_first(&mut pending);
    let cost = pending.iter().map(|job| job.cost).sum();
    let mut progress = Progress::new(total, total - pending.len(), cost);
    let (sender, exits) = mpsc::channel::<Exit>();
    let mut running: Vec<Child> = Vec::new();
    let mut outcomes = Vec::with_capacity(pending.len());
    let start = Instant::now();
    let mut printed = start;
    let mut failed = false;
    loop {
        if watch.stop.load(Ordering::SeqCst) {
            stop_all(&running, &exits, watch.grace);
            return Err(stopped(&outcomes, running.len(), pending.len()));
        }
        loop {
            let now = Running {
                jobs: running.len(),
                peak_mib: running.iter().map(|c| c.job.peak_mib).sum(),
            };
            // After a failure, a run that fails fast starts nothing more.
            let admitted = match failed && policy.fail_fast {
                true => None,
                false => admission::next(&pending, now, policy, (watch.memory)()),
            };
            let Some(index) = admitted else {
                break;
            };
            let job = pending.remove(index);
            match start_job(job, &sender, finish) {
                Ok(child) => running.push(child),
                Err(error) => {
                    stop_all(&running, &exits, watch.grace);
                    return Err(error);
                }
            }
        }
        if running.is_empty() {
            break;
        }
        if let Ok((group, status, error)) = exits.recv_timeout(Duration::from_millis(100)) {
            let at = running.iter().position(|c| c.group == group);
            if let Some(child) = at.map(|at| running.swap_remove(at)) {
                let status = status.map_err(|e| {
                    Diagnostic::new(
                        Kind::Io,
                        format!("cannot wait for job {}: {e}", child.job.id),
                    )
                })?;
                let outcome = Outcome {
                    job: child.job.id,
                    status,
                    wall_s: child.started.elapsed().as_secs_f64(),
                    error,
                };
                failed |= !outcome.succeeded();
                progress.finish(child.job.cost);
                outcomes.push(outcome);
            }
        }
        if printed.elapsed() >= watch.every {
            printed = Instant::now();
            let _ = writeln!(watch.progress, "{}", progress.line(start.elapsed()));
        }
    }
    let _ = writeln!(watch.progress, "{}", progress.line(start.elapsed()));
    Ok(outcomes)
}

/// Starts `job` in a process group of its own, with a thread waiting on
/// it that runs `finish` when it exits with success, then sends its exit
/// to `sender`.
fn start_job(job: Job, sender: &mpsc::Sender<Exit>, finish: &Finish) -> Result<Child> {
    let log = open_log(&job.log)?;
    let err = log
        .try_clone()
        .map_err(|e| Diagnostic::io("open", &job.log, &e))?;
    let (program, args) = job
        .argv
        .split_first()
        .ok_or_else(|| Diagnostic::new(Kind::Invalid, format!("job {} has no program", job.id)))?;
    let mut child = Command::new(program)
        .args(args)
        .envs(job.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .process_group(0)
        .spawn()
        .map_err(|e| Diagnostic::io("start", Path::new(program), &e))?;
    let group = child.id();
    let sender = sender.clone();
    let (finish, waited) = (Arc::clone(finish), job.clone());
    thread::spawn(move || {
        let status = child.wait();
        let error = match &status {
            Ok(status) if status.success() => finish(&waited).err(),
            _ => None,
        };
        let _ = sender.send((group, status, error));
    });
    Ok(Child {
        job,
        group,
        started: Instant::now(),
    })
}

/// The log at `path`, made empty, its folder made first.
fn open_log(path: &Path) -> Result<File> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
    }
    File::create(path).map_err(|e| Diagnostic::io("create", path, &e))
}

/// Asks every running child's group to stop, then kills those still
/// running after `grace`, and waits until each has exited.
fn stop_all(running: &[Child], exits: &mpsc::Receiver<Exit>, grace: Duration) {
    let mut left: Vec<u32> = running.iter().map(|c| c.group).collect();
    for &group in &left {
        let _ = signal_group(group, Signal::Terminate);
    }
    let deadline = Instant::now() + grace;
    let mut killed = false;
    while !left.is_empty() {
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(50));
        match exits.recv_timeout(wait) {
            Ok((group, ..)) => left.retain(|&g| g != group),
            Err(mpsc::RecvTimeoutError::Timeout) if !killed => {
                killed = true;
                for &group in &left {
                    let _ = signal_group(group, Signal::Kill);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// The diagnostic of a run stopped with `outcomes` ended, `running` jobs
/// stopped and `pending` not started.
fn stopped(outcomes: &[Outcome], running: usize, pending: usize) -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        format!(
            "stopped: {} jobs ended, {running} stopped, {pending} not started",
            outcomes.len()
        ),
    )
    .expected("the same command again, which resumes where this run stopped")
}

#[cfg(test)]
#[path = "../../tests/unit/jobs/mod.rs"]
mod tests;
