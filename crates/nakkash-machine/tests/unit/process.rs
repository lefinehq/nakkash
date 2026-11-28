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

#[test]
fn a_caught_stop_sets_the_flag() {
    let flag = catch_stops().unwrap();
    assert!(!flag.load(Ordering::SeqCst));
    // SAFETY: `raise` only sends a signal to this process, whose handler
    // now sets the flag.
    assert_eq!(unsafe { libc::raise(libc::SIGTERM) }, 0);
    assert!(flag.load(Ordering::SeqCst));
    assert!(std::ptr::eq(catch_stops().unwrap(), flag));
}
