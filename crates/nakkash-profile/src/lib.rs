//! What the toolchain's coverage tools write, read: the text form of a
//! merged profile ([`text`]: each function's counters, by its symbol) and
//! the JSON export of a binary's coverage map ([`export`]: each function's
//! symbol, file and lines). A symbol's crate is read from its mangling
//! ([`symbol`]), and a raw profile is merged into text by the toolchain's
//! profile tool ([`merge`]).
//!
//! Function symbols and hashes depend on the build (its paths and its
//! platform), so a profile is only ever matched against the export of the
//! binary that wrote it; the evaluator joins the two into its table of a
//! tree's functions.
//!
//! The evaluator and the fuzzer both read coverage through this crate, so
//! the fuzzer never links the evaluator, which must never be linked by what
//! it judges ([D103], [D98]).
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations
//! [D98]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d98-the-evaluator-decides-which-frames-a-change-can-affect-from-the-code-each-frame-ran

pub mod export;
pub mod merge;
pub mod symbol;
pub mod text;
