//! Unit tests for `src/compiled/recipe.rs`: the recipe's command line, a
//! target folder readied for one tree at a time, and the link's own
//! temporary list of symbols left out.

use pretty_assertions::assert_eq;

use super::*;
use crate::support::scratch;

#[test]
fn the_command_line_is_the_recipe_s() {
    let table = Table::compiled().unwrap();
    let argv: Vec<String> = cargo_args(&table, Path::new("/t/link.txt"), 6)
        .into_iter()
        .map(|arg| arg.into_string().unwrap())
        .collect();
    let head = [
        "rustc",
        "--locked",
        "--profile",
        "release",
        "-p",
        "nakkash-cli",
        "--bin",
        "nakkash",
        "-j",
        "6",
    ];
    assert_eq!(argv[..head.len()], head);
    // Every setting, then the binary's own flags after `--`, the link line
    // printed last.
    for setting in &table.recipe.config {
        let at = argv.iter().position(|arg| arg == setting).unwrap();
        assert_eq!(argv[at - 1], "--config");
    }
    let split = argv.iter().position(|arg| arg == "--").unwrap();
    assert_eq!(
        argv[split + 1..split + 1 + table.recipe.rustc.len()],
        table.recipe.rustc[..]
    );
    assert_eq!(argv.last().unwrap(), "--print=link-args=/t/link.txt");
}

#[test]
fn a_target_folder_holds_one_tree_s_build_at_a_time() {
    let target = scratch("compiled-recipe-ready").join("target");
    // Absent: made and stamped.
    ready(&target, "tree a\n").unwrap();
    assert_eq!(fs::read_to_string(target.join(STAMP)).unwrap(), "tree a\n");
    fs::write(target.join("built"), "x").unwrap();
    // The same tree: kept as it is.
    ready(&target, "tree a\n").unwrap();
    assert!(target.join("built").exists());
    // Another tree: removed and made again.
    ready(&target, "tree b\n").unwrap();
    assert!(!target.join("built").exists());
    assert_eq!(fs::read_to_string(target.join(STAMP)).unwrap(), "tree b\n");
    // A folder holding something else is never removed.
    let other = scratch("compiled-recipe-other");
    fs::write(other.join("mine"), "x").unwrap();
    let error = ready(&other, "tree a\n").unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert!(other.join("mine").exists());
    // An empty one is taken.
    let empty = scratch("compiled-recipe-empty");
    ready(&empty, "tree a\n").unwrap();
    assert!(empty.join(STAMP).exists());
}

#[test]
fn only_the_link_s_own_list_of_symbols_is_temporary() {
    let temp = std::env::temp_dir();
    assert!(temporary(&temp.join("rustcAbC123").join("symbols.o")));
    assert!(!temporary(&temp.join("rustcAbC123").join("other.o")));
    assert!(!temporary(Path::new("/target/release/deps/symbols.o")));
}
