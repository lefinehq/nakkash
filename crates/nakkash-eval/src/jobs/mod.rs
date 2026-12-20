//! The job runner: child processes, longest first by predicted cost, as
//! many at once as the slots, the threads cap and the memory allow
//! ([`admission`]), each in a process group of its own and waited on by
//! its process id.
//!
//! - **Resume.** A job whose output a caller's check finds complete is not
//!   run again, so a run stopped midway picks up where it was.
//! - **Stop.** When the stop flag is set (the evaluator catches its own
//!   interrupt, [`nakkash_machine::process::catch_stops`], and puts the
//!   signals' handling back when the run ends), the runner signals its own
//!   children's groups, never another process: a child's exit is waited
//!   for without reaping it ([`nakkash_machine::process::wait_exited`]),
//!   and it is reaped under a lock the signalling takes too, so a group is
//!   signalled only while its leader's id is still its own. It waits for
//!   them and their finish steps, a bounded time, and reports the run as
//!   stopped; their outputs are left as they are, for the check to judge
//!   on resume.
//! - **Progress.** Every interval it prints jobs done, core-seconds done
//!   and an estimate of the time left to stderr ([`progress`]).
//! - **Finish.** Once a child exits with success, a step of the caller's
//!   runs in the thread that waited on it ([`Finish`]), so work on a job's
//!   output (reading, checking, compressing it) runs in parallel too; its
//!   failure is the job's.
//! - **Memory.** A job just started has not reached its peak, so until it
//!   has run [`Watch::settle`] its predicted peak is taken off what the
//!   machine says it could still give ([`admission`]).
//! - **Threads.** Each job draws on its own threads, which count against
//!   the run's threads cap beside the running jobs'; with no cap given, it
//!   is the slots times the widest job's threads, so the slots alone
//!   decide. A job wider than the cap starts only when nothing runs.
//! - **Order.** Pending jobs start longest first by predicted cost, or in
//!   the order given ([`Start`]), each the first that fits.
//! - **Limits.** A job past its wall time or above its resident memory
//!   ([`Limits`]) is stopped as an interrupt stops jobs: its group is asked
//!   to stop, then killed after the grace. Its outcome says which limit
//!   stopped it ([`Stopped`]).
//! - **Halt.** A run that halts on a failure stops the jobs running when
//!   one fails, the same way, and starts no more.
//! - **Cost.** Children write what they cost into their own outputs, so
//!   the runner reads no resource use but each child's resident memory,
//!   against its limit.

pub mod admission;
pub mod progress;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::num::NonZero;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_machine::process::{Signal, catch_stops, signal_group, wait_exited};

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
    /// The threads it draws on, counted against the threads cap.
    pub threads: usize,
    /// Its predicted peak memory, in MiB.
    pub peak_mib: u64,
    /// What it writes, which the resume check reads.
    pub output: PathBuf,
    /// Where what it prints, stdout and stderr, goes.
    pub log: PathBuf,
    /// The most it may take, past which it is stopped.
    pub limits: Limits,
    /// The folder it runs in; the evaluator's when none.
    pub dir: Option<PathBuf>,
    /// Variables taken out of its environment, after `env` is set: such
    /// as the flags of another build, which an empty value would not undo
    /// (cargo reads an empty `RUSTFLAGS` as no flags, over its config's).
    pub unset: Vec<OsString>,
}

/// What a job may take before it is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limits {
    /// Its wall time, in seconds.
    pub wall_s: Option<f64>,
    /// Its resident memory, in MiB.
    pub resident_mib: Option<u64>,
}

/// Why the runner stopped a job before it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// It ran past its wall time.
    TimedOut,
    /// It held more memory resident than its limit.
    OverMemory,
    /// Another job failed in a run that halts on a failure.
    Halted,
}

/// The order pending jobs start in, each the first that fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Longest first by predicted cost, equal costs by id.
    LongestFirst,
    /// As given.
    AsGiven,
}

/// How many jobs run at once, on how many threads, and within what
/// memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// The most jobs running at once.
    pub slots: usize,
    /// The most threads the running jobs may draw on together; the slots
    /// times the widest job's threads when none ([`admission::threads_cap`]).
    pub threads_cap: Option<NonZero<usize>>,
    /// The most the running jobs' predicted peaks may sum to, in MiB.
    pub mem_cap_mib: u64,
    /// The least memory the system must still be able to give, in MiB,
    /// once a starting job has its peak.
    pub floor_mib: u64,
    /// Whether a failed job stops new jobs from starting; those running
    /// finish.
    pub fail_fast: bool,
    /// Whether a failed job also stops the jobs running, and the run then
    /// ends with their outcomes.
    pub halt: bool,
    /// The order pending jobs start in.
    pub start: Start,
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
    /// Why the runner stopped it, when it did.
    pub stopped: Option<Stopped>,
}

impl Outcome {
    /// Whether the job and its finish step succeeded, and the runner did
    /// not stop it.
    pub fn succeeded(&self) -> bool {
        self.status.success() && self.error.is_none() && self.stopped.is_none()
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
    /// How long stopped children may take to exit before they are killed,
    /// and then how long their finish steps may take before the run gives
    /// up waiting for them.
    pub grace: Duration,
    /// How long a job runs before the machine's memory reading is taken to
    /// show its use.
    pub settle: Duration,
    /// Reads the memory a child process holds resident, in bytes, by its
    /// id.
    pub resident: &'a dyn Fn(u32) -> Option<u64>,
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
    // Caught for the run only: dropped, the signals are handled as before.
    let stops = catch_stops()
        .map_err(|e| Diagnostic::new(Kind::Io, format!("cannot catch interrupts: {e}")))?;
    let mut stderr = std::io::stderr();
    let watch = Watch {
        stop: stops.flag(),
        memory: &machine_memory,
        every: Duration::from_secs(10),
        progress: &mut stderr,
        grace: Duration::from_secs(10),
        settle: Duration::from_secs(10),
        resident: &nakkash_machine::resident_of,
    };
    run_with(jobs, policy, done, finish, watch)
}

/// A running child: its job, the group it leads, when it started, when its
/// waiting thread saw it exit, whether it has been reaped, set under the
/// lock its group is signalled under, and, once the runner stops it, why
/// and when, and whether it was killed.
struct Child {
    job: Job,
    group: u32,
    started: Instant,
    exited: Arc<Mutex<Option<Instant>>>,
    reaped: Arc<Mutex<bool>>,
    stopping: Option<(Stopped, Instant)>,
    killed: bool,
}

impl Child {
    /// Sends `signal` to the child's group unless the child was reaped,
    /// when its id may be another process's.
    fn signal(&self, signal: Signal) {
        let reaped = self.reaped.lock().unwrap_or_else(PoisonError::into_inner);
        if !*reaped {
            let _ = signal_group(self.group, signal);
        }
    }

    /// Whether the child has been reaped.
    fn reaped(&self) -> bool {
        *self.reaped.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the child's waiting thread saw it exit, if it has.
    fn exited(&self) -> Option<Instant> {
        *self.exited.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How long the child ran: to its exit once it exited, else to now.
    fn wall_s(&self) -> f64 {
        let end = self.exited().unwrap_or_else(Instant::now);
        end.duration_since(self.started).as_secs_f64()
    }

    /// Asks the child's group to stop, for `why`, unless it is stopping.
    fn stop(&mut self, why: Stopped) {
        if self.stopping.is_none() {
            self.signal(Signal::Terminate);
            self.stopping = Some((why, Instant::now()));
        }
    }

    /// The limit the child has passed, if any, its resident memory read by
    /// `resident`.
    fn over(&self, resident: &dyn Fn(u32) -> Option<u64>) -> Option<Stopped> {
        let limits = self.job.limits;
        let late = (limits.wall_s).is_some_and(|s| self.wall_s() > s);
        let big = || {
            (limits.resident_mib).is_some_and(|mib| {
                resident(self.group).is_some_and(|bytes| bytes / nakkash_machine::MIB > mib)
            })
        };
        match (late, late || big()) {
            (true, _) => Some(Stopped::TimedOut),
            (false, true) => Some(Stopped::OverMemory),
            (false, false) => None,
        }
    }

    /// Kills the child's group once it has had `grace` to stop.
    fn kill_after(&mut self, grace: Duration) {
        if let Some((_, since)) = self.stopping
            && !self.killed
            && since.elapsed() >= grace
        {
            self.signal(Signal::Kill);
            self.killed = true;
        }
    }
}

/// Why a child that ended for `stopped` after `wall_s` seconds is said to
/// have stopped: a time-out only when it ran past its wall limit, so a
/// child that exited in time, however late its exit was read, never timed
/// out.
pub fn stopped_for(stopped: Option<Stopped>, wall_s: f64, limits: &Limits) -> Option<Stopped> {
    match stopped {
        Some(Stopped::TimedOut) if limits.wall_s.is_none_or(|s| wall_s <= s) => None,
        other => other,
    }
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
/// What `done` returns; an I/O diagnostic when a log cannot be made, a
/// job cannot be started or waited for (the running ones are stopped
/// first); an invalid one, once every child has exited, when the stop
/// flag was set.
pub fn run_with(
    jobs: Vec<Job>,
    policy: &Policy,
    done: impl Fn(&Job) -> Result<bool>,
    finish: &Finish,
    watch: Watch<'_>,
) -> Result<Vec<Outcome>> {
    let total = jobs.len();
    // The cap is taken over every job, done ones too, so a run that
    // resumes holds the cap it began with.
    let policy = &Policy {
        threads_cap: NonZero::new(admission::threads_cap(policy, &jobs)),
        ..*policy
    };
    let mut pending = Vec::with_capacity(total);
    for job in jobs {
        if !done(&job)? {
            pending.push(job);
        }
    }
    if policy.start == Start::LongestFirst {
        admission::longest_first(&mut pending);
    }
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
            let unfinished = stop_all(&running, &exits, watch.grace);
            return Err(stopped(
                &outcomes,
                running.len(),
                pending.len(),
                &unfinished,
            ));
        }
        loop {
            let settling = running
                .iter()
                .filter(|c| c.started.elapsed() < watch.settle);
            let now = Running {
                jobs: running.len(),
                threads: running.iter().map(|c| c.job.threads).sum(),
                peak_mib: running.iter().map(|c| c.job.peak_mib).sum(),
                settling_mib: settling.map(|c| c.job.peak_mib).sum(),
            };
            // After a failure, a run that fails fast starts nothing more.
            let admitted = match failed && (policy.fail_fast || policy.halt) {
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
        // Exits that arrived first: a child that ended is never held to a
        // limit, nor is one already reaped whose exit is on its way.
        let mut arrived: Vec<Exit> = exits.try_iter().collect();
        for child in &mut running {
            let ended = child.exited().is_some() || child.reaped();
            if ended || arrived.iter().any(|exit| exit.0 == child.group) {
                continue;
            }
            if let Some(why) = child.over(watch.resident) {
                child.stop(why);
            }
            child.kill_after(watch.grace);
        }
        if arrived.is_empty() {
            arrived.extend(exits.recv_timeout(Duration::from_millis(100)));
        }
        for (group, status, error) in arrived {
            let at = running.iter().position(|c| c.group == group);
            if let Some(child) = at.map(|at| running.swap_remove(at)) {
                let status = match status {
                    Ok(status) => status,
                    Err(e) => {
                        let _ = stop_all(&running, &exits, watch.grace);
                        let message = format!("cannot wait for job {}: {e}", child.job.id);
                        return Err(Diagnostic::new(Kind::Io, message));
                    }
                };
                let wall_s = child.wall_s();
                let stopped = stopped_for(
                    child.stopping.map(|(why, _)| why),
                    wall_s,
                    &child.job.limits,
                );
                let outcome = Outcome {
                    job: child.job.id,
                    status,
                    wall_s,
                    error,
                    stopped,
                };
                if !outcome.succeeded() && outcome.stopped != Some(Stopped::Halted) {
                    failed = true;
                    if policy.halt {
                        running.iter_mut().for_each(|c| c.stop(Stopped::Halted));
                    }
                }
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
/// it: once it exits, the thread reaps it under its lock, runs `finish`
/// when it exited with success, then sends its exit to `sender`.
fn start_job(job: Job, sender: &mpsc::Sender<Exit>, finish: &Finish) -> Result<Child> {
    let log = open_log(&job.log)?;
    let err = log
        .try_clone()
        .map_err(|e| Diagnostic::io("open", &job.log, &e))?;
    let (program, args) = job
        .argv
        .split_first()
        .ok_or_else(|| Diagnostic::new(Kind::Invalid, format!("job {} has no program", job.id)))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(job.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .process_group(0);
    for name in &job.unset {
        command.env_remove(name);
    }
    if let Some(dir) = &job.dir {
        command.current_dir(dir);
    }
    let mut child = command
        .spawn()
        .map_err(|e| Diagnostic::io("start", Path::new(program), &e))?;
    let started = Instant::now();
    let group = child.id();
    let sender = sender.clone();
    let (finish, waited) = (Arc::clone(finish), job.clone());
    let reaped = Arc::new(Mutex::new(false));
    let reaping = Arc::clone(&reaped);
    let exited = Arc::new(Mutex::new(None));
    let stamping = Arc::clone(&exited);
    thread::spawn(move || {
        let stamp = || {
            let mut at = stamping.lock().unwrap_or_else(PoisonError::into_inner);
            at.get_or_insert_with(Instant::now);
        };
        let waited_exit = wait_exited(group);
        if waited_exit.is_ok() {
            stamp();
        }
        let status = reap(&mut child, &reaping, waited_exit);
        stamp();
        let error = match &status {
            Ok(status) if status.success() => finish(&waited).err(),
            _ => None,
        };
        let _ = sender.send((group, status, error));
    });
    Ok(Child {
        job,
        group,
        started,
        exited,
        reaped,
        stopping: None,
        killed: false,
    })
}

/// How long a reap polls between tries when the child's exit could not be
/// waited for without reaping it.
const REAP_POLL: Duration = Duration::from_millis(20);

/// Reaps `child` once it has exited, setting `reaped` under its lock, so no
/// signal reaches a group that is no longer the job's. `exited` is how the
/// wait for its exit without reaping it ended: once it has exited, one
/// wait under the lock reaps it at once. When that wait failed, the child
/// may still run, so the lock is never held across a blocking wait: the
/// reap polls, taking the lock for each try only, and signals still reach
/// the group meanwhile.
fn reap(
    child: &mut std::process::Child,
    reaped: &Mutex<bool>,
    exited: std::io::Result<()>,
) -> std::io::Result<ExitStatus> {
    let lock = || reaped.lock().unwrap_or_else(PoisonError::into_inner);
    if exited.is_ok() {
        let mut reaped = lock();
        *reaped = true;
        return child.wait();
    }
    loop {
        let mut reaped = lock();
        // Reaped, or no longer this process's child to reap: its id is no
        // longer the job's either way.
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) => {
                *reaped = true;
                return Ok(status);
            }
            Err(error) => {
                *reaped = true;
                return Err(error);
            }
        }
        drop(reaped);
        thread::sleep(REAP_POLL);
    }
}

/// The log at `path`, made empty, its folder made first.
fn open_log(path: &Path) -> Result<File> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
    }
    File::create(path).map_err(|e| Diagnostic::io("create", path, &e))
}

/// Asks every running child's group to stop, then kills those not yet
/// reaped after `grace`, and waits until each has exited and its finish
/// step has ended, for `grace` again at most. Returns the ids of the jobs
/// whose finish step it gave up waiting for.
fn stop_all(running: &[Child], exits: &mpsc::Receiver<Exit>, grace: Duration) -> Vec<String> {
    for child in running {
        child.signal(Signal::Terminate);
    }
    let mut left: Vec<&Child> = running.iter().collect();
    let killing = Instant::now() + grace;
    let giving_up = killing + grace;
    let mut killed = false;
    while !left.is_empty() {
        let now = Instant::now();
        if !killed && now >= killing {
            killed = true;
            for child in &left {
                child.signal(Signal::Kill);
            }
        }
        if now >= giving_up {
            break;
        }
        let until = match killed {
            true => giving_up,
            false => killing,
        };
        let wait = until
            .saturating_duration_since(now)
            .max(Duration::from_millis(10));
        match exits.recv_timeout(wait) {
            Ok((group, ..)) => left.retain(|c| c.group != group),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    left.into_iter().map(|c| c.job.id.clone()).collect()
}

/// The diagnostic of a run stopped with `outcomes` ended, `running` jobs
/// stopped, `pending` not started, and the finish steps of `unfinished`
/// still running when it gave up waiting.
fn stopped(
    outcomes: &[Outcome],
    running: usize,
    pending: usize,
    unfinished: &[String],
) -> Diagnostic {
    let mut message = format!(
        "stopped: {} jobs ended, {running} stopped, {pending} not started",
        outcomes.len()
    );
    if !unfinished.is_empty() {
        let ids = unfinished.join(", ");
        message.push_str(&format!("; still finishing, left running: {ids}"));
    }
    Diagnostic::new(Kind::Invalid, message)
        .expected("the same command again, which resumes where this run stopped")
}

#[cfg(test)]
#[path = "../../tests/unit/jobs/mod.rs"]
mod tests;
