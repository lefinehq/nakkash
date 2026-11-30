//! Finds and shrinks nakkash's bugs with nakkash alone ([D103]).
//!
//! - [`ddmin`]: delta debugging, the minimising search every reduction
//!   runs, over any list of changes;
//! - [`pointer`](mod@pointer): a place in a scene's JSON, and removing or replacing what
//!   is there;
//! - [`tree`]: the scene as a tree of nodes and keys, read from the
//!   format's own tables;
//! - [`refs`]: what refers to what, from the same tables, and the repair
//!   that follows a removal so a candidate stays a scene;
//! - [`reduce`]: hierarchical delta debugging over the tree, pass by pass,
//!   to the smallest scene that keeps a predicate;
//! - [`predicate`]: what a reduction keeps true, and what a test of it
//!   answers;
//! - [`probe`]: one nakkash process observing one candidate, and
//!   [`exec`], where it runs: here, or in a bounded child of any binary;
//! - [`oracle`]: the predicates of a case, tested by probes;
//! - [`relation`]: the metamorphic relations, each a test, a rule and a
//!   reason, and [`compare`], how far one frame is from another;
//! - [`localise`]: what in nakkash's own frame makes a region differ from
//!   a reference render;
//! - [`case`]: a scene with its predicate, frames and signature, as a
//!   folder a test replays;
//! - [`generate`]: scenes drawn from the format's tables, and mutated with
//!   the same pieces;
//! - [`campaign`]: the fuzz loop: cases drawn and mutated, probed for
//!   crashes and judged by relations, kept when they reach new code, and
//!   every violation reduced and filed.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

pub mod campaign;
pub mod case;
pub mod compare;
pub mod ddmin;
pub mod exec;
pub mod generate;
pub mod localise;
pub mod oracle;
pub mod pointer;
pub mod predicate;
pub mod probe;
pub mod reduce;
pub mod refs;
pub mod relation;
pub mod tree;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod support;
