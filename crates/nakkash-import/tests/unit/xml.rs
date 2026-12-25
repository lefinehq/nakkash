//! Unit tests for `src/xml.rs`: what the parser refuses, and how a file is
//! told by its root element.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

#[test]
fn reaches_into_a_tree_by_name() {
    let document = parse("<a><b><c> one </c><c/></b><b>two</b></a>").expect("XML");
    let root = document.root_element();
    assert_eq!(root.all("b").count(), 2);
    let inner = root.child("b").expect("a b");
    assert_eq!(inner.text_of("c"), Some("one"));
    assert_eq!(root.down(&["b", "c"]).and_then(|c| c.text()), Some(" one "));
    assert_eq!(root.down(&["b", "d"]), None);
    assert_eq!(root.text_of("none"), None);
}

#[test]
fn a_document_type_is_refused_so_no_entity_expands() {
    let bomb = "<!DOCTYPE a [<!ENTITY x \"ha\"><!ENTITY y \"&x;&x;\">]><a>&y;</a>";
    let error = parse(bomb).expect_err("a document type");
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(
        error.expected.as_deref(),
        Some("well-formed XML without a document type that declares anything")
    );
}

#[rstest]
#[case::bare("<!DOCTYPE a><a/>", true)]
#[case::after_a_prologue("<?xml version=\"1.0\"?>\n<!-- > -->\n<!DOCTYPE a>\n<a/>", true)]
#[case::naming_a_file("<!DOCTYPE a SYSTEM \"a[1]>.dtd\"><a/>", true)]
#[case::declaring_after_a_name("<!DOCTYPE a SYSTEM \"x>\" [<!ENTITY y \"z\">]><a>&y;</a>", false)]
#[case::reading_a_file("<!DOCTYPE a [<!ENTITY y SYSTEM \"/etc/hosts\">]><a>&y;</a>", false)]
#[case::using_what_none_declares("<!DOCTYPE a><a>&y;</a>", false)]
fn a_document_type_may_only_name_itself(#[case] file: &str, #[case] reads: bool) {
    assert_eq!(parse(file).is_ok(), reads);
    assert!(
        starts(file.as_bytes(), "a"),
        "it is told by its root all the same"
    );
}

#[test]
fn elements_nested_past_any_use_are_an_error_or_a_tree() {
    let deep = format!("{}{}", "<a>".repeat(200_000), "</a>".repeat(200_000));
    // Either is fine; the stack must hold.
    let _ = parse(&deep).map(|document| document.descendants().count());
}

#[test]
fn text_that_is_not_utf_8_says_where() {
    let error = text(b"<a>\xFF</a>").expect_err("no UTF-8");
    assert_eq!(
        error.message,
        "the file's XML is not UTF-8 text from byte 3"
    );
}

#[rstest]
#[case::bare("<Root>", true)]
#[case::with_an_attribute("<Root a=\"1\">", true)]
#[case::empty("<Root/>", true)]
#[case::after_a_prologue(
    "\u{FEFF}<?xml version=\"1.0\"?>\n<!-- saved by hand -->\n<Root>",
    true
)]
#[case::after_a_document_type("<!DOCTYPE Root>\n<!-- of its kind --><Root>", true)]
#[case::a_document_type_alone("<!DOCTYPE Root>", false)]
#[case::a_longer_name("<Rooted>", false)]
#[case::cut_short("<Roo", false)]
#[case::another("{}", false)]
#[case::inside_a_comment("<!-- <Root> -->", false)]
fn a_file_is_told_by_its_root(#[case] head: &str, #[case] ours: bool) {
    assert_eq!(starts(head.as_bytes(), "Root"), ours);
}

#[rstest]
#[case::escaped("file:///shoot/a%20b%C3%A9.mov", "/shoot/a bé.mov")]
#[case::on_a_machine("file://localhost/shoot/a.mov", "/shoot/a.mov")]
#[case::without_slashes("file:/a.mov", "/a.mov")]
#[case::beside_the_project("./media/a%20b.mov", "./media/a%20b.mov")]
#[case::an_escape_cut_short("file:///100%", "/100%")]
#[case::no_escape("file:///50%zz", "/50%zz")]
fn a_file_is_where_its_address_says(#[case] address: &str, #[case] stored: &str) {
    assert_eq!(path(address), stored);
}
