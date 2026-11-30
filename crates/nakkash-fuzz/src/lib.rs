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
//! - [`case`]: a scene with its predicate, frames and signature, as a
//!   folder a test replays.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

pub mod case;
pub mod ddmin;
pub mod pointer;
pub mod predicate;
pub mod reduce;
pub mod refs;
pub mod tree;

#[cfg(test)]
#[path = "../tests/unit/support.rs"]
mod support;
