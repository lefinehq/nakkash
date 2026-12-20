//! The evaluator's own build (Plan B Task 20, Review Focus 7): what its
//! build script named it, and the refusal to judge from a build that does
//! not say exactly what code it is.
//!
//! A pinned evaluator is built from a clean checkout at one commit
//! (by a pin script outside the repository), so its
//! build names that commit and no changes. A build with changes, or
//! without a commit, could be any code: `run`, `cover` and `record`
//! refuse to work from it, and every report names the build it came from.

use nakkash_engine::record::{Build, Hex128};
use nakkash_format::{Diagnostic, Kind, Result};

/// This evaluator's build.
pub fn evaluator() -> Build {
    from_script(
        env!("NAKKASH_EVAL_BUILD_COMMIT"),
        env!("NAKKASH_EVAL_BUILD_TREE"),
        env!("NAKKASH_EVAL_BUILD_PROFILE"),
    )
}

/// The build the script named by `commit`, `tree` and `profile`, each empty
/// when it could not tell. A tree the script did not write as a hash
/// leaves the build unidentified, never clean.
pub fn from_script(commit: &str, tree: &str, profile: &str) -> Build {
    let tree = match tree {
        "" => Ok(None),
        hash => hash.parse::<Hex128>().map(Some),
    };
    let (commit, tree) = match (commit, tree) {
        ("", _) | (_, Err(_)) => (None, None),
        (commit, Ok(tree)) => (Some(commit.to_owned()), tree),
    };
    Build {
        commit,
        tree,
        profile: profile.to_owned(),
    }
}

/// Whether the evaluator built as `build` may judge: a clean checkout's
/// build, named by its commit.
///
/// # Errors
/// An invalid diagnostic when the build does not know its commit, or was
/// made from a tree with changes.
pub fn judges(build: &Build) -> Result<()> {
    let wrong = match (&build.commit, build.tree) {
        (None, _) => Some("the evaluator does not know the commit it was built from".to_owned()),
        (Some(commit), Some(changes)) => Some(format!(
            "the evaluator was built from commit {commit} with changes {changes}"
        )),
        (Some(_), None) => None,
    };
    match wrong {
        None => Ok(()),
        Some(message) => Err(Diagnostic::new(Kind::Invalid, message)
            .expected("an evaluator built from a clean checkout at one commit: a pinned build")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/pin.rs"]
mod tests;
