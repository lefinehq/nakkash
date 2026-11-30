//! What stops a run before its budget, so no run wears the machine
//! ([D103]): the machine starting to swap (the swap in use, or the pages
//! written out to it, rising past their start by more than a limit, 64 MiB
//! unless asked otherwise), or the system saying memory is critically
//! short. Both are machine-wide: no system says whose page was swapped.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use nakkash_machine::{Pressure, Swap};
use serde::{Deserialize, Serialize};

/// Why a run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Stop {
    /// Its time ran out.
    Time,
    /// It ran the cases it was asked for.
    Cases,
    /// The machine swapped this many MiB more than at the start.
    Swap {
        /// The swap added, in MiB.
        grown_mib: f64,
    },
    /// The system said memory was critically short.
    Pressure,
}

/// The machine's state at a run's start, and the limit it is held to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watch {
    /// The swap at the start, when the system says.
    start: Option<Swap>,
    /// The bytes of a page.
    page: u64,
    /// The most swap a run may add, in bytes.
    limit: u64,
}

/// One MiB.
const MIB: u64 = 1 << 20;

impl Watch {
    /// Watches from now, holding the swap added to `limit_mib`.
    pub fn start(limit_mib: u64) -> Watch {
        Watch {
            start: nakkash_machine::swap(),
            page: nakkash_machine::page_size(),
            limit: limit_mib.saturating_mul(MIB),
        }
    }

    /// Why the run should stop now, if it should.
    pub fn check(&self) -> Option<Stop> {
        self.judge(nakkash_machine::swap(), nakkash_machine::pressure())
    }

    /// The swap added since the start, in bytes, when the system says.
    pub fn grown(&self) -> Option<u64> {
        let now = nakkash_machine::swap()?;
        now.grown(self.start?, self.page)
    }

    /// Why a run seeing `now` and `pressure` should stop, if it should:
    /// critical pressure first, then swap added past the limit.
    pub fn judge(&self, now: Option<Swap>, pressure: Pressure) -> Option<Stop> {
        if pressure == Pressure::Critical {
            return Some(Stop::Pressure);
        }
        let grown = now?.grown(self.start?, self.page)?;
        (grown > self.limit).then(|| Stop::Swap {
            grown_mib: grown as f64 / MIB as f64,
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/campaign/watch.rs"]
mod tests;
