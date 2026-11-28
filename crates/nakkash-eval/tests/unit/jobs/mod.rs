//! Unit tests for `src/jobs/mod.rs`, with `sh` children: jobs start
//! longest first, wait for memory, are not run again when their output is
//! complete, and an interrupt stops the runner's own children only.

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
        peak_mib,
        output: dir.join(format!("{id}.out")),
        log: dir.join("logs").join(format!("{id}.log")),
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
    mem_cap_mib: u64::MAX,
    floor_mib: 0,
    fail_fast: false,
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

/// A job waits while it would pass the cap beside what runs, or while
/// the memory the system could give would fall below the floor.
#[rstest]
#[case::cap(Policy { slots: 2, mem_cap_mib: 10_240, floor_mib: 0, fail_fast: false }, false)]
#[case::floor(Policy { slots: 2, mem_cap_mib: u64::MAX, floor_mib: 4096, fail_fast: false }, true)]
fn admission_holds_a_job_until_memory_frees(#[case] policy: Policy, #[case] by_floor: bool) {
    let dir = scratch(&format!("jobs-admission-{by_floor}"));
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
    // The machine has room for one 6 GiB job above the floor, until the
    // first has ended.
    let first_end = dir.join("first.end");
    let memory = || {
        readings.fetch_add(1, Ordering::SeqCst);
        Reading {
            available_mib: Some(match (by_floor, first_end.exists()) {
                (true, false) => 4096 + 6143,
                _ => 1 << 20,
            }),
            pressed: false,
        }
    };
    let outcomes = run_here(vec![second, first], &policy, &memory, &mut Vec::new()).unwrap();
    assert!(
        dir.join("second.after").is_file(),
        "the second job started before the first ended"
    );
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.iter().all(|o| o.status.success()));
    assert!(readings.load(Ordering::SeqCst) > 1);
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
    for pid in &pids {
        let pid = fs::read_to_string(pid).unwrap();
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
        stopped(&[], 2, 1).to_string(),
    ];
    insta::assert_snapshot!(lines.join("\n"));
}
