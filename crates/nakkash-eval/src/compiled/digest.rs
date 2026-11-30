//! Each atom's digest: its class, size and bytes, and every relocation
//! with what it points at, so two builds of the same code give every atom
//! the same digest wherever it lies.
//!
//! A relocation to a symbol with a stable name hashes the name, a local
//! one's without its object ([`stem`]): the code there is compared under
//! its own name, so two copies of one function made in two objects, each
//! pointing at its own object's helpers, digest alike. A relocation to an atom without
//! one hashes that atom's digest, so a change to a literal or a table is a
//! change to the code that reads it. Atoms without names that point at
//! one another round about have no digest by content; each such atom is
//! given a digest of this build alone, so whatever points at it differs
//! from every other build's and is redrawn.

use std::collections::HashMap;
use std::hash::BuildHasher;

use nakkash_engine::record::Hex128;
use nakkash_hash::ContentHasher;

use super::Atom;
use super::names::stem;
use super::read::{RawAtom, Reference, Target};
use super::table::Class;

/// The atoms of a build with their digests and the atoms each refers to.
pub fn atoms(raw: Vec<RawAtom>) -> Vec<Atom> {
    let by_name = names(&raw);
    let identity = Identities::of(&raw);
    let digests: Vec<u128> = (0..raw.len()).map(|at| identity.digest(&raw, at)).collect();
    raw.into_iter()
        .zip(digests)
        .map(|(atom, digest)| {
            let mut refs: Vec<u32> = (atom.references.iter())
                .flat_map(|r| [Some(&r.target), r.minus.as_ref()])
                .flatten()
                .flat_map(|target| resolved(target, &by_name))
                .collect();
            refs.sort_unstable();
            refs.dedup();
            Atom {
                names: atom.names,
                class: atom.class,
                digest: Hex128(digest),
                refs,
            }
        })
        .collect()
}

/// Every atom of each stable name.
fn names(raw: &[RawAtom]) -> HashMap<String, Vec<u32>> {
    let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
    for (at, atom) in raw.iter().enumerate() {
        for name in &atom.names {
            by_name.entry(name.clone()).or_default().push(at as u32);
        }
    }
    by_name
}

/// The atoms `target` may stand for in the link.
fn resolved(target: &Target, by_name: &HashMap<String, Vec<u32>>) -> Vec<u32> {
    match target {
        Target::Named(name) => by_name.get(name).cloned().unwrap_or_default(),
        Target::Atom(at) => vec![*at as u32],
        Target::Span { first, count } => (*first..first + count).map(|at| at as u32).collect(),
        Target::Unread(_) | Target::Absolute => Vec::new(),
    }
}

/// The digest each atom without a name is known by.
struct Identities {
    /// Each atom's identity when it has no stable name; zero otherwise.
    of: Vec<u128>,
}

impl Identities {
    /// The identities of `raw`'s anonymous atoms, each after every
    /// anonymous atom it points at, those in a cycle given this build's own.
    fn of(raw: &[RawAtom]) -> Identities {
        let edges: Vec<Vec<usize>> = (raw.iter())
            .map(|atom| {
                (atom.references.iter())
                    .flat_map(|r| [Some(&r.target), r.minus.as_ref()])
                    .flatten()
                    .flat_map(|target| anonymous_targets(target, raw))
                    .collect()
            })
            .collect();
        let order = components(&edges);
        let salt =
            std::collections::hash_map::RandomState::new().hash_one("nakkash.compiled.cycle");
        let mut identities = Identities {
            of: vec![0; raw.len()],
        };
        for component in order {
            let cyclic = component.len() > 1 || edges[component[0]].contains(&component[0]);
            for &at in &component {
                if !raw[at].names.is_empty() {
                    continue;
                }
                identities.of[at] = match cyclic {
                    true => ContentHasher::new("nakkash.compiled.cycle")
                        .u64(salt)
                        .u64(at as u64)
                        .finish(),
                    false => identities.digest(raw, at),
                };
            }
        }
        identities
    }

    /// The digest of the atom `at` of `raw`, the anonymous atoms it points
    /// at already known.
    fn digest(&self, raw: &[RawAtom], at: usize) -> u128 {
        let atom = &raw[at];
        let mut hasher = ContentHasher::new("nakkash.compiled.atom");
        hasher
            .bytes(class_tag(atom.class).as_bytes())
            .u64(atom.size)
            .bytes(&atom.bytes.to_le_bytes())
            .u64(atom.references.len() as u64);
        for reference in &atom.references {
            self.reference(raw, reference, &mut hasher);
        }
        hasher.finish()
    }

    /// Writes `reference` to `hasher`, its targets by what they are.
    fn reference(&self, raw: &[RawAtom], reference: &Reference, hasher: &mut ContentHasher) {
        hasher
            .u64(reference.at)
            .bytes(reference.how.as_bytes())
            .u64(reference.offset as u64);
        self.target(raw, &reference.target, hasher);
        match &reference.minus {
            Some(minus) => self.target(raw, minus, hasher.u32(1)),
            None => {
                hasher.u32(0);
            }
        }
    }

    /// Writes `target` to `hasher`: a name, or what an anonymous atom holds.
    fn target(&self, raw: &[RawAtom], target: &Target, hasher: &mut ContentHasher) {
        match target {
            Target::Named(name) => {
                hasher.u32(0).bytes(stem(name).as_bytes());
            }
            Target::Atom(at) => {
                hasher.u32(1).bytes(&self.of[*at].to_le_bytes());
            }
            Target::Span { first, count } => {
                hasher.u32(2).u64(*count as u64);
                let span = *first..first + count;
                for (atom, identity) in raw[span.clone()].iter().zip(&self.of[span]) {
                    match atom.names.first() {
                        Some(name) => hasher.u32(0).bytes(stem(name).as_bytes()),
                        None => hasher.u32(1).bytes(&identity.to_le_bytes()),
                    };
                }
            }
            Target::Unread(class) => {
                hasher.u32(3).bytes(class_tag(*class).as_bytes());
            }
            Target::Absolute => {
                hasher.u32(4);
            }
        }
    }
}

/// The anonymous atoms whose identities `target` is hashed by.
fn anonymous_targets(target: &Target, raw: &[RawAtom]) -> Vec<usize> {
    match target {
        Target::Atom(at) => vec![*at],
        Target::Span { first, count } => (*first..first + count)
            .filter(|at| raw[*at].names.is_empty())
            .collect(),
        Target::Named(_) | Target::Unread(_) | Target::Absolute => Vec::new(),
    }
}

/// A class's name in a digest.
fn class_tag(class: Class) -> &'static str {
    match class {
        Class::Code => "code",
        Class::Data => "data",
        Class::Root => "root",
        Class::Unwind => "unwind",
        Class::Skip => "skip",
    }
}

/// The strongly connected components of the graph `edges`, each after
/// every component it points at (Tarjan's order), found without recursion.
pub fn components(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    /// Not yet visited.
    const NONE: usize = usize::MAX;
    let n = edges.len();
    let (mut index, mut low) = (vec![NONE; n], vec![0; n]);
    let mut on_stack = vec![false; n];
    let (mut stack, mut found) = (Vec::new(), Vec::new());
    let mut next = 0;
    for root in 0..n {
        if index[root] != NONE {
            continue;
        }
        // Each frame: a node and how many of its edges are walked.
        let mut work: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some((node, walked)) = work.pop() {
            if walked == 0 {
                index[node] = next;
                low[node] = next;
                next += 1;
                stack.push(node);
                on_stack[node] = true;
            }
            if let Some(&to) = edges[node].get(walked) {
                work.push((node, walked + 1));
                if index[to] == NONE {
                    work.push((to, 0));
                } else if on_stack[to] {
                    low[node] = low[node].min(index[to]);
                }
                continue;
            }
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[node]);
            }
            if low[node] == index[node] {
                let mut component = Vec::new();
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    component.push(member);
                    if member == node {
                        break;
                    }
                }
                found.push(component);
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/digest.rs"]
mod tests;
