//! The objects of a build, read into atoms: each section cut at its
//! symbols, as a linker that strips what nothing uses cuts it, every piece
//! with its bytes and the relocations within it.
//!
//! An atom is the run of a section from one symbol's address to the next
//! one's, or to the section's end; bytes before the first symbol are an
//! atom without a name. Each relocation is read as what it points at,
//! never as where: a symbol by its name when the name is stable, an atom
//! by its content when it has none, and the place within it. What a
//! relocation's field holds of an address (a pointer between two places of
//! one object) is zeroed in the bytes and read as the place it points at,
//! since the address moves with whatever comes before it. A relocation
//! whose place cannot be read so is listed as unreadable, which redraws
//! every frame.
//!
//! Sections of the [`Class::Unwind`] and [`Class::Skip`] classes are not
//! read: what points into them is read as pointing at their class.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Place, Result};
use nakkash_hash::ContentHasher;
use object::read::archive::ArchiveFile;
use object::{
    Object, ObjectSection, ObjectSymbol, RelocationKind, RelocationTarget, SectionIndex,
    SymbolIndex, SymbolKind,
};

use super::names::{Name, key, local, name, unit};
use super::table::{Class, Table};

/// What a relocation points at.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    /// A symbol by its stable name, as the link resolves it.
    Named(String),
    /// An atom of the build without a stable name, by its index.
    Atom(usize),
    /// The atoms a place may lie in, by the index of the first and how
    /// many: a place a place-relative addend names, which may fall short of
    /// it by up to the table's `relative_reach`, across an atom's end.
    Span {
        /// The index of its first atom.
        first: usize,
        /// How many atoms it covers.
        count: usize,
    },
    /// A section the comparison does not read, by its class.
    Unread(Class),
    /// An absolute value.
    Absolute,
}

/// One relocation within an atom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// Its offset from the atom's start.
    pub at: u64,
    /// How it is applied, as the format writes it.
    pub how: String,
    /// What it points at.
    pub target: Target,
    /// The offset within the target, or the addend.
    pub offset: i64,
    /// What is subtracted from it, for a difference of two places.
    pub minus: Option<Target>,
}

/// One atom as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAtom {
    /// Its symbols' stable names, as [`key`] writes them.
    pub names: Vec<String>,
    /// Its section's class: code, data or root.
    pub class: Class,
    /// How many bytes it covers.
    pub size: u64,
    /// The hash of its bytes, the fields of its relocations to places of
    /// the object zeroed; none for zero-fill.
    pub bytes: u128,
    /// Its relocations, by offset.
    pub references: Vec<Reference>,
}

/// A build's objects, read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Objects {
    /// Every atom of every object.
    pub atoms: Vec<RawAtom>,
    /// What could not be read, each naming its object and place.
    pub unreadable: Vec<String>,
}

/// An invalid diagnostic at `path`.
fn invalid(path: &Path, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message)
        .at(Place::other(path.display().to_string()))
        .expected("an object file, or an archive of them, as the toolchain writes them")
}

impl Objects {
    /// The objects of `inputs`, each an object file or an archive of them
    /// (an rlib holds its metadata beside its objects, which is not one and
    /// is passed over), read by `table`.
    ///
    /// # Errors
    /// An I/O diagnostic when an input cannot be read; an invalid one when
    /// an input, or an archive's member, does not read.
    pub fn read(inputs: &[PathBuf], table: &Table) -> Result<Objects> {
        let mut objects = Objects::default();
        for input in inputs {
            let data = fs::read(input).map_err(|e| Diagnostic::io("read", input, &e))?;
            match ArchiveFile::parse(&*data) {
                Ok(archive) => {
                    for member in archive.members() {
                        let member = member.map_err(|e| invalid(input, e.to_string()))?;
                        let bytes = member
                            .data(&*data)
                            .map_err(|e| invalid(input, e.to_string()))?;
                        let member = String::from_utf8_lossy(member.name());
                        let label = format!("{}({member})", input.display());
                        if let Ok(file) = object::File::parse(bytes) {
                            objects.add(&file, &label, &unit(&member), table);
                        }
                    }
                }
                Err(_) => {
                    let file =
                        object::File::parse(&*data).map_err(|e| invalid(input, e.to_string()))?;
                    let name = input.file_name().unwrap_or_default().to_string_lossy();
                    objects.add(&file, &input.display().to_string(), &unit(&name), table);
                }
            }
        }
        Ok(objects)
    }

    /// Adds the atoms of `file`, called `label` in what cannot be read,
    /// the object [`unit()`] names in its local symbols' keys.
    pub fn add(&mut self, file: &object::File<'_>, label: &str, unit: &str, table: &Table) {
        let layout = Layout::of(file, table, self.atoms.len(), unit);
        for (section, cuts) in &layout.sections {
            let Some(section) = file.section_by_index(*section).ok() else {
                continue;
            };
            let data = section
                .uncompressed_data()
                .map(|d| d.into_owned())
                .unwrap_or_default();
            let mut zeroed: Vec<Vec<(u64, u64)>> = vec![Vec::new(); cuts.atoms.len()];
            let mut references: Vec<Vec<Reference>> = vec![Vec::new(); cuts.atoms.len()];
            for (offset, relocation) in section.relocations() {
                let Some(at) = cuts.atom_at(offset) else {
                    self.unreadable.push(format!(
                        "{label}: a relocation at {offset:#x} of {} lies outside it",
                        section.name().unwrap_or("?")
                    ));
                    continue;
                };
                let start = cuts.atoms[at].start;
                match layout.reference(file, &data, offset, &relocation, table) {
                    Ok((reference, zero)) => {
                        let reference = Reference {
                            at: offset - start,
                            ..reference
                        };
                        if let Some((from, to)) = zero {
                            zeroed[at].push((from - start, to - start));
                        }
                        references[at].push(reference);
                    }
                    Err(why) => self.unreadable.push(format!(
                        "{label}: a relocation at {offset:#x} of {}: {why}",
                        section.name().unwrap_or("?")
                    )),
                }
            }
            for (at, cut) in cuts.atoms.iter().enumerate() {
                let bytes = match data.is_empty() {
                    true => 0,
                    false => {
                        let mut own = data[cut.start as usize..cut.end as usize].to_vec();
                        for (from, to) in &zeroed[at] {
                            own[*from as usize..*to as usize].fill(0);
                        }
                        ContentHasher::new("nakkash.compiled.bytes")
                            .bytes(&own)
                            .finish()
                    }
                };
                let mut refs = std::mem::take(&mut references[at]);
                refs.sort_by_key(|r| r.at);
                self.atoms.push(RawAtom {
                    names: cut.names.clone(),
                    class: cuts.class,
                    size: cut.end - cut.start,
                    bytes,
                    references: refs,
                });
            }
        }
    }
}

/// One atom's place in its section.
#[derive(Debug, Clone)]
struct Cut {
    /// Its first byte, from the section's start.
    start: u64,
    /// The byte past its last.
    end: u64,
    /// Its symbols' stable names.
    names: Vec<String>,
}

/// One section's atoms.
#[derive(Debug, Clone)]
struct Cuts {
    /// The section's class.
    class: Class,
    /// The section's address in the object.
    address: u64,
    /// The index of its first atom in the build.
    first: usize,
    /// Its atoms, by address.
    atoms: Vec<Cut>,
}

impl Cuts {
    /// The atom holding the byte at `offset` from the section's start.
    fn atom_at(&self, offset: u64) -> Option<usize> {
        let after = self.atoms.partition_point(|cut| cut.start <= offset);
        let at = after.checked_sub(1)?;
        (offset < self.atoms[at].end || self.atoms[at].start == self.atoms[at].end).then_some(at)
    }
}

/// Where every atom of one object lies.
struct Layout {
    /// The read sections' atoms, in the object's order.
    sections: Vec<(SectionIndex, Cuts)>,
    /// Where each read section is in `sections`.
    by_index: HashMap<SectionIndex, usize>,
    /// The object's name in its local symbols' keys.
    unit: String,
}

impl Layout {
    /// The atoms of `file`'s read sections, numbered from `first`.
    fn of(file: &object::File<'_>, table: &Table, first: usize, unit: &str) -> Layout {
        let mut defined: HashMap<SectionIndex, Vec<(u64, Option<String>)>> = HashMap::new();
        for symbol in file.symbols() {
            let Some(section) = symbol.section_index() else {
                continue;
            };
            if !symbol.is_definition() || symbol.kind() == SymbolKind::Section {
                continue;
            }
            let raw = symbol.name().unwrap_or("");
            let stable = match name(raw, symbol.is_local(), table) {
                Name::Stable(_) => Some(Layout::keyed(raw, symbol.is_local(), unit)),
                Name::Anonymous => None,
            };
            defined
                .entry(section)
                .or_default()
                .push((symbol.address(), stable));
        }
        let mut sections = Vec::new();
        let mut next = first;
        for section in file.sections() {
            let class = table.class(section.name().unwrap_or(""), section.kind());
            if matches!(class, Class::Unwind | Class::Skip) {
                continue;
            }
            let address = section.address();
            let size = section.size();
            let mut starts: Vec<(u64, Option<String>)> = (defined.remove(&section.index()))
                .unwrap_or_default()
                .into_iter()
                .map(|(at, stable)| (at.saturating_sub(address), stable))
                .collect();
            starts.sort();
            let mut atoms: Vec<Cut> = Vec::new();
            if starts.first().is_none_or(|(start, _)| *start > 0) && size > 0 {
                atoms.push(Cut {
                    start: 0,
                    end: 0,
                    names: Vec::new(),
                });
            }
            for (start, stable) in starts {
                match atoms.last_mut() {
                    Some(last) if last.start == start => last.names.extend(stable),
                    _ => atoms.push(Cut {
                        start,
                        end: 0,
                        names: stable.into_iter().collect(),
                    }),
                }
            }
            let ends: Vec<u64> = (atoms.iter().skip(1).map(|cut| cut.start))
                .chain([size])
                .collect();
            for (cut, end) in atoms.iter_mut().zip(ends) {
                cut.end = end.max(cut.start);
                cut.names.sort();
                cut.names.dedup();
            }
            let count = atoms.len();
            sections.push((
                section.index(),
                Cuts {
                    class,
                    address,
                    first: next,
                    atoms,
                },
            ));
            next += count;
        }
        let by_index = (sections.iter().enumerate())
            .map(|(at, (index, _))| (*index, at))
            .collect();
        Layout {
            sections,
            by_index,
            unit: unit.to_owned(),
        }
    }

    /// The key of the stable symbol `raw`: [`key`], and for a local one
    /// its object's name too ([`local`]).
    fn keyed(raw: &str, is_local: bool, unit: &str) -> String {
        match is_local {
            true => local(&key(raw), unit),
            false => key(raw),
        }
    }

    /// The atoms of the section `index`, if it is read.
    fn cuts(&self, index: SectionIndex) -> Option<&Cuts> {
        (self.by_index.get(&index)).map(|at| &self.sections[*at].1)
    }

    /// What the symbol `index` names, `addend` bytes on, the target up to
    /// `reach` bytes further: by its name when stable, else the atoms
    /// holding the bytes the symbol and `addend` point at, and the offset
    /// in the first. A symbol without a name of its own marks a place, not
    /// a piece (a section's start, a constant pool), so the place it and
    /// the addend point at decides the atom.
    fn symbol(
        &self,
        file: &object::File<'_>,
        index: SymbolIndex,
        table: &Table,
        addend: i64,
        reach: u64,
    ) -> std::result::Result<(Target, i64), String> {
        let symbol = file.symbol_by_index(index).map_err(|e| e.to_string())?;
        let raw = symbol.name().map_err(|e| e.to_string())?;
        let section_symbol = symbol.kind() == SymbolKind::Section;
        if let (Name::Stable(_), false) = (name(raw, symbol.is_local(), table), section_symbol) {
            return Ok((
                Target::Named(Layout::keyed(raw, symbol.is_local(), &self.unit)),
                addend,
            ));
        }
        let Some(section) = symbol.section_index() else {
            return Err(format!("the symbol {raw} is anonymous and defined nowhere"));
        };
        let section_class = (file.section_by_index(section).ok())
            .map(|s| table.class(s.name().unwrap_or(""), s.kind()));
        let Some(cuts) = self.cuts(section) else {
            return Ok((Target::Unread(section_class.unwrap_or(Class::Skip)), addend));
        };
        let offset = (symbol.address().wrapping_sub(cuts.address) as i64).wrapping_add(addend);
        cuts.span(offset, reach)
            .ok_or_else(|| format!("the symbol {raw} and its addend point outside its section"))
    }

    /// Whether the symbol `index` is known by its place rather than by a
    /// name: a section's, or one whose name the compiler made up.
    fn placed(&self, file: &object::File<'_>, index: SymbolIndex, table: &Table) -> bool {
        file.symbol_by_index(index).is_ok_and(|symbol| {
            let section = symbol.kind() == SymbolKind::Section && symbol.section_index().is_some();
            let made_up = symbol.is_definition()
                && name(symbol.name().unwrap_or(""), symbol.is_local(), table) == Name::Anonymous;
            section || made_up
        })
    }

    /// The reference `relocation` at `offset` of a section whose bytes are
    /// `data` makes, and the bytes of its field to zero when they hold an
    /// address of the object.
    fn reference(
        &self,
        file: &object::File<'_>,
        data: &[u8],
        offset: u64,
        relocation: &object::Relocation,
        table: &Table,
    ) -> std::result::Result<(Reference, Option<(u64, u64)>), String> {
        let how = format!("{:?}", relocation.flags());
        let minus = match relocation.subtractor() {
            Some(index) => Some(self.symbol(file, index, table, 0, 0)?.0),
            None => None,
        };
        // How far past the place its addend names the target may lie: a
        // place-relative addend may count from past the field.
        let reach = match relocation.kind() {
            RelocationKind::Relative | RelocationKind::PltRelative => table.relative_reach,
            _ => 0,
        };
        // A pointer field's own value, when it is part of a place of the
        // object: an addend to a place without a name, or the address of a
        // section's byte.
        let pointer = relocation.has_implicit_addend()
            && relocation.kind() == RelocationKind::Absolute
            && matches!(relocation.size(), 32 | 64);
        let width = u64::from(relocation.size() / 8);
        let held = || field(file, data, offset, width);
        let (target, offset_in, zero) = match relocation.target() {
            RelocationTarget::Symbol(index) if pointer && self.placed(file, index, table) => {
                let value = held()?;
                let addend = relocation.addend().wrapping_add(value as i64);
                let (target, at) = self.symbol(file, index, table, addend, 0)?;
                (target, at, Some((offset, offset + width)))
            }
            RelocationTarget::Symbol(index) => {
                let (target, at) = self.symbol(file, index, table, relocation.addend(), reach)?;
                (target, at, None)
            }
            RelocationTarget::Section(index) => {
                let cuts = self
                    .cuts(index)
                    .ok_or_else(|| "it points into a section that is not read".to_owned())?;
                let outside = || "it points outside its section".to_owned();
                match (relocation.has_implicit_addend(), pointer) {
                    (false, _) => {
                        let (target, at) =
                            cuts.span(relocation.addend(), reach).ok_or_else(outside)?;
                        (target, at, None)
                    }
                    (true, true) => {
                        let address = held()?.wrapping_sub(cuts.address) as i64;
                        let (target, at) = cuts.span(address, 0).ok_or_else(outside)?;
                        (target, at, Some((offset, offset + width)))
                    }
                    (true, false) => {
                        return Err("its field holds a place this reader cannot read".into());
                    }
                }
            }
            RelocationTarget::Absolute => (Target::Absolute, relocation.addend(), None),
            _ => return Err("it points at a kind of target this reader cannot read".into()),
        };
        let reference = Reference {
            at: offset,
            how,
            target,
            offset: offset_in,
            minus,
        };
        Ok((reference, zero))
    }
}

/// The value a relocation's field of `width` bytes at `offset` of a
/// section's bytes `data` holds, in `file`'s byte order.
fn field(
    file: &object::File<'_>,
    data: &[u8],
    offset: u64,
    width: u64,
) -> std::result::Result<u64, String> {
    let bytes = data
        .get(offset as usize..(offset + width) as usize)
        .ok_or_else(|| "its field lies past the section".to_owned())?;
    let mut word = [0u8; 8];
    let value = match file.is_little_endian() {
        true => {
            word[..bytes.len()].copy_from_slice(bytes);
            u64::from_le_bytes(word)
        }
        false => {
            word[8 - bytes.len()..].copy_from_slice(bytes);
            u64::from_be_bytes(word)
        }
    };
    Ok(value)
}

impl Cuts {
    /// What the bytes from `offset` to `reach` bytes on, from the
    /// section's start, lie in, and the offset of `offset` in the first:
    /// one atom by a stable name when it has one, else by its index; more
    /// than one as a [`Target::Span`]. None when none of those bytes lies
    /// in the section. A place-relative addend may fall before the
    /// section's start, its target within `reach`.
    fn span(&self, offset: i64, reach: u64) -> Option<(Target, i64)> {
        let to = u64::try_from(offset.saturating_add_unsigned(reach)).ok()?;
        let from = u64::try_from(offset).unwrap_or(0);
        let first = self.atom_at(from)?;
        let last = self.atom_at(to).unwrap_or(self.atoms.len() - 1);
        let cut = &self.atoms[first];
        let within = offset - cut.start as i64;
        Some(match (last > first, cut.names.first()) {
            (true, _) => (
                Target::Span {
                    first: self.first + first,
                    count: last - first + 1,
                },
                within,
            ),
            (false, Some(name)) => (Target::Named(name.clone()), within),
            (false, None) => (Target::Atom(self.first + first), within),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/read.rs"]
mod tests;
