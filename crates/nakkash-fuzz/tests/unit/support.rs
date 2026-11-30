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
