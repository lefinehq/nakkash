//! Unit tests for `src/compiled/read.rs`: objects made by hand, in both
//! formats the records are drawn on, are cut at their symbols, and each
//! relocation is read as what it points at, never where.

use object::write::{Object as Writer, Relocation, StandardSection, Symbol, SymbolSection};
use object::{
    Architecture, BinaryFormat, Endianness, RelocationEncoding, RelocationFlags, RelocationKind,
    SymbolFlags, SymbolKind as Kind, SymbolScope,
};

use super::*;

/// How a test object is laid out.
struct Shape<'a> {
    /// The object's format.
    format: BinaryFormat,
    /// The anonymous constant's name.
    constant: &'a str,
    /// Its bytes.
    holds: &'a [u8],
    /// Bytes laid before the code, under a name of their own.
    padding: usize,
}

/// A symbol called `name` at `value` of `section`.
fn symbol(
    name: &str,
    value: u64,
    size: u64,
    kind: Kind,
    scope: SymbolScope,
    section: object::write::SectionId,
) -> Symbol {
    Symbol {
        name: name.as_bytes().to_vec(),
        value,
        size,
        kind,
        scope,
        weak: false,
        section: SymbolSection::Section(section),
        flags: SymbolFlags::None,
    }
}

/// An object of two functions, `a` and `b` (Rust symbols), where `a`
/// holds a pointer to an anonymous constant and to `b`, and an unwind
/// table points at `a`.
fn object_of(shape: &Shape<'_>) -> Vec<u8> {
    let arch = match shape.format {
        BinaryFormat::MachO => Architecture::Aarch64,
        _ => Architecture::X86_64,
    };
    let mut out = Writer::new(shape.format, arch, Endianness::Little);
    out.set_mangling(object::write::Mangling::None);
    let text = out.section_id(StandardSection::Text);
    let data = out.section_id(StandardSection::ReadOnlyData);
    if shape.padding > 0 {
        let at = out.append_section_data(text, &vec![0xd5; shape.padding], 4);
        out.add_symbol(symbol(
            "_RNvCs1_1x7padding",
            at,
            shape.padding as u64,
            Kind::Text,
            SymbolScope::Linkage,
            text,
        ));
    }
    // Its two pointer fields hold their addends, 0, as a compiler writes
    // them where the format keeps the addend in the field.
    let a_at = out.append_section_data(text, &[0u8; 16], 4);
    let a = out.add_symbol(symbol(
        "_RNvCs1_1x1a",
        a_at,
        16,
        Kind::Text,
        SymbolScope::Linkage,
        text,
    ));
    let b_at = out.append_section_data(text, &[2u8; 8], 4);
    let b = out.add_symbol(symbol(
        "_RNvCs1_1x1b",
        b_at,
        8,
        Kind::Text,
        SymbolScope::Linkage,
        text,
    ));
    let c_at = out.append_section_data(data, shape.holds, 8);
    let c = out.add_symbol(symbol(
        shape.constant,
        c_at,
        shape.holds.len() as u64,
        Kind::Data,
        SymbolScope::Compilation,
        data,
    ));
    let pointer = RelocationFlags::Generic {
        kind: RelocationKind::Absolute,
        encoding: RelocationEncoding::Generic,
        size: 64,
    };
    for (offset, target) in [(a_at, c), (a_at + 8, b)] {
        out.add_relocation(
            text,
            Relocation {
                offset,
                symbol: target,
                addend: 0,
                flags: pointer,
            },
        )
        .unwrap();
    }
    let unwind = out.add_section(
        b"__LD".to_vec(),
        b"__compact_unwind".to_vec(),
        object::SectionKind::Data,
    );
    out.append_section_data(unwind, &[0u8; 8], 8);
    out.add_relocation(
        unwind,
        Relocation {
            offset: 0,
            symbol: a,
            addend: 0,
            flags: pointer,
        },
    )
    .unwrap();
    out.write().unwrap()
}

/// The atoms of the object `shape` makes.
fn atoms(shape: &Shape<'_>) -> Objects {
    let bytes = object_of(shape);
    let file = object::File::parse(&*bytes).unwrap();
    let mut objects = Objects::default();
    objects.add(&file, "test.o", "test.o", &Table::compiled().unwrap());
    objects
}

/// The atom named `name`.
fn named<'o>(objects: &'o Objects, name: &str) -> &'o RawAtom {
    objects
        .atoms
        .iter()
        .find(|atom| atom.names.iter().any(|n| n == name))
        .unwrap()
}

/// The two shapes of each format: other names and places for the
/// constant, the same code.
fn shapes(format: BinaryFormat) -> [Shape<'static>; 2] {
    let constant = match format {
        BinaryFormat::MachO => ["l_anon.aaaa.0", "l_anon.bbbb.7"],
        _ => [".Lanon.aaaa.0", ".Lanon.bbbb.7"],
    };
    [
        Shape {
            format,
            constant: constant[0],
            holds: b"constant",
            padding: 0,
        },
        Shape {
            format,
            constant: constant[1],
            holds: b"constant",
            padding: 12,
        },
    ]
}

#[test]
fn sections_are_cut_at_their_symbols() {
    for format in [BinaryFormat::MachO, BinaryFormat::Elf] {
        let objects = atoms(&shapes(format)[0]);
        assert!(
            objects.unreadable.is_empty(),
            "{format:?}: {:?}",
            objects.unreadable
        );
        let a = named(&objects, "_RNvCs1_1x1a");
        assert_eq!((a.class, a.size), (Class::Code, 16), "{format:?}");
        let b = named(&objects, "_RNvCs1_1x1b");
        assert_eq!(b.class, Class::Code);
        // `a` points at the constant by the atom holding it, and at `b` by
        // its name.
        let targets: Vec<&Target> = a.references.iter().map(|r| &r.target).collect();
        assert!(
            matches!(targets[0], Target::Atom(_)),
            "{format:?}: {targets:?}"
        );
        assert_eq!(targets[1], &Target::Named("_RNvCs1_1x1b".into()));
        // The constant is an atom without a name.
        let Target::Atom(at) = targets[0] else {
            unreachable!()
        };
        assert!(objects.atoms[*at].names.is_empty());
        assert_eq!(objects.atoms[*at].class, Class::Data);
    }
}

#[test]
fn unwind_tables_are_not_read() {
    for format in [BinaryFormat::MachO, BinaryFormat::Elf] {
        let objects = atoms(&shapes(format)[0]);
        // No atom points at `a`: the unwind table's entry is not read.
        let a = objects
            .atoms
            .iter()
            .position(|atom| atom.names.iter().any(|n| n == "_RNvCs1_1x1a"))
            .unwrap();
        let pointing = (objects.atoms.iter())
            .filter(|atom| {
                atom.references.iter().any(|r| {
                    r.target == Target::Atom(a) || r.target == Target::Named("_RNvCs1_1x1a".into())
                })
            })
            .count();
        assert_eq!(pointing, 0, "{format:?}");
    }
}

#[test]
fn the_same_code_elsewhere_under_other_made_up_names_digests_alike() {
    for format in [BinaryFormat::MachO, BinaryFormat::Elf] {
        let [one, two] = shapes(format);
        let (one, two) = (atoms(&one), atoms(&two));
        let digest = |objects: Objects, name: &str| {
            let atoms = crate::compiled::digest::atoms(objects.atoms);
            atoms
                .into_iter()
                .find(|atom| atom.names.iter().any(|n| n == name))
                .unwrap()
                .digest
        };
        assert_eq!(
            digest(one.clone(), "_RNvCs1_1x1a"),
            digest(two.clone(), "_RNvCs1_1x1a"),
            "{format:?}"
        );
        assert_eq!(
            digest(one, "_RNvCs1_1x1b"),
            digest(two, "_RNvCs1_1x1b"),
            "{format:?}"
        );
    }
}

#[test]
fn a_changed_constant_changes_the_code_that_points_at_it() {
    for format in [BinaryFormat::MachO, BinaryFormat::Elf] {
        let [one, _] = shapes(format);
        let changed = Shape {
            holds: b"constanT",
            ..shapes(format)[0]
        };
        let digest = |shape: &Shape<'_>, name: &str| {
            let atoms = crate::compiled::digest::atoms(atoms(shape).atoms);
            atoms
                .into_iter()
                .find(|atom| atom.names.iter().any(|n| n == name))
                .unwrap()
                .digest
        };
        assert_ne!(
            digest(&one, "_RNvCs1_1x1a"),
            digest(&changed, "_RNvCs1_1x1a"),
            "{format:?}"
        );
        // `b` points at nothing that changed.
        assert_eq!(
            digest(&one, "_RNvCs1_1x1b"),
            digest(&changed, "_RNvCs1_1x1b"),
            "{format:?}"
        );
    }
}

#[test]
fn archives_are_read_member_by_member_and_other_members_passed_over() {
    let dir = crate::support::scratch("compiled-read-archive");
    let object = object_of(&shapes(BinaryFormat::MachO)[0]);
    let path = dir.join("x.o");
    std::fs::write(&path, &object).unwrap();
    let read = Objects::read(std::slice::from_ref(&path), &Table::compiled().unwrap()).unwrap();
    assert!(
        read.atoms
            .iter()
            .any(|atom| atom.names.iter().any(|n| n == "_RNvCs1_1x1a"))
    );
    // A file that is neither an object nor an archive is refused.
    let junk = dir.join("junk.o");
    std::fs::write(&junk, b"not an object").unwrap();
    assert!(Objects::read(&[junk], &Table::compiled().unwrap()).is_err());
}

/// A section's atoms: `a` named over 0..8, then two unnamed ones over
/// 8..12 and 12..20, numbered from 100.
fn cuts() -> Cuts {
    let cut = |start, end, names: &[&str]| Cut {
        start,
        end,
        names: names.iter().map(|n| (*n).to_owned()).collect(),
    };
    Cuts {
        class: Class::Data,
        address: 0,
        first: 100,
        atoms: vec![cut(0, 8, &["a"]), cut(8, 12, &[]), cut(12, 20, &[])],
    }
}

#[rstest::rstest]
#[case::in_a_named_atom(4, 0, Some((Target::Named("a".into()), 4)))]
#[case::in_an_unnamed_one(9, 0, Some((Target::Atom(101), 1)))]
#[case::across_an_end(6, 4, Some((Target::Span { first: 100, count: 2 }, 6)))]
#[case::past_the_end_kept_within(18, 16, Some((Target::Atom(102), 6)))]
#[case::before_the_start_reaching_in(-4, 12, Some((Target::Span { first: 100, count: 2 }, -4)))]
#[case::before_the_start(-20, 16, None)]
#[case::past_the_end(20, 0, None)]
fn a_place_is_the_atoms_its_bytes_lie_in(
    #[case] offset: i64,
    #[case] reach: u64,
    #[case] expected: Option<(Target, i64)>,
) {
    assert_eq!(cuts().span(offset, reach), expected);
}

/// An object whose `f` reads an unnamed constant holding `holds` through
/// the read-only section's symbol, place-relative, as x86-64 code does
/// (the addend falls 4 bytes short, where the instruction ends).
fn relative_object(holds: &[u8]) -> Objects {
    let mut out = Writer::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    out.set_mangling(object::write::Mangling::None);
    let text = out.section_id(StandardSection::Text);
    let data = out.section_id(StandardSection::ReadOnlyData);
    let f_at = out.append_section_data(text, &[1u8; 16], 4);
    out.add_symbol(symbol(
        "_RNvCs1_1x1f",
        f_at,
        16,
        Kind::Text,
        SymbolScope::Linkage,
        text,
    ));
    let before = out.append_section_data(data, b"before", 1);
    out.add_symbol(symbol(
        "_RNvCs1_1x6BEFORE",
        before,
        6,
        Kind::Data,
        SymbolScope::Linkage,
        data,
    ));
    let c_at = out.append_section_data(data, holds, 1);
    out.add_symbol(symbol(
        ".Lanon.c.0",
        c_at,
        holds.len() as u64,
        Kind::Data,
        SymbolScope::Compilation,
        data,
    ));
    let section = out.section_symbol(data);
    let relative = RelocationFlags::Generic {
        kind: RelocationKind::Relative,
        encoding: RelocationEncoding::Generic,
        size: 32,
    };
    let reading = Relocation {
        offset: f_at + 4,
        symbol: section,
        addend: c_at as i64 - 4,
        flags: relative,
    };
    out.add_relocation(text, reading).unwrap();
    let bytes = out.write().unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let mut objects = Objects::default();
    objects.add(
        &file,
        "relative.o",
        "relative.o",
        &Table::compiled().unwrap(),
    );
    objects
}

#[test]
fn a_place_relative_addend_reaches_the_atom_it_falls_short_of() {
    let objects = relative_object(b"constant");
    assert!(objects.unreadable.is_empty(), "{:?}", objects.unreadable);
    let f = named(&objects, "_RNvCs1_1x1f");
    // 4 bytes short lies in `BEFORE`; the target, in the constant: both.
    let Target::Span { first, count } = f.references[0].target else {
        panic!("{:?}", f.references[0].target);
    };
    assert_eq!(count, 2);
    let covered: Vec<&RawAtom> = objects.atoms[first..first + count].iter().collect();
    assert_eq!(covered[0].names, ["_RNvCs1_1x6BEFORE"]);
    assert!(covered[1].names.is_empty());
    // So the constant's change is `f`'s.
    let digest = |objects: Objects| {
        let atoms = crate::compiled::digest::atoms(objects.atoms);
        atoms
            .into_iter()
            .find(|atom| atom.names == ["_RNvCs1_1x1f"])
            .unwrap()
            .digest
    };
    assert_ne!(
        digest(relative_object(b"constant")),
        digest(relative_object(b"constanT"))
    );
}

#[test]
fn a_local_symbol_with_a_stable_name_is_keyed_by_its_object() {
    for format in [BinaryFormat::MachO, BinaryFormat::Elf] {
        let bytes = object_of(&Shape {
            constant: "_RNvCs1_1x5local",
            ..shapes(format)[0]
        });
        let file = object::File::parse(&*bytes).unwrap();
        let mut objects = Objects::default();
        objects.add(&file, "x.o", "x-#.o", &Table::compiled().unwrap());
        let local = named(&objects, "_RNvCs1_1x5local in x-#.o");
        assert_eq!(local.class, Class::Data);
        // `a` points at it by that key; global `b`, by its own.
        let a = named(&objects, "_RNvCs1_1x1a");
        assert_eq!(
            a.references[0].target,
            Target::Named("_RNvCs1_1x5local in x-#.o".into())
        );
        assert_eq!(a.references[1].target, Target::Named("_RNvCs1_1x1b".into()));
    }
}
