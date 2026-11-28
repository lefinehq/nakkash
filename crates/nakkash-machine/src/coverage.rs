//! A process's coverage counters split in two phases: what ran before a
//! point, written to a file of its own, and what ran after it, written at
//! exit, so the code that builds a frame's lists is told apart from the
//! code that draws them.
//!
//! The counters exist only in a binary built with them and with
//! `--cfg nakkash_coverage`; there the runtime that keeps them is called
//! through its own symbols, which are linked only when called. Everywhere
//! else [`dump_phase`] refuses, touching nothing.
//!
//! At [`dump_phase`] the counters so far are written to its file, then
//! reset, and the runtime is pointed back at the file it was given at
//! start-up by its environment (the default name when none, or an empty
//! one, was given), so the write it makes at exit holds only what ran
//! after the split, and no file holds a phase twice.
//!
//! Between that write and the reset, counts that other threads add are in
//! neither file: the split is made when no other thread runs counted code,
//! as `nakkash frames --phases` makes it, after every frame's lists are
//! built and before any frame is drawn. A process splits its counters once;
//! a second split is refused, as its first phase would hold only the
//! counts since the first. File names holding `%` are refused: the runtime
//! reads them as patterns, and one of them changes how it writes.

use std::ffi::{CString, OsStr};
use std::path::Path;

use nakkash_format::{Diagnostic, Kind, Result};

/// Whether this binary was built with coverage counters
/// (`cfg(nakkash_coverage)`).
pub const COUNTED: bool = cfg!(nakkash_coverage);

/// Writes the coverage counters so far to `path`, which it replaces, and
/// resets them, so the counters the process writes at exit hold only what
/// runs after this call. Called once a process, when no other thread runs
/// counted code.
///
/// # Errors
/// An invalid diagnostic, before anything is written, in a binary built
/// without coverage counters ([`require_counters`]); for `path`, or the
/// start-up file, holding `%`, which the runtime reads as a pattern, or a nul byte; or on a
/// second call in the process. An I/O one when an earlier file at `path`
/// cannot be removed or the counters cannot be written.
pub fn dump_phase(path: &Path) -> Result<()> {
    require_counters()?;
    counters::dump(path)
}

/// Refuses in a binary built without coverage counters: what a command
/// asks first, before it does the work a phase would split.
///
/// # Errors
/// An invalid diagnostic, expecting a binary built with them.
pub fn require_counters() -> Result<()> {
    match COUNTED {
        true => Ok(()),
        false => Err(Diagnostic::new(
            Kind::Invalid,
            "this binary keeps no coverage counters, so its phases cannot be split",
        )
        .expected("a binary built with coverage counters")),
    }
}

/// The file names a split hands the runtime, as C strings: `path`, for
/// the counters so far, and `start_up`, the file the runtime was given at
/// start-up by its environment, for the counters written at exit; none
/// when it was given none, or an empty one, which the runtime takes as its
/// default name.
///
/// # Errors
/// An invalid diagnostic, with the name, for one holding `%`, which the
/// runtime would read as a pattern, or a nul byte.
#[cfg_attr(
    not(nakkash_coverage),
    allow(dead_code, reason = "split with counters only, tested everywhere")
)]
pub(crate) fn phase_files(
    path: &Path,
    start_up: Option<&OsStr>,
) -> Result<(CString, Option<CString>)> {
    let named = |name: &OsStr| {
        let bytes = name.as_encoded_bytes();
        let refusal = match (bytes.contains(&b'%'), CString::new(bytes)) {
            (true, _) => Err("it holds `%`, which the runtime reads as a pattern".to_owned()),
            (false, Err(e)) => Err(e.to_string()),
            (false, Ok(name)) => Ok(name),
        };
        refusal.map_err(|why| {
            Diagnostic::new(Kind::Invalid, format!("{name:?}: {why}"))
                .expected("a coverage file name without `%` or nul bytes")
        })
    };
    let phase = named(path.as_os_str())?;
    let rest = start_up
        .filter(|name| !name.is_empty())
        .map(named)
        .transpose()?;
    Ok((phase, rest))
}

/// The stub of a binary built without coverage counters: it refuses.
#[cfg(not(nakkash_coverage))]
mod counters {
    use std::path::Path;

    use nakkash_format::Result;

    /// Refuses, touching nothing ([`super::require_counters`]).
    ///
    /// # Errors
    /// Always, as [`super::require_counters`].
    pub(super) fn dump(_path: &Path) -> Result<()> {
        super::require_counters()
    }
}

/// The calls into the counters' runtime, in a binary built with them.
#[cfg(nakkash_coverage)]
mod counters {
    use std::ffi::{CString, c_char, c_int};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::{fs, io};

    use nakkash_format::{Diagnostic, Kind, Result};

    // The runtime's own symbols, present in a binary built with coverage
    // counters and linked because they are called here.
    unsafe extern "C" {
        /// Points the runtime's writes at the file named by the pattern,
        /// or at its default name when null.
        fn __llvm_profile_set_filename(pattern: *const c_char);
        /// Writes the counters so far to the runtime's file; 0 on success.
        fn __llvm_profile_write_file() -> c_int;
        /// Sets every counter back to zero.
        fn __llvm_profile_reset_counters();
    }

    /// The environment variable the runtime reads its file from at
    /// start-up.
    const FILE_VARIABLE: &str = "LLVM_PROFILE_FILE";

    /// Whether the process split its counters already.
    static SPLIT: AtomicBool = AtomicBool::new(false);

    /// `name`, kept for the rest of the process: the runtime may keep the
    /// pointer it is given. Leaked once, as a process splits once.
    fn kept(name: CString) -> &'static CString {
        Box::leak(Box::new(name))
    }

    /// Writes the counters so far to `path`, resets them and points the
    /// runtime back at its start-up file, in that order.
    ///
    /// # Errors
    /// As [`super::dump_phase`].
    pub(super) fn dump(path: &Path) -> Result<()> {
        let start_up = std::env::var_os(FILE_VARIABLE);
        let (phase, rest) = super::phase_files(path, start_up.as_deref())?;
        if SPLIT.swap(true, Ordering::AcqRel) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the coverage counters were split once already in this process",
            )
            .expected("one split a process"));
        }
        let phase = kept(phase);
        let rest = rest.map_or(std::ptr::null(), |rest| kept(rest).as_ptr());
        // A write appends to a file of the same name, so one from before
        // goes first.
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(Diagnostic::io("remove", path, &e));
            }
            _ => {}
        }
        // SAFETY: the pointer is to a nul-terminated string without `%`
        // that lives for the rest of the process (`kept`), and the runtime
        // reads it as a file name.
        unsafe { __llvm_profile_set_filename(phase.as_ptr()) };
        // SAFETY: takes no argument; the runtime writes its counters to
        // the file set above.
        let written = unsafe { __llvm_profile_write_file() };
        // SAFETY: takes no argument; the runtime zeroes its own counters.
        unsafe { __llvm_profile_reset_counters() };
        // SAFETY: `rest` is null, which the runtime takes as its default
        // name, or a nul-terminated string without `%` that lives for the
        // rest of the process (`kept`).
        unsafe { __llvm_profile_set_filename(rest) };
        match written {
            0 => Ok(()),
            code => Err(Diagnostic::new(
                Kind::Io,
                format!(
                    "the coverage counters could not be written to `{}` (code {code})",
                    path.display()
                ),
            )
            .expected("a writable file for the counters")),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/coverage.rs"]
mod tests;
