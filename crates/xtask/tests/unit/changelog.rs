use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

const LOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Added\n\n- Old add.\n\n### Fixed\n\n- Old fix.\n\n## [0.1.0] - 2026-01-01\n\n### Added\n\n- First.\n";

fn fragment(file: &str, text: &str) -> Fragment {
    parse(file, text).unwrap()
}

#[rstest]
#[case("feat-glow.added.md", "\n- A glow.\n  More.\n\n", Ok((0, "- A glow.\n  More.")))]
#[case("fix.v2.fixed.md", "- Fixed.", Ok((4, "- Fixed.")))]
#[case("feat-glow.new.md", "- A.", Err("`new` is not a kind"))]
#[case("glow.added.txt", "- A.", Err("a fragment is a `.md` file"))]
#[case("added.md", "- A.", Err("name it `<name>.<kind>.md`"))]
#[case("feat/glow.added.md", "- A.", Err("the name before the kind"))]
#[case(
    "glow.added.md",
    "A glow.",
    Err("write the entries as a Markdown list")
)]
#[case("glow.added.md", "\n\n", Err("write the entries as a Markdown list"))]
fn parse_reads_name_kind_and_entries(
    #[case] file: &str,
    #[case] text: &str,
    #[case] expected: Result<(usize, &str), &str>,
) {
    match (parse(file, text), expected) {
        (Ok(f), Ok((kind, entries))) => {
            assert_eq!((f.kind, f.text.as_str()), (kind, entries));
        }
        (Err(e), Err(part)) => assert!(e.contains(part), "{e}"),
        (got, want) => panic!("{got:?} for {want:?}"),
    }
}

#[test]
fn assemble_puts_entries_at_the_top_of_their_sections_in_order() {
    let fragments = [
        fragment("b.added.md", "- New add B."),
        fragment("a.fixed.md", "- New fix."),
        fragment("c.added.md", "- New add C.\n  Wrapped."),
        fragment("d.removed.md", "- Gone."),
        fragment("e.security.md", "- Safe."),
    ];
    let out = assemble(LOG, &fragments).unwrap();
    assert_eq!(
        out,
        "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Added\n\n- New add B.\n- New add C.\n  Wrapped.\n- Old add.\n\n\
### Removed\n\n- Gone.\n\n### Fixed\n\n- New fix.\n- Old fix.\n\n### Security\n\n- Safe.\n\n\
## [0.1.0] - 2026-01-01\n\n### Added\n\n- First.\n"
    );
    assert_eq!(assemble(LOG, &[]).unwrap(), LOG);
    assert!(assemble("# Changelog\n", &fragments).is_err());
}

#[test]
fn release_dates_unreleased_under_a_new_one() {
    let out = release(LOG, "0.2.0", "2026-12-06").unwrap();
    assert!(out.contains("## [Unreleased]\n\n## [0.2.0] - 2026-12-06\n\n### Added\n\n- Old add."));
    for (version, date, part) in [
        ("0.2", "2026-12-06", "not a version"),
        ("0.2.x", "2026-12-06", "not a version"),
        ("0.2.0", "06-12-2026", "not a date"),
        ("0.2.0", "2026-12-0x", "not a date"),
        ("0.1.0", "2026-12-06", "already has"),
    ] {
        let e = release(LOG, version, date).unwrap_err();
        assert!(e.contains(part), "{e}");
    }
}

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| (*p).to_owned()).collect()
}

#[rstest]
#[case(&["crates/a/src/lib.rs"], "feat: a", true)]
#[case(&["crates/a/src/lib.rs", "changelog.d/feat-a.added.md"], "feat: a", false)]
#[case(&["crates/a/src/lib.rs", "changelog.d/README.md"], "feat: a", true)]
#[case(&["crates/a/src/lib.rs"], "test: a\n\nchangelog: None\n", false)]
#[case(&["crates/a/src/lib.rs"], "test: a\n\nChangelog: some\n", true)]
#[case(&["docs/x.md"], "docs: x", false)]
fn lacks_entry_when_code_changes_without_a_fragment(
    #[case] changed: &[&str],
    #[case] messages: &str,
    #[case] lacks: bool,
) {
    assert_eq!(lacks_entry(&paths(changed), messages), lacks);
}
