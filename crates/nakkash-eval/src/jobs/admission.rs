//! Which job starts next: the longest one that fits, by its predicted cost,
//! within the slots, the threads and the memory the runner may use.
//!
//! A job fits when the threads of the running jobs and its own stay within
//! the threads cap, so jobs of different widths share a machine without
//! oversubscribing it; when the predicted peaks of the running jobs and its
//! own stay within the memory cap; and when the memory the system could
//! still give, where
//! it says, stays above the floor once the job has its peak. Jobs started
//! too lately for the reading to show their use are taken to be at their
//! predicted peaks already: that much less could still be given. Under memory
//! pressure nothing new starts. When nothing runs, the longest pending job
//! starts whatever it predicts, so a job larger than a cap, wider or
//! heavier, still runs, alone.

use std::num::NonZero;

use super::{Job, Policy};

/// What the machine says of its memory when a job may start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reading {
    /// The memory a new process could have now, in MiB, where the system
    /// says.
    pub available_mib: Option<u64>,
    /// Whether the system is pressed for memory.
    pub pressed: bool,
}

/// What runs now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Running {
    /// How many jobs run.
    pub jobs: usize,
    /// The sum of their threads.
    pub threads: usize,
    /// The sum of their predicted peaks, in MiB.
    pub peak_mib: u64,
    /// The sum of the predicted peaks of those started too lately for the
    /// machine's reading to show what they use, in MiB.
    pub settling_mib: u64,
}

/// The index in `pending`, which is ordered longest first, of the job to
/// start now; none when no slot is free or no job fits.
pub fn next(pending: &[Job], running: Running, policy: &Policy, reading: Reading) -> Option<usize> {
    if pending.is_empty() || running.jobs >= policy.slots.max(1) {
        return None;
    }
    if running.jobs == 0 {
        return Some(0);
    }
    if reading.pressed {
        return None;
    }
    pending
        .iter()
        .position(|job| fits(job, running, policy, reading))
}

/// The threads cap a run of `jobs` under `policy` holds: the policy's,
/// else the slots times the widest job's threads, which never holds a job
/// back.
pub fn threads_cap(policy: &Policy, jobs: &[Job]) -> usize {
    let widest = jobs.iter().map(|job| job.threads).max().unwrap_or(1).max(1);
    policy
        .threads_cap
        .map_or_else(|| policy.slots.max(1).saturating_mul(widest), NonZero::get)
}

/// Whether `job` fits beside what runs; with no threads cap in `policy`,
/// threads are not counted.
fn fits(job: &Job, running: Running, policy: &Policy, reading: Reading) -> bool {
    let within_threads = policy
        .threads_cap
        .is_none_or(|cap| running.threads.saturating_add(job.threads) <= cap.get());
    let within_cap = running.peak_mib.saturating_add(job.peak_mib) <= policy.mem_cap_mib;
    let above_floor = reading.available_mib.is_none_or(|free| {
        let needed = policy.floor_mib.saturating_add(job.peak_mib);
        free.saturating_sub(running.settling_mib) >= needed
    });
    within_threads && within_cap && above_floor
}

/// Orders `jobs` longest first by predicted cost; equal costs by id, so
/// the order is the same in every run.
pub fn longest_first(jobs: &mut [Job]) {
    jobs.sort_by(|a, b| b.cost.total_cmp(&a.cost).then_with(|| a.id.cmp(&b.id)));
}

#[cfg(test)]
#[path = "../../tests/unit/jobs/admission.rs"]
mod tests;
