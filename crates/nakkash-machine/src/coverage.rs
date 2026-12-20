//! A process's coverage counters, or flags, split in two phases: what ran before a
//! point, written to a file of its own, and what ran after it, written at
//! exit, so the code that builds a frame's lists is told apart from the
//! code that draws them.
//!
//! The counters exist only in a binary built with them and with
//! `--cfg nakkash_coverage`; there the runtime that keeps them is called
//! through its own symbols, which are linked only when called. Everywhere
//! else [`dump_phase`] refuses, touching nothing.
//!
//! A flag build (`--cfg nakkash_flagcov`, the evaluator's D109) keeps a
//! flag per block instead, set by the code SanitizerCoverage put in it;
//! its runtime is here (the module `counters` in that build): it writes the set
//! flags' indices at exit to the file `NAKKASH_FLAGCOV_FILE` names, and
//! [`dump_phase`] writes those so far and clears them, as the counters do.
//! `NAKKASH_FLAGCOV_TABLE` names a file for the flags' PC table, written at
//! exit too.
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
/// (`cfg(nakkash_coverage)`) or flags (`cfg(nakkash_flagcov)`).
pub const COUNTED: bool = cfg!(any(nakkash_coverage, nakkash_flagcov));

#[cfg(all(nakkash_coverage, nakkash_flagcov))]
compile_error!("a binary keeps coverage counters or flags, not both");

#[cfg(all(nakkash_flagcov, not(target_os = "macos")))]
compile_error!("the flag runtime takes the image's slide from dyld: macOS only");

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
#[cfg(not(any(nakkash_coverage, nakkash_flagcov)))]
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

/// The flags' runtime, in a flag build (`cfg(nakkash_flagcov)`): the
/// symbols SanitizerCoverage's module constructors call with the flags'
/// and the PC table's bounds, and the writes.
///
/// Every object of the build has a constructor that calls both with the
/// bounds of the whole linked section, so each call gives the same bounds;
/// one that gives others is reported at exit. The exit write is hooked at
/// the first call, before `main`, so it runs after every exit handler the
/// program registers later.
#[cfg(nakkash_flagcov)]
mod counters {
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use nakkash_format::{Diagnostic, Kind, Result};

    /// The file the set flags' indices are written to at exit.
    const FLAGS_VARIABLE: &str = "NAKKASH_FLAGCOV_FILE";
    /// The file the PC table is written to at exit.
    const TABLE_VARIABLE: &str = "NAKKASH_FLAGCOV_TABLE";

    /// The flags' bounds.
    static FLAGS: Bounds = Bounds::new();
    /// The PC table's bounds.
    static PCS: Bounds = Bounds::new();
    /// Whether a constructor gave other bounds than the first.
    static MISMATCH: AtomicBool = AtomicBool::new(false);
    /// Whether the exit write is hooked.
    static HOOKED: AtomicBool = AtomicBool::new(false);
    /// Whether the process split its flags already.
    static SPLIT: AtomicBool = AtomicBool::new(false);

    unsafe extern "C" {
        /// Calls `f` at exit, after the handlers registered later.
        fn atexit(f: extern "C" fn()) -> i32;
        /// How far the loader moved the image `image` (0: the program).
        fn _dyld_get_image_vmaddr_slide(image: u32) -> isize;
    }

    /// A section's bounds as a constructor gave them.
    struct Bounds {
        start: AtomicUsize,
        stop: AtomicUsize,
    }

    impl Bounds {
        const fn new() -> Bounds {
            Bounds {
                start: AtomicUsize::new(0),
                stop: AtomicUsize::new(0),
            }
        }

        /// Keeps the first bounds; marks any other.
        fn keep(&self, start: usize, stop: usize) {
            let first =
                (self.start).compare_exchange(0, start, Ordering::AcqRel, Ordering::Acquire);
            match first {
                Ok(_) => self.stop.store(stop, Ordering::Release),
                Err(held) if held != start || self.stop.load(Ordering::Acquire) != stop => {
                    MISMATCH.store(true, Ordering::Release);
                }
                Err(_) => {}
            }
            if !HOOKED.swap(true, Ordering::AcqRel) {
                // SAFETY: `at_exit` takes nothing and lives as long as the
                // program; a failed registration only loses the exit write,
                // which the evaluator then finds missing.
                unsafe { atexit(at_exit) };
            }
        }

        /// The bounds, (0, 0) when no constructor gave any.
        fn get(&self) -> (usize, usize) {
            (
                self.start.load(Ordering::Acquire),
                self.stop.load(Ordering::Acquire),
            )
        }
    }

    /// Called by every object's constructor with the bounds of the flags.
    ///
    /// # Safety
    /// `start..stop` is the linked section of the flags, which lives as
    /// long as the program.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn __sanitizer_cov_bool_flag_init(start: *mut bool, stop: *mut bool) {
        FLAGS.keep(start as usize, stop as usize);
    }

    /// Called by every object's constructor with the bounds of the PC
    /// table.
    ///
    /// # Safety
    /// `start..stop` is the linked section of the PC table, which lives as
    /// long as the program.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn __sanitizer_cov_pcs_init(start: *const usize, stop: *const usize) {
        PCS.keep(start as usize, stop as usize);
    }

    /// Each flag, read without tearing by the code that sets it.
    fn flags() -> &'static [AtomicBool] {
        let (start, stop) = FLAGS.get();
        if start == 0 || stop <= start {
            return &[];
        }
        // SAFETY: the bounds are the flags' linked section, which lives as
        // long as the program; an `AtomicBool` has a `bool`'s layout, and
        // instrumented code only ever stores 1 into a flag.
        unsafe { std::slice::from_raw_parts(start as *const AtomicBool, stop - start) }
    }

    /// Writes the indices of the set flags to `path`, little-endian `u32`s.
    fn write_set(path: &Path) -> std::io::Result<()> {
        let set: Vec<u8> = (flags().iter().enumerate())
            .filter(|(_, flag)| flag.load(Ordering::Relaxed))
            .flat_map(|(at, _)| (at as u32).to_le_bytes())
            .collect();
        std::fs::write(path, set)
    }

    /// Writes the PC table to `path`: each flag's block address with the
    /// image's slide taken off, then its flags, little-endian `u64`s.
    fn write_table(path: &Path) -> std::io::Result<()> {
        let (start, stop) = PCS.get();
        let words = match start {
            0 => &[][..],
            // SAFETY: the bounds are the PC table's linked section, words
            // that live as long as the program.
            _ => unsafe { std::slice::from_raw_parts(start as *const usize, (stop - start) / 8) },
        };
        // SAFETY: takes an image index; 0 is the program, always loaded.
        let slide = unsafe { _dyld_get_image_vmaddr_slide(0) } as usize;
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        for entry in words.chunks_exact(2) {
            out.write_all(&(entry[0].wrapping_sub(slide) as u64).to_le_bytes())?;
            out.write_all(&(entry[1] as u64).to_le_bytes())?;
        }
        out.flush()
    }

    /// The exit write: the table, then the flags, each when asked for.
    extern "C" fn at_exit() {
        if MISMATCH.load(Ordering::Acquire) {
            eprintln!("nakkash: the flags' constructors gave other bounds; no flags written");
            return;
        }
        for (variable, write) in [
            (
                TABLE_VARIABLE,
                write_table as fn(&Path) -> std::io::Result<()>,
            ),
            (FLAGS_VARIABLE, write_set),
        ] {
            if let Some(path) = std::env::var_os(variable)
                && let Err(e) = write(Path::new(&path))
            {
                eprintln!("nakkash: cannot write {}: {e}", Path::new(&path).display());
            }
        }
    }

    /// Writes the flags so far to `path` and clears them.
    ///
    /// # Errors
    /// As [`super::dump_phase`].
    pub(super) fn dump(path: &Path) -> Result<()> {
        if SPLIT.swap(true, Ordering::AcqRel) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the coverage flags were split once already in this process",
            )
            .expected("one split a process"));
        }
        write_set(path).map_err(|e| Diagnostic::io("write", path, &e))?;
        for flag in flags() {
            flag.store(false, Ordering::Relaxed);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/coverage.rs"]
mod tests;
