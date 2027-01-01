//! What the machine a render runs on holds and how it is doing ([D90]):
//! how much memory a render may plan with, how hard the machine is pressed
//! for it, and what the process used, so a render stays inside its budget,
//! reacts before the system swaps and says what it cost. It also says how
//! much room a file system has ([`free_space`]) and which system the
//! process runs on ([`system`]), whose maths library a render calls; and,
//! in a binary built with coverage counters, splits them at a point
//! ([`coverage`]). For a runner of child processes, it says how much
//! memory a new process could have ([`available`]), signals a child's
//! process group and catches a request to stop ([`process`]). It holds
//! the process's thread cap ([`set_thread_limit`], [`threads`]) and shares
//! a few items of work among no more threads than it ([`fan`]).
//!
//! The figures come from the operating system: on Linux from `/proc` and
//! the control group (cgroup) the process runs in, which is how a container
//! is limited; on macOS from the kernel's variables. Where the system does
//! not say, the answer is `None` or the calm one, never a guess.
//!
//! Besides `nakkash-videotoolbox`, and `nakkash-fill`'s one block, this is
//! the one crate allowed unsafe code ([D48], [D97]): the few calls into the
//! C library that have no safe form, each in a block that says why it is
//! sound. Its API is safe.
//!
//! [D48]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D048-unsafe-code-lives-only-in-platform-bindings.md
//! [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
//! [D97]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D097-big-blocks-are-kept-in-one-store-inside-the-budget-and-the.md

use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

// Each platform reads some of these; the tests read all of them.
#[allow(dead_code, reason = "each platform reads some parsers, the tests all")]
mod parse;

// The pure part of naming a loaded library, which every platform tests.
#[cfg_attr(
    not(all(target_os = "linux", target_env = "gnu")),
    allow(dead_code, reason = "read with glibc, tested everywhere")
)]
mod library;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod loader;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

mod alloc;
pub mod coverage;
pub mod fan;
pub mod process;

pub use alloc::store as blocks;
pub use alloc::{BIG, GivesBack, held};
pub use parse::Psi;

/// One mebibyte.
pub const MIB: u64 = 1 << 20;

/// The least the default budget grows to below a quarter of memory: 4 GiB,
/// the budget of a render of one or two threads ([D90]).
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
pub const DEFAULT_BUDGET_LEAST: u64 = 4 << 30;

/// What the default budget grows by for each thread a render draws on, as
/// each may draw a frame: 2 GiB, as [`DEFAULT_BUDGET_LEAST`] is for a
/// 2-core job ([D97]).
///
/// [D97]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D097-big-blocks-are-kept-in-one-store-inside-the-budget-and-the.md
pub const DEFAULT_BUDGET_PER_THREAD: u64 = 2 << 30;

/// The budget when the machine's memory is not known: 1 GiB.
pub const DEFAULT_BUDGET_UNKNOWN: u64 = 1 << 30;

/// How hard the machine is pressed for memory, calmest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Pressure {
    /// Memory is to be had.
    #[default]
    Normal,
    /// Memory is getting short: a render keeps less.
    Warning,
    /// The system is about to swap or is swapping: a render keeps nothing
    /// it can draw again.
    Critical,
}

/// The memory a render may plan with, in bytes: the machine's physical
/// memory, or the limit of the container the process runs in when that is
/// lower. `None` when the system does not say.
pub fn memory() -> Option<u64> {
    #[cfg(target_os = "linux")]
    return linux::memory();
    #[cfg(target_os = "macos")]
    return macos::memory();
    #[cfg(windows)]
    return windows::memory();
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return None;
}

/// The memory the system could give a new process now without swapping,
/// in bytes: on Linux, `MemAvailable`, and below a container's limit the
/// room left under it; on Windows, the physical memory free. `None` where the system keeps no such figure, as
/// macOS does not; [`pressure`] stands for it there.
pub fn available() -> Option<u64> {
    #[cfg(target_os = "linux")]
    return linux::available();
    #[cfg(windows)]
    return windows::available();
    #[cfg(not(any(target_os = "linux", windows)))]
    return None;
}

/// The budget of a render not given one, drawing on `threads` threads: a
/// quarter of `memory` at most, and below that [`DEFAULT_BUDGET_LEAST`] or
/// [`DEFAULT_BUDGET_PER_THREAD`] for each thread, whichever is more
/// ([D97]); [`DEFAULT_BUDGET_UNKNOWN`] when the memory is not known. Runs
/// of one or two threads get the budget they had before it grew with the
/// threads.
///
/// | Machine | Threads | Budget |
/// |---|---|---|
/// | the render machine, 62 GiB | 14 | 15.5 GiB, its quarter |
/// | the render machine | 2 | 4 GiB |
/// | the workstation, 36 GiB | 10 | 9 GiB, its quarter |
/// | an 8 GiB machine | any | 2 GiB, its quarter |
///
/// ```
/// use nakkash_machine::{budget_for, MIB};
/// const GIB: u64 = 1 << 30;
/// assert_eq!(budget_for(Some(62 * GIB), 14), 31 * GIB / 2);
/// assert_eq!(budget_for(Some(62 * GIB), 2), 4 * GIB);
/// assert_eq!(budget_for(Some(36 * GIB), 10), 9 * GIB);
/// assert_eq!(budget_for(Some(8 * GIB), 1), 2 * GIB);
/// assert_eq!(budget_for(Some(8 * GIB), 8), 2 * GIB);
/// assert_eq!(budget_for(Some(64 * GIB), 1), 4 * GIB);
/// assert_eq!(budget_for(Some(512 * MIB), 4), 128 * MIB);
/// assert_eq!(budget_for(None, 14), GIB);
/// ```
///
/// [D97]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D097-big-blocks-are-kept-in-one-store-inside-the-budget-and-the.md
pub fn budget_for(memory: Option<u64>, threads: usize) -> u64 {
    let threads = u64::try_from(threads).unwrap_or(u64::MAX);
    let grown = DEFAULT_BUDGET_PER_THREAD
        .saturating_mul(threads)
        .max(DEFAULT_BUDGET_LEAST);
    match memory {
        Some(bytes) => (bytes / 4).min(grown),
        None => DEFAULT_BUDGET_UNKNOWN,
    }
}

/// The budget of a render on this machine not given one, drawing on
/// `threads` threads ([`budget_for`]).
pub fn default_budget(threads: usize) -> u64 {
    budget_for(memory(), threads)
}

/// How many threads a render uses when not told: on macOS its performance
/// cores, so the efficiency cores stay free for the desktop; elsewhere the
/// processors the process may use, which on Linux are its job's or its
/// container's. A process whose environment caps its threads uses no more:
/// `NAKKASH_THREADS`, else `RAYON_NUM_THREADS` (what a job runner sets for
/// a child it starts without `--threads`). Never more than the process may
/// use, never 0.
pub fn default_threads() -> usize {
    let usable = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    #[cfg(target_os = "macos")]
    let usable = macos::performance_cores().map_or(usable, |cores| cores.min(usable));
    let cap = |name: &str| std::env::var(name).ok();
    capped(
        usable,
        cap(THREADS_VAR).or_else(|| cap(RAYON_VAR)).as_deref(),
    )
}

/// The most threads the process's work uses, as [`set_thread_limit`] set
/// it; 0 when it set none.
static THREAD_LIMIT: AtomicUsize = AtomicUsize::new(0);

/// Caps the threads every part of this process works on from now on, or,
/// with `None`, takes the cap away: drawing, checking, comparing and
/// encoding all ask [`threads`]. What `--threads` sets.
pub fn set_thread_limit(limit: Option<NonZero<usize>>) {
    THREAD_LIMIT.store(limit.map_or(0, NonZero::get), Ordering::Relaxed);
}

/// The cap [`set_thread_limit`] set, if any.
pub fn thread_limit() -> Option<NonZero<usize>> {
    NonZero::new(THREAD_LIMIT.load(Ordering::Relaxed))
}

/// How many threads a part of this process works on: the cap
/// [`set_thread_limit`] set, else [`default_threads`]. Every pool and every
/// fan-out of threads in the workspace is this size, so one cap holds them
/// all.
pub fn threads() -> usize {
    thread_limit().map_or_else(default_threads, NonZero::get)
}

/// The variable that caps a process's threads.
pub const THREADS_VAR: &str = "NAKKASH_THREADS";

/// The thread pool library's own cap, read when [`THREADS_VAR`] is not set.
const RAYON_VAR: &str = "RAYON_NUM_THREADS";

/// `usable` threads, at most the whole number `cap` reads as when it is
/// one above 0; never 0.
fn capped(usable: usize, cap: Option<&str>) -> usize {
    let cap = cap
        .and_then(|c| c.trim().parse::<usize>().ok())
        .filter(|c| *c > 0);
    cap.map_or(usable, |c| c.min(usable)).max(1)
}

/// How hard the machine is pressed for memory now. On macOS, the kernel's
/// own level. On Linux, the hardest of three readings: the container's use
/// against its limit, its pressure stall information (or the machine's),
/// and the memory available against the total. On Windows, the last alone.
pub fn pressure() -> Pressure {
    #[cfg(target_os = "linux")]
    return linux::pressure();
    #[cfg(target_os = "macos")]
    return macos::pressure();
    #[cfg(windows)]
    return windows::pressure();
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return Pressure::Normal;
}

/// What this process has used so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Time on processors in user code.
    pub user: Duration,
    /// Time on processors in the kernel for it, page zeroing included.
    pub system: Duration,
    /// The most memory it held resident at once, in bytes.
    pub peak_resident: u64,
    /// Page faults that had to read a page in: from swap, or a file.
    pub major_faults: u64,
    /// Bytes it caused to be written to storage, when the system counts
    /// them.
    pub written: Option<u64>,
}

/// What this process has used so far; zero where the system does not say.
pub fn usage() -> Usage {
    #[cfg(unix)]
    {
        let mut usage = unix::rusage();
        #[cfg(target_os = "linux")]
        {
            usage.written = linux::written();
        }
        #[cfg(target_os = "macos")]
        {
            usage.written = macos::written();
        }
        usage
    }
    #[cfg(windows)]
    return windows::usage();
    #[cfg(not(any(unix, windows)))]
    Usage::default()
}

/// What this process's children used, those it has waited for; zero where
/// the system does not say. Its peak is the largest single child's.
pub fn children_usage() -> Usage {
    #[cfg(unix)]
    return unix::children_rusage();
    #[cfg(not(unix))]
    return Usage::default();
}

/// The memory the process `pid` holds resident now, in bytes, when the
/// system says: what a runner holds a child's memory limit to. None when
/// the process has gone or is another user's.
pub fn resident_of(pid: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    return linux::resident_of(pid);
    #[cfg(target_os = "macos")]
    return macos::resident_of(pid);
    #[cfg(windows)]
    return windows::resident_of(pid);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = pid;
        None
    }
}

/// The memory this process holds resident now, in bytes, when the system
/// says: what a budget is finally held to.
pub fn resident() -> Option<u64> {
    #[cfg(target_os = "linux")]
    return linux::resident();
    #[cfg(target_os = "macos")]
    return macos::resident();
    #[cfg(windows)]
    return windows::resident();
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return None;
}

/// The machine's swap, as its system counts it: machine-wide, since no
/// system says which process a swapped page was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swap {
    /// Pages swapped in and out since the machine started (Linux).
    Pages {
        /// Pages read back in.
        ins: u64,
        /// Pages written out.
        outs: u64,
    },
    /// Bytes of swap in use (macOS).
    Used(u64),
}

impl Swap {
    /// What changed from `before` to `self`, as a line: pages in and out,
    /// or the change in swap used.
    pub fn since(self, before: Swap) -> String {
        match (before, self) {
            (Swap::Pages { ins: i0, outs: o0 }, Swap::Pages { ins, outs }) => format!(
                "{} pages in, {} out (machine-wide)",
                ins.saturating_sub(i0),
                outs.saturating_sub(o0)
            ),
            (Swap::Used(b0), Swap::Used(b)) => {
                let change = i128::from(b) - i128::from(b0);
                format!(
                    "swap used {:+.1} MiB (machine-wide, {:.1} MiB now)",
                    change as f64 / MIB as f64,
                    b as f64 / MIB as f64
                )
            }
            _ => "unknown".to_owned(),
        }
    }

    /// The swap added from `before` to `self`, in bytes: the rise in swap
    /// used, or the pages written out since, of `page` bytes each. Swap
    /// given back counts as none added; two counts of different kinds say
    /// nothing. What a long run is stopped by when the machine starts to
    /// swap.
    pub fn grown(self, before: Swap, page: u64) -> Option<u64> {
        match (before, self) {
            (Swap::Pages { outs: o0, .. }, Swap::Pages { outs, .. }) => {
                Some(outs.saturating_sub(o0).saturating_mul(page))
            }
            (Swap::Used(b0), Swap::Used(b)) => Some(b.saturating_sub(b0)),
            _ => None,
        }
    }
}

/// The size of a memory page, in bytes: what [`Swap::Pages`] counts in.
/// 4096 where the system does not say.
pub fn page_size() -> u64 {
    #[cfg(unix)]
    return unix::page_size();
    #[cfg(windows)]
    return windows::page_size();
    #[cfg(not(any(unix, windows)))]
    return 4096;
}

/// The machine's swap now, when its system says.
pub fn swap() -> Option<Swap> {
    #[cfg(target_os = "linux")]
    return linux::swap();
    #[cfg(target_os = "macos")]
    return macos::swap();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    return None;
}

/// The system the process runs on, as far as it can change the bits of a
/// render's maths, whose functions (`exp`, `sin`, `powf`, …) come from the
/// system's own library:
///
/// - on macOS its product version and build (`macOS 26.3, build 25D125`).
///   The maths library (`libsystem_m`) lives in the system's shared
///   library cache, on the sealed system volume, which changes only with an
///   update of the system, and every update changes the build, so the build
///   stands for the library and it is not hashed apart;
/// - on Linux the version of the GNU C library (glibc), the content hash of
///   the maths library loaded, and the kernel's release (`glibc 2.39, libm
///   <32 hex digits>, Linux 6.8.0-49-generic`). glibc's version is its
///   upstream one, which a distribution's patch update keeps, so the hash
///   names the library the process calls by its bytes and by the version of
///   `sin` it calls.
///
/// - on Windows its build and the number of the update it has (`Windows
///   build 20348, update 2849`). The maths functions are part of the program
///   there, which is linked with the C library, so the build of nakkash
///   stands for them.
///
/// `None` when the system does not say, or on any other system or C
/// library: a caller must never take an unknown system for a known one.
pub fn system() -> Option<String> {
    #[cfg(target_os = "linux")]
    return linux::system();
    #[cfg(target_os = "macos")]
    return macos::system();
    #[cfg(windows)]
    return windows::system();
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return None;
}

/// `path` resolved: absolute, with no link and no `..` in it, in the form a
/// scene or another program can name it by. Windows marks the paths it
/// resolves with `\\?\`, which takes no `/`; the mark is left off where the
/// path names the same file without it.
///
/// # Errors
/// As [`std::fs::canonicalize`]: when `path` does not exist or cannot be
/// read.
pub fn real_path(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let real = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    let real = windows::plain(real);
    Ok(real)
}

/// `path`, a shared library's, as the system is to be given it. Windows adds
/// `.dll` to a name without an extension, and a dot at its end says it has
/// none; a store names its files by their content alone.
pub fn library_path(path: &std::path::Path) -> std::borrow::Cow<'_, std::path::Path> {
    if cfg!(windows) && path.extension().is_none() {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        return std::path::PathBuf::from(name).into();
    }
    path.into()
}

/// The bytes free to this process on the file system holding `path`, which
/// must exist: what a writer that must never fill the disk checks first.
/// `None` when the path does not exist, cannot be named to the system, or
/// the system does not say.
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    #[cfg(unix)]
    return unix::free_space(path);
    #[cfg(windows)]
    return windows::free_space(path);
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
