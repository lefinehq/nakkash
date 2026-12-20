//! A run's progress: jobs done, the predicted core-seconds of the jobs
//! done, and the time left, estimated from the costs: the time so far per
//! core-second done, times the core-seconds left.

use std::time::Duration;

/// What a run has done so far.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Progress {
    /// Every job of the run, done before (resumed) or not.
    pub jobs: usize,
    /// The jobs a run before this one finished, which this one skips.
    pub resumed: usize,
    /// The jobs this run finished.
    pub done: usize,
    /// The predicted core-seconds of the jobs this run has to do.
    pub cost: f64,
    /// The predicted core-seconds of the jobs it finished.
    pub cost_done: f64,
}

impl Progress {
    /// A run of `jobs` jobs, of which `resumed` are done already, with
    /// `cost` predicted core-seconds to do.
    pub fn new(jobs: usize, resumed: usize, cost: f64) -> Progress {
        Progress {
            jobs,
            resumed,
            cost,
            ..Progress::default()
        }
    }

    /// Counts a finished job of predicted `cost`.
    pub fn finish(&mut self, cost: f64) {
        self.done += 1;
        self.cost_done += cost;
    }

    /// The time left after `elapsed`, from the time per core-second done;
    /// none before any cost is done.
    pub fn eta(&self, elapsed: Duration) -> Option<Duration> {
        if self.cost_done <= 0.0 {
            return None;
        }
        let left = (self.cost - self.cost_done).max(0.0);
        Duration::try_from_secs_f64(elapsed.as_secs_f64() * left / self.cost_done).ok()
    }

    /// The progress line after `elapsed`: `jobs 12/340 (5 resumed), core-s
    /// 123/4567, 1m 03s, eta 5m 31s`.
    pub fn line(&self, elapsed: Duration) -> String {
        let resumed = match self.resumed {
            0 => String::new(),
            n => format!(" ({n} resumed)"),
        };
        let eta = self.eta(elapsed).map_or("eta unknown".to_owned(), |eta| {
            format!("eta {}", clock(eta))
        });
        format!(
            "jobs {}/{}{resumed}, core-s {:.0}/{:.0}, {}, {eta}",
            self.done + self.resumed,
            self.jobs,
            self.cost_done,
            self.cost,
            clock(elapsed)
        )
    }
}

/// `time` as `1h 02m 03s`, `2m 03s` or `3s`.
fn clock(time: Duration) -> String {
    let s = time.as_secs();
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, s) => format!("{h}h {m:02}m {s:02}s"),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/jobs/progress.rs"]
mod tests;
