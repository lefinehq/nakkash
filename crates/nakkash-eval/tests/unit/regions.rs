//! Unit tests for `src/regions.rs`: items of the fixture tree
//! `tests/fixtures/confine/`, made a clean git checkout, resolve to their
//! whole lines without doc comments; every item a region cannot be is
//! refused, and each refusal's text is pinned once.

use std::fs;
use std::path::{Path, PathBuf};

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::source::tests::library;
use crate::support::{git, scratch};

/// The fixture tree.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/confine")
}

/// Copies the folder `from` into `to`.
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &target),
            false => {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
}

/// The fixture tree as a clean git checkout for `name`.
pub(crate) fn base(name: &str) -> PathBuf {
    base_of(&fixture(), name)
}

/// The fixture tree at `from` as a clean git checkout for `name`.
pub(crate) fn base_of(from: &Path, name: &str) -> PathBuf {
    let root = scratch(name);
    copy(from, &root);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "base"]);
    root
}

/// A region of the crate `fx`.
pub(crate) fn region(id: &str, module: &[&str], impl_of: Option<&str>, name: &str) -> RegionSpec {
    RegionSpec {
        id: id.to_owned(),
        krate: "fx".to_owned(),
        module: module.iter().map(|m| (*m).to_owned()).collect(),
        impl_of: impl_of.map(str::to_owned),
        name: name.to_owned(),
    }
}

/// The region `box_pass`, the fixture's block.
pub(crate) fn box_pass() -> RegionSpec {
    region("box_pass", &["blur"], None, "box_pass")
}

/// The regions `specs` names in the tree at `root`.
pub(crate) fn found(root: &Path, specs: Vec<RegionSpec>) -> Result<Regions> {
    let tree = clean(root)?;
    find(
        &tree,
        &[library()],
        &Spec { region: specs },
        &Table::compiled().unwrap(),
    )
}

/// The lines `lines` of the fixture's file `file`, their line feeds
/// included.
fn lines_of_fixture(file: &str, lines: [u32; 2]) -> String {
    let text = fs::read_to_string(fixture().join(file)).unwrap();
    (text.split_inclusive('\n'))
        .skip(lines[0] as usize - 1)
        .take((lines[1] - lines[0] + 1) as usize)
        .collect()
}

#[test]
fn a_fn_resolves_to_its_lines_without_doc_comments() {
    let root = base("regions-fn");
    let regions = found(&root, vec![box_pass()]).unwrap();
    let commit = git(&root, &["rev-parse", "HEAD"]);
    assert_eq!(regions.tree.commit, commit);
    let [one] = regions.regions.as_slice() else {
        panic!("{regions:?}")
    };
    assert_eq!(one.file.as_str(), "src/blur.rs");
    assert_eq!(one.lines, [17, 25]);
    assert_eq!(one.kind, RegionKind::Fn);
    let text = lines_of_fixture("src/blur.rs", one.lines);
    assert!(text.starts_with("#[inline]\npub fn box_pass("), "{text}");
    assert!(text.ends_with("    }\n}\n"), "{text}");
    assert_eq!(one.hash, hash(text.as_bytes()));
}

#[test]
fn an_impl_method_resolves_by_self_type() {
    let root = base("regions-impl");
    let regions = found(
        &root,
        vec![region("spread", &["twin"], Some("Spread"), "spread")],
    )
    .unwrap();
    let one = &regions.regions[0];
    let text = lines_of_fixture("src/twin.rs", one.lines);
    assert_eq!(
        text,
        "    pub fn spread(&self, x: u32) -> u32 {\n        x * self.0\n    }\n"
    );
}

#[test]
fn a_const_resolves_to_its_line() {
    let root = base("regions-const");
    let regions = found(&root, vec![region("scale", &[], None, "SCALE")]).unwrap();
    assert_eq!(regions.regions[0].lines, [8, 8]);
    assert_eq!(regions.regions[0].kind, RegionKind::Const);
}

#[rstest]
#[case::missing(region("gone", &["blur"], None, "gone"))]
#[case::repeated(region("get", &["twin"], Some("Pair"), "get"))]
#[case::test_module(region("reference", &["tests"], None, "reference"))]
fn a_missing_or_repeated_item_is_refused(#[case] spec: RegionSpec) {
    let root = base(&format!("regions-missing-{}", spec.id));
    let error = found(&root, vec![spec]).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
    assert!(error.message.contains("names"), "{error}");
}

#[test]
fn an_unsafe_item_is_refused() {
    let root = base("regions-unsafe");
    let error = found(&root, vec![region("raw", &[], None, "raw")]).unwrap_err();
    assert!(error.message.contains("`unsafe`"), "{error}");
    assert_eq!(error.path_text().as_deref(), Some("src/lib.rs:23"));
}

#[test]
fn two_regions_in_one_file_are_refused() {
    let root = base("regions-two");
    let specs = vec![box_pass(), region("before", &["blur"], None, "before")];
    let error = found(&root, specs).unwrap_err();
    assert!(error.message.contains("in one file"), "{error}");
}

#[test]
fn a_dirty_base_tree_is_refused() {
    let root = base("regions-dirty");
    fs::write(root.join("notes.txt"), "untracked").unwrap();
    let error = found(&root, vec![box_pass()]).unwrap_err();
    assert!(error.message.contains("has changes"), "{error}");
}

#[rstest]
#[case::cfg(region("linux_only", &[], None, "linux_only"))]
#[case::macro_rules(region("twice", &[], None, "twice"))]
#[case::const_fn(region("tripled", &[], None, "tripled"))]
#[case::shared_line(region("shared", &["twin"], None, "shared"))]
#[case::nested_item(region("nesting", &["twin"], None, "nesting"))]
#[case::struct_(region("blur", &["blur"], None, "Blur"))]
fn an_item_a_region_cannot_be_is_refused(#[case] spec: RegionSpec) {
    let root = base(&format!("regions-cannot-{}", spec.id));
    let error = found(&root, vec![spec]).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid, "{error}");
}

#[rstest]
#[case::macro_rules("macro_rules", "macro_rules! twice", "macro_rules! vec", false)]
#[case::use_from_elsewhere("use_elsewhere", "mod twin;\n", "mod twin;\nuse other::vec;\n", false)]
#[case::use_renamed(
    "use_renamed",
    "mod twin;\n",
    "mod twin;\nuse other::make as matches;\n",
    false
)]
#[case::use_from_alloc(
    "use_alloc",
    "mod twin;\n",
    "mod twin;\nuse alloc::vec;\nuse std::{assert, vec::Vec};\n",
    true
)]
fn a_tree_that_binds_an_allowed_macro_name_is_refused(
    #[case] name: &str,
    #[case] from: &str,
    #[case] to: &str,
    #[case] standard: bool,
) {
    let root = base(&format!("regions-shadow-{name}"));
    let lib = root.join("src/lib.rs");
    let text = fs::read_to_string(&lib).unwrap();
    fs::write(&lib, text.replacen(from, to, 1)).unwrap();
    git(&root, &["commit", "-q", "-am", "shadow"]);
    match (found(&root, vec![box_pass()]), standard) {
        (Ok(_), true) => {}
        (Err(error), false) => assert!(
            error.message.contains("binds the name of a macro"),
            "{error}"
        ),
        (other, _) => panic!("{other:?}"),
    }
}

/// A spec file for `name` holding `text`.
fn spec_file(name: &str, text: &str) -> PathBuf {
    let path = scratch(name).join("spec.toml");
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_spec_reads_as_the_item_matchers() {
    let path = spec_file(
        "regions-spec",
        "[[region]]\nid = \"spread\"\ncrate = \"fx\"\nmodule = [\"twin\"]\nimpl = \"Spread\"\nname = \"spread\"\n",
    );
    let spec = read_spec(&path).unwrap();
    assert_eq!(
        spec.region,
        vec![region("spread", &["twin"], Some("Spread"), "spread")]
    );
}

/// Each text a region or a spec is refused with, pinned once.
#[test]
fn regions_error_messages() {
    let root = base("regions-messages");
    let specs = [
        vec![region("gone", &["blur"], None, "gone")],
        vec![region("get", &["twin"], Some("Pair"), "get")],
        vec![region("reference", &["tests"], None, "reference")],
        vec![region("raw", &[], None, "raw")],
        vec![box_pass(), region("before", &["blur"], None, "before")],
        vec![region("linux_only", &[], None, "linux_only")],
        vec![region("twice", &[], None, "twice")],
        vec![region("tripled", &[], None, "tripled")],
        vec![region("shared", &["twin"], None, "shared")],
        vec![region("nesting", &["twin"], None, "nesting")],
        vec![region("blur", &["blur"], None, "Blur")],
    ];
    let mut lines: Vec<String> = (specs.into_iter())
        .map(|specs| found(&root, specs).unwrap_err().to_string())
        .collect();
    let spec_texts = [
        "[[region]]\nid = \"a\"\ncrate = \"fx\"\nmodule = []\nname = \"a\"\ntrait = \"T\"\n",
        "region = []\n",
        "[[region]]\nid = \"a\"\ncrate = \"fx\"\nmodule = []\nname = \"a\"\n\n[[region]]\nid = \"a\"\ncrate = \"fx\"\nmodule = []\nname = \"b\"\n",
    ];
    for (at, text) in spec_texts.iter().enumerate() {
        let path = spec_file(&format!("regions-spec-{at}"), text);
        let error = read_spec(&path).unwrap_err().to_string();
        lines.push(error.replace(&path.display().to_string(), "<spec>"));
    }
    fs::write(root.join("notes.txt"), "untracked").unwrap();
    let dirty = found(&root, vec![box_pass()]).unwrap_err().to_string();
    lines.push(dirty.replace(&root.display().to_string(), "<tree>"));
    let text = lines.join("\n");
    let text = (text.split(' '))
        .map(
            |word| match word.len() == 32 && word.bytes().all(|b| b.is_ascii_hexdigit()) {
                true => "<changes>",
                false => word,
            },
        )
        .collect::<Vec<_>>()
        .join(" ");
    insta::assert_snapshot!(text);
}
