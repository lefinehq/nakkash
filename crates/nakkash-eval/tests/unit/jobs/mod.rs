//! Unit tests for `src/jobs/mod.rs`, with `sh` children: jobs start
//! longest first, wait for memory, are not run again when their output is
//! complete, and an interrupt stops the runner's own children only.

use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use rstest::rstest;

use super::*;
use crate::support::scratch;

/// A job `id` running `script` with `sh` in `dir`, of `cost` and
/// `peak_mib`, writing `dir/<id>.out`.
fn sh(dir: &Path, id: &str, cost: f64, peak_mib: u64, script: &str) -> Job {
    Job {
        id: id.to_owned(),
        argv: ["sh", "-c", script].map(OsString::from).to_vec(),
        env: vec![("JOB_DIR".into(), dir.into())],
        cost,
        threads: 1,
        peak_mib,
        output: dir.join(format!("{id}.out")),
        log: dir.join("logs").join(format!("{id}.log")),
        limits: Limits::default(),
        dir: None,
        unset: Vec::new(),
    }
}

/// Plenty of memory and no pressure.
fn calm() -> Reading {
    Reading {
        available_mib: Some(1 << 20),
        pressed: false,
    }
}

/// Runs `jobs` with `policy`, never stopped, the memory `memory` reads,
/// and progress every 10 ms into `printed`.
fn run_here(
    jobs: Vec<Job>,
    policy: &Policy,
    memory: &dyn Fn() -> Reading,
    printed: &mut Vec<u8>,
) -> Result<Vec<Outcome>> {
    let stop = AtomicBool::new(false);
    let watch = Watch {
        stop: &stop,
        memory,
        every: Duration::from_millis(10),
        progress: printed,
        grace: Duration::from_secs(5),
        settle: Duration::ZERO,
        resident: &|_| None,
    };
    run_with(
        jobs,
        policy,
        |job| Ok(job.output.is_file()),
        &no_finish(),
        watch,
    )
}

/// One slot, no memory limit.
const ONE: Policy = Policy {
    slots: 1,
    threads_cap: None,
    mem_cap_mib: u64::MAX,
    floor_mib: 0,
    fail_fast: false,
    halt: false,
    start: Start::LongestFirst,
};

#[test]
fn jobs_start_longest_first() {
    let dir = scratch("jobs-order");
    let append = r#"echo "$0" >> "$JOB_DIR/order""#;
    let jobs = [("short", 1.0), ("long", 3.0), ("middle", 2.0)]
        .map(|(id, cost)| Job {
            argv: ["sh", "-c", append, id].map(OsString::from).to_vec(),
            ..sh(&dir, id, cost, 0, "")
        })
        .to_vec();
    let mut printed = Vec::new();
    let outcomes = run_here(jobs, &ONE, &calm, &mut printed).unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("order")).unwrap(),
        "long\nmiddle\nshort\n"
    );
    let ended: Vec<&str> = outcomes.iter().map(|o| o.job.as_str()).collect();
    assert_eq!(ended, ["long", "middle", "short"]);
    assert!(
        outcomes
            .iter()
            .all(|o| o.status.success() && o.wall_s >= 0.0)
    );
    let printed = String::from_utf8(printed).unwrap();
    assert!(
        printed.ends_with("eta 0s\n") && printed.contains("jobs 3/3"),
        "{printed}"
    );
}

/// How the machine's memory holds the second job back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// By the cap on predicted peaks.
    Cap,
    /// By the floor, the reading showing the first job's use.
    Floor,
    /// By the floor, the reading not yet showing the first job's use: it
    /// has not run long enough.
    Settling,
}

/// A job waits while it would pass the cap beside what runs, or while
/// the memory the system could give would fall below the floor, a job
/// just started counted at its peak.
#[rstest]
#[case::cap(Policy { slots: 2, threads_cap: None, mem_cap_mib: 10_240, floor_mib: 0, fail_fast: false, halt: false, start: Start::LongestFirst }, Held::Cap)]
#[case::floor(Policy { slots: 2, threads_cap: None, mem_cap_mib: u64::MAX, floor_mib: 4096, fail_fast: false, halt: false, start: Start::LongestFirst }, Held::Floor)]
#[case::settling(Policy { slots: 2, threads_cap: None, mem_cap_mib: u64::MAX, floor_mib: 4096, fail_fast: false, halt: false, start: Start::LongestFirst }, Held::Settling)]
fn admission_holds_a_job_until_memory_frees(#[case] policy: Policy, #[case] held: Held) {
    let dir = scratch(&format!("jobs-admission-{held:?}"));
    let first = sh(
        &dir,
        "first",
        2.0,
        6144,
        r#"sleep 0.3; touch "$JOB_DIR/first.end""#,
    );
    // Started beside the first, it would find no end mark.
    let second = sh(
        &dir,
        "second",
        1.0,
        6144,
        r#"test -e "$JOB_DIR/first.end" && touch "$JOB_DIR/second.after""#,
    );
    let readings = AtomicUsize::new(0);
    // Under the floor, the machine has room for one 6 GiB job above it
    // until the first has ended; settling, it has room for two, but one
    // is the first's, which the reading does not show yet.
    let first_end = dir.join("first.end");
    let memory = || {
        readings.fetch_add(1, Ordering::SeqCst);
        Reading {
            available_mib: Some(match (held, first_end.exists()) {
                (Held::Floor, false) => 4096 + 6143,
                (Held::Settling, _) => 4096 + 6144 + 6143,
                _ => 1 << 20,
            }),
            pressed: false,
        }
    };
    let stop = AtomicBool::new(false);
    let watch = Watch {
        stop: &stop,
        memory: &memory,
        every: Duration::from_secs(60),
        progress: &mut Vec::new(),
        grace: Duration::from_secs(5),
        settle: match held {
            Held::Settling => Duration::from_secs(60),
            _ => Duration::ZERO,
        },
        resident: &|_| None,
    };
    let done = |job: &Job| Ok(job.output.is_file());
    let outcomes = run_with(vec![second, first], &policy, done, &no_finish(), watch).unwrap();
    assert!(
        dir.join("second.after").is_file(),
        "the second job started before the first ended"
    );
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.iter().all(|o| o.status.success()));
    assert!(readings.load(Ordering::SeqCst) > 1);
}

/// A job whose threads would pass the cap beside what runs waits for it
/// to end, whatever the slots: two of two threads under a cap of two, and
/// a job wider than the cap, which runs alone.
#[rstest]
#[case::two_of_two_threads(2, 2)]
#[case::wider_than_the_cap(4, 1)]
fn the_threads_cap_holds_a_job_until_threads_free(#[case] first: usize, #[case] second: usize) {
    let dir = scratch(&format!("jobs-threads-{first}-{second}"));
    let first = Job {
        threads: first,
        ..sh(
            &dir,
            "first",
            2.0,
            0,
            r#"sleep 0.3; touch "$JOB_DIR/first.end""#,
        )
    };
    // Started beside the first, it would find no end mark.
    let second = Job {
        threads: second,
        ..sh(
            &dir,
            "second",
            1.0,
            0,
            r#"test -e "$JOB_DIR/first.end" && touch "$JOB_DIR/second.after""#,
        )
    };
    let policy = Policy {
        slots: 2,
        threads_cap: std::num::NonZero::new(2),
        ..ONE
    };
    let outcomes = run_here(vec![second, first], &policy, &calm, &mut Vec::new()).unwrap();
    assert!(
        dir.join("second.after").is_file(),
        "the second job started before the first ended"
    );
    assert!(outcomes.iter().all(|o| o.status.success()));
}

/// With no cap given, jobs of any width share the slots as before.
#[test]
fn without_a_threads_cap_the_slots_decide() {
    let dir = scratch("jobs-threads-default");
    // Each waits for the other's start mark: they must run side by side.
    let meet = r#"touch "$JOB_DIR/$0.start"; i=0; while [ ! -e "$JOB_DIR/$1.start" ] && [ $i -lt 100 ]; do sleep 0.05; i=$((i+1)); done; test -e "$JOB_DIR/$1.start""#;
    let jobs: Vec<Job> = [("a", "b", 2.0), ("b", "a", 1.0)]
        .map(|(id, other, cost)| Job {
            argv: ["sh", "-c", meet, id, other].map(OsString::from).to_vec(),
            threads: 14,
            ..sh(&dir, id, cost, 0, "")
        })
        .to_vec();
    let policy = Policy { slots: 2, ..ONE };
    let outcomes = run_here(jobs, &policy, &calm, &mut Vec::new()).unwrap();
    assert!(outcomes.iter().all(|o| o.status.success()), "{outcomes:?}");
}

#[test]
fn a_complete_output_is_not_run_again() {
    let dir = scratch("jobs-resume");
    let write = r#"echo again > "$JOB_DIR/$0.out""#;
    let jobs: Vec<Job> = ["kept", "new"]
        .map(|id| Job {
            argv: ["sh", "-c", write, id].map(OsString::from).to_vec(),
            ..sh(&dir, id, 1.0, 0, "")
        })
        .to_vec();
    fs::write(dir.join("kept.out"), "first\n").unwrap();
    let mut printed = Vec::new();
    let outcomes = run_here(jobs, &ONE, &calm, &mut printed).unwrap();
    assert_eq!(fs::read_to_string(dir.join("kept.out")).unwrap(), "first\n");
    assert_eq!(fs::read_to_string(dir.join("new.out")).unwrap(), "again\n");
    let ended: Vec<&str> = outcomes.iter().map(|o| o.job.as_str()).collect();
    assert_eq!(ended, ["new"]);
    assert!(
        String::from_utf8(printed)
            .unwrap()
            .contains("jobs 2/2 (1 resumed)")
    );
}

/// Whether the process `pid` still runs.
fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .status()
        .unwrap()
        .success()
}

#[test]
fn an_interrupt_stops_only_its_own_children() {
    let dir = scratch("jobs-interrupt");
    let mut bystander = Command::new("sleep").arg("30").spawn().unwrap();
    // Each job starts a grandchild in its own group, says so, and waits.
    let script = r#"sleep 30 & echo $! > "$JOB_DIR/$0.pid"; wait"#;
    let jobs: Vec<Job> = ["a", "b", "c"]
        .map(|id| Job {
            argv: ["sh", "-c", script, id].map(OsString::from).to_vec(),
            ..sh(&dir, id, 1.0, 0, "")
        })
        .to_vec();
    let stop = Arc::new(AtomicBool::new(false));
    let setter = Arc::clone(&stop);
    let pids = ["a", "b"].map(|id| dir.join(format!("{id}.pid")));
    let waiting = pids.clone();
    let interrupt = thread::spawn(move || {
        while !waiting.iter().all(|p| p.is_file()) {
            thread::sleep(Duration::from_millis(10));
        }
        setter.store(true, Ordering::SeqCst);
    });
    let policy = Policy { slots: 2, ..ONE };
    let mut printed = Vec::new();
    let watch = Watch {
        stop: &stop,
        memory: &calm,
        every: Duration::from_secs(60),
        progress: &mut printed,
        grace: Duration::from_secs(5),
        settle: Duration::ZERO,
        resident: &|_| None,
    };
    let started = Instant::now();
    let error = run_with(jobs, &policy, |_| Ok(false), &no_finish(), watch).unwrap_err();
    interrupt.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert_eq!(
        error.message,
        "stopped: 0 jobs ended, 2 stopped, 1 not started"
    );
    // A grandchild may still be a zombie for a moment, until the system
    // reaps it in its parent's place.
    for pid in &pids {
        let pid = fs::read_to_string(pid).unwrap();
        let gone = Instant::now() + Duration::from_secs(5);
        while alive(pid.trim()) && Instant::now() < gone {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(pid.trim()), "grandchild {pid} still runs");
    }
    assert!(
        !dir.join("c.pid").exists(),
        "a job started after the interrupt"
    );
    assert!(
        bystander.try_wait().unwrap().is_none(),
        "the bystander was stopped"
    );
    bystander.kill().unwrap();
    bystander.wait().unwrap();
}

/// A stopped run waits for finish steps a bounded time, then reports
/// those it left running.
#[test]
fn a_stop_gives_up_on_a_hung_finish_step() {
    let dir = scratch("jobs-hung-finish");
    let stop = Arc::new(AtomicBool::new(false));
    let setter = Arc::clone(&stop);
    // The finish step asks the run to stop, then hangs.
    let finish: Finish = Arc::new(move |_: &Job| {
        setter.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_secs(30));
        Ok(())
    });
    let watch = Watch {
        stop: &stop,
        memory: &calm,
        every: Duration::from_secs(60),
        progress: &mut Vec::new(),
        grace: Duration::from_millis(200),
        settle: Duration::ZERO,
        resident: &|_| None,
    };
    let started = Instant::now();
    let jobs = vec![sh(&dir, "hangs", 1.0, 0, "exit 0")];
    let error = run_with(jobs, &ONE, |_| Ok(false), &finish, watch).unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        error.message,
        "stopped: 0 jobs ended, 1 stopped, 0 not started; still finishing, left running: hangs"
    );
}

/// A reaped child's group is never signalled: its id may be another's.
#[test]
fn a_reaped_child_group_is_never_signalled() {
    let mut other = Command::new("sleep")
        .arg("30")
        .process_group(0)
        .spawn()
        .unwrap();
    let dir = scratch("jobs-reaped");
    let child = Child {
        job: sh(&dir, "gone", 1.0, 0, ""),
        group: other.id(),
        started: Instant::now(),
        exited: Arc::new(Mutex::new(None)),
        reaped: Arc::new(Mutex::new(true)),
        stopping: None,
        killed: false,
    };
    child.signal(Signal::Kill);
    assert!(
        other.try_wait().unwrap().is_none(),
        "a reaped job's group was signalled"
    );
    *child.reaped.lock().unwrap() = false;
    child.signal(Signal::Kill);
    assert!(other.wait().unwrap().signal().is_some());
}

#[test]
fn a_failed_job_stops_new_ones_when_asked() {
    let dir = scratch("jobs-fail-fast");
    let jobs = vec![
        sh(&dir, "fails", 2.0, 0, "exit 3"),
        sh(&dir, "after", 1.0, 0, r#"touch "$JOB_DIR/after.ran""#),
    ];
    let policy = Policy {
        fail_fast: true,
        ..ONE
    };
    let outcomes = run_here(jobs, &policy, &calm, &mut Vec::new()).unwrap();
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].status.code(), Some(3));
    assert!(!dir.join("after.ran").exists());
}

/// The finish step runs for each job that exited with success, in its
/// waiting thread, and its failure is the job's: a run that fails fast
/// starts nothing more.
#[test]
fn a_finish_step_runs_after_each_successful_job() {
    let dir = scratch("jobs-finish");
    let jobs = vec![
        sh(&dir, "fine", 3.0, 0, r#"echo out > "$JOB_DIR/fine.out""#),
        sh(&dir, "exits", 2.0, 0, "exit 4"),
        sh(&dir, "after", 1.0, 0, ""),
    ];
    let finish: Finish = Arc::new(|job: &Job| match fs::read_to_string(&job.output) {
        Ok(text) if text == "out\n" => {
            Err(Diagnostic::new(Kind::Invalid, format!("{} read", job.id)))
        }
        _ => Ok(()),
    });
    let stop = AtomicBool::new(false);
    let watch = Watch {
        stop: &stop,
        memory: &calm,
        every: Duration::from_secs(60),
        progress: &mut Vec::new(),
        grace: Duration::from_secs(5),
        settle: Duration::ZERO,
        resident: &|_| None,
    };
    let policy = Policy {
        fail_fast: true,
        ..ONE
    };
    let outcomes = run_with(jobs, &policy, |_| Ok(false), &finish, watch).unwrap();
    assert_eq!(outcomes.len(), 1, "{outcomes:?}");
    assert!(outcomes[0].status.success() && !outcomes[0].succeeded());
    assert_eq!(outcomes[0].error.as_ref().unwrap().message, "fine read");
}

/// Runs `jobs` with `policy` and a short grace, never stopped, each
/// child's memory read by `resident`.
fn run_limited(
    jobs: Vec<Job>,
    policy: &Policy,
    resident: &dyn Fn(u32) -> Option<u64>,
) -> Vec<Outcome> {
    let stop = AtomicBool::new(false);
    let watch = Watch {
        stop: &stop,
        memory: &calm,
        every: Duration::from_secs(60),
        progress: &mut Vec::new(),
        grace: Duration::from_millis(200),
        settle: Duration::ZERO,
        resident,
    };
    run_with(jobs, policy, |_| Ok(false), &no_finish(), watch).unwrap()
}

/// A job past its wall time, or above its resident memory, is stopped and
/// says which limit stopped it; one within its limits is not.
#[rstest]
#[case::wall(Limits { wall_s: Some(0.3), resident_mib: None }, Some(Stopped::TimedOut))]
#[case::memory(Limits { wall_s: None, resident_mib: Some(100) }, Some(Stopped::OverMemory))]
#[case::within(Limits { wall_s: Some(60.0), resident_mib: Some(1 << 20) }, None)]
fn a_job_past_its_limits_is_stopped(#[case] limits: Limits, #[case] stopped: Option<Stopped>) {
    let dir = scratch(&format!("jobs-limits-{stopped:?}"));
    let job = Job {
        limits,
        ..sh(&dir, "slow", 1.0, 0, "sleep 1")
    };
    // The child holds 200 MiB, as the reading says.
    let started = Instant::now();
    let outcomes = run_limited(vec![job], &ONE, &|_| Some(200 * nakkash_machine::MIB));
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].stopped, stopped);
    assert_eq!(outcomes[0].succeeded(), stopped.is_none());
    match stopped {
        Some(_) => assert!(started.elapsed() < Duration::from_millis(900)),
        None => assert!(outcomes[0].status.success()),
    }
}

/// A child that exited is never held to its wall limit, however long its
/// finish step takes after it.
#[test]
fn a_job_that_exited_in_time_never_timed_out() {
    let dir = scratch("jobs-exited-in-time");
    let job = Job {
        limits: Limits {
            wall_s: Some(0.3),
            resident_mib: None,
        },
        ..sh(&dir, "quick", 1.0, 0, "")
    };
    let finish: Finish = Arc::new(|_: &Job| {
        thread::sleep(Duration::from_millis(800));
        Ok(())
    });
    let stop = AtomicBool::new(false);
    let watch = Watch {
        stop: &stop,
        memory: &calm,
        every: Duration::from_secs(60),
        progress: &mut Vec::new(),
        grace: Duration::from_millis(200),
        settle: Duration::ZERO,
        resident: &|_| None,
    };
    let outcomes = run_with(vec![job], &ONE, |_| Ok(false), &finish, watch).unwrap();
    assert_eq!(outcomes[0].stopped, None, "{outcomes:?}");
    assert!(outcomes[0].succeeded());
    assert!(outcomes[0].wall_s < 0.3, "{}", outcomes[0].wall_s);
}

/// A time-out stands only past the wall limit.
#[rstest]
#[case::in_time(Some(Stopped::TimedOut), 0.2, None)]
#[case::late(Some(Stopped::TimedOut), 0.4, Some(Stopped::TimedOut))]
#[case::memory(Some(Stopped::OverMemory), 0.2, Some(Stopped::OverMemory))]
#[case::halted(Some(Stopped::Halted), 0.2, Some(Stopped::Halted))]
#[case::running(None, 0.4, None)]
fn a_time_out_stands_only_past_the_limit(
    #[case] stopped: Option<Stopped>,
    #[case] wall_s: f64,
    #[case] expected: Option<Stopped>,
) {
    let limits = Limits {
        wall_s: Some(0.3),
        resident_mib: None,
    };
    assert_eq!(stopped_for(stopped, wall_s, &limits), expected);
}

#[test]
fn a_run_that_halts_stops_the_running_jobs_at_a_failure() {
    let dir = scratch("jobs-halt");
    let jobs = vec![
        sh(&dir, "fails", 1.0, 0, "sleep 0.2; exit 3"),
        sh(&dir, "long", 2.0, 0, "sleep 30"),
        sh(&dir, "later", 0.5, 0, "true"),
    ];
    let policy = Policy {
        slots: 2,
        halt: true,
        start: Start::AsGiven,
        ..ONE
    };
    let started = Instant::now();
    let outcomes = run_limited(jobs, &policy, &|_| None);
    assert!(started.elapsed() < Duration::from_secs(5));
    let ended: Vec<(&str, Option<Stopped>)> = outcomes
        .iter()
        .map(|o| (o.job.as_str(), o.stopped))
        .collect();
    assert_eq!(ended, [("fails", None), ("long", Some(Stopped::Halted))]);
}

#[test]
fn jobs_start_in_the_order_given_when_asked() {
    let dir = scratch("jobs-as-given");
    let append = r#"echo "$0" >> "$JOB_DIR/order""#;
    let jobs = [("short", 1.0), ("long", 3.0), ("middle", 2.0)]
        .map(|(id, cost)| Job {
            argv: ["sh", "-c", append, id].map(OsString::from).to_vec(),
            ..sh(&dir, id, cost, 0, "")
        })
        .to_vec();
    let policy = Policy {
        start: Start::AsGiven,
        ..ONE
    };
    run_limited(jobs, &policy, &|_| None);
    assert_eq!(
        fs::read_to_string(dir.join("order")).unwrap(),
        "short\nlong\nmiddle\n"
    );
}

/// Each error text the runner stops with, pinned once.
#[test]
fn jobs_error_messages() {
    let dir = scratch("jobs-messages");
    let missing = Job {
        argv: vec![OsString::from("/nonexistent/program")],
        ..sh(&dir, "missing", 1.0, 0, "")
    };
    let start = run_here(vec![missing], &ONE, &calm, &mut Vec::new()).unwrap_err();
    let empty = Job {
        argv: Vec::new(),
        ..sh(&dir, "empty", 1.0, 0, "")
    };
    let no_program = run_here(vec![empty], &ONE, &calm, &mut Vec::new()).unwrap_err();
    let lines = [
        start.to_string(),
        no_program.to_string(),
        stopped(&[], 2, 1, &[]).to_string(),
        stopped(&[], 2, 1, &["m001/0/one".to_owned()]).to_string(),
    ];
    insta::assert_snapshot!(lines.join("\n"));
}

/// A reap whose wait for the exit failed never holds the lock across a
/// blocking wait: a signal can take it while the child still runs, and the
/// reap still returns the child's exit.
#[test]
fn a_failed_wait_never_holds_the_reap_lock_while_the_child_runs() {
    let mut child = Command::new("sleep").arg("1").spawn().unwrap();
    let reaped = Arc::new(Mutex::new(false));
    let reaping = Arc::clone(&reaped);
    let waiter = thread::spawn(move || {
        let failed = Err(std::io::Error::other("no wait"));
        reap(&mut child, &reaping, failed)
    });
    let started = Instant::now();
    let mut taken = 0;
    while started.elapsed() < Duration::from_millis(500) {
        if reaped.try_lock().is_ok_and(|reaped| !*reaped) {
            taken += 1;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(taken > 0, "the lock was held while the child ran");
    let status = waiter.join().unwrap().unwrap();
    assert!(status.success());
    assert!(*reaped.lock().unwrap());
}
