//! The help of `nakkash vary --axis` is the engine's table of axes: it
//! names every scheme, pairing, size, pace and look the build has, as the
//! engine names them, and nothing else.

use clap::CommandFactory;
use nakkash_engine::vary::{Axis, LOOKS, SCHEMES};
use strum::VariantArray;

use super::Cli;

/// The help of `nakkash vary --axis`.
fn axis_help() -> String {
    let cli = Cli::command();
    let vary = cli.find_subcommand("vary").expect("a `vary` command");
    let axis = vary
        .get_arguments()
        .find(|arg| arg.get_id() == "axes")
        .expect("an `--axis` option");
    axis.get_help().expect("help on `--axis`").to_string()
}

#[test]
fn the_axis_help_is_the_engines_table() {
    assert_eq!(axis_help(), Axis::help());
}

#[test]
fn the_axis_help_lists_exactly_the_names_each_axis_takes() {
    let help = axis_help();
    for axis in Axis::VARIANTS {
        let usage = axis.usage();
        assert!(
            help.contains(&format!("`{usage}`")),
            "{usage} is not in: {help}"
        );
        // The names between `=` and the end, as the help lists them.
        let listed = usage
            .split_once('=')
            .map(|(_, forms)| forms.trim_end_matches(']'))
            .unwrap_or_default();
        let takes = axis.takes();
        let mut forms: Vec<&str> = takes.names.clone();
        forms.extend(takes.other);
        assert_eq!(listed, forms.join("|"), "{axis:?}");
    }
}

#[test]
fn the_axis_help_names_every_look_and_scheme() {
    let help = axis_help();
    let looks = format!("`look[={}]`", LOOKS.join("|"));
    assert!(help.contains(&looks), "{looks} is not in: {help}");
    let schemes = format!("`palette[={}]`", SCHEMES.join("|"));
    assert!(help.contains(&schemes), "{schemes} is not in: {help}");
}

#[test]
fn the_axis_help_names_none_of_the_old_looks() {
    let help = axis_help();
    for old in ["chrome", "acid", "amber", "paper", "duotone", "crimson"] {
        assert!(!help.contains(old), "{old} is in: {help}");
    }
}
