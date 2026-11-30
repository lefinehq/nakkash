//! What a binary's coverage says about the tree it was built from: the
//! readers of what the toolchain's coverage tools write (the text form of a
//! merged profile, the JSON export of a binary's coverage map, a symbol's
//! crate) live in [`nakkash_profile`], and [`table`] joins the two: the
//! functions of the tree a binary was built from, and which of them a run
//! executed.
//!
//! Function symbols and hashes depend on the build (its paths and its
//! platform), so a profile is only ever matched against the export of the
//! binary that wrote it.

pub mod table;
