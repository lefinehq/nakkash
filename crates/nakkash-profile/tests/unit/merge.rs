//! Unit tests for `src/merge.rs`: what the profile tool writes is read,
//! and a tool that is missing, fails or writes what is not a profile is
//! refused with what went wrong. The tool is stood in for by a script in a
//! scratch folder under the workspace's `target/`.

use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::Kind;

use super::*;

/// An empty scratch folder for the test `name`, under `target/`.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/nakkash-profile-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A tools folder whose profile tool is a shell script running `body`.
#[cfg(unix)]
fn tools(name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch(name);
    let tool = dir.join(PROFDATA);
    fs::write(&tool, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn what_the_tool_writes_is_read_as_the_profile() {
    let fixture = format!(
        "{}/tests/fixtures/macos.proftext",
        env!("CARGO_MANIFEST_DIR")
    );
    // The stand-in checks it is asked to merge into text on stdout, every
    // function or only those that ran.
    let body = format!(
        r#"case "$*" in
  "merge --text -o - "*|"merge --sparse --text -o - "*) cat "{fixture}" ;;
  *) exit 9 ;;
esac"#
    );
    let dir = tools("reads", &body);
    let whole = text::parse(&fs::read_to_string(&fixture).unwrap()).unwrap();
    for functions in [Functions::All, Functions::Ran] {
        let counted = merged(&dir, &dir.join("probe.profraw"), functions).unwrap();
        assert_eq!(counted, whole);
    }
    assert!(whole.iter().any(Counted::ran));
}

#[cfg(unix)]
#[test]
fn a_tool_that_fails_is_refused_with_what_it_said() {
    let dir = tools("fails", "echo 'no such profile' >&2; exit 1");
    let error = merged(&dir, Path::new("gone.profraw"), Functions::All).unwrap_err();
    assert_eq!(error.kind, Kind::Io);
    assert!(
        error
            .message
            .contains("cannot merge `gone.profraw`: no such profile")
    );
}

#[cfg(unix)]
#[test]
fn what_is_not_text_or_not_a_profile_is_refused_under_the_profile() {
    let dir = tools("binary", r"printf '\377\376'");
    let error = merged(&dir, Path::new("a.profraw"), Functions::All).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(error.message.contains("is not text"));

    let dir = tools("garbage", "echo 'not a record'");
    let error = merged(&dir, Path::new("b.profraw"), Functions::Ran).unwrap_err();
    assert!(error.to_string().contains("b.profraw"), "{error}");
}

#[test]
fn a_missing_tool_is_an_io_error_naming_it() {
    let dir = scratch("missing");
    let error = merged(&dir, Path::new("c.profraw"), Functions::Ran).unwrap_err();
    assert_eq!(error.kind, Kind::Io);
    assert!(error.to_string().contains(PROFDATA), "{error}");
}

#[test]
fn a_sparse_merge_asks_the_tool_for_only_what_ran() {
    assert!(!Functions::All.args().contains(&"--sparse"));
    assert_eq!(Functions::Ran.args()[..2], ["merge", "--sparse"]);
}
