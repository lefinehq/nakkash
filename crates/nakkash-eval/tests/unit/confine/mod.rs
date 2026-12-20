//! Unit tests for `src/confine/mod.rs`: pairs of trees, the fixture tree
//! `tests/fixtures/confine/` as a clean checkout and a clone of it with
//! uncommitted edits, one case per check; every refusal's text pinned; and
//! no edit outside a region is ever confined.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::regions::tests::{base, box_pass, found, region};
use crate::regions::{Region, RegionSpec};
use crate::source::tests::library;
use crate::support::git;

/// One edit of a candidate tree.
#[derive(Debug, Clone)]
enum Edit {
    /// The file's first `from` replaced by `to`.
    Replace(&'static str, &'static str, String),
    /// The file written whole.
    Write(&'static str, String),
    /// The file removed.
    Remove(&'static str),
}

/// `Edit::Replace` with a borrowed text.
fn replace(path: &'static str, from: &'static str, to: &str) -> Edit {
    Edit::Replace(path, from, to.to_owned())
}

/// Applies `edits` to the tree at `root`.
fn apply(root: &Path, edits: &[Edit]) {
    for edit in edits {
        match edit {
            Edit::Replace(path, from, to) => {
                let file = root.join(path);
                let text = fs::read_to_string(&file).unwrap();
                assert!(text.contains(from), "{path} has no `{from}`");
                fs::write(&file, text.replacen(from, to, 1)).unwrap();
            }
            Edit::Write(path, text) => {
                let file = root.join(path);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, text).unwrap();
            }
            Edit::Remove(path) => fs::remove_file(root.join(path)).unwrap(),
        }
    }
}

/// A clone of the checkout `base` for `name`, at its commit.
fn clone(base: &Path, name: &str) -> PathBuf {
    let to = crate::support::scratch(name);
    fs::remove_dir(&to).unwrap();
    git(
        base.parent().unwrap(),
        &["clone", "-q", base.to_str().unwrap(), to.to_str().unwrap()],
    );
    to
}

/// The fixture's crate roots, in any tree.
fn roots(_: &Path) -> Result<Vec<CrateRoot>> {
    Ok(vec![library()])
}

/// The verdict on the trees at `base` and `candidate` for `regions`.
fn judged_trees(base: &Path, candidate: &Path, regions: &Regions) -> Confined {
    let rules = crate::change::tests::rules();
    judge(
        base,
        candidate,
        regions,
        &Table::compiled().unwrap(),
        &rules,
        &roots,
    )
    .unwrap()
}

/// The verdict on the fixture with `edits`, its regions `specs`.
fn judged_with(name: &str, specs: Vec<RegionSpec>, edits: &[Edit]) -> Confined {
    let b = base(&format!("{name}-b"));
    let regions = found(&b, specs).unwrap();
    let c = clone(&b, &format!("{name}-c"));
    apply(&c, edits);
    judged_trees(&b, &c, &regions)
}

/// The verdict on the fixture with `edits`, its region `box_pass`.
fn judged(name: &str, edits: &[Edit]) -> Confined {
    judged_with(name, vec![box_pass()], edits)
}

/// The regions a confined verdict changed; panics on a refusal.
fn changed(confined: &Confined) -> Vec<String> {
    match &confined.verdict {
        Outcome::Confined { changed } => changed.clone(),
        Outcome::Refused(refused) => panic!("refused: {refused:?}"),
    }
}

/// A refusal's text, with commits and folders made stable; panics on a
/// confined verdict.
fn refusal(confined: &Confined) -> String {
    match &confined.verdict {
        Outcome::Refused(refused) => {
            let at = match (&refused.path, refused.line) {
                (Some(path), Some(line)) => format!("{path}:{line}"),
                (Some(path), None) => path.to_string(),
                _ => "-".to_owned(),
            };
            let text = format!("{at}: {}", refused.reason);
            (text.split(' '))
                .map(|word| {
                    let hex = word.trim_end_matches([',', ':', ';']);
                    match hex.len() >= 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        true => word.replace(hex, "<hex>"),
                        false => word.to_owned(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        Outcome::Confined { changed } => panic!("confined: {changed:?}"),
    }
}

/// The fixture's region text of `box_pass`, as `blur.rs` holds it.
const REGION: &str = "#[inline]\npub fn box_pass(";

#[rstest]
#[case::body("body", vec![replace("src/blur.rs", "let mut sum = 0u32;", "let mut sum: u32 = 0;")])]
#[case::helper_fn("helper_fn", vec![replace(
    "src/blur.rs",
    REGION,
    "fn window_of(whole: usize) -> u32 {\n    whole as u32 + 1\n}\n\n#[inline]\npub fn box_pass(",
)])]
#[case::helper_const("helper_const", vec![replace(
    "src/blur.rs",
    "for p in",
    "debug_assert!(WIDE > 0);\n    for p in",
), replace("src/blur.rs", REGION, "const WIDE: u32 = 1;\n\n#[inline]\npub fn box_pass(")])]
#[case::attributes("attributes", vec![replace("src/blur.rs", "#[inline]\npub", "#[inline(always)]\n#[allow(clippy::cast_possible_truncation)]\npub")])]
#[case::lifetime("lifetime", vec![replace("src/blur.rs", "// The window's sum.", "let _: &'static str = \"\";")])]
fn an_edit_inside_the_region_is_confined(#[case] name: &str, #[case] edits: Vec<Edit>) {
    let confined = judged(&format!("confine-in-{name}"), &edits);
    assert_eq!(changed(&confined), ["box_pass"]);
}

#[test]
fn a_body_edit_inside_the_region_is_confined() {
    let confined = judged(
        "confine-body",
        &[replace(
            "src/blur.rs",
            "sum += *p;",
            "sum = sum.wrapping_add(*p);",
        )],
    );
    assert_eq!(changed(&confined), ["box_pass"]);
}

#[test]
fn a_new_helper_fn_inside_the_region_is_confined() {
    let confined = judged(
        "confine-helper",
        &[
            replace(
                "src/blur.rs",
                REGION,
                "fn divisor(whole: usize) -> u32 {\n    whole as u32 + 1\n}\n\n#[inline]\npub fn box_pass(",
            ),
            replace("src/blur.rs", "(whole as u32 + 1)", "divisor(whole)"),
        ],
    );
    assert_eq!(changed(&confined), ["box_pass"]);
}

#[test]
fn an_impl_method_region_and_its_helper_are_confined() {
    let specs = vec![region("spread", &["twin"], Some("Spread"), "spread")];
    let confined = judged_with(
        "confine-method",
        specs,
        &[replace(
            "src/twin.rs",
            "    pub fn spread(&self, x: u32) -> u32 {\n        x * self.0\n    }\n",
            "    fn scaled(&self, x: u32) -> u32 {\n        self.0 * x\n    }\n\n    pub fn spread(&self, x: u32) -> u32 {\n        self.scaled(x)\n    }\n",
        )],
    );
    assert_eq!(changed(&confined), ["spread"]);
}

#[test]
fn edits_in_two_region_files_are_confined() {
    let specs = vec![
        box_pass(),
        region("spread", &["twin"], Some("Spread"), "spread"),
    ];
    let confined = judged_with(
        "confine-two",
        specs,
        &[
            replace("src/blur.rs", "sum += *p;", "sum = sum.wrapping_add(*p);"),
            replace("src/twin.rs", "x * self.0", "self.0 * x"),
        ],
    );
    assert_eq!(changed(&confined), ["box_pass", "spread"]);
}

/// Each refused case: its name, which its text is pinned under, and its
/// edits.
#[rstest]
#[case::an_edit_one_byte_after_the_region_is_refused("after", vec![replace("src/blur.rs", "/// After the region.", "/// After the region!")])]
#[case::an_edit_one_byte_before_the_region_is_refused("before", vec![replace("src/blur.rs", "/// More words.", "/// More words!")])]
#[case::a_doc_comment_edit_outside_the_region_is_refused("doc_before", vec![replace("src/blur.rs", "/// Sums a line", "/// Sums one line")])]
#[case::an_untracked_file_is_refused("untracked", vec![Edit::Write("src/extra.rs", "fn extra() {}\n".to_owned())])]
#[case::a_cargo_lock_edit_is_refused("cargo_lock", vec![Edit::Write("Cargo.lock", "# lock 2\n".to_owned())])]
#[case::another_file_is_refused("other_file", vec![replace("src/lib.rs", "x * SCALE", "SCALE * x")])]
#[case::a_removed_region_file_is_refused("removed", vec![Edit::Remove("src/blur.rs")])]
#[case::unsafe_inside_the_region_is_refused("unsafe", vec![replace("src/blur.rs", "let mut sum = 0u32;", "let mut sum = unsafe { 0u32 };")])]
#[case::a_static_inside_the_region_is_refused("static", vec![replace("src/blur.rs", REGION, "static ZERO: u32 = 0;\n\n#[inline]\npub fn box_pass(")])]
#[case::a_static_in_the_body_is_refused("static_in_body", vec![replace("src/blur.rs", "let mut sum = 0u32;", "static ZERO: u32 = 0;\n    let mut sum = ZERO;")])]
#[case::include_str_inside_the_region_is_refused("include_str", vec![replace("src/blur.rs", "// The window's sum.", "let _ = include_str!(\"lib.rs\");")])]
#[case::a_cfg_attribute_inside_the_region_is_refused("cfg", vec![replace("src/blur.rs", "#[inline]\npub", "#[cfg(unix)]\n#[inline]\npub")])]
#[case::a_struct_inside_the_region_is_refused("struct", vec![replace("src/blur.rs", REGION, "struct Window;\n\n#[inline]\npub fn box_pass(")])]
#[case::a_region_that_does_not_lex_is_refused("does_not_lex", vec![replace("src/blur.rs", "let mut sum = 0u32;", "let mut sum = (0u32;")])]
#[case::a_region_that_opens_a_comment_is_refused("open_comment", vec![replace("src/blur.rs", "// The window's sum.", "/* The window's sum.")])]
#[case::a_region_that_runs_into_the_next_line_is_refused("into_next_line", vec![replace("src/blur.rs", "    }\n}\n\n/// After", "    }\n} //\n/// After")])]
#[case::a_renamed_region_item_is_refused("renamed", vec![replace("src/blur.rs", "pub fn box_pass(", "pub fn box_pass_fast(")])]
#[case::a_changed_signature_is_refused("signature", vec![replace("src/blur.rs", "whole: usize)", "whole: u64)")])]
#[case::a_changed_visibility_is_refused("visibility", vec![replace("src/blur.rs", "pub fn box_pass(", "pub(crate) fn box_pass(")])]
#[case::a_public_helper_is_refused("pub_helper", vec![replace("src/blur.rs", REGION, "pub fn helper() {}\n\n#[inline]\npub fn box_pass(")])]
#[case::a_helper_that_takes_a_spelled_name_is_refused("spelled_helper", vec![replace("src/blur.rs", REGION, "fn radius() -> u32 {\n    1\n}\n\n#[inline]\npub fn box_pass(")])]
#[case::a_nested_fn_is_refused("nested_fn", vec![replace("src/blur.rs", "// The window's sum.", "fn zero() -> u32 { 0 }")])]
#[case::a_nested_impl_is_refused("nested_impl", vec![replace("src/blur.rs", "// The window's sum.", "impl Clone for super::Blur { fn clone(&self) -> Self { todo() } }")])]
#[case::a_macro_from_elsewhere_is_refused("macro", vec![replace("src/blur.rs", "// The window's sum.", "println!(\"sum\");")])]
#[case::a_macro_writing_items_is_refused("macro_items", vec![replace("src/blur.rs", "// The window's sum.", "debug_assert!({ impl super::Blur {} true });")])]
#[case::an_attribute_macro_is_refused("attribute_macro", vec![replace("src/blur.rs", "#[inline]\npub", "#[fx::trace]\npub")])]
#[case::a_bidi_override_is_refused("bidi", vec![replace("src/blur.rs", "// The window's sum.", "// The window's \u{202e}sum.")])]
#[case::a_raw_identifier_of_a_refused_name_is_refused("raw_ident", vec![replace("src/blur.rs", "let mut sum = 0u32;", "let r#static = 0u32;\n    let mut sum = r#static;")])]
#[case::a_comment_only_edit_reaches_no_code("comment_only", vec![replace("src/blur.rs", "// The window's sum.", "// The sum of the window.")])]
#[case::a_whitespace_only_edit_reaches_no_code("whitespace_only", vec![replace("src/blur.rs", "let mut sum = 0u32;", "let mut sum  =  0u32;")])]
fn a_candidate_outside_its_regions_is_refused(#[case] name: &str, #[case] edits: Vec<Edit>) {
    let confined = judged(&format!("confine-out-{name}"), &edits);
    insta::assert_snapshot!(format!("refused_{name}"), refusal(&confined));
}

/// The fixture holding a copy of `nakkash-raster`'s `blur.rs`.
fn real() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/confine-real")
}

/// The base is its own candidate on the real `box_pass`: its text passes
/// every check, the unchanged tree reaches no code, and an edit of its body
/// in its own words is confined.
#[test]
fn the_base_is_its_own_candidate_on_the_real_box_pass() {
    let b = crate::regions::tests::base_of(&real(), "confine-real-b");
    let regions = found(&b, vec![box_pass()]).unwrap();
    assert_eq!(regions.regions[0].lines, [79, 144]);
    let c = clone(&b, "confine-real-c");
    let same = judged_trees(&b, &c, &regions);
    assert_eq!(refusal(&same), "-: the change reaches no code");
    apply(
        &c,
        &[replace(
            "src/blur.rs",
            "    let pad = whole + 1;\n    padded.clear();",
            "    let pad = 1 + whole;\n    padded.clear();",
        )],
    );
    let edited = judged_trees(&b, &c, &regions);
    assert_eq!(changed(&edited), ["box_pass"]);
}

/// Edits of the real `box_pass` a search would make to speed it up, each
/// on the tree as the one before left it: the running sum's loops turned
/// inside out, its window read with `chunks_exact`, the division by the
/// width hoisted into a reciprocal, and the partial pixels' weight fused
/// with `mul_add`. Every one is confined.
#[test]
fn optimisations_of_the_real_box_pass_are_confined() {
    let b = crate::regions::tests::base_of(&real(), "confine-real-opt-b");
    let regions = found(&b, vec![box_pass()]).unwrap();
    let c = clone(&b, "confine-real-opt-c");
    let edits = [
        replace(
            "src/blur.rs",
            "    for p in &padded[1..2 * whole + 2] {\n        for c in 0..4 {\n            sum[c] += f64::from(p[c]);\n        }\n    }",
            "    for c in 0..4 {\n        for p in &padded[1..2 * whole + 2] {\n            sum[c] += f64::from(p[c]);\n        }\n    }",
        ),
        replace(
            "src/blur.rs",
            "        for p in &padded[1..2 * whole + 2] {\n            sum[c] += f64::from(p[c]);\n        }",
            "        for p in padded[1..2 * whole + 2].chunks_exact(1) {\n            sum[c] += f64::from(p[0][c]);\n        }",
        ),
        replace(
            "src/blur.rs",
            "    let width = (2 * whole + 1) as f32 + 2.0 * part;\n",
            "    let width = (2 * whole + 1) as f32 + 2.0 * part;\n    let inverse = width.recip();\n",
        ),
        replace(
            "src/blur.rs",
            "            out[c] = ((sum[c] + f64::from(part) * f64::from(low[c] + high[c])) as f32) / width;",
            "            out[c] = (f64::from(part).mul_add(f64::from(low[c] + high[c]), sum[c]) as f32) * inverse;",
        ),
    ];
    for edit in edits {
        apply(&c, std::slice::from_ref(&edit));
        let edited = judged_trees(&b, &c, &regions);
        assert_eq!(changed(&edited), ["box_pass"], "{edit:?}");
    }
}

#[test]
fn a_base_tree_that_moved_is_refused() {
    let b = base("confine-moved-b");
    let regions = found(&b, vec![box_pass()]).unwrap();
    let c = clone(&b, "confine-moved-c");
    apply(&b, &[replace("src/blur.rs", "x + 2", "x + 3")]);
    git(&b, &["commit", "-q", "-am", "moved"]);
    let confined = judged_trees(&b, &c, &regions);
    insta::assert_snapshot!("refused_moved", refusal(&confined));
}

#[test]
fn a_dirty_base_tree_is_refused() {
    let b = base("confine-dirty-b");
    let regions = found(&b, vec![box_pass()]).unwrap();
    let c = clone(&b, "confine-dirty-c");
    fs::write(b.join("notes.txt"), "untracked").unwrap();
    let confined = judged_trees(&b, &c, &regions);
    let text = refusal(&confined).replace(&b.display().to_string(), "<tree>");
    insta::assert_snapshot!("refused_dirty_base", text);
}

#[test]
fn a_candidate_at_another_commit_is_refused() {
    let b = base("confine-commit-b");
    let regions = found(&b, vec![box_pass()]).unwrap();
    let c = clone(&b, "confine-commit-c");
    apply(
        &c,
        &[replace(
            "src/blur.rs",
            "sum += *p;",
            "sum = sum.wrapping_add(*p);",
        )],
    );
    git(&c, &["-c", "user.name=t", "commit", "-q", "-am", "moved"]);
    let confined = judged_trees(&b, &c, &regions);
    insta::assert_snapshot!("refused_candidate_commit", refusal(&confined));
}

#[rstest]
#[case::widened_lines("widened", |r: &mut Region| r.lines[1] += 4)]
#[case::other_hash("hash", |r: &mut Region| r.hash = nakkash_engine::record::Hex128(1))]
#[case::other_item("item", |r: &mut Region| r.item.name = Some("after".to_owned()))]
fn a_regions_file_the_base_does_not_bear_out_is_refused(
    #[case] name: &str,
    #[case] tamper: fn(&mut Region),
) {
    let b = base(&format!("confine-tamper-{name}-b"));
    let mut regions = found(&b, vec![box_pass()]).unwrap();
    tamper(&mut regions.regions[0]);
    let c = clone(&b, &format!("confine-tamper-{name}-c"));
    apply(
        &c,
        &[replace(
            "src/blur.rs",
            "/// After the region.",
            "/// After the region!",
        )],
    );
    let confined = judged_trees(&b, &c, &regions);
    insta::assert_snapshot!(format!("refused_tamper_{name}"), refusal(&confined));
}

/// A region file the rules make plain, and a region item they make
/// metric, are refused by the change model's verdict.
#[rstest]
#[case::plain("plain", "[[plain]]\nfile = \"src/blur.rs\"\n")]
#[case::global("global", "[[global]]\nfile = \"src/blur.rs\"\n")]
#[case::metric_only(
    "metric_only",
    "[[metric]]\nitem = { crate = \"fx\", module = [\"blur\"], name = \"box_pass\" }\n"
)]
fn a_verdict_other_than_code_is_refused(#[case] name: &str, #[case] rule: &str) {
    let b = base(&format!("confine-verdict-{name}-b"));
    let regions = found(&b, vec![box_pass()]).unwrap();
    let c = clone(&b, &format!("confine-verdict-{name}-c"));
    apply(
        &c,
        &[replace(
            "src/blur.rs",
            "sum += *p;",
            "sum = sum.wrapping_add(*p);",
        )],
    );
    let rules = Rules::parse(&format!("{}\n{rule}", crate::change::tests::RULES)).unwrap();
    let confined = judge(
        &b,
        &c,
        &regions,
        &Table::compiled().unwrap(),
        &rules,
        &roots,
    )
    .unwrap();
    insta::assert_snapshot!(format!("refused_verdict_{name}"), refusal(&confined));
}

#[test]
fn a_verdict_is_written_as_pinned() {
    let confined = Confined {
        schema: ConfinedSchema::V1,
        verdict: Outcome::Confined {
            changed: vec!["box_pass".to_owned()],
        },
    };
    let refused = Confined {
        schema: ConfinedSchema::V1,
        verdict: Outcome::Refused(Refused {
            reason: "the change reaches no code".to_owned(),
            path: Some(RepoPath::try_from("src/blur.rs".to_owned()).unwrap()),
            line: Some(17),
        }),
    };
    let lines = [&confined, &refused].map(|c| serde_json::to_string(c).unwrap());
    insta::assert_snapshot!(lines.join("\n"));
    for (text, verdict) in lines.iter().zip([confined, refused]) {
        assert_eq!(serde_json::from_str::<Confined>(text).unwrap(), verdict);
    }
}

/// A base, its regions and a candidate clone, made once for the property
/// below; each case rewrites the candidate's files.
fn shared() -> &'static (PathBuf, PathBuf, Regions) {
    static TREES: OnceLock<(PathBuf, PathBuf, Regions)> = OnceLock::new();
    TREES.get_or_init(|| {
        let b = base("confine-prop-b");
        let regions = found(&b, vec![box_pass()]).unwrap();
        let c = clone(&b, "confine-prop-c");
        (b, c, regions)
    })
}

/// The fixture's `blur.rs`.
fn blur() -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/confine/src/blur.rs"))
        .unwrap()
}

/// The byte range of the `box_pass` region in the fixture's `blur.rs`.
fn region_bytes() -> std::ops::Range<usize> {
    let text = String::from_utf8(blur()).unwrap();
    let start = text.find(REGION).unwrap();
    let end = start + text[start..].find("\n}\n").unwrap() + 3;
    start..end
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Whatever `around` accepts is the base's bytes before the region,
    /// the text it returns, and the base's bytes after it: no byte outside
    /// a region can differ. A byte replaced outside the region is always
    /// refused; nothing panics.
    #[test]
    fn around_accepts_only_the_base_bytes_around_the_region(
        base in proptest::collection::vec(any::<u8>(), 0..64),
        cut in (0..64usize, 0..64usize),
        candidate in proptest::collection::vec(any::<u8>(), 0..64),
        at in 0..64usize,
        byte in any::<u8>(),
    ) {
        let (low, high) = (cut.0.min(cut.1).min(base.len()), cut.0.max(cut.1).min(base.len()));
        let region = low..high;
        if let Ok(text) = around(&base, region.clone(), &candidate) {
            let rebuilt = [&base[..low], text, &base[high..]].concat();
            prop_assert_eq!(rebuilt, candidate.clone());
        }
        let mut edited = base.clone();
        if at < base.len() && !region.contains(&at) && base[at] != byte {
            edited[at] = byte;
            prop_assert!(around(&base, region, &edited).is_err());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// A byte of `blur.rs` outside the region replaced, inserted or deleted,
    /// or any byte of `lib.rs` replaced, is never confined, whatever it is.
    #[test]
    fn confine_never_accepts_an_edit_outside_a_region(
        at in 0..1000usize,
        byte in 32u8..127,
        how in 0..4u8,
    ) {
        let (b, c, regions) = shared();
        let mut text = blur();
        let region = region_bytes();
        let outside: Vec<usize> = (0..text.len()).filter(|i| !region.contains(i)).collect();
        let at = outside[at % outside.len()];
        let lib = fs::read(b.join("src/lib.rs")).unwrap();
        let mut lib_text = lib.clone();
        match how {
            0 if text[at] != byte => text[at] = byte,
            1 if at < region.start => text.insert(at, byte),
            2 => { text.remove(at); }
            _ => {
                let at = at % lib_text.len();
                lib_text[at] = if lib_text[at] == byte { b'#' ^ byte } else { byte };
            }
        }
        if text == blur() && lib_text == lib {
            return Ok(());
        }
        fs::write(c.join("src/blur.rs"), &text).unwrap();
        fs::write(c.join("src/lib.rs"), &lib_text).unwrap();
        let confined = judged_trees(b, c, regions);
        fs::write(c.join("src/blur.rs"), blur()).unwrap();
        fs::write(c.join("src/lib.rs"), &lib).unwrap();
        prop_assert!(matches!(confined.verdict, Outcome::Refused(_)), "{:?}", confined);
    }
}
