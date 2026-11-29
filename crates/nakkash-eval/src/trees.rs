//! The trees the evaluator judges, and the checks that it judges the ones
//! it names (design §4, Review Focus 7):
//!
//! - the base tree is a clean checkout at its record's commit
//!   ([`Tree::base`]);
//! - a candidate tree is named by its commit and the hash of its changes,
//!   as the binary's build script names it ([`Tree::candidate`],
//!   `nakkash-checkout`);
//! - a binary is the tree's only when its build names the same commit and
//!   changes ([`Tree::binary_matches`]);
//! - the evaluator's own binary lies outside every tree it judges
//!   ([`outside`]), so a candidate cannot replace it.

use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::{Build, Hex128};
use nakkash_format::{Diagnostic, Kind, Place, Result};

/// A git checkout the evaluator judges: its top folder, its commit and the
/// hash of its changes from that commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    /// The checkout's top folder, with links resolved.
    root: PathBuf,
    /// The commit checked out.
    commit: String,
    /// The hash of the tree's changes from the commit; none when clean.
    tree: Option<Hex128>,
}

/// What a tree must stay while it is judged.
pub const UNCHANGED: &str = "a tree left as it is until the run has read it";

/// An invalid diagnostic at `path`.
fn invalid(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(path.display().to_string()))
}

/// `build`'s commit and changes as they print.
fn named(commit: Option<&str>, tree: Option<Hex128>) -> String {
    match (commit, tree) {
        (None, _) => "no commit".to_owned(),
        (Some(commit), None) => format!("commit {commit}, clean"),
        (Some(commit), Some(tree)) => format!("commit {commit} with changes {tree}"),
    }
}

impl Tree {
    /// The checkout whose top folder is `root`, as git says of it.
    ///
    /// # Errors
    /// An I/O diagnostic when `root` cannot be resolved; an invalid one,
    /// at `root`, when it is not the top folder of a git checkout.
    fn at(root: &Path) -> Result<Tree> {
        let root = fs::canonicalize(root).map_err(|e| Diagnostic::io("resolve", root, &e))?;
        let identity = nakkash_checkout::identity(&root);
        let commit = identity.commit.ok_or_else(|| {
            invalid(&root, "it is not the top folder of a git checkout")
                .expected("a tree checked out with git, named by its top folder")
        })?;
        Ok(Tree {
            root,
            commit,
            tree: identity.tree.map(Hex128),
        })
    }

    /// The base tree at `root`, which must be the code `record` was made
    /// with: a clean checkout at its commit.
    ///
    /// # Errors
    /// An I/O diagnostic when `root` cannot be resolved; an invalid one at
    /// `root` when the record's build is unidentified or was made from a
    /// tree with changes (no checkout is that code), when `root` is not the
    /// top folder of a git checkout, when the checkout is at another
    /// commit, or when it has changes.
    pub fn base(root: &Path, record: &Build) -> Result<Tree> {
        let expected = || match &record.commit {
            Some(commit) => format!("a clean checkout at the record's commit {commit}"),
            None => "a record made by an identified build".to_owned(),
        };
        let (Some(commit), None) = (&record.commit, record.tree) else {
            return Err(invalid(
                root,
                format!(
                    "the record was made by a build of {}, which no clean checkout is",
                    named(record.commit.as_deref(), record.tree)
                ),
            )
            .expected("a record made by a build of a clean checkout"));
        };
        let tree = Tree::at(root)?;
        if &tree.commit != commit {
            return Err(invalid(
                &tree.root,
                format!("the base tree is at commit {}", tree.commit),
            )
            .expected(expected()));
        }
        if let Some(changes) = tree.tree {
            return Err(invalid(
                &tree.root,
                format!("the base tree has changes {changes} from its commit"),
            )
            .expected(expected()));
        }
        Ok(tree)
    }

    /// The candidate tree at `root`, named by its commit and the hash of
    /// its changes, as a build of it names itself.
    ///
    /// # Errors
    /// An I/O diagnostic when `root` cannot be resolved; an invalid one,
    /// at `root`, when it is not the top folder of a git checkout.
    pub fn candidate(root: &Path) -> Result<Tree> {
        Tree::at(root)
    }

    /// The checkout's top folder, with links resolved.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The commit checked out.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The hash of the tree's changes from its commit; none when clean.
    pub fn changes(&self) -> Option<Hex128> {
        self.tree
    }

    /// Checks the tree is still what it was when read: the same commit
    /// and the same changes. Called after reading its source, so what was
    /// read is the code the tree's binary was built from.
    ///
    /// # Errors
    /// An invalid diagnostic at the tree's top folder when it now names
    /// another commit or other changes; an I/O one when it cannot be read.
    pub fn unchanged(&self) -> Result<()> {
        let now = Tree::at(&self.root)?;
        match (&now.commit, now.tree) == (&self.commit, self.tree) {
            true => Ok(()),
            false => Err(invalid(
                &self.root,
                format!(
                    "the tree changed while it was judged: it was at {}, and is at {}",
                    named(Some(&self.commit), self.tree),
                    named(Some(&now.commit), now.tree)
                ),
            )
            .expected(UNCHANGED)),
        }
    }

    /// Whether `build`, a binary's, was built from this tree: the same
    /// commit and the same changes.
    ///
    /// # Errors
    /// An invalid diagnostic at the tree's top folder when the build names
    /// another commit or other changes, or none.
    pub fn binary_matches(&self, build: &Build) -> Result<()> {
        match build.commit.as_deref() == Some(self.commit.as_str()) && build.tree == self.tree {
            true => Ok(()),
            false => Err(invalid(
                &self.root,
                format!(
                    "the binary was built from {}, not from this tree",
                    named(build.commit.as_deref(), build.tree)
                ),
            )
            .expected(format!(
                "a binary built from this tree, {}",
                named(Some(&self.commit), self.tree)
            ))),
        }
    }
}

/// Whether the evaluator's binary at `exe` lies outside every tree of
/// `trees`, so no tree it judges can change the code that judges it.
///
/// # Errors
/// An I/O diagnostic when `exe` cannot be resolved; an invalid one, at the
/// binary, when it lies inside a tree.
pub fn outside(exe: &Path, trees: &[&Tree]) -> Result<()> {
    let exe = fs::canonicalize(exe).map_err(|e| Diagnostic::io("resolve", exe, &e))?;
    match trees.iter().find(|tree| exe.starts_with(&tree.root)) {
        None => Ok(()),
        Some(tree) => Err(invalid(
            &exe,
            format!(
                "the evaluator runs from inside the tree {} it judges",
                tree.root.display()
            ),
        )
        .expected("an evaluator binary installed outside the trees it judges")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/trees.rs"]
mod tests;
