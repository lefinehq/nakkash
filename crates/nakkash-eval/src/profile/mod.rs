//! What the toolchain's coverage tools write, read: the text form of a
//! merged profile ([`text`]: each function's counters, by its symbol), the
//! JSON export of a binary's coverage map ([`export`]: each function's
//! symbol, file and lines), and the two joined ([`table`]): the functions
//! of the tree a binary was built from, and which of them a run executed.
//! A symbol's crate is read from its mangling ([`symbol`]).
//!
//! Function symbols and hashes depend on the build (its paths and its
//! platform), so a profile is only ever matched against the export of the
//! binary that wrote it.

pub mod export;
pub mod symbol;
pub mod table;
pub mod text;
