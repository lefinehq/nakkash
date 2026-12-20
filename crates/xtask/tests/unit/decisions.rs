use std::collections::BTreeMap;

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

fn names() -> BTreeMap<u32, String> {
    BTreeMap::from([
        (5, "D005-json-with-short-value-strings.md".to_owned()),
        (73, "D073-the-project-is-named-nakkash.md".to_owned()),
    ])
}

#[rstest]
#[case("### D5. JSON with short value strings", Some((5, "JSON with short value strings")))]
#[case("### D141. A traced figure ", Some((141, "A traced figure")))]
#[case("### Q1. Name and packages", None)]
#[case("## D5. Not a record", None)]
#[case("### D. No number", None)]
#[case("### D5 No dot", None)]
fn heading_reads_number_and_title(#[case] line: &str, #[case] expected: Option<(u32, &str)>) {
    assert_eq!(heading(line), expected);
}

#[rstest]
#[case("3D in two steps", "3d-in-two-steps")]
#[case(
    "A repeater's copies may take turns in time",
    "a-repeater-copies-may-take-turns-in-time"
)]
#[case(
    "The site is built from the repository’s docs, and isn't copied",
    "the-site-is-built-from-the-repository-docs-and-isnt-copied"
)]
#[case("Its own's", "its-own")]
#[case("`seen-by`: a layer, (some) cameras…", "seen-by-a-layer-some-cameras")]
#[case(
    "Bugs are shrunk to minimal scenes by delta debugging and found by scenes generated",
    "bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and"
)]
fn slug_is_short_ascii_words(#[case] title: &str, #[case] expected: &str) {
    assert_eq!(slug(title), expected);
    assert!(slug(title).len() <= 60);
}

#[rstest]
#[case("D005-json.md", Some(5))]
#[case("D1000-a-b.md", Some(1000))]
#[case("D05-json.md", None)]
#[case("D005-JSON.md", None)]
#[case("D005-.md", None)]
#[case("D005-json.txt", None)]
#[case("README.md", None)]
fn file_number_needs_the_record_form(#[case] name: &str, #[case] expected: Option<u32>) {
    assert_eq!(file_number(name), expected);
    if let Some(n) = expected {
        assert_eq!(file_number(&file_name(n, "json")), Some(n));
    }
}

#[test]
fn split_moves_records_and_rebases_their_links() {
    let index = "# Decisions\n\nSee [D73](#d73-the-project).\n\n## Design decisions\n\n\
### D5. JSON\n\n- **Why:** [scope](scope.md), [plan](../plans/p.md#x), [Q1](#q1-name), \
[D73](#d73-the-project), [web](https://example.com/a.md).\n\n\
## Open questions\n\n### Q1. Name\n\nOpen.\n\n### D73. The project\n\nNamed.\n\n";
    let (kept, moved) = split(index);
    assert_eq!(
        kept,
        "# Decisions\n\nSee [D73](#d73-the-project).\n\n## Design decisions\n\n\
## Open questions\n\n### Q1. Name\n\nOpen.\n"
    );
    assert_eq!(
        moved,
        vec![
            Moved {
                number: 5,
                title: "JSON".to_owned(),
                text:
                    "### D5. JSON\n\n- **Why:** [scope](../scope.md), [plan](../../plans/p.md#x), \
[Q1](../decisions.md#q1-name), [D73](#d73-the-project), [web](https://example.com/a.md).\n"
                        .to_owned(),
            },
            Moved {
                number: 73,
                title: "The project".to_owned(),
                text: "### D73. The project\n\nNamed.\n".to_owned(),
            },
        ]
    );
}

#[test]
fn split_leaves_headings_in_code_alone() {
    let index = "## Design decisions\n\n```md\n### D9. Example\n```\n";
    let (kept, moved) = split(index);
    assert_eq!(kept, index);
    assert!(moved.is_empty());
}

#[rstest]
#[case(
    Place::Other,
    "// [D5](https://x/blob/main/docs/design/decisions.md#d5-json-with).",
    "// [D5](https://x/blob/main/docs/design/decisions/D005-json-with-short-value-strings.md)."
)]
#[case(
    Place::Markdown,
    "see [D73](../design/decisions.md#d73-the-project-is-named-nakkash), [i](decisions.md)",
    "see [D73](../design/decisions/D073-the-project-is-named-nakkash.md), [i](decisions.md)"
)]
#[case(Place::Markdown, "[a](#d5-local-heading)", "[a](#d5-local-heading)")]
#[case(
    Place::Index,
    "nakkash ([D73](#d73-the-project-is-named-nakkash)).",
    "nakkash ([D73](decisions/D073-the-project-is-named-nakkash.md))."
)]
#[case(
    Place::Record,
    "[D5](#d5-json) and [D73](../decisions.md#d73-x)",
    "[D5](D005-json-with-short-value-strings.md) and [D73](D073-the-project-is-named-nakkash.md)"
)]
#[case(
    Place::Record,
    "[D5](D005-old-name.md#why)",
    "[D5](D005-json-with-short-value-strings.md#why)"
)]
#[case(
    Place::Markdown,
    "[D5](design/decisions/D005-old.md). Next",
    "[D5](design/decisions/D005-json-with-short-value-strings.md). Next"
)]
#[case(
    Place::Markdown,
    "[D5](design/decisions/D005-json-with-short-value-strings.md)",
    "[D5](design/decisions/D005-json-with-short-value-strings.md)"
)]
#[case(
    Place::Other,
    "D13 in docs/design/decisions.md, ünï ÇÖ",
    "D13 in docs/design/decisions.md, ünï ÇÖ"
)]
fn fix_points_links_at_files(#[case] place: Place, #[case] text: &str, #[case] expected: &str) {
    let (fixed, findings) = fix(text, place, &names());
    assert_eq!(fixed, expected);
    assert_eq!(findings.is_empty(), text == expected);
    assert!(findings.iter().all(|f| f.becomes.is_some()));
    // Fixed text has nothing left to fix.
    assert_eq!(fix(&fixed, place, &names()).1, vec![]);
}

#[test]
fn fix_reports_links_to_missing_decisions_with_their_line() {
    let text = "one\n[D9](decisions.md#d9-gone) and [D8](decisions/D008-gone.md)\n";
    let (fixed, findings) = fix(text, Place::Markdown, &names());
    assert_eq!(fixed, text);
    assert_eq!(
        findings,
        vec![
            Finding {
                line: 2,
                found: "decisions.md#d9-gone".to_owned(),
                becomes: None
            },
            Finding {
                line: 2,
                found: "decisions/D008-gone.md".to_owned(),
                becomes: None
            },
        ]
    );
}

#[rstest]
#[case(Place::Index, "docs/design/decisions.md")]
#[case(Place::Record, "docs/design/decisions/D005-json.md")]
#[case(Place::Markdown, "docs/design/decisions/sub/x.md")]
#[case(Place::Markdown, "CHANGELOG.md")]
#[case(Place::Other, "crates/nakkash-hash/src/lib.rs")]
fn place_of_path(#[case] place: Place, #[case] path: &str) {
    assert_eq!(Place::of(path), place);
}

fn file(name: &str, text: &str) -> (String, String) {
    (name.to_owned(), text.to_owned())
}

#[test]
fn check_records_accepts_good_records_and_finds_the_next_number() {
    let files = [
        file("D005-json.md", "### D5. JSON\n\nWhy.\n"),
        file("D073-name.md", "### D73. Name\n"),
    ];
    let (names, problems) = check_records(&files, &format!("# Decisions\n\n{MARKER}\n"));
    assert_eq!(problems, vec![]);
    assert_eq!(names.len(), 2);
    assert_eq!(next(&names), 74);
    assert_eq!(next(&BTreeMap::new()), 1);
}

#[test]
fn check_records_finds_every_problem() {
    let files = [
        file("D005-json.md", "### D5. JSON\n"),
        file("D005-other.md", "### D5. Other\n"),
        file("D006-six.md", "### D7. Seven\n"),
        file("D008-eight.md", "Intro\n### D8. Eight\n"),
        file("D009-nine.md", "### D9. Nine\n\n### D10. Ten\n"),
        file("notes.md", "### D11. Notes\n"),
    ];
    let (names, problems) = check_records(&files, "# Decisions\n\n### D12. Stray\n");
    let messages: Vec<String> = problems
        .iter()
        .map(|p| {
            format!(
                "{}: {}",
                p.path,
                p.message.split([';', ':']).next().unwrap()
            )
        })
        .collect();
    assert_eq!(
        messages,
        vec![
            "docs/design/decisions/D005-other.md: D5 is taken by docs/design/decisions/D005-json.md too",
            "docs/design/decisions/D006-six.md: its heading is D7, its name D6",
            "docs/design/decisions/D008-eight.md: the first line must be the record's heading, `### D8. Title`",
            "docs/design/decisions/D009-nine.md: holds more than one record",
            "docs/design/decisions/notes.md: not a record's name",
            "docs/design/decisions.md: line 3",
            "docs/design/decisions.md: the line `<!-- decision records -->`, where the site lists the records, is missing",
        ]
    );
    assert_eq!(names.keys().copied().collect::<Vec<_>>(), vec![5, 6, 8, 9]);
}
