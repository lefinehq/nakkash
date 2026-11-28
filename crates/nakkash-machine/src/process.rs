//! What a runner of child processes needs from the system: a signal sent to
//! a whole process group, so a child and everything it started stop
//! together while no other process does, and a flag set when the runner
//! itself is asked to stop (interrupted at the terminal, terminated or
//! hung up), so it can stop its own children before it exits.
//!
//! A child put in a process group of its own (`process_group(0)`) leads
//! it: the group's id is the child's process id. On systems without
//! process groups, signalling fails and nothing is caught.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// Catches the signals that ask this process to stop (`SIGINT`, `SIGTERM`,
/// `SIGHUP`), so they set the returned flag rather than end it: the runner
/// stops its children, then exits. Calling it again changes nothing.
///
/// # Errors
/// The system's error when a handler cannot be installed; unsupported
/// where there are no signals.
pub fn catch_stops() -> io::Result<&'static AtomicBool> {
    #[cfg(unix)]
    {
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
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
            // SAFETY: `action` is a valid handler that only stores to an
            // atomic, which is safe in a signal handler; no old action is
            // asked for.
            let done = unsafe { libc::sigaction(signal, &raw const action, std::ptr::null_mut()) };
            if done != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(&STOP)
    }
    #[cfg(not(unix))]
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(all(test, unix))]
#[path = "../tests/unit/process.rs"]
mod tests;
