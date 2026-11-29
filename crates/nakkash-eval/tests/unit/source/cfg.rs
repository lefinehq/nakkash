//! Unit tests for `src/source/cfg.rs`: a predicate is known on a listed
//! platform only through the options its processor and system fix, in
//! three values, and every predicate reads without a panic.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// `text`, a `cfg` predicate, read.
fn read(text: &str) -> Cfg {
    predicate(&syn::parse_str::<Meta>(text).unwrap())
}

#[rstest]
#[case::arch_holds("target_arch = \"aarch64\"", "aarch64-macos", Truth::True)]
#[case::arch_fails("target_arch = \"x86_64\"", "aarch64-macos", Truth::False)]
#[case::os("target_os = \"linux\"", "x86_64-linux", Truth::True)]
#[case::family("unix", "x86_64-linux", Truth::True)]
#[case::windows("windows", "aarch64-macos", Truth::False)]
#[case::not("not(target_os = \"macos\")", "aarch64-macos", Truth::False)]
#[case::feature("feature = \"simd\"", "aarch64-macos", Truth::Unknown)]
#[case::target_feature("target_feature = \"avx2\"", "x86_64-linux", Truth::Unknown)]
#[case::build_script("nakkash_coverage", "x86_64-linux", Truth::Unknown)]
#[case::all_false_beats_unknown(
    "all(target_arch = \"x86_64\", target_feature = \"avx2\")",
    "aarch64-macos",
    Truth::False
)]
#[case::all_unknown(
    "all(target_arch = \"x86_64\", target_feature = \"avx2\")",
    "x86_64-linux",
    Truth::Unknown
)]
#[case::any_true_beats_unknown("any(unix, feature = \"x\")", "aarch64-macos", Truth::True)]
#[case::any_unknown("any(windows, feature = \"x\")", "aarch64-macos", Truth::Unknown)]
#[case::empty_any("any()", "aarch64-macos", Truth::False)]
#[case::empty_all("all()", "aarch64-macos", Truth::True)]
#[case::unlisted_platform("unix", "riscv64-linux", Truth::Unknown)]
#[case::docs_rs("docsrs", "aarch64-macos", Truth::False)]
#[case::not_test("not(test)", "riscv64-linux", Truth::True)]
#[case::unreadable("not(a, b)", "aarch64-macos", Truth::Unknown)]
fn a_predicate_is_known_by_the_options_a_platform_fixes(
    #[case] text: &str,
    #[case] target: &str,
    #[case] truth: Truth,
) {
    assert_eq!(Known::named(target).eval(&read(text)), truth);
}

#[test]
fn every_listed_platform_says_every_exact_option() {
    for target in TARGETS {
        for (name, _) in target.holds {
            assert!(EXACT.contains(name), "{} lists {name}", target.name);
        }
    }
}

proptest! {
    #[test]
    fn a_never_panicking_predicate_reader(
        text in r#"(all|any|not)?\(?([a-z_]{1,8}( = "[a-z0-9]{0,6}")?(, )?){0,4}\)?"#
    ) {
        if let Ok(meta) = syn::parse_str::<Meta>(&text) {
            let cfg = predicate(&meta);
            for target in TARGETS {
                let _ = Known::named(target.name).eval(&cfg);
            }
        }
    }
}
