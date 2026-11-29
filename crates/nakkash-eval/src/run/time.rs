//! `--time-against A`: the candidate timed against the base binary `A` on
//! the affected frames' jobs, after every check pass found no difference
//! (plan C, "How time is scored").
//!
//! - **A's provenance.** `A` must name the base record's build and draw on
//!   its platform. When `A`'s bytes are the candidate's, nothing is timed
//!   ([`Against::SameBinary`]).
//! - **Interleaving.** For each round `r` and job `j`, `A` and the
//!   candidate draw the job back to back on one slot, twice each, as
//!   A C C A when `j + r` is even and C A A C otherwise ([`order`]), so a
//!   drift through the pair and warm caches fall on both sides alike.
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
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use nakkash_engine::Manifest;
use nakkash_engine::record::{Build, FrameHashes, FramePlan, Platform, SampleRecord};
use nakkash_format::{Diagnostic, Kind, Place};
use nakkash_machine::process::catch_stops;

use super::report::{Against, Failure, Interleaved, JobTiming, Percentiles, Round, Verdict};
use super::{Ended, HASHES, Step, Stop, pixels, run_limited, same_pixels};
use crate::cover::FIDELITY;
use crate::jobs::Limits;
use crate::plan::PlannedJob;
use crate::record::probe_bin;

/// The timing's own folder, in the run's folder.
const TIME: &str = "time";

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
    /// Each job's limits, by its id.
    pub limits: &'a BTreeMap<String, Limits>,
    /// The candidate's build, as it named itself.
    pub candidate_build: &'a Build,
    /// The candidate's plans, by sample.
    pub plans: &'a BTreeMap<String, FramePlan>,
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

/// `numerator / denominator`; none when the denominator is not above 0.
pub fn ratio(numerator: f64, denominator: f64) -> Option<f64> {
    (denominator > 0.0).then(|| numerator / denominator)
}

/// Sums the pairs of `rounds` rounds of `jobs` into the report's
/// interleaved timing at `threads`. Every ratio sums frames, never averages
/// jobs; one over a base that took no time is none.
pub fn sums(pairs: &[PairTook], threads: usize, rounds: usize, jobs: &[PlannedJob]) -> Interleaved {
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
    let by_job: Vec<JobTiming> = (jobs.iter().enumerate())
        .map(|(place, job)| {
            let of = pairs.iter().filter(|p| p.job == place);
            let (base_ms, candidate_ms) =
                of.fold((0.0, 0.0), |(b, c), p| (b + p.base.ms, c + p.candidate.ms));
            JobTiming {
                job: job.id.clone(),
                sample: job.sample.clone(),
                frames: job.frames.clone(),
                base_ms,
                candidate_ms,
                ratio: ratio(candidate_ms, base_ms),
            }
        })
        .collect();
    let job_ratios: Vec<f64> = (pairs.iter())
        .filter_map(|p| ratio(p.candidate.ms, p.base.ms))
        .collect();
    let total = |f: fn(&Round) -> f64| by_round.iter().map(f).sum::<f64>();
    Interleaved {
        threads,
        rounds,
        jobs: jobs.len(),
        frames: jobs.iter().map(|j| j.frames.len()).sum(),
        job_ratio: Percentiles::of(&job_ratios),
        ratio: ratio(total(|r| r.candidate_ms), total(|r| r.base_ms)),
        core_ratio: ratio(total(|r| r.candidate_core_s), total(|r| r.base_core_s)),
        by_round,
        by_job,
    }
}

/// An invalid diagnostic at `path` expecting `expected`, refusing the run.
fn refused(path: &Path, message: impl Into<String>, expected: &'static str) -> Stop {
    Stop::Refused(
        Diagnostic::new(Kind::Invalid, message)
            .at(Place::other(path.display().to_string()))
            .expected(expected),
    )
}

/// What `--time-against` must name.
pub const BASE_BINARY: &str = "a base binary built from the base record's clean commit";

/// What the base binary must draw.
pub const BASE_DRAWS: &str = "a base binary that draws the base record's pixels";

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
            BASE_BINARY,
        ));
    }
    if let Some(why) = timing.platform.unlike(&probed.platform) {
        return Err(refused(
            &args.against,
            format!("the base binary draws on another platform than the base record's: {why}"),
            "a base binary that draws on the base record's platform",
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
        jobs,
    )))
}

/// The four draws of job `job` in round `round`: one side, the other
/// twice, the first again (A C C A, or C A A C), so a drift through the
/// pair falls on both sides alike; which side opens alternates by job and
/// round ([`first`]).
pub fn order(job: usize, round: usize) -> [Side; 4] {
    match first(job, round) {
        Side::Base => [Side::Base, Side::Candidate, Side::Candidate, Side::Base],
        Side::Candidate => [Side::Candidate, Side::Base, Side::Base, Side::Candidate],
    }
}

/// Draws `job` with both binaries, twice each, in round `round`'s order;
/// each side's two draws are summed.
fn pair(
    timing: &Timing<'_>,
    job: &PlannedJob,
    round: usize,
    place: usize,
    stop: &AtomicBool,
) -> Step<PairTook> {
    let mut took = PairTook {
        round,
        job: place,
        base: Took::default(),
        candidate: Took::default(),
    };
    for side in order(place, round) {
        let drew = draw(timing, job, round, side, stop)?;
        let sum = match side {
            Side::Base => &mut took.base,
            Side::Candidate => &mut took.candidate,
        };
        sum.ms += drew.ms;
        sum.core_s += drew.core_s;
        sum.frames = drew.frames;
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
        "--hashes".into(),
        dir.join(HASHES).into(),
    ]);
    fs::create_dir_all(&dir).map_err(|e| Diagnostic::io("create", &dir, &e))?;
    let wall = timing.limits.get(&job.id).and_then(|l| l.wall_s);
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
    let draws = FrameHashes::read(&dir.join(HASHES)).map_err(|e| {
        failed(Failure::Output {
            message: e.to_string(),
        })
    })?;
    // The candidate's draws are held to its plan as a pass's are.
    if side == Side::Candidate {
        let plan = timing.plans.get(&job.sample);
        super::consistent(&draws, job, plan, timing.candidate_build, &dir).map_err(|e| {
            failed(Failure::Output {
                message: e.to_string(),
            })
        })?;
    }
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
            .is_some_and(|r| same_pixels(pixels(drawn), r));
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
                    BASE_DRAWS,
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

#[cfg(test)]
#[path = "../../tests/unit/run/time.rs"]
mod tests;
