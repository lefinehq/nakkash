//! The flag coverage (D109): which atoms of a flag build a frame ran, and
//! which frames a change between two flag builds can reach.
//!
//! A flag build ([`super::recipe::Build::Flags`]) is optimised as the
//! release ships, and SanitizerCoverage puts a flag in every block of every
//! function it compiles, after the whole optimisation pipeline, with a table
//! of where each flag lies (the PC table: each flag's block address, and
//! whether it is the function's entry). Its runtime (`cfg(nakkash_flagcov)`
//! in `nakkash-machine`) writes the indices of the set flags at exit, and of
//! the prepare phase on its own, and the table on request.
//!
//! - [`FlagTable`]: each flag's atom, by the code symbol of the binary that
//!   holds its block, named as the compiled file names atoms
//!   ([`super::names::key`]), so the flags a frame set name the atoms it
//!   ran.
//! - [`reach`]: the atoms whose frames a change between two flag builds can
//!   draw otherwise. D106's difference and reach, where the coverage names
//!   an atom when the flag table holds its name.
//!
//! **Why it is exact.** The comparison is of the code that ran, not of a
//! model of it: the flags are in the very build whose objects are compared,
//! so inlining cannot hide a function's change (an inlined callee that
//! changes changes the code of the caller it was folded into, and that
//! caller's flags are where it ran). Every block of every function the
//! build compiled has a flag (no pruning) but one whose first instruction
//! is `unreachable`, which never runs; so a frame that ran any instruction
//! of such an atom set one of its flags. Code with no flags (the
//! toolchain's prebuilt libraries, other languages' objects) and data are
//! not named, and are reached through what points at them, as D106 reaches
//! what its coverage does not name.

use std::collections::{BTreeSet, HashMap, HashSet};

use nakkash_format::{Diagnostic, Kind, Result};
use object::{Object, ObjectSection, ObjectSymbol, SectionKind, SymbolKind};

use super::diff::{self, Difference, Reach};
use super::names::{IN, key};
use super::{Atom, Compiled};

/// What the runtime writes of one flag in the PC table: the block's address
/// with the image's slide taken off, and SanitizerCoverage's flags (bit 0:
/// the function's entry).
pub const PC_ENTRY_BYTES: usize = 16;

/// A PC table entry's bit that marks a function's entry block.
const ENTRY: u64 = 1;

/// The flags of a flag build, each with the atom that holds its block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlagTable {
    /// The names of the atoms that hold flags, as [`key`] makes them,
    /// sorted.
    pub names: Vec<String>,
    /// For each flag, its atom's names, by index into [`FlagTable::names`]:
    /// one per symbol at its function's address.
    pub of_flag: Vec<Vec<u32>>,
}

/// The PC table in the runtime's file `bytes`: (address, flags) pairs.
///
/// # Errors
/// An invalid diagnostic when its length is not a whole number of entries.
pub fn read_pcs(bytes: &[u8]) -> Result<Vec<(u64, u64)>> {
    if !bytes.len().is_multiple_of(PC_ENTRY_BYTES) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("a PC table of {} bytes", bytes.len()),
        )
        .expected("16-byte entries: address and flags, little-endian"));
    }
    let word = |at: &[u8]| u64::from_le_bytes(at.try_into().unwrap_or([0; 8]));
    Ok(bytes
        .chunks_exact(PC_ENTRY_BYTES)
        .map(|entry| (word(&entry[..8]), word(&entry[8..])))
        .collect())
}

/// The set flags' indices in the runtime's file `bytes`: little-endian
/// `u32`s.
///
/// # Errors
/// An invalid diagnostic when its length is not a whole number of them.
pub fn read_set(bytes: &[u8]) -> Result<Vec<u32>> {
    if !bytes.len().is_multiple_of(4) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("a flag list of {} bytes", bytes.len()),
        )
        .expected("little-endian u32 indices"));
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|at| u32::from_le_bytes(at.try_into().unwrap_or([0; 4])))
        .collect())
}

/// The name an atom goes by in a flag table: its key, without the object a
/// local symbol's key names (a linked binary does not say which object a
/// symbol came from, and its linker makes a library's hidden symbols
/// local), so every copy of a function shares it.
pub fn bare(name: &str) -> &str {
    name.split_once(IN).map_or(name, |(key, _)| key)
}

/// The code symbols of a linked binary: (address, raw name), sorted.
fn code_symbols<'a>(file: &'a object::File<'a>) -> Vec<(u64, &'a str)> {
    let code: HashSet<object::SectionIndex> = (file.sections())
        .filter(|section| section.kind() == SectionKind::Text)
        .map(|section| section.index())
        .collect();
    let mut symbols: Vec<(u64, &str)> = (file.symbols())
        .filter(|symbol| symbol.kind() != SymbolKind::Section && !symbol.is_undefined())
        .filter(|symbol| symbol.section_index().is_some_and(|at| code.contains(&at)))
        .filter_map(|symbol| Some((symbol.address(), symbol.name().ok()?)))
        .filter(|(_, name)| !name.is_empty())
        .collect();
    symbols.sort_unstable();
    symbols.dedup();
    symbols
}

/// The flag table of the linked binary `binary`, whose runtime wrote the
/// PC table `pcs`.
///
/// Each flag's block lies in the code symbol at or before it. An entry
/// flag must lie at a symbol's address: SanitizerCoverage writes a
/// function's own address for its entry, so an entry flag between symbols
/// would mean the table is not the binary's, or not in the flags' order.
///
/// # Errors
/// An invalid diagnostic when the binary does not read, a flag lies before
/// every symbol, or an entry flag lies inside a symbol.
pub fn table(binary: &[u8], pcs: &[(u64, u64)]) -> Result<FlagTable> {
    let file = object::File::parse(binary).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("the flag build does not read: {e}"))
            .expected("the flag build's linked binary")
    })?;
    let symbols = code_symbols(&file);
    let mut starts: Vec<u64> = symbols.iter().map(|(at, _)| *at).collect();
    starts.dedup();
    let invalid = |message: String| {
        Diagnostic::new(Kind::Invalid, message)
            .expected("a PC table written by this binary's runtime, in its flags' order")
    };
    // Each flag's symbol address first: only symbols that hold a flag are
    // named, so code without flags is reached through what points at it.
    let mut flag_at = Vec::with_capacity(pcs.len());
    for (flag, (pc, bits)) in pcs.iter().enumerate() {
        let Some(start) = starts.partition_point(|start| start <= pc).checked_sub(1) else {
            return Err(invalid(format!("flag {flag} lies before every symbol")));
        };
        let address = starts[start];
        if bits & ENTRY != 0 && address != *pc {
            return Err(invalid(format!(
                "flag {flag}, a function's entry at {pc:#x}, lies inside a symbol"
            )));
        }
        flag_at.push(address);
    }
    let flagged: HashSet<u64> = flag_at.iter().copied().collect();
    let mut names: Vec<String> = (symbols.iter())
        .filter(|(at, _)| flagged.contains(at))
        .map(|(_, raw)| key(raw))
        .collect();
    names.sort_unstable();
    names.dedup();
    let index: HashMap<&str, u32> = (names.iter().enumerate())
        .map(|(at, name)| (name.as_str(), at as u32))
        .collect();
    let mut at_address: HashMap<u64, Vec<u32>> = HashMap::new();
    for (address, raw) in symbols.iter().filter(|(at, _)| flagged.contains(at)) {
        at_address
            .entry(*address)
            .or_default()
            .push(index[key(raw).as_str()]);
    }
    let of_flag = (flag_at.iter())
        .map(|address| at_address[address].clone())
        .collect();
    Ok(FlagTable { names, of_flag })
}

impl FlagTable {
    /// The atoms, by index into [`FlagTable::names`], whose flags among
    /// `set` were set.
    ///
    /// # Errors
    /// An invalid diagnostic for an index past the table.
    pub fn atoms(&self, set: &[u32]) -> Result<BTreeSet<u32>> {
        let mut atoms = BTreeSet::new();
        for flag in set {
            let Some(names) = self.of_flag.get(*flag as usize) else {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("flag {flag} of a table of {}", self.of_flag.len()),
                )
                .expected("flags of the build whose table it is"));
            };
            atoms.extend(names.iter().copied());
        }
        Ok(atoms)
    }
}

/// What a change between the flag builds `base` and `candidate` reaches:
/// the difference, and the names of the base's flag table (by index) whose
/// frames may draw otherwise, or the roots that redraw every frame.
///
/// An atom is named when its [`bare`] name is in `flags`; D106's reach
/// walks from a changed atom the table does not name (data, code without
/// flags) through what points at it to the nearest atoms it does.
pub fn reach(
    base: &Compiled,
    candidate: &Compiled,
    flags: &FlagTable,
    entries: &[String],
) -> (Difference, Reach<u32>) {
    let difference = diff::difference(base, candidate);
    let index: HashMap<&str, u32> = (flags.names.iter().enumerate())
        .map(|(at, name)| (name.as_str(), at as u32))
        .collect();
    let named = |atom: &Atom| -> Option<Vec<u32>> {
        let found: Vec<u32> = (atom.names.iter())
            .filter_map(|name| index.get(bare(name)).copied())
            .collect();
        (!found.is_empty()).then_some(found)
    };
    let reach = diff::reach(base, &difference.changed, named, entries);
    (difference, reach)
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/flags.rs"]
mod tests;
