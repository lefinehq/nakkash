//! `--time-against A`: the candidate timed against the base binary `A` on
//! the affected frames' jobs, after every check pass found no difference
//! (plan C, "How time is scored").
//!
//! - **A's provenance.** `A` must name the base record's build and draw on
//!   its platform. When `A`'s bytes are the candidate's, nothing is timed
//!   ([`Against::SameBinary`]).
//! - **Interleaving.** For each round `r` and job `j`, `A` and the
//!   candidate draw the job back to back on one slot, `A` first when
//!   `j + r` is even, so drift and warm caches fall on both sides alike.
//!   `A` draws from the base record's sample folder, the candidate from
//!   its prepared one.
//! - **Checks.** Every frame either side draws must be the base record's
//!   bits: the candidate's not being so is a difference (exit 10) at the
//!   timing's thread count; `A`'s refuses the run (exit 30), as `A` is not
//!   the record's binary.
//! - **Sums.** Frame milliseconds (draw, coverage, shown mask) and each
//!   process's user and system seconds, as the draws report them: the
//!   runner reads no clock of its own. Timing never changes a verdict.
//! - **Limits.** Each process may run its job's wall limit; past it, its
//!   group is killed and the run ends: the candidate's as a failure, `A`'s
//!   as a refusal.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::fs::{self, File};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use nakkash_engine::Manifest;
use nakkash_engine::record::{Build, FrameDraws, Platform, SampleRecord};
use nakkash_format::{Diagnostic, Kind, Place};
use nakkash_machine::process::{Signal, catch_stops, signal_group};

use super::report::{Against, Failure, Interleaved, LimitPolicy, Percentiles, Round, Verdict};
use super::{Step, Stop, limits, same_bits};
use crate::cover::FIDELITY;
use crate::plan::PlannedJob;
use crate::record::probe_bin;

/// The timing's own folder, in the run's folder.
const TIME: &str = "time";

/// How often a waiting slot looks at its process.
const POLL: Duration = Duration::from_millis(20);

/// What `--time-against` takes.
#[derive(Debug, Clone)]
pub struct TimeArgs {
    /// The base binary, built from the base record's commit.
    pub against: PathBuf,
    /// The thread count both sides draw at.
    pub threads: usize,
    /// The rounds.
    pub rounds: usize,
    /// The slots pairs run on at once.
    pub slots: usize,
}

/// What a timing reads.
pub struct Timing<'a> {
    /// What was asked.
    pub args: &'a TimeArgs,
    /// The candidate binary.
    pub candidate: &'a Path,
    /// The manifest.
    pub manifest: &'a Path,
    /// The base record's folder.
    pub record: &'a Path,
    /// The run's folder.
    pub out: &'a Path,
    /// The base record's build.
    pub base_build: &'a Build,
    /// The base record's platform.
    pub platform: &'a Platform,
    /// The base record's samples.
    pub records: &'a BTreeMap<String, SampleRecord>,
    /// The jobs' limits.
    pub limits: &'a LimitPolicy,
}

/// One side of a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The base binary.
    Base,
    /// The candidate.
    Candidate,
}

/// Which side draws first for job `job` in round `round`: the base when
/// `job + round` is even.
pub fn first(job: usize, round: usize) -> Side {
    match (job + round) % 2 {
        0 => Side::Base,
        _ => Side::Candidate,
    }
}

/// What one side's draws of one job took.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Took {
    /// Its frames' milliseconds.
    pub ms: f64,
    /// Its process's user and system seconds.
    pub core_s: f64,
    /// Its frames.
    pub frames: usize,
}

/// One pair's result: round, job, and what each side took.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairTook {
    /// The round.
    pub round: usize,
    /// The job's place.
    pub job: usize,
    /// The base binary's.
    pub base: Took,
    /// The candidate's.
    pub candidate: Took,
}

/// Sums the pairs of `rounds` rounds of `jobs` jobs into the report's
/// interleaved timing at `threads`.
pub fn sums(pairs: &[PairTook], threads: usize, rounds: usize, jobs: usize) -> Interleaved {
    let ratio = |c: f64, b: f64| match b > 0.0 {
        true => c / b,
        false => 0.0,
    };
    let by_round: Vec<Round> = (0..rounds)
        .map(|round| {
            let of = pairs.iter().filter(|p| p.round == round);
            let (mut b, mut c, mut bc, mut cc) = (0.0, 0.0, 0.0, 0.0);
            for pair in of {
                b += pair.base.ms;
                c += pair.candidate.ms;
                bc += pair.base.core_s;
                cc += pair.candidate.core_s;
            }
            Round {
                base_ms: b,
                candidate_ms: c,
                ratio: ratio(c, b),
                base_core_s: bc,
                candidate_core_s: cc,
                core_ratio: ratio(cc, bc),
            }
        })
        .collect();
    let job_ratios: Vec<f64> = (pairs.iter())
        .filter(|p| p.base.ms > 0.0)
        .map(|p| p.candidate.ms / p.base.ms)
        .collect();
    let total = |f: fn(&Round) -> f64| by_round.iter().map(f).sum::<f64>();
    Interleaved {
        threads,
        rounds,
        jobs,
        frames: pairs
            .iter()
            .filter(|p| p.round == 0)
            .map(|p| p.candidate.frames)
            .sum(),
        job_ratio: Percentiles::of(&job_ratios).unwrap_or(Percentiles {
            p10: 0.0,
            p50: 0.0,
            p90: 0.0,
        }),
        ratio: ratio(total(|r| r.candidate_ms), total(|r| r.base_ms)),
        core_ratio: ratio(total(|r| r.candidate_core_s), total(|r| r.base_core_s)),
        by_round,
    }
}

/// An invalid diagnostic at `path`, refusing the run.
fn refused(path: &Path, message: impl Into<String>) -> Stop {
    Stop::Refused(
        Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string())),
    )
}

/// Times the candidate against the base binary on `jobs`.
pub(super) fn time_against(timing: &Timing<'_>, jobs: &[PlannedJob]) -> Step<Against> {
    let args = timing.args;
    let manifest = Manifest::read(timing.manifest)?;
    let folder = timing.out.join(TIME);
    fs::create_dir_all(&folder).map_err(|e| Diagnostic::io("create", &folder, &e))?;
    let probed = probe_bin(
        &args.against,
        timing.manifest,
        &manifest,
        &folder.join("build.json"),
    )?;
    if probed.build != *timing.base_build || probed.build.dirty() {
        return Err(refused(
            &args.against,
            "the base binary was not built from the base record's clean commit",
        ));
    }
    if let Some(why) = timing.platform.unlike(&probed.platform) {
        return Err(refused(
            &args.against,
            format!("the base binary draws on another platform than the base record's: {why}"),
        ));
    }
    let read = |path: &Path| fs::read(path).map_err(|e| Diagnostic::io("read", path, &e));
    if read(&args.against)? == read(timing.candidate)? {
        return Ok(Against::SameBinary);
    }
    let pairs: VecDeque<(usize, usize)> = (0..args.rounds)
        .flat_map(|round| (0..jobs.len()).map(move |job| (round, job)))
        .collect();
    let queue = Mutex::new(pairs);
    let results = Mutex::new(Vec::new());
    let ended: Mutex<Option<Stop>> = Mutex::new(None);
    let stops = catch_stops()
        .map_err(|e| Diagnostic::new(Kind::Io, format!("cannot catch interrupts: {e}")))?;
    let halt = AtomicBool::new(false);
    let flag = stops.flag();
    thread::scope(|scope| {
        for _ in 0..args.slots.max(1) {
            scope.spawn(|| {
                loop {
                    if halt.load(Ordering::SeqCst) || flag.load(Ordering::SeqCst) {
                        return;
                    }
                    let next = queue
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .pop_front();
                    let Some((round, job)) = next else {
                        return;
                    };
                    match pair(timing, &jobs[job], round, job, flag) {
                        Ok(took) => results
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(took),
                        Err(stop) => {
                            halt.store(true, Ordering::SeqCst);
                            let mut first = ended.lock().unwrap_or_else(PoisonError::into_inner);
                            if first.is_none() {
                                *first = Some(stop);
                            }
                            return;
                        }
                    }
                }
            });
        }
    });
    if let Some(stop) = ended.into_inner().unwrap_or_else(PoisonError::into_inner) {
        return Err(stop);
    }
    if flag.load(Ordering::SeqCst) {
        return Err(Stop::Fault(Diagnostic::new(
            Kind::Invalid,
            "stopped while timing",
        )));
    }
    let mut pairs = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    pairs.sort_by_key(|p| (p.round, p.job));
    Ok(Against::Interleaved(sums(
        &pairs,
        args.threads,
        args.rounds,
        jobs.len(),
    )))
}

/// Draws `job` with both binaries, in round `round`'s order.
fn pair(
    timing: &Timing<'_>,
    job: &PlannedJob,
    round: usize,
    place: usize,
    stop: &AtomicBool,
) -> Step<PairTook> {
    let sides = match first(place, round) {
        Side::Base => [Side::Base, Side::Candidate],
        Side::Candidate => [Side::Candidate, Side::Base],
    };
    let mut took = PairTook {
        round,
        job: place,
        base: Took::default(),
        candidate: Took::default(),
    };
    for side in sides {
        let side_took = draw(timing, job, round, side, stop)?;
        match side {
            Side::Base => took.base = side_took,
            Side::Candidate => took.candidate = side_took,
        }
    }
    Ok(took)
}

/// One side's draws of `job` in round `round`, checked against the base
/// record; the drawn frames' files are removed once read.
fn draw(
    timing: &Timing<'_>,
    job: &PlannedJob,
    round: usize,
    side: Side,
    stop: &AtomicBool,
) -> Step<Took> {
    let args = timing.args;
    let first = job.frames.first().copied().unwrap_or(0);
    let (bin, from, name): (&Path, PathBuf, &str) = match side {
        Side::Base => (&args.against, timing.record.join(FIDELITY), "base"),
        Side::Candidate => (timing.candidate, timing.out.join("prepare"), "candidate"),
    };
    let dir = (timing.out.join(TIME).join(round.to_string()).join(name))
        .join(&job.sample)
        .join(format!("{first:05}"));
    let list: Vec<String> = job.frames.iter().map(usize::to_string).collect();
    let mut argv: Vec<OsString> = vec!["--threads".into(), args.threads.to_string().into()];
    if let Some(mib) = job.mem_mib {
        argv.extend(["--mem-mib".into(), mib.to_string().into()]);
    }
    argv.extend([
        "frames".into(),
        from.join(&job.sample).into(),
        "--frames".into(),
        list.join(",").into(),
        "--record".into(),
        dir.clone().into(),
        "--record-cap".into(),
        job.frames.len().clamp(1, 8).to_string().into(),
    ]);
    let wall = limits(job, timing.limits).wall_s;
    let ended = run_limited(bin, &argv, &dir.with_extension("log"), wall, stop)?;
    let failed = |reason: Failure| -> Stop {
        match side {
            Side::Candidate => Stop::Verdict(Verdict::CandidateFailed {
                sample: Some(job.sample.clone()),
                index: Some(first),
                reason,
            }),
            Side::Base => Stop::Refused(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "the base binary failed drawing {}/{first} while timed: {reason:?}",
                    job.sample
                ),
            )),
        }
    };
    match ended {
        Ended::TimedOut => return Err(failed(Failure::TimedOut)),
        Ended::Exited(Some(0)) => {}
        Ended::Exited(code) => return Err(failed(Failure::Exited { code })),
    }
    let draws = FrameDraws::read(&dir).map_err(|e| {
        failed(Failure::Output {
            message: e.to_string(),
        })
    })?;
    let record = timing.records.get(&job.sample);
    let indices: Vec<usize> = draws.frames.iter().map(|f| f.index).collect();
    if indices != job.frames {
        return Err(failed(Failure::Output {
            message: format!(
                "{}: drew frames {indices:?}, not {:?}",
                dir.display(),
                job.frames
            ),
        }));
    }
    for drawn in &draws.frames {
        let same = record
            .and_then(|r| r.frames.get(drawn.index))
            .is_some_and(|r| same_bits(drawn, r));
        if !same {
            return Err(match side {
                Side::Candidate => Stop::Verdict(Verdict::PixelsDiffer {
                    sample: job.sample.clone(),
                    index: Some(drawn.index),
                    threads: Some(args.threads),
                }),
                Side::Base => refused(
                    &dir,
                    format!(
                        "the base binary drew frame {} of {} otherwise than the base record",
                        drawn.index, job.sample
                    ),
                ),
            });
        }
    }
    let took = Took {
        ms: (draws.frames.iter())
            .map(|f| f.ms.draw + f.ms.coverage + f.ms.shown)
            .sum(),
        core_s: draws.cost.user_s + draws.cost.sys_s,
        frames: draws.frames.len(),
    };
    fs::remove_dir_all(&dir).map_err(|e| Diagnostic::io("remove", &dir, &e))?;
    Ok(took)
}

/// How a timed process ended.
enum Ended {
    /// It ran past its limit and was killed.
    TimedOut,
    /// It exited, with this code; none when a signal ended it.
    Exited(Option<i32>),
}

/// Runs `bin argv` in a process group of its own, its output in `log`,
/// killed past `wall_s`; a stop kills it and is the evaluator's.
fn run_limited(
    bin: &Path,
    argv: &[OsString],
    log: &Path,
    wall_s: Option<f64>,
    stop: &AtomicBool,
) -> Step<Ended> {
    if let Some(folder) = log.parent() {
        fs::create_dir_all(folder).map_err(|e| Diagnostic::io("create", folder, &e))?;
    }
    let out = File::create(log).map_err(|e| Diagnostic::io("create", log, &e))?;
    let err = out
        .try_clone()
        .map_err(|e| Diagnostic::io("open", log, &e))?;
    let started = Instant::now();
    let mut child = Command::new(bin)
        .args(argv)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .process_group(0)
        .spawn()
        .map_err(|e| Diagnostic::io("start", bin, &e))?;
    let group = child.id();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| Diagnostic::io("wait for", bin, &e))?
        {
            return Ok(Ended::Exited(status.code()));
        }
        let late = wall_s.is_some_and(|s| started.elapsed().as_secs_f64() > s);
        let stopped = stop.load(Ordering::SeqCst);
        if late || stopped {
            // Not reaped yet, the group is still the child's own.
            let _ = signal_group(group, Signal::Kill);
            let _ = child.wait();
            return match stopped {
                true => Err(Stop::Fault(Diagnostic::new(
                    Kind::Invalid,
                    "stopped while timing",
                ))),
                false => Ok(Ended::TimedOut),
            };
        }
        thread::sleep(POLL);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/run/time.rs"]
mod tests;
