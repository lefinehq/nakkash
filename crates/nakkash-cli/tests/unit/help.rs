//! The help of `nakkash vary --axis` names the palette schemes and the
//! looks the engine has, as the engine names them.

use clap::CommandFactory;
use nakkash_engine::vary::{LOOKS, SCHEMES};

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
fn the_axis_help_names_every_look() {
    let looks = format!("`look[={}]`", LOOKS.join("|"));
    let help = axis_help();
    assert!(help.contains(&looks), "{looks} is not in: {help}");
}

#[test]
fn the_axis_help_names_every_drawn_palette_scheme() {
    // `brand` is chosen by `brand=#hex`, not by name.
    let drawn: Vec<&str> = SCHEMES.into_iter().filter(|s| *s != "brand").collect();
    let schemes = format!("`palette[={}]`", drawn.join("|"));
    let help = axis_help();
    assert!(help.contains(&schemes), "{schemes} is not in: {help}");
}
