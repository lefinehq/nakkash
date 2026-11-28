//! The evaluator (design §4, Plan B): judges a candidate tree against a
//! base record, drawing only the frames a change can reach, and assembles
//! the candidate's ledger through the exact reuse path.
//!
//! - [`rules`]: what a change makes a run do, compiled in;
//! - [`trees`]: the trees it judges, and the checks that each binary is its
//!   tree's and that the evaluator lies outside them.

pub mod rules;
pub mod trees;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod support;
