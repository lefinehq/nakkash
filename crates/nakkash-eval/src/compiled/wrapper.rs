//! The compiler wrapper the recipe's build runs every compilation through
//! (cargo's `RUSTC_WRAPPER`): the evaluator's own binary, called with the
//! compiler and its arguments, when [`ACTIVE`] is set.
//!
//! It changes two things, neither of which changes what the code does:
//!
//! - **A crate of the tree is named by its package and crate alone.**
//!   Cargo's `-C metadata` for a crate depends on where the tree lies and on
//!   everything the crate depends on, and it seeds the crate's symbols and
//!   the ids of its types. Two trees whose crate gained a dependency, or
//!   that lie in two folders, would name every symbol of the crate and of
//!   each crate above it apart, and type ids written into code would differ
//!   though nothing it does does. The wrapper writes a value of the
//!   package's name, the crate's name and its types instead, for the crates
//!   whose manifest lies in the tree; cargo's other crates keep cargo's.
//! - **Paths are named alike.** The target folder, and for a crate of the
//!   tree the tree's folder, are written as fixed names in what the code
//!   holds of a path (a panic's place, `file!()`), so two trees built in
//!   two folders hold the same bytes. Another crate's arguments do not name
//!   the tree, so a compiler cache keyed by them ([`CACHE`]) serves every
//!   tree's build alike.
//! - **The build is named alike.** The variables a build script sets to
//!   name the build (the recipe's `same_env`) are given one value.

use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use nakkash_hash::ContentHasher;

/// The variable that makes the evaluator's binary act as the wrapper.
pub const ACTIVE: &str = "NAKKASH_EVAL_RUSTC_WRAPPER";

/// The variable naming the tree's top folder.
pub const TREE: &str = "NAKKASH_EVAL_TREE";

/// The variable naming the target folder.
pub const TARGET: &str = "NAKKASH_EVAL_TARGET";

/// The variable naming a compiler cache the compiler is run through,
/// keyed by the compiler's inputs and arguments, not by when
/// files changed.
pub const CACHE: &str = "NAKKASH_EVAL_CACHE";

/// The value every variable that names the build is given.
pub const SAME: &str = "nakkash-eval";

/// What the tree's folder is written as.
pub const TREE_NAME: &str = "/nakkash-eval/tree";

/// What the target folder is written as.
pub const TARGET_NAME: &str = "/nakkash-eval/target";

/// Whether this process was started as the wrapper.
pub fn active() -> bool {
    std::env::var_os(ACTIVE).is_some()
}

/// The arguments the compiler is run with in place of `args`, for a crate
/// whose manifest lies in `manifest` (cargo's `CARGO_MANIFEST_DIR`, none
/// when the call compiles no crate), of the package `package`, in the
/// tree `tree` built into `target`.
pub fn arguments(
    args: &[OsString],
    manifest: Option<&Path>,
    package: &str,
    tree: &Path,
    target: &Path,
) -> Vec<OsString> {
    let Some(manifest) = manifest else {
        return args.to_vec();
    };
    let mut out: Vec<OsString> = args.to_vec();
    let ours = manifest.starts_with(tree);
    if ours {
        let crate_name = value_after(args, "--crate-name").unwrap_or_default();
        let types: Vec<String> = (args.windows(2))
            .filter(|pair| pair[0] == "--crate-type")
            .map(|pair| pair[1].to_string_lossy().into_owned())
            .collect();
        let mut hasher = ContentHasher::new("nakkash.compiled.metadata");
        hasher
            .bytes(package.as_bytes())
            .bytes(crate_name.as_bytes());
        for kind in &types {
            hasher.bytes(kind.as_bytes());
        }
        let metadata = format!("metadata={:016x}", hasher.finish() as u64);
        for at in 0..out.len() {
            let joined = (out[at].to_str()).is_some_and(|arg| arg.starts_with("-Cmetadata="));
            let split = out[at] == "-C"
                && (out.get(at + 1).and_then(|a| a.to_str()))
                    .is_some_and(|a| a.starts_with("metadata="));
            match (joined, split) {
                (true, _) => out[at] = format!("-C{metadata}").into(),
                (false, true) => out[at + 1] = metadata.clone().into(),
                (false, false) => {}
            }
        }
    }
    let folders = [(ours, tree, TREE_NAME), (true, target, TARGET_NAME)];
    for (_, folder, name) in folders.into_iter().filter(|(named, _, _)| *named) {
        let mut remap = OsString::from("--remap-path-prefix=");
        remap.push(folder.as_os_str());
        remap.push("=");
        remap.push(name);
        out.push(remap);
    }
    out
}

/// The argument after `flag` in `args`.
fn value_after(args: &[OsString], flag: &str) -> Option<String> {
    (args.windows(2))
        .find(|pair| pair[0] == OsStr::new(flag))
        .map(|pair| pair[1].to_string_lossy().into_owned())
}

/// Runs the compiler as the wrapper: the process's arguments after the
/// first are the compiler and its own; returns only when it cannot start.
pub fn run() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(compiler) = args.next() else {
        eprintln!("nakkash-eval: run as a compiler wrapper without a compiler");
        return ExitCode::from(2);
    };
    let args: Vec<OsString> = args.collect();
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR");
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let tree = std::env::var_os(TREE).unwrap_or_default();
    let target = std::env::var_os(TARGET).unwrap_or_default();
    let args = arguments(
        &args,
        manifest.as_deref().map(Path::new),
        &package,
        Path::new(&tree),
        Path::new(&target),
    );
    let table = match super::table::Table::compiled() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("nakkash-eval: {error}");
            return ExitCode::from(2);
        }
    };
    let mut command = match std::env::var_os(CACHE).filter(|cache| !cache.is_empty()) {
        Some(cache) => {
            let mut command = Command::new(cache);
            command.arg(&compiler);
            command
        }
        None => Command::new(&compiler),
    };
    command.args(args);
    for name in &table.recipe.same_env {
        if std::env::var_os(name).is_some() {
            command.env(name, SAME);
        }
    }
    let error = command.exec();
    eprintln!(
        "nakkash-eval: cannot run the compiler {}: {error}",
        Path::new(&compiler).display()
    );
    ExitCode::from(2)
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/wrapper.rs"]
mod tests;
