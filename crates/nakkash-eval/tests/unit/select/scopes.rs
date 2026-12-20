//! Unit tests for `src/select/scopes.rs`: a changed import's module
//! reaches its children, the modules that glob-import it (by `crate`,
//! `self`, `super` or a bare path) and the imports that pass on what it
//! binds, and no other module.

use std::collections::BTreeSet;

use rstest::rstest;

use super::*;
use crate::source::items::index;
use crate::source::tests::{library, tree};

/// The modules of the library `lib` (one file) that a changed import in
/// `seed`, binding `imports`, reaches, as `a::b` paths (the root as `""`).
fn reached(name: &str, lib: &str, seed: &[&str], imports: &[&str]) -> Vec<String> {
    let root = tree(name, &[("src/lib.rs", lib)]);
    let index = index(&root, &[library()]).unwrap();
    let krate = library().krate;
    let seeds = BTreeSet::from([ModuleScope {
        krate: krate.clone(),
        module: seed.iter().map(|s| (*s).to_owned()).collect(),
    }]);
    let imports = imports.iter().map(|name| Ident::new(*name)).collect();
    (close(&seeds, &imports, &index).into_iter())
        .map(|scope| scope.module.join("::"))
        .collect()
}

#[rstest]
#[case::alone("pub mod a { use std::fmt; }\npub mod b {}\n", &[], &["a"])]
#[case::by_crate("pub mod a { use std::fmt; }\npub mod b { use crate::a::*; }\n", &[], &["a", "b"])]
#[case::by_super("pub mod a { use std::fmt; pub mod c { use super::*; } }\npub mod b {}\n", &[], &["a", "a::c"])]
#[case::by_self("use self::a::*;\npub mod a { use std::fmt; }\n", &[], &["", "a"])]
#[case::by_bare_path("use a::*;\npub mod a { use std::fmt; }\npub mod b { use a::x; }\n", &[], &["", "a"])]
#[case::through_globs("pub mod a { use std::fmt; }\npub mod b { pub use crate::a::*; }\npub mod c { use crate::b::*; }\n", &[], &["a", "b", "c"])]
#[case::re_export("pub mod a { pub use crate::two::Ext as Mixer; }\npub mod b { use crate::a::Mixer; }\npub mod c { use crate::a::Other; }\n", &["Ext", "Mixer"], &["a", "b"])]
fn a_changed_import_reaches_its_module_and_its_importers(
    #[case] lib: &str,
    #[case] imports: &[&str],
    #[case] expected: &[&str],
) {
    let name = format!("scopes-{}", lib.len());
    assert_eq!(reached(&name, lib, &["a"], imports), expected);
}

#[test]
fn a_module_in_scope_holds_its_children() {
    let scope = BTreeSet::from([ModuleScope {
        krate: "fx".to_owned(),
        module: vec!["a".to_owned()],
    }]);
    let module = |path: &[&str]| path.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(contains(&scope, "fx", &module(&["a"])));
    assert!(contains(&scope, "fx", &module(&["a", "b"])));
    assert!(!contains(&scope, "fx", &module(&["b"])));
    assert!(!contains(&scope, "fx", &module(&[])));
    assert!(!contains(&scope, "gx", &module(&["a"])));
}
