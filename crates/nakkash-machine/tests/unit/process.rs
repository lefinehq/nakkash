//! Unit tests for `src/process.rs`: a signal to a child's group stops the
//! child and what it started, and nothing else; a caught stop sets the
//! flag instead of ending the process.

use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;

use super::*;

#[test]
fn a_signal_to_a_group_stops_only_that_group() {
    let mut bystander = Command::new("sleep").arg("30").spawn().unwrap();
    let mut child = Command::new("sleep")
        .arg("30")
        .process_group(0)
        .spawn()
        .unwrap();
    signal_group(child.id(), Signal::Terminate).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGTERM));
    assert!(
        bystander.try_wait().unwrap().is_none(),
        "the bystander was stopped"
    );
    bystander.kill().unwrap();
    bystander.wait().unwrap();
}

#[test]
fn group_zero_is_refused() {
    let error = signal_group(0, Signal::Kill).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

/// The handling of `signal` now.
fn handling(signal: libc::c_int) -> libc::sighandler_t {
    // SAFETY: a zeroed `sigaction` is valid; the system writes it.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: no new handling is set; `action` is ours to write.
    let done = unsafe { libc::sigaction(signal, std::ptr::null(), &raw mut action) };
    assert_eq!(done, 0);
    action.sa_sigaction
}

/// One test, so no other test catches the signals meanwhile: a caught
/// stop sets the flag, and dropping the catch puts back the handling the
/// signals had.
#[test]
fn a_caught_stop_sets_the_flag_until_the_catch_is_dropped() {
    let before = STOPS.map(handling);
    let stops = catch_stops().unwrap();
    let flag = stops.flag();
    assert!(!flag.load(Ordering::SeqCst));
    assert!(STOPS.iter().all(|&s| handling(s) != libc::SIG_DFL));
    // SAFETY: `raise` only sends a signal to this process, whose handler
    // now sets the flag.
    assert_eq!(unsafe { libc::raise(libc::SIGTERM) }, 0);
    assert!(flag.load(Ordering::SeqCst));
    drop(stops);
    assert_eq!(STOPS.map(handling), before);
    // Caught again, the flag starts clear.
    let again = catch_stops().unwrap();
    assert!(!again.flag().load(Ordering::SeqCst));
}

/// A child waited on with [`wait_exited`] has exited but stays unreaped:
/// its group can still be signalled, and its status is still there to
/// reap.
#[test]
fn an_exited_child_stays_unreaped_until_reaped() {
    let mut child = Command::new("sh")
        .args(["-c", "exit 7"])
        .process_group(0)
        .spawn()
        .unwrap();
    wait_exited(child.id()).unwrap();
    // The group still exists: a signal reaches it (Linux) or is refused
    // for a group of exited processes (macOS), never sent to no group.
    let sent = signal_group(child.id(), Signal::Terminate);
    let refused = sent.as_ref().err().map(io::Error::raw_os_error);
    assert!(
        refused.is_none_or(|code| code == Some(libc::EPERM)),
        "{sent:?}"
    );
    assert_eq!(child.wait().unwrap().code(), Some(7));
    // Reaped, it is no child to wait on.
    assert!(wait_exited(child.id()).is_err());
}
