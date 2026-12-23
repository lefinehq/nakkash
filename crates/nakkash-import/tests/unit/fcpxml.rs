//! Unit tests for `src/fcpxml.rs`: whole projects written in memory, read
//! and printed, and files that are damaged or made to do harm.

use pretty_assertions::assert_eq;
use proptest::prelude::*;

use super::test_support::{File, full};
use super::*;

#[test]
fn prints_a_project_as_a_tree() {
    insta::assert_snapshot!(format!("{}{}", full().read(), full().read().report()));
}

#[test]
fn a_file_is_told_by_its_root_past_its_document_type() {
    let format = crate::format::recognise(full().xml().as_bytes()).expect("a format");
    assert_eq!(format.extension(), ".fcpxml");
}

#[test]
fn a_file_cut_short_is_an_error() {
    let xml = full().xml();
    let error = read(&xml.as_bytes()[..xml.len() / 2]).expect_err("cut short");
    assert_eq!(error.kind, Kind::Invalid);
}

#[test]
fn what_is_no_project_says_what_it_is() {
    let error = read(b"<other/>").expect_err("another root");
    assert_eq!(error.message, "the file's XML is a `other`, not a project");
    let error = read(b"<fcpxml version=\"1.13\"/>").expect_err("nothing in it");
    assert_eq!(error.kind, Kind::Missing);
}

#[test]
fn clips_connected_without_end_are_left_out_past_a_depth() {
    let deep = 5000;
    let open = "<gap lane=\"1\" offset=\"0s\" duration=\"1s\">".repeat(deep);
    let project = File::of(format!("{open}{}", "</gap>".repeat(deep))).read();
    assert_eq!(project.problems.len(), 1, "{:?}", project.problems);
    assert!(
        project.problems[0]
            .what
            .contains("connected to one another past"),
        "{:?}",
        project.problems
    );
    let _ = project.to_string();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    /// Whatever is done to a project's XML, reading and printing it end in
    /// a tree or an error.
    #[test]
    fn a_damaged_project_never_panics(
        cuts in prop::collection::vec((any::<prop::sample::Index>(), 0_usize..40, "[-0-9a-zA-Z<>/.,:;=\" ]{0,8}"), 1..5),
    ) {
        let mut xml = full().xml().into_bytes();
        for (at, length, put) in cuts {
            let at = at.index(xml.len());
            let end = (at + length).min(xml.len());
            xml.splice(at..end, put.into_bytes());
        }
        if let Ok(project) = read(&xml) {
            let _ = project.to_string();
            let _ = project.report().to_string();
            let _ = project.model().expect("JSON");
        }
    }

    /// Texts no project has, wherever a project has a value.
    #[test]
    fn wild_values_never_panic(
        at in any::<prop::sample::Index>(),
        wild in prop::sample::select(vec![
            "", "-1", "0", "0s", "1/0s", "-5s", "1e308s", "9223372036854775807/1s", "NaN", "inf", "nan nan", "1 2 3 4 5", "r9999",
        ]),
    ) {
        let xml = full().xml();
        let values: Vec<_> = xml
            .match_indices("=\"")
            .filter_map(|(i, _)| Some(i + 2..i + 2 + xml[i + 2..].find('"')?))
            .collect();
        let mut wilder = xml.clone();
        wilder.replace_range(values[at.index(values.len())].clone(), wild);
        if let Ok(project) = read(wilder.as_bytes()) {
            let _ = project.to_string();
        }
    }
}
