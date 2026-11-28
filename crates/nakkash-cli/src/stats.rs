//! `--stats`: what a command cost the machine ([D90]), printed at its end:
//! time, memory and the budget, the allocator's block store, and, when it
//! compared any, how many compared frames (a diff's, a fidelity run's,
//! `frames`') it drew and reused from a record or drawn frames.
//!
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d90-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is-under-one-memory-budget

use std::time::Instant;

use nakkash_engine::FrameCounts;
use nakkash_machine::blocks::BlockStats;
use nakkash_machine::{MIB, Swap};

/// What was true when the command started.
pub struct Start {
    at: Instant,
    swap: Option<Swap>,
}

impl Start {
    /// Now.
    pub fn now() -> Start {
        Start {
            at: Instant::now(),
            swap: nakkash_machine::swap(),
        }
    }

    /// The summary, one line per kind of resource, each starting `stats:`.
    pub fn report(&self) -> Vec<String> {
        let usage = nakkash_machine::usage();
        let memory = nakkash_engine::memory_stats();
        let frames = nakkash_engine::frame_counts();
        let over = memory.peak_working.saturating_sub(memory.budget);
        let swap = match (self.swap, nakkash_machine::swap()) {
            (Some(before), Some(after)) => after.since(before),
            _ => "unknown".to_owned(),
        };
        let written = match usage.written {
            Some(bytes) => format!("{bytes} B"),
            None => "unknown".to_owned(),
        };
        [
            format!(
                "stats: time: wall {:.2} s, user {:.2} s, system {:.2} s",
                self.at.elapsed().as_secs_f64(),
                usage.user.as_secs_f64(),
                usage.system.as_secs_f64()
            ),
            format!(
                "stats: memory: peak resident {:.1} MiB; budget {:.0} MiB, held at most {:.1} MiB, working grids at most {:.1} MiB ({:.1} MiB over the budget), beside the grids at most {:.1} MiB, rising by at most {:.1} MiB between readings",
                mib(usage.peak_resident),
                mib(memory.budget),
                mib(memory.peak),
                mib(memory.peak_working),
                mib(over),
                mib(memory.outside),
                mib(memory.rise),
            ),
            format!(
                "stats: budget: reached {} times; drawings let go {}; grids made {}; kept blocks let go {:.1} MiB; frames held back {}; frames at once at most {}; memory pressure {} times",
                memory.hits,
                memory.evictions,
                memory.made,
                mib(memory.trimmed_bytes),
                memory.held_back,
                memory.frames_at_once,
                memory.pressed,
            ),
            blocks_line(nakkash_machine::blocks::stats()),
            format!(
                "stats: plan: drawings reused {}; frames copied {}",
                nakkash_engine::drawings_reused(),
                nakkash_engine::frames_copied(),
            ),
        ]
        .into_iter()
        .chain(frames_line(frames))
        .chain([
            format!("stats: swap: {} major faults; {swap}", usage.major_faults),
            format!("stats: storage: written {written}"),
        ])
        .collect()
    }
}

/// Bytes as mebibytes.
fn mib(bytes: u64) -> f64 {
    bytes as f64 / MIB as f64
}

/// The line of the allocator's block store: the big blocks the system
/// mapped fresh and those the store handed out again, those that left the
/// process (and of them, those let go unused), and what the store keeps
/// now and kept at most.
fn blocks_line(blocks: BlockStats) -> String {
    format!(
        "stats: blocks: mapped {}, reused {}; unmapped {} ({} let go unused); kept now {:.1} MiB, at most {:.1} MiB",
        blocks.mapped,
        blocks.reused,
        blocks.unmapped,
        blocks.stale,
        mib(blocks.kept),
        mib(blocks.kept_peak),
    )
}

/// The line of the compared frames a command drew and reused from a
/// record or drawn frames; none for a command that compared none, such as `render`.
fn frames_line(frames: FrameCounts) -> Option<String> {
    (frames.drawn + frames.read > 0).then(|| {
        format!(
            "stats: compared frames: drawn {}, reused {}",
            frames.drawn, frames.read
        )
    })
}

#[cfg(test)]
#[path = "../tests/unit/stats.rs"]
mod tests;
