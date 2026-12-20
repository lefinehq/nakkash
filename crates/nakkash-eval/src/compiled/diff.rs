//! What differs between the base's compiled code and the candidate's, and
//! the functions of the base's coverage that reach it.
//!
//! - **Whole builds.** Another toolchain or recipe, other link flags, a
//!   root table that differs (the loader's and runtime's own lists), or a
//!   relocation either side could not read: every frame
//!   ([`Difference::causes`]).
//! - **Changed atoms.** An atom of the base with a stable name is changed
//!   when its name has other digests in the candidate (`changed`). An
//!   atom without a name is never changed itself: its digest is part of
//!   every atom that points at it.
//! - **Reach** ([`reach`]). A changed atom the coverage names (by its
//!   function's name, [`super::names::function`]) is its function. One it
//!   does not name runs only when something points at it: the atoms that
//!   do are followed, through atoms the coverage does not name either, up
//!   to the nearest ones it names. Reaching an atom nothing points at that
//!   is the program's entry or a root table redraws every frame; one that
//!   is neither never runs.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use super::table::Class;
use super::{Atom, Compiled};

/// What differs between two builds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Difference {
    /// Why every frame is redrawn, if any reason is.
    pub causes: Vec<String>,
    /// The base's changed atoms, by index.
    pub changed: BTreeSet<u32>,
}

/// The digests each stable name has in `atoms`, each with how many atoms
/// have it.
fn digests(atoms: &[Atom]) -> HashMap<&str, BTreeMap<u128, usize>> {
    let mut by_name: HashMap<&str, BTreeMap<u128, usize>> = HashMap::new();
    for atom in atoms {
        for name in &atom.names {
            *by_name
                .entry(name.as_str())
                .or_default()
                .entry(atom.digest.0)
                .or_default() += 1;
        }
    }
    by_name
}

/// Whether a name whose atoms have the digests `was` in the base and `is`
/// in the candidate (none when the candidate has no atom of it) changed.
///
/// A name the candidate lacks is no change of its own: code that still
/// points at it would not link, so whatever pointed at it changed. One
/// digest on each side changed when the two differ. Where a side has
/// copies of several digests (copies of one function made in several
/// places, which the link resolves within each object), the copies must
/// be the same on both sides, each as many times.
fn changed(was: &BTreeMap<u128, usize>, is: Option<&BTreeMap<u128, usize>>) -> bool {
    let Some(is) = is else {
        return false;
    };
    let one = |digests: &BTreeMap<u128, usize>| digests.len() == 1;
    match one(was) && one(is) {
        true => was.keys().ne(is.keys()),
        false => was != is,
    }
}

/// The digests of the root tables in `atoms`, sorted.
fn roots(atoms: &[Atom]) -> Vec<u128> {
    let mut found: Vec<u128> = (atoms.iter())
        .filter(|atom| atom.class == Class::Root)
        .map(|atom| atom.digest.0)
        .collect();
    found.sort_unstable();
    found
}

/// What differs between `base` and `candidate`.
pub fn difference(base: &Compiled, candidate: &Compiled) -> Difference {
    let mut causes = Vec::new();
    if base.toolchain != candidate.toolchain {
        causes.push("the trees build with other toolchains".to_owned());
    }
    if base.recipe != candidate.recipe {
        causes.push("the trees were compiled by other recipes".to_owned());
    }
    if base.link != candidate.link {
        causes.push("the binary is linked with other flags".to_owned());
    }
    for (side, compiled) in [("base", base), ("candidate", candidate)] {
        if let Some(first) = compiled.unreadable.first() {
            causes.push(format!(
                "{} relocations of the {side} could not be read, such as {first}",
                compiled.unreadable.len()
            ));
        }
    }
    if roots(&base.atoms) != roots(&candidate.atoms) {
        causes.push("a table the loader or the runtime reads changed".to_owned());
    }
    let (before, after) = (digests(&base.atoms), digests(&candidate.atoms));
    let changed_name = |name: &str| changed(&before[name], after.get(name));
    let changed = (base.atoms.iter().enumerate())
        .filter(|(_, atom)| atom.names.iter().any(|name| changed_name(name)))
        .map(|(at, _)| at as u32)
        .collect();
    Difference { causes, changed }
}

/// What the changed atoms reach in the coverage.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reach<F> {
    /// The functions of the coverage whose frames may draw otherwise.
    pub functions: BTreeSet<F>,
    /// The roots reached, by a name or their class: any redraws every
    /// frame.
    pub roots: Vec<String>,
}

/// What the `changed` atoms of `base` reach: `named` gives the coverage's
/// functions an atom is, none when the coverage names it not; `entries`
/// are the names the program starts at.
pub fn reach<F: Ord + Clone>(
    base: &Compiled,
    changed: &BTreeSet<u32>,
    named: impl Fn(&Atom) -> Option<Vec<F>>,
    entries: &[String],
) -> Reach<F> {
    let mut referrers: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (at, atom) in base.atoms.iter().enumerate() {
        for target in &atom.refs {
            if *target != at as u32 {
                referrers.entry(*target).or_default().push(at as u32);
            }
        }
    }
    let mut reach = Reach {
        functions: BTreeSet::new(),
        roots: Vec::new(),
    };
    let mut seen: BTreeSet<u32> = changed.clone();
    let mut queue: VecDeque<u32> = changed.iter().copied().collect();
    while let Some(at) = queue.pop_front() {
        let atom = &base.atoms[at as usize];
        if let Some(functions) = named(atom) {
            reach.functions.extend(functions);
            continue;
        }
        let entry = atom.names.iter().any(|name| entries.contains(name));
        if entry || atom.class == Class::Root {
            let what = atom
                .names
                .first()
                .cloned()
                .unwrap_or_else(|| "a root table".to_owned());
            reach.roots.push(what);
            continue;
        }
        for referrer in referrers.get(&at).into_iter().flatten() {
            if seen.insert(*referrer) {
                queue.push_back(*referrer);
            }
        }
    }
    reach
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/diff.rs"]
mod tests;
