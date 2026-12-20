//! Names the evaluator's own build (`nakkash-checkout`): the commit of the
//! checkout, the hash of the tree's changes from it, and the cargo profile.
//! The evaluator refuses to judge from a build that is dirty or does not
//! know its commit, and names this build in every report. The script runs
//! again whenever a source file, the lock file, `HEAD` or a branch changes.

use std::path::Path;

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    // Unresolvable only if the workspace is gone; then the build is
    // unidentified, and refused.
    let root = Path::new(&manifest)
        .join("../..")
        .canonicalize()
        .unwrap_or_default();
    let identity = nakkash_checkout::identity(&root);
    let commit = identity.commit.unwrap_or_default();
    let tree = (identity.tree)
        .map(|tree| format!("{tree:032x}"))
        .unwrap_or_default();
    let profile = std::env::var("PROFILE").unwrap_or_default();
    println!("cargo:rustc-env=NAKKASH_EVAL_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=NAKKASH_EVAL_BUILD_TREE={tree}");
    println!("cargo:rustc-env=NAKKASH_EVAL_BUILD_PROFILE={profile}");
    println!("cargo:rerun-if-changed=build.rs");
    for path in nakkash_checkout::watched(&root) {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}
