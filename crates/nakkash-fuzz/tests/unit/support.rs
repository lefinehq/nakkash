//! What the unit tests share: scratch folders under the workspace's
//! `target/`, never the system's temporary folder.

use std::fs;
use std::path::{Path, PathBuf};

/// An empty scratch folder for the test `name`, under the workspace's
/// `target/`.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/nakkash-fuzz-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// An executable shell script `name` in `dir` that runs `body`: a stand-in
/// for a nakkash binary whose behaviour is the same on every system, as a
/// system tool's is not (GNU `yes` refuses an option BSD `yes` prints).
#[cfg(unix)]
pub(crate) fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}
