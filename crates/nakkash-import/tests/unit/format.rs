//! Unit tests for `src/format.rs`: which reader takes a file, and what an
//! import takes from the notes of the format it came from.

use pretty_assertions::assert_eq;

use super::*;
use crate::test_support::sample_project;

/// The extension of the format that takes `file`.
fn taken_by(file: &[u8]) -> Option<&'static str> {
    recognise(file).map(|format| format.extension())
}

#[test]
fn a_file_is_taken_by_what_it_holds() {
    assert_eq!(taken_by(b"RIFX\0\0\0\x04Egg!"), Some(".aep"));
    assert_eq!(taken_by(b"PK\x03\x04rest"), Some(".mogrt"));
    assert_eq!(taken_by(b""), None);
    assert_eq!(taken_by(b"{\"nakkash\": 1}"), None);
}

#[test]
fn an_unknown_file_names_the_formats_there_are() {
    let error = open(b"{}").expect_err("no format");
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(error.message, "the file is in no format nakkash imports");
    let expected = error.expected.expect("what it may be");
    for format in FORMATS {
        assert!(expected.contains(format.extension()), "{expected}");
    }
}

/// The sample project with `notes` from its format.
fn noted(project: &Project, notes: Vec<Note>) -> Layered<'_> {
    Layered {
        notes,
        ..Layered::of(project)
    }
}

fn note(item: Option<u32>, what: &str) -> Note {
    Note {
        item,
        at: "Somewhere".into(),
        what: what.into(),
    }
}

#[test]
fn a_report_opens_with_the_notes_of_what_the_scene_draws() {
    let project = sample_project();
    let import = noted(
        &project,
        vec![
            note(None, "the whole file"),
            note(Some(2), "the composition"),
            note(Some(99), "one the scene does not draw"),
        ],
    )
    .import(&Options::default())
    .expect("the sample imports");
    let what: Vec<&str> = import
        .mapping
        .unsupported
        .iter()
        .take(2)
        .map(|finding| finding.what.as_str())
        .collect();
    assert_eq!(what, ["the whole file", "the composition"]);
    assert!(!import.mapping.to_string().contains("does not draw"));
}

#[test]
fn a_project_without_notes_imports_as_it_does_alone() {
    let project = sample_project();
    let layered = Layered::of(&project)
        .import(&Options::default())
        .expect("the sample imports");
    let alone = crate::map::import(&project, &Options::default()).expect("the sample imports");
    assert_eq!(layered.json, alone.json);
    assert_eq!(layered.mapping, alone.mapping);
}

#[test]
fn lines_a_format_does_not_store_are_nothing_to_compare_with() {
    let project = sample_project();
    let texts = |stores_lines| {
        Layered {
            stores_lines,
            ..Layered::of(&project)
        }
        .import(&Options::default())
        .expect("the sample imports")
        .texts
        .len()
    };
    assert!(texts(true) > 0, "the sample has a text");
    assert_eq!(texts(false), 0);
}
