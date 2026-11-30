//! A raw profile, as a binary built with coverage counters writes it at
//! exit, merged into its text form by the toolchain's profile tool
//! (`llvm-profdata merge --text`) and read ([`crate::text`]).
//!
//! The raw form changes with the toolchain; the text form is what this
//! crate reads, so every reader of counters goes through the tool: the
//! evaluator for a frame's functions, the fuzzer for a case's features.

use std::path::Path;
use std::process::Command;

use nakkash_format::{Diagnostic, Kind, Place, Result};

use crate::text::{self, Counted};

/// The profile tool's name, in the toolchain's tool folder
/// (`lib/rustlib/<host>/bin` below its sysroot).
pub const PROFDATA: &str = "llvm-profdata";

/// Which functions a merge writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Functions {
    /// Every function the binary counts, those that never ran with zero
    /// counters: what pins a binary's table of functions.
    All,
    /// Only those that ran (`--sparse`): what a run reached, in a twentieth
    /// of the text and about half the time for the `nakkash` binary.
    Ran,
}

impl Functions {
    /// The profile tool's arguments for a merge into text on stdout.
    fn args(self) -> &'static [&'static str] {
        match self {
            Functions::All => &["merge", "--text", "-o", "-"],
            Functions::Ran => &["merge", "--sparse", "--text", "-o", "-"],
        }
    }
}

/// The raw profile at `path`, merged into text by the profile tool in the
/// folder `tools` and read: the `functions` asked for, with their
/// counters.
///
/// # Errors
/// An I/O diagnostic when the tool cannot run or fails, with what it said;
/// an invalid one when what it writes is not text; a syntax one, under
/// the profile's path, when the text does not read.
pub fn merged(tools: &Path, path: &Path, functions: Functions) -> Result<Vec<Counted>> {
    let tool = tools.join(PROFDATA);
    let output = Command::new(&tool)
        .args(functions.args())
        .arg(path)
        .output()
        .map_err(|e| Diagnostic::io("run", &tool, &e))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(Diagnostic::new(
            Kind::Io,
            format!("cannot merge `{}`: {}", path.display(), said.trim()),
        ));
    }
    let text = String::from_utf8(output.stdout).map_err(|_| {
        Diagnostic::new(
            Kind::Invalid,
            format!("the merged profile of `{}` is not text", path.display()),
        )
    })?;
    text::parse(&text).map_err(|e| e.under(Place::other(path.display().to_string())))
}

#[cfg(test)]
#[path = "../tests/unit/merge.rs"]
pub(crate) mod tests;
