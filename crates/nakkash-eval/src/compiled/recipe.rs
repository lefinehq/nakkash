//! `nakkash-eval compile --tree T --target DIR --out FILE`: a tree built by
//! the recipe of [`Table`], and its link's inputs read and digested.
//!
//! 1. **Toolchain.** `rustc -vV`, run in the tree, names the toolchain its
//!    `rust-toolchain.toml` picks.
//! 2. **Build.** `cargo rustc --locked --profile P -p PACKAGE --bin BIN`
//!    with the recipe's settings (`--config`), its flags for every crate
//!    (`CARGO_ENCODED_RUSTFLAGS`, no other flags read) and for the binary's
//!    crate (after `--`, with `--print link-args=DIR/link-args.txt`), every
//!    compilation through the evaluator itself as the wrapper
//!    ([`super::wrapper`]), in the target folder `DIR`.
//! 3. **Read.** The link line's inputs, every object of each, cut into
//!    atoms and digested, with the link's flags; the tree must not have
//!    changed meanwhile.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use nakkash_engine::record::Hex128;
use nakkash_format::{Diagnostic, Kind, Place, Result};
use nakkash_hash::content_hash;

use super::link::Link;
use super::read::Objects;
use super::table::{Recipe, TABLE, Table};
use super::wrapper::{self, TARGET_NAME, TREE_NAME};
use super::{Compiled, CompiledSchema, Source, digest};
use crate::jobs::{Job, Limits};
use crate::mutate::lab::{Ended, run_one};
use crate::trees::Tree;

/// The file the binary's link line is printed to, in the target folder.
pub const LINK_ARGS: &str = "nakkash-eval-link-args.txt";

/// The build's log, in the target folder.
pub const LOG: &str = "nakkash-eval-compile.log";

/// The tree a target folder holds a build of, in it.
pub const STAMP: &str = "nakkash-eval-tree.txt";

/// The variables the build must not read: other flags, another wrapper.
const UNSET: &[&str] = &[
    "RUSTFLAGS",
    "CARGO_BUILD_RUSTFLAGS",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_RUSTC_WRAPPER",
];

/// What `compile` takes.
#[derive(Debug, Clone)]
pub struct CompileArgs {
    /// The tree.
    pub tree: PathBuf,
    /// The target folder the build is made in. It must be absent, empty, or
    /// hold an earlier build of this command: one of another tree is
    /// removed first, since cargo would take the other tree's crates for
    /// fresh when their files are older than its outputs. Give one fixed
    /// folder for every tree, so a cache serves each build alike.
    pub target: PathBuf,
    /// A compiler cache to compile through, keyed by content.
    pub cache: Option<PathBuf>,
    /// The most compilations at once.
    pub jobs: usize,
    /// The memory the build may use, in MiB.
    pub mem_mib: u64,
    /// Which build of the tree.
    pub build: Build,
    /// Where the linked binary is copied to, if anywhere.
    pub binary: Option<PathBuf>,
}

/// Which build `compile` makes of a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Build {
    /// The recipe's: no optimisation, compared per function (D106).
    #[default]
    Plain,
    /// The flag build (D109): optimised as the release ships, with a flag
    /// in every block, for the host's target.
    Flags,
}

/// The recipe of `build` under `table`, and the target it names outright
/// (none: the host's, unnamed), for a toolchain whose host is `host`.
pub fn recipe_of(table: &Table, build: Build, host: &str) -> (Recipe, Option<String>) {
    let mut recipe = table.recipe.clone();
    match build {
        Build::Plain => (recipe, None),
        Build::Flags => {
            recipe.config.clone_from(&table.flags.config);
            recipe
                .rustflags
                .extend(table.flags.rustflags.iter().cloned());
            // Mach-O's linker refuses an undefined symbol unless told; ELF's
            // leaves a shared library's to the loader.
            if host.contains("-apple-") {
                let undefined = (table.flags.undefined.iter())
                    .map(|symbol| format!("-Clink-arg=-Wl,-U,_{symbol}"));
                recipe.rustflags.extend(undefined);
            }
            (recipe, Some(host.to_owned()))
        }
    }
}

/// The hash a compiled file names its recipe by: the table's, and for the
/// flag build its own tag, so the two builds never compare as one.
pub fn recipe_hash(build: Build) -> Hex128 {
    let tag = match build {
        Build::Plain => "nakkash.compiled.recipe",
        Build::Flags => "nakkash.compiled.recipe.flags",
    };
    Hex128(content_hash(tag, TABLE.as_bytes()))
}

/// The host the toolchain `rustc -vV` described as `toolchain` builds on.
///
/// # Errors
/// An invalid diagnostic when it names none.
pub fn host_of(toolchain: &str) -> Result<String> {
    (toolchain.lines())
        .find_map(|line| line.strip_prefix("host: "))
        .map(|host| host.trim().to_owned())
        .ok_or_else(|| {
            Diagnostic::new(Kind::Invalid, "rustc -vV names no host")
                .expected("a `host:` line, as rustc prints it")
        })
}

/// Where a build of `recipe` for `target` (none: the host's, unnamed)
/// links its binary, in the target folder `dir`.
pub fn binary_path(dir: &Path, recipe: &Recipe, target: Option<&str>) -> PathBuf {
    let mut path = dir.to_path_buf();
    if let Some(target) = target {
        path.push(target);
    }
    path.join(&recipe.profile).join(&recipe.bin)
}

/// The cargo command line of `recipe`, for `target` when named, for the
/// binary's link line to go to `link_args`.
pub fn cargo_args(
    recipe: &Recipe,
    target: Option<&str>,
    link_args: &Path,
    jobs: usize,
) -> Vec<OsString> {
    let mut argv: Vec<OsString> = ["rustc", "--locked", "--profile", &recipe.profile]
        .into_iter()
        .chain(["-p", &recipe.package, "--bin", &recipe.bin, "-j"])
        .map(OsString::from)
        .collect();
    argv.push(jobs.to_string().into());
    if let Some(target) = target {
        argv.extend(["--target".into(), target.into()]);
    }
    for setting in &recipe.config {
        argv.push("--config".into());
        argv.push(setting.into());
    }
    argv.push("--".into());
    argv.extend(recipe.rustc.iter().map(OsString::from));
    let mut print = OsString::from("--print=link-args=");
    print.push(link_args.as_os_str());
    argv.push(print);
    argv
}

/// Builds `args.tree` by the recipe and writes its compiled file.
///
/// # Errors
/// An I/O diagnostic when a tool cannot run or a file be read or written;
/// an invalid one when the build fails, prints no link line, the line
/// does not read, an input or object does not read, or the tree changed
/// while it was built.
pub fn compile(args: &CompileArgs) -> Result<Compiled> {
    let table = Table::compiled()?;
    let tree = Tree::candidate(&args.tree)?;
    ready(&args.target, &stamp_of(&tree))?;
    let target =
        fs::canonicalize(&args.target).map_err(|e| Diagnostic::io("resolve", &args.target, &e))?;
    let toolchain = toolchain(tree.root())?;
    let (recipe, target_named) = recipe_of(&table, args.build, &host_of(&toolchain)?);
    let link_args = target.join(LINK_ARGS);
    match fs::remove_file(&link_args) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Diagnostic::io("remove", &link_args, &e)),
    }
    let exe = std::env::current_exe().map_err(|e| {
        Diagnostic::new(Kind::Io, format!("cannot find the evaluator's binary: {e}"))
    })?;
    let mut argv = vec![OsString::from("cargo")];
    argv.extend(cargo_args(
        &recipe,
        target_named.as_deref(),
        &link_args,
        args.jobs,
    ));
    let flags = recipe.rustflags.join("\u{1f}");
    let log = target.join(LOG);
    let build = Job {
        id: "compile".to_owned(),
        argv,
        env: vec![
            ("CARGO_TARGET_DIR".into(), target.clone().into()),
            ("CARGO_ENCODED_RUSTFLAGS".into(), flags.into()),
            ("RUSTC_WRAPPER".into(), exe.into()),
            (wrapper::ACTIVE.into(), "1".into()),
            (wrapper::TREE.into(), tree.root().into()),
            (wrapper::TARGET.into(), target.clone().into()),
            (
                wrapper::CACHE.into(),
                (args.cache.clone())
                    .map(PathBuf::into_os_string)
                    .unwrap_or_default(),
            ),
        ],
        cost: 1.0,
        threads: 1,
        peak_mib: 0,
        output: log.clone(),
        log: log.clone(),
        limits: Limits {
            wall_s: None,
            resident_mib: None,
        },
        dir: Some(tree.root().to_path_buf()),
        unset: UNSET.iter().map(OsString::from).collect(),
    };
    let stop = AtomicBool::new(false);
    match run_one(build, args.mem_mib, &stop)? {
        Ended::Succeeded => {}
        Ended::Failed | Ended::RanPast => {
            return Err(Diagnostic::new(Kind::Invalid, "the build failed")
                .at(Place::other(log.display().to_string()))
                .expected("a tree the recipe builds"));
        }
    }
    let text =
        fs::read_to_string(&link_args).map_err(|e| Diagnostic::io("read", &link_args, &e))?;
    let link = Link::read(&text)?;
    let inputs: Vec<PathBuf> = link
        .inputs()
        .into_iter()
        .filter(|input| !temporary(input))
        .collect();
    if let Some(missing) = inputs.iter().find(|input| !input.is_file()) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "the link reads a file the build did not keep",
        )
        .at(Place::other(missing.display().to_string()))
        .expected("every input of the link kept by the build"));
    }
    let objects = Objects::read(&inputs, &table)?;
    let temp = std::env::temp_dir();
    let folders = [
        (tree.root(), TREE_NAME),
        (target.as_path(), TARGET_NAME),
        (temp.as_path(), "<temp>"),
    ];
    tree.unchanged()?;
    let binary = match &args.binary {
        Some(to) => {
            let from = binary_path(&target, &recipe, target_named.as_deref());
            fs::copy(&from, to).map_err(|e| Diagnostic::io("copy", &from, &e))?;
            Some(super::binary_hash(to)?)
        }
        None => None,
    };
    Ok(Compiled {
        schema: CompiledSchema::V1,
        source: Source {
            commit: tree.commit().to_owned(),
            changes: tree.changes(),
        },
        toolchain,
        recipe: recipe_hash(args.build),
        link: link.flags(&folders),
        unreadable: objects.unreadable,
        atoms: digest::atoms(objects.atoms),
        binary,
    })
}

/// What a target folder's stamp says of `tree`: its folder, commit and
/// changes.
fn stamp_of(tree: &Tree) -> String {
    let changes = tree
        .changes()
        .map_or_else(|| "clean".to_owned(), |c| c.to_string());
    format!("{}\n{}\n{changes}\n", tree.root().display(), tree.commit())
}

/// Readies the target folder `target` for a build of the tree `stamp`
/// names: made when absent, removed and made again when it holds a build
/// of another tree, and stamped.
///
/// # Errors
/// An I/O diagnostic when it cannot be read, removed, made or stamped; an
/// invalid one when it holds anything but a build of this command.
fn ready(target: &Path, stamp: &str) -> Result<()> {
    let at = target.join(STAMP);
    let held = match fs::read_to_string(&at) {
        Ok(held) => Some(held),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Diagnostic::io("read", &at, &e)),
    };
    let empty = match fs::read_dir(target) {
        Ok(mut entries) => entries.next().is_none(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => return Err(Diagnostic::io("list", target, &e)),
    };
    match (held, empty) {
        (Some(held), _) if held == stamp => return Ok(()),
        (Some(_), _) => {
            fs::remove_dir_all(target).map_err(|e| Diagnostic::io("remove", target, &e))?
        }
        (None, true) => {}
        (None, false) => {
            return Err(Diagnostic::new(Kind::Invalid, "the target folder holds something else")
                .at(Place::other(target.display().to_string()))
                .expected("a target folder that is absent, empty, or holds a build of `nakkash-eval compile`"));
        }
    }
    fs::create_dir_all(target).map_err(|e| Diagnostic::io("create", target, &e))?;
    crate::cover::store::write_whole(&at, stamp.as_bytes())
}

/// Whether `input` is a file the compiler makes for the link alone, in a
/// temporary folder of its own, and deletes: the list of symbols the link
/// must keep, which holds no code.
fn temporary(input: &Path) -> bool {
    let in_temp = input.starts_with(std::env::temp_dir())
        || input.starts_with(fs::canonicalize(std::env::temp_dir()).unwrap_or_default());
    in_temp && input.file_name().is_some_and(|name| name == "symbols.o")
}

/// The toolchain the tree at `root` builds with, as `rustc -vV` names it.
///
/// # Errors
/// An I/O diagnostic when `rustc` cannot run; an invalid one when it fails.
fn toolchain(root: &Path) -> Result<String> {
    let output = Command::new("rustc")
        .arg("-vV")
        .current_dir(root)
        .output()
        .map_err(|e| Diagnostic::io("run rustc in", root, &e))?;
    match output.status.success() {
        true => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        false => Err(Diagnostic::new(Kind::Invalid, "rustc -vV failed")
            .at(Place::other(root.display().to_string()))
            .expected("the tree's toolchain, installed")),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/recipe.rs"]
mod tests;
