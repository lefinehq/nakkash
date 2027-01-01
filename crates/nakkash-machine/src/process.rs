//! What a runner of child processes needs from the system: a signal sent to
//! a whole process group, so a child and everything it started stop
//! together while no other process does; a wait for a child's exit that
//! leaves it unreaped, so its id, and its group's, cannot be another
//! process's until the runner reaps it; and a flag set when the runner
//! itself is asked to stop (interrupted at the terminal, terminated or
//! hung up), so it can stop its own children before it exits, with the
//! signals' handling as it was once the runner is done.
//!
//! A child put in a process group of its own (`process_group(0)`) leads
//! it: the group's id is the child's process id. On systems without
//! process groups, signalling fails and nothing is caught.

use std::io;
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::atomic::Ordering;

/// The signals that ask a process to stop: `SIGINT`, `SIGTERM`, `SIGHUP`.
#[cfg(unix)]
const STOPS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

/// A signal a runner sends its children's groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Asks the processes to stop (`SIGTERM`).
    Terminate,
    /// Stops them at once (`SIGKILL`).
    Kill,
}

/// Sends `signal` to every process of the group `group`, which a child
/// started in a group of its own leads.
///
/// # Errors
/// The system's error when the group does not exist, cannot be signalled
/// by this process, or `group` is 0 or out of range; unsupported where
/// there are no process groups.
pub fn signal_group(group: u32, signal: Signal) -> io::Result<()> {
    #[cfg(unix)]
    {
        let group = libc::pid_t::try_from(group)
            .ok()
            .filter(|&g| g > 0)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let signal = match signal {
            Signal::Terminate => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        // SAFETY: `killpg` only sends a signal; it reads no memory of ours.
        // The group is positive, so it never names every process.
        match unsafe { libc::killpg(group, signal) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (group, signal);
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Set by the signal handler [`catch_stops`] installs.
static STOP: AtomicBool = AtomicBool::new(false);

/// Whether this process was asked to stop since [`catch_stops`]: setting
/// a flag is all the handler does, which is safe inside a signal handler.
#[cfg(unix)]
extern "C" fn stop_asked(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Waits until the child `pid` of this process has exited, and leaves it
/// unreaped: until it is reaped (`Child::wait`), its process id, and the
/// id of the group it leads, name no other process, so its group can be
/// signalled safely.
///
/// # Errors
/// The system's error when `pid` is no unreaped child of this process;
/// unsupported where there are no processes to wait on so.
pub fn wait_exited(pid: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        let pid = libc::id_t::from(pid);
        loop {
            // SAFETY: a zeroed `siginfo_t` is valid, as it holds only
            // integers and a union of them; `waitid` writes it.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            // SAFETY: `info` is ours and lives across the call; `WNOWAIT`
            // leaves the child as it is, unreaped.
            let done = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid,
                    &raw mut info,
                    libc::WEXITED | libc::WNOWAIT,
                )
            };
            match done {
                0 => return Ok(()),
                _ => {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// The stop signals caught ([`catch_stops`]): their flag, and how each was
/// handled before, which is put back when this is dropped.
#[derive(Debug)]
pub struct Stops {
    /// The handling of each signal before it was caught.
    #[cfg(unix)]
    previous: Vec<(libc::c_int, libc::sigaction)>,
}

impl Stops {
    /// Set when this process is asked to stop while the signals are caught.
    pub fn flag(&self) -> &'static AtomicBool {
        &STOP
    }
}

impl Drop for Stops {
    /// Puts back each signal's handling as it was before it was caught,
    /// the last caught first.
    fn drop(&mut self) {
        #[cfg(unix)]
        for (signal, action) in self.previous.drain(..).rev() {
            // SAFETY: `action` is what the system handed back for this
            // signal, so it is a valid handling of it.
            unsafe { libc::sigaction(signal, &raw const action, std::ptr::null_mut()) };
        }
    }
}

/// Catches the signals that ask this process to stop (`SIGINT`, `SIGTERM`,
/// `SIGHUP`) until the returned value is dropped, so they set its flag,
/// cleared here, rather than end the process: the runner stops its
/// children, then exits. Dropping it puts back how they were handled.
///
/// # Errors
/// The system's error when a handler cannot be installed, those installed
/// put back first; unsupported where there are no signals.
pub fn catch_stops() -> io::Result<Stops> {
    #[cfg(unix)]
    {
        STOP.store(false, Ordering::SeqCst);
        let mut stops = Stops {
            previous: Vec::with_capacity(STOPS.len()),
        };
        for signal in STOPS {
            let handler: extern "C" fn(libc::c_int) = stop_asked;
            // SAFETY: a zeroed `sigaction` is valid, as it holds only an
            // integer handler, a signal set and flags; the fields set
            // below make it a handler with an empty mask that restarts
            // interrupted calls.
            let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
            action.sa_sigaction = handler as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            // SAFETY: `sigemptyset` writes the set the pointer points at,
            // which is `action`'s own.
            unsafe { libc::sigemptyset(&raw mut action.sa_mask) };
            // SAFETY: as above, a zeroed `sigaction` is valid; the system
            // writes the old handling into it.
            let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
            // SAFETY: `action` is a valid handler that only stores to an
            // atomic, which is safe in a signal handler; `previous` is
            // ours to write.
            let done = unsafe { libc::sigaction(signal, &raw const action, &raw mut previous) };
            if done != 0 {
                // Dropping `stops` puts back those already caught.
                return Err(io::Error::last_os_error());
            }
            stops.previous.push((signal, previous));
        }
        Ok(stops)
    }
    #[cfg(not(unix))]
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(all(test, unix))]
#[path = "../tests/unit/process.rs"]
mod tests;
