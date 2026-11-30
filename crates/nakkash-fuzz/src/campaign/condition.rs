//! The run conditions a case is probed under: its thread count and memory
//! budget, as `nakkash-eval cover` names them (`one/default`,
//! `production/default`, `production/512`). A function reached under one
//! condition and not another is a feature of its own ([D103]): the paths
//! of one thread, of many, and of a tight budget, where eviction and
//! admission run, differ.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::fmt;

use crate::exec::Child;

/// How many threads a condition draws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Threads {
    /// One.
    One,
    /// The run's production count: the most a probe may use.
    Production,
}

/// The memory budget a condition draws within.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Memory {
    /// The binary's own budget.
    Default,
    /// A cap, in MiB (`--mem-mib`).
    Mib(u64),
}

/// One run condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Condition {
    /// Its threads.
    pub threads: Threads,
    /// Its memory budget.
    pub memory: Memory,
}

/// The tight budget of the third condition, in MiB: the evaluator's.
pub const TIGHT_MIB: u64 = 512;

/// The conditions cases are probed under, in turn: the evaluator's.
pub const CONDITIONS: [Condition; 3] = [
    Condition {
        threads: Threads::One,
        memory: Memory::Default,
    },
    Condition {
        threads: Threads::Production,
        memory: Memory::Default,
    },
    Condition {
        threads: Threads::Production,
        memory: Memory::Mib(TIGHT_MIB),
    },
];

impl Condition {
    /// Its thread count when the production count is `production`.
    pub fn thread_count(self, production: usize) -> usize {
        match self.threads {
            Threads::One => 1,
            Threads::Production => production.max(1),
        }
    }

    /// Its budget's `--mem-mib`, when it caps one.
    pub fn mem_mib(self) -> Option<u64> {
        match self.memory {
            Memory::Default => None,
            Memory::Mib(mib) => Some(mib),
        }
    }

    /// `child`, started under this condition.
    pub fn child(self, child: &Child, production: usize) -> Child {
        Child {
            threads: Some(self.thread_count(production)),
            mem_mib: self.mem_mib(),
            ..child.clone()
        }
    }
}

impl fmt::Display for Condition {
    /// `one/default`, `production/512`, as the evaluator writes them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let threads = match self.threads {
            Threads::One => "one",
            Threads::Production => "production",
        };
        match self.memory {
            Memory::Default => write!(f, "{threads}/default"),
            Memory::Mib(mib) => write!(f, "{threads}/{mib}"),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/campaign/condition.rs"]
mod tests;
