//! Unit tests for `src/compiled/flags.rs`: the runtime's files read whole
//! or refused, each flag named by the code symbol that holds its block
//! (only symbols holding flags named), and a change between two flag
//! builds reaching the frames that set a flag in what it changed or in
//! what points at it.

use object::write::{Object as Writer, StandardSection, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SymbolFlags, SymbolKind, SymbolScope};
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::compiled::table::Class;
use crate::compiled::{CompiledSchema, Source};
use nakkash_engine::record::Hex128;

/// A linked binary's stand-in: one code section of `size` bytes holding
/// the symbols `symbols` (name, address), and a data symbol `table` at 0
/// of a data section, which no flag may be named by.
fn binary(format: BinaryFormat, size: usize, symbols: &[(&str, u64)]) -> Vec<u8> {
    let mut out = Writer::new(format, Architecture::Aarch64, Endianness::Little);
    out.set_mangling(object::write::Mangling::None);
    let text = out.section_id(StandardSection::Text);
    out.append_section_data(text, &vec![0xd5; size], 4);
    for (name, address) in symbols {
        out.add_symbol(Symbol {
            name: name.as_bytes().to_vec(),
            value: *address,
            size: 0,
            kind: SymbolKind::Text,
            scope: SymbolScope::Compilation,
            weak: false,
            section: SymbolSection::Section(text),
            flags: SymbolFlags::None,
        });
    }
    let data = out.section_id(StandardSection::Data);
    out.append_section_data(data, &[0; 16], 8);
    out.add_symbol(Symbol {
        name: b"table".to_vec(),
        value: 0,
        size: 16,
        kind: SymbolKind::Data,
        scope: SymbolScope::Linkage,
        weak: false,
        section: SymbolSection::Section(data),
        flags: SymbolFlags::None,
    });
    out.write().unwrap()
}

/// The names of `table`'s flags, each as its names joined.
fn named(table: &FlagTable) -> Vec<String> {
    (table.of_flag.iter())
        .map(|names| {
            (names.iter())
                .map(|at| table.names[*at as usize].as_str())
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect()
}

#[test]
fn the_runtime_s_files_read_whole_or_not_at_all() {
    let mut pcs = Vec::new();
    for (pc, bits) in [(0x1000_u64, 1_u64), (0x1010, 0)] {
        pcs.extend(pc.to_le_bytes());
        pcs.extend(bits.to_le_bytes());
    }
    assert_eq!(read_pcs(&pcs).unwrap(), vec![(0x1000, 1), (0x1010, 0)]);
    assert!(read_pcs(&pcs[..20]).is_err());
    assert_eq!(read_pcs(&[]).unwrap(), Vec::new());
    let set: Vec<u8> = [3_u32, 70_000]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    assert_eq!(read_set(&set).unwrap(), vec![3, 70_000]);
    assert!(read_set(&set[..7]).is_err());
}

#[rstest]
#[case::global("_RNvCs1_4core1f", "_RNvCs1_4core1f")]
#[case::local("_RNvCs1_4core1f in core-#.o", "_RNvCs1_4core1f")]
#[case::foreign("memcpy", "memcpy")]
fn a_name_is_bare_of_its_object(#[case] name: &str, #[case] expected: &str) {
    assert_eq!(bare(name), expected);
}

#[rstest]
fn each_flag_is_named_by_the_symbol_that_holds_its_block(
    #[values(BinaryFormat::MachO, BinaryFormat::Elf)] format: BinaryFormat,
) {
    // `a` at 0 (two blocks), `b` and its alias `b2` at 0x20, `c` at 0x40
    // without flags (prebuilt code), `d` at 0x60.
    let file = binary(
        format,
        0x80,
        &[
            ("a", 0),
            ("b", 0x20),
            ("b2", 0x20),
            ("c", 0x40),
            ("d", 0x60),
        ],
    );
    let pcs = [
        (0, 1),
        (0x08, 0),
        (0x20, 1),
        (0x2c, 0),
        (0x60, 1),
        (0x7c, 0),
    ];
    let table = table(&file, &pcs).unwrap();
    assert_eq!(table.names, vec!["a", "b", "b2", "d"]);
    assert_eq!(named(&table), vec!["a", "a", "b+b2", "b+b2", "d", "d"]);
    let atoms = |set: &[u32]| -> Vec<&str> {
        (table.atoms(set).unwrap().into_iter())
            .map(|at| table.names[at as usize].as_str())
            .collect()
    };
    assert_eq!(atoms(&[1, 5]), vec!["a", "d"]);
    assert_eq!(atoms(&[3]), vec!["b", "b2"]);
    assert_eq!(atoms(&[]), Vec::<&str>::new());
    assert!(table.atoms(&[6]).is_err());
}

#[rstest]
#[case::entry_inside_a_symbol(&[(0x10, 0), (0x24, 1)], "lies inside a symbol")]
#[case::before_every_symbol(&[(0x04, 0)], "before every symbol")]
fn a_table_that_is_not_the_binary_s_is_refused(#[case] pcs: &[(u64, u64)], #[case] message: &str) {
    let file = binary(BinaryFormat::Elf, 0x40, &[("a", 0x08), ("b", 0x20)]);
    let error = table(&file, pcs).unwrap_err();
    assert!(error.message.contains(message), "{}", error.message);
}

/// An atom of `class` named `names`, of digest `digest`, pointing at
/// `refs`.
fn atom(names: &[&str], class: Class, digest: u128, refs: &[u32]) -> Atom {
    Atom {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        class,
        digest: Hex128(digest),
        refs: refs.to_vec(),
    }
}

/// A flag build of `atoms`, its other parts alike in every test.
fn build(atoms: Vec<Atom>) -> Compiled {
    Compiled {
        schema: CompiledSchema::V1,
        source: Source {
            commit: "c0".to_owned(),
            changes: None,
        },
        toolchain: "rustc 1.92.0".to_owned(),
        recipe: Hex128(7),
        link: vec!["-arch".to_owned(), "arm64".to_owned()],
        unreadable: Vec::new(),
        binary: None,
        atoms,
    }
}

/// The flag table of a build whose flagged code is `names`, one flag each.
fn flagged(names: &[&str]) -> FlagTable {
    let mut names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    names.sort_unstable();
    FlagTable {
        of_flag: (0..names.len() as u32).map(|at| vec![at]).collect(),
        names,
    }
}

/// The base of the reach tests: `main` calls `draw` (flagged) and `memcpy`
/// (no flags), `draw` reads the static `LUT` and a literal, a vtable points
/// at `paint` (flagged, a local copy), and `setup` (flagged) builds the
/// trait object from the vtable.
fn base() -> Vec<Atom> {
    vec![
        atom(&["main"], Class::Code, 1, &[1, 2]),            // 0
        atom(&["draw"], Class::Code, 2, &[3, 4]),            // 1
        atom(&["memcpy"], Class::Code, 3, &[]),              // 2
        atom(&["LUT"], Class::Data, 4, &[]),                 // 3
        atom(&[], Class::Data, 5, &[]),                      // 4: a literal
        atom(&["vtable"], Class::Data, 6, &[6]),             // 5
        atom(&["paint in engine-#.o"], Class::Code, 7, &[]), // 6
        atom(&["setup"], Class::Code, 8, &[5]),              // 7
    ]
}

/// The flag table's names the change from `base()` to `candidate` reaches.
fn reached(candidate: Vec<Atom>) -> (Vec<String>, Vec<String>) {
    let flags = flagged(&["draw", "main", "paint", "setup"]);
    let entries = vec!["main".to_owned()];
    let (difference, reach) = super::reach(&build(base()), &build(candidate), &flags, &entries);
    assert_eq!(difference.causes, Vec::<String>::new());
    let names = (reach.functions.iter())
        .map(|at| flags.names[*at as usize].clone())
        .collect();
    (names, reach.roots)
}

#[test]
fn a_change_reaches_the_flagged_code_it_is_or_that_points_at_it() {
    let with = |at: usize, digest: u128| {
        let mut atoms = base();
        atoms[at].digest = Hex128(digest);
        atoms
    };
    // Flagged code that changed: itself.
    assert_eq!(reached(with(1, 20)), (vec!["draw".to_owned()], vec![]));
    // A local copy is named by its key without its object.
    assert_eq!(reached(with(6, 70)), (vec!["paint".to_owned()], vec![]));
    // A static: the flagged code that reads it.
    assert_eq!(reached(with(3, 40)), (vec!["draw".to_owned()], vec![]));
    // A vtable: the code that makes the trait object, not the methods.
    assert_eq!(reached(with(5, 60)), (vec!["setup".to_owned()], vec![]));
    // Code without flags: the flagged code that calls it.
    assert_eq!(reached(with(2, 30)), (vec!["main".to_owned()], vec![]));
    // Nothing changed: nothing reached.
    assert_eq!(reached(base()), (vec![], vec![]));
}

#[test]
fn code_without_flags_that_only_the_entry_reaches_redraws_every_frame() {
    let flags = flagged(&["draw"]);
    let mut candidate = base();
    candidate[2].digest = Hex128(30);
    let entries = vec!["main".to_owned()];
    let (_, reach) = super::reach(&build(base()), &build(candidate), &flags, &entries);
    assert_eq!(reach.roots, vec!["main".to_owned()]);
}

#[test]
fn another_recipe_redraws_every_frame() {
    let flags = flagged(&["draw"]);
    let mut candidate = build(base());
    candidate.recipe = Hex128(8);
    let (difference, _) = super::reach(&build(base()), &candidate, &flags, &[]);
    assert_eq!(
        difference.causes,
        vec!["the trees were compiled by other recipes".to_owned()]
    );
}
