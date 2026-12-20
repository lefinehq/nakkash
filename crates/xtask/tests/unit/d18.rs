use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

#[rstest]
#[case("as After Effects does", "after-effects")]
#[case("After Effects' Fill", "after-effects")]
#[case("docs/after-effects-guide.md", "after-effects")]
#[case("aftereffects-parser", "aftereffects")]
#[case("Adobe font", "adobe")]
#[case("Photoshop's posterize", "photoshop")]
#[case("Premiere Pro export", "premiere-pro")]
#[case("Illustrator artboard", "illustrator")]
#[case("Final Cut timeline", "final-cut")]
#[case("DaVinci Resolve grade", "davinci-resolve")]
#[case("Apple Motion template", "apple-motion")]
#[case("Trapcode plugin", "trapcode")]
#[case("Red Giant suite", "red-giant")]
#[case("Cinema 4D scene", "cinema-4d")]
#[case("Element 3D rig", "element-3d")]
#[case("the AE references", "ae-abbrev")]
#[case("AE's frame", "ae-abbrev")]
#[case("AE\u{2019}s frame", "ae-abbrev")]
fn detects_single_line_trademarks(#[case] text: &str, #[case] rule: &str) {
    let findings = check_text("docs/example.md", text);
    assert!(
        findings.iter().any(|f| f.rule == rule),
        "expected rule {rule} for {text:?}, got {findings:?}"
    );
}

#[rstest]
#[case("/// The light pixel gives a glow, After\n/// Effects' Glow mode.")]
#[case("// As m820's glitch layers, After\n// Effects moves nothing outside it.")]
#[case("# Note about After\n# Effects compatibility")]
#[case("/* After\n * Effects style */")]
fn detects_comment_wrapped_trademarks(#[case] text: &str) {
    let findings = check_text("crates/example/src/lib.rs", text);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].rule, "after-effects");
    assert_eq!(findings[0].line, 1);
}

#[test]
fn blank_line_breaks_wrapped_match() {
    let text = "/// Something after\n\n/// effects run on the layer.";
    assert_eq!(check_text("crates/example/src/lib.rs", text), vec![]);
}

#[test]
fn checks_repository_path_names() {
    let bad = check_path("docs/design/decisions/D999-foo-after-effects.md");
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].line, 0);
    assert_eq!(bad[0].rule, "after-effects");

    assert_eq!(
        check_path("docs/design/decisions/D124-a-stroke-may-taper-and-wave-along-its-length.md"),
        vec![]
    );
}

#[rstest]
#[case(
    "crates/nakkash-raster/src/projected.rs",
    "fn after_effects(x: i32) {}"
)]
#[case(
    "docs/design/aep-evidence.md",
    "radial_blur_keeps_the_layer_edges_as_after_effects"
)]
#[case(
    "crates/nakkash-format/src/item.rs",
    "/// after effects and transform, laid below"
)]
#[case("crates/nakkash-query/tests/unit/check.rs", r#"{"text":"Final cut."}"#)]
#[case(
    "crates/nakkash-import/tests/fixtures/NOTICE.md",
    "boltframe/aftereffects-aep-parser"
)]
#[case(
    "docs/research/2026-11-16-prior-art.md",
    "`aftereffects-aep-parser` (boltframe)"
)]
#[case(
    "crates/nakkash-fonts/src/sources.json",
    r#""github": "adobe-fonts/source-sans-pro""#
)]
#[case(
    "crates/nakkash-fonts/src/sources.json",
    r#""github": "adobe-fonts/source-serif-pro""#
)]
#[case("crates/example/src/lib.rs", "let ae = 1; // aerodynamic")]
#[case("crates/example/src/lib.rs", "let match_name = \"ADBE Fill\";")]
#[case("crates/example/src/lib.rs", "let byte = 0xAE;")]
#[case("docs/example.md", "Visit https://example.com/home/docs for details.")]
fn allows_false_positives_and_scoped_exceptions(#[case] path: &str, #[case] text: &str) {
    assert_eq!(check_text(path, text), vec![]);
}

#[test]
fn font_coordinate_allowlist_is_scoped_to_sources_json() {
    let text = r#""github": "adobe-fonts/source-sans-pro""#;
    assert_eq!(
        check_text("crates/nakkash-fonts/src/sources.json", text),
        vec![]
    );
    let other = check_text("docs/example.md", text);
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].rule, "adobe");
}

#[rstest]
#[case("path = \"/Users/dev/project\"")]
#[case("path = \"/home/dev/project\"")]
#[case(r#"path = "C:\Users\dev\project""#)]
#[case("path = \"c:/users/dev/project\"")]
#[case("tmp = \"/var/folders/ab/cd/T/out\"")]
fn detects_home_and_temp_paths(#[case] line: &str) {
    let findings = check_text("docs/example.md", line);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].rule, "home-path");
    assert_eq!(findings[0].line, 1);
}

#[test]
fn home_path_allowlist_is_scoped_by_file_and_prefix() {
    let file = "crates/nakkash-engine/tests/unit/footage.rs";
    assert_eq!(
        check_text(file, r#"let p = "/Users/author/Project/a.png";"#),
        vec![]
    );
    assert_eq!(
        check_text(
            "docs/example.md",
            r#"let p = "/Users/author/Project/a.png";"#
        )
        .len(),
        1
    );
    assert_eq!(
        check_text(file, r#"let p = "/Users/realdev/Project/a.png";"#).len(),
        1
    );
}

#[test]
fn skip_table_excludes_vendor_and_lockfiles() {
    assert!(is_skipped("vendor/vello_cpu/src/lib.rs"));
    assert!(is_skipped("Cargo.lock"));
    assert!(is_skipped("docs/pnpm-lock.yaml"));
    assert!(is_skipped("crates/xtask/src/d18.rs"));
    assert!(!is_skipped("crates/nakkash-format/src/item.rs"));
}

#[test]
fn formats_path_and_line_findings() {
    let path_f = Finding {
        path: "docs/bad.md".to_owned(),
        line: 0,
        rule: "adobe",
        snippet: "docs/bad.md".to_owned(),
    };
    assert_eq!(format_finding(&path_f), "docs/bad.md: [adobe] docs/bad.md");

    let line_f = Finding {
        path: "docs/bad.md".to_owned(),
        line: 12,
        rule: "home-path",
        snippet: "/Users/dev".to_owned(),
    };
    assert_eq!(
        format_finding(&line_f),
        "docs/bad.md:12: [home-path] /Users/dev"
    );
}
