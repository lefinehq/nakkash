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
//! start-up by its environment (the default name when none was given), so
//! the write it makes at exit holds only what ran after the split, and no
//! file holds a phase twice.

use std::path::Path;

use nakkash_format::{Diagnostic, Kind, Result};

/// Whether this binary was built with coverage counters
/// (`cfg(nakkash_coverage)`).
pub const COUNTED: bool = cfg!(nakkash_coverage);

/// Writes the coverage counters so far to `path`, which it replaces, and
/// resets them, so the counters the process writes at exit hold only what
/// runs after this call.
///
/// # Errors
/// An invalid diagnostic, before anything is written, in a binary built
/// without coverage counters ([`require_counters`]), or for a path holding
/// a nul byte; an I/O one when an earlier file at `path` cannot be
/// removed or the counters cannot be written.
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

/// The calls into the counters' runtime, in a binary built with them. Each
/// call leaks its two file names, a few bytes, once a process.
#[cfg(nakkash_coverage)]
mod counters {
    use std::ffi::{CString, c_char, c_int};
    use std::path::Path;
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

    /// `path` as a C string that lives for the rest of the process: the
    /// runtime may keep the pointer it is given.
    ///
    /// # Errors
    /// An invalid diagnostic for a path holding a nul byte.
    fn kept(path: &Path) -> Result<&'static CString> {
        let name = CString::new(path.as_os_str().as_encoded_bytes()).map_err(|e| {
            Diagnostic::new(Kind::Invalid, format!("`{}`: {e}", path.display()))
                .expected("a path without nul bytes")
        })?;
        Ok(Box::leak(Box::new(name)))
    }

    /// Writes the counters so far to `path`, resets them and points the
    /// runtime back at its start-up file, in that order.
    ///
    /// # Errors
    /// As [`super::dump_phase`].
    pub(super) fn dump(path: &Path) -> Result<()> {
        let phase = kept(path)?;
        let rest = match std::env::var_os(FILE_VARIABLE) {
            Some(file) => kept(Path::new(&file))?.as_ptr(),
            None => std::ptr::null(),
        };
        // A write appends to a file of the same name, so one from before
        // goes first.
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(Diagnostic::io("remove", path, &e));
            }
            _ => {}
        }
        // SAFETY: the pointer is to a nul-terminated string that lives for
        // the rest of the process (`kept`), and the runtime reads it as a
        // file name pattern.
        unsafe { __llvm_profile_set_filename(phase.as_ptr()) };
        // SAFETY: takes no argument; the runtime writes its counters to
        // the file set above.
        let written = unsafe { __llvm_profile_write_file() };
        // SAFETY: takes no argument; the runtime zeroes its own counters.
        unsafe { __llvm_profile_reset_counters() };
        // SAFETY: `rest` is null, which the runtime takes as its default
        // name, or a nul-terminated string that lives for the rest of the
        // process (`kept`).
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

#[cfg(test)]
#[path = "../tests/unit/coverage.rs"]
mod tests;
