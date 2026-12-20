//! Unit tests for `src/compiled/table.rs`: the compiled table reads, its
//! section lists class what they name, and a section none names is classed
//! by its kind.

use rstest::rstest;

use super::*;
use crate::rules::{CodeKind, RepoPath};
use crate::source::Reason;

#[test]
fn the_compiled_table_reads() {
    let table = Table::compiled().unwrap();
    assert_eq!(table.recipe.bin, "nakkash");
    assert!(
        table
            .recipe
            .config
            .iter()
            .any(|c| c == "profile.release.opt-level=0")
    );
    assert!(table.entries.contains(&"_main".to_owned()));
}

#[rstest]
#[case::init("__mod_init_func", Class::Root)]
#[case::init_array(".init_array.00099", Class::Root)]
#[case::objc("__objc_classlist", Class::Root)]
#[case::compact("__compact_unwind", Class::Unwind)]
#[case::eh(".eh_frame", Class::Unwind)]
#[case::lsda(".gcc_except_table._ZN3foo", Class::Unwind)]
#[case::addrsig(".llvm_addrsig", Class::Skip)]
fn named_sections_take_their_lists_class(#[case] name: &str, #[case] class: Class) {
    let table = Table::compiled().unwrap();
    assert_eq!(table.class(name, object::SectionKind::Data), class);
}

#[rstest]
#[case::text(object::SectionKind::Text, Class::Code)]
#[case::data(object::SectionKind::Data, Class::Data)]
#[case::rodata(object::SectionKind::ReadOnlyData, Class::Data)]
#[case::cstring(object::SectionKind::ReadOnlyString, Class::Data)]
#[case::bss(object::SectionKind::UninitializedData, Class::Data)]
#[case::tls(object::SectionKind::Tls, Class::Data)]
#[case::debug(object::SectionKind::Debug, Class::Skip)]
#[case::note(object::SectionKind::Note, Class::Root)]
#[case::unknown(object::SectionKind::Unknown, Class::Root)]
fn other_sections_are_classed_by_their_kind(
    #[case] kind: object::SectionKind,
    #[case] class: Class,
) {
    let table = Table::compiled().unwrap();
    assert_eq!(table.class("__other", kind), class);
}

#[test]
fn it_sees_what_is_compiled_and_not_what_is_outside() {
    let table = Table::compiled().unwrap();
    let rule = |rule: Match| Cause::Rule {
        rule,
        at: "x".into(),
    };
    assert!(table.sees(&rule(Match::File(
        RepoPath::try_from("Cargo.lock".to_owned()).unwrap()
    ))));
    assert!(table.sees(&rule(Match::Kind(CodeKind::MacroRules))));
    assert!(table.sees(&rule(Match::Kind(CodeKind::Manifest))));
    assert!(table.sees(&Cause::Module { at: "m".into() }));
    assert!(table.sees(&Cause::GlobImport { at: "m".into() }));
    assert!(table.sees(&Cause::Unmodelled {
        reason: Reason::ForeignItems,
        at: "m".into()
    }));
    // The toolchain, what git ignores and unclassified files stay global.
    assert!(!table.sees(&rule(Match::File(
        RepoPath::try_from("rust-toolchain.toml".to_owned()).unwrap()
    ))));
    assert!(!table.sees(&rule(Match::File(
        RepoPath::try_from(".gitignore".to_owned()).unwrap()
    ))));
    let file = RepoPath::try_from("site/a.ts".to_owned()).unwrap();
    assert!(!table.sees(&Cause::Unclassified { file }));
    assert!(!table.sees(&Cause::Compiled { reason: "r".into() }));
}

#[test]
fn a_table_of_another_form_is_refused() {
    assert!(Table::read("[recipe]\n").is_err());
    let unknown = TABLE.replace("[sections]", "[sections]\nother = []");
    assert!(Table::read(&unknown).is_err());
}
