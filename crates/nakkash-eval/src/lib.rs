//! The evaluator (design §4, Plan B): judges a candidate tree against a
//! base record, drawing only the frames a change can reach, and assembles
//! the candidate's ledger through the exact reuse path.
//!
//! - [`rules`]: what a change makes a run do, compiled in;
//! - [`trees`]: the trees it judges, and the checks that each binary is its
//!   tree's and that the evaluator lies outside them;
//! - [`jobs`]: the runner of its child processes, longest first within the
//!   memory it may use, each in a process group of its own;
//! - [`profile`]: the coverage counters the toolchain's tools write, read;
//! - [`cover`]: which functions each frame of a base record runs, under
//!   every run condition, and [`history`], what they cost;
//! - [`record`]: a base record, made by sample, longest first;
//! - [`source`]: every item of the code the binary is built from, with its
//!   lines and the names it uses;
//! - [`change`]: what differs between two trees, judged by the rules;
//! - [`compiled`]: each tree's compiled code, cut into atoms and digested,
//!   and what differs between two trees' (D106);
//! - [`select`]: the frames a change can affect, each with its reason;
//! - [`mutate`]: mechanical edits that test the selection;
//! - [`plan`]: a selective run's frame jobs, their order and its audit;
//! - [`run`]: a candidate judged against a base record, its ledger
//!   assembled through the exact reuse path;
//! - [`compare`]: two runs, frame by frame, bit for bit;
//! - [`pin`]: the evaluator's own build, which must be a clean commit's;
//! - [`regions`]: the lines of listed items in a base tree, the only lines
//!   a search's candidate may change, and [`confine`], which refuses a
//!   candidate that changes anything else, before it is built.
//!
//! It runs on Unix: its children are stopped by their process groups.

pub mod change;
pub mod compare;
pub mod compiled;
pub mod confine;
pub mod cover;
pub mod history;
pub mod jobs;
pub mod mutate;
pub mod pin;
pub mod plan;
pub mod profile;
pub mod record;
pub mod regions;
pub mod rules;
pub mod run;
pub mod select;
pub mod source;
pub mod trees;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod support;
