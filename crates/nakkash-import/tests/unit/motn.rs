use nakkash_format::Kind as Failure;
use proptest::prelude::*;
use rstest::rstest;

use super::test_support::{file, full};
use super::*;
use crate::format::recognise;
use crate::map::Options;

#[test]
fn prints_a_file_as_a_tree() {
    let project = read(full().as_bytes()).expect("a project");
    insta::assert_snapshot!(format!("{project}{}", project.report()));
}

#[test]
fn a_file_is_known_by_what_it_holds() {
    let format = recognise(full().as_bytes()).expect("a format");
    assert_eq!(format.extension(), ".motn");
    assert_eq!(format.siblings(), [".moti", ".moef", ".motr"]);
    assert!(recognise(b"<ozmlish/>").is_none());
}

#[rstest]
#[case::cut_short("<ozml><scene>", Failure::Invalid)]
#[case::of_something_else("<html/>", Failure::Invalid)]
#[case::without_a_scene("<ozml/>", Failure::Missing)]
#[case::with_an_entity(
    "<!DOCTYPE ozml [<!ENTITY x \"y\">]><ozml><scene/></ozml>",
    Failure::Invalid
)]
#[case::with_another_file(
    "<!DOCTYPE ozml [<!ENTITY x SYSTEM \"file:///etc/hosts\">]><ozml><scene>&x;</scene></ozml>",
    Failure::Invalid
)]
fn a_file_that_is_no_project_says_so(#[case] xml: &str, #[case] kind: Failure) {
    let error = read(xml.as_bytes()).expect_err("an error");
    assert_eq!(error.kind, kind);
    assert!(error.expected.is_some());
}

#[test]
fn an_empty_scene_reads() {
    let project = read(file("").as_bytes()).expect("a project");
    assert_eq!(project.nodes, []);
    assert_eq!(project.size, [200, 100]);
}

/// Reads, prints, counts and imports `xml`, whatever is in it.
fn use_up(xml: &[u8]) {
    if let Ok(project) = read(xml) {
        let _ = project.to_string();
        let _ = project.report().to_string();
        let _ = project.model().expect("JSON");
        let _ = project.layered().import(&Options::default());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    /// Whatever is done to a file's XML, reading and printing it end.
    #[test]
    fn a_damaged_file_never_panics(
        cuts in prop::collection::vec((any::<prop::sample::Index>(), 0_usize..40, "[-0-9a-zA-Z<>/.,:;=\" ]{0,8}"), 1..5),
    ) {
        let mut xml = full().into_bytes();
        for (at, length, put) in cuts {
            let at = at.index(xml.len());
            let end = (at + length).min(xml.len());
            xml.splice(at..end, put.into_bytes());
        }
        use_up(&xml);
    }

    /// Values no file has, wherever a file has a number.
    #[test]
    fn wild_values_never_panic(
        at in prop::collection::vec(any::<prop::sample::Index>(), 1..6),
        put in prop::sample::select(vec!["-1", "0", "1e308", "-1e308", "nan", "inf", "18446744073709551615", "", "1e-300"]),
    ) {
        let xml = full();
        let numbers: Vec<(usize, usize)> = numbers(&xml);
        let mut chosen: Vec<(usize, usize)> = at.iter().map(|at| *at.get(&numbers)).collect();
        chosen.sort_unstable();
        chosen.dedup();
        let mut xml = xml;
        for (from, to) in chosen.into_iter().rev() {
            xml.replace_range(from..to, put);
        }
        use_up(xml.as_bytes());
    }
}

/// Where the numbers of `xml` are, past the kinds at its top.
fn numbers(xml: &str) -> Vec<(usize, usize)> {
    let scene = xml.find("<scene>").expect("a scene");
    let mut found = Vec::new();
    let mut from = None;
    for (at, c) in xml.char_indices().skip(scene) {
        let is_number = c.is_ascii_digit() || matches!(c, '.' | '-');
        match (is_number, from) {
            (true, None) => from = Some(at),
            (false, Some(start)) => {
                found.push((start, at));
                from = None;
            }
            _ => {}
        }
    }
    found
}
