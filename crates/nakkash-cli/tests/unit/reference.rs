//! The command reference, as one JSON snapshot of the command tree: every
//! command, its usage, its arguments with their help, defaults and allowed
//! values, and the global options. The documentation site renders its CLI
//! reference from this snapshot, so the page is the parser's own tree and
//! cannot drift from it; a change to a command, a flag or its help shows
//! here in review.
//!
//! The learned-model commands (`nakkash ml`) are behind the `ml` feature,
//! which the workspace build leaves off (D80); the snapshot is the default
//! build's tree, and the module is left out of a build with the feature.
//!
//! Some values depend on the platform the binary is built for: `--codec`
//! takes the codecs the build has, and H.264, HEVC and ProRes come from
//! the system's encoder on macOS. So each platform has its snapshot,
//! `@linux` and `@macos`, as CI tests on both; the site merges them and
//! marks a value only one platform has. Other platforms have no snapshot,
//! so the module is left out there.
//!
//! To accept a change, run `cargo insta review` (or set `INSTA_UPDATE=always`
//! for this test) and commit the snapshot.

use clap::{Arg, ArgAction, Command, CommandFactory};
use serde_json::{Value, json};

use super::Cli;

/// The arguments clap adds to every command itself.
const BUILT_IN: [&str; 2] = ["help", "version"];

fn text(styled: Option<&clap::builder::StyledStr>) -> Option<String> {
    styled.map(ToString::to_string)
}

fn arg(command: &Command, arg: &Arg) -> Value {
    let values: Vec<String> = arg
        .get_value_names()
        .map(|names| names.iter().map(ToString::to_string).collect())
        .unwrap_or_default();
    let possible: Vec<Value> = arg
        .get_possible_values()
        .iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| {
            json!({
                "name": value.get_name(),
                "help": text(value.get_help()),
            })
        })
        .collect();
    let defaults: Vec<String> = arg
        .get_default_values()
        .iter()
        .map(|value| value.to_string_lossy().into_owned())
        .collect();
    let conflicts: Vec<String> = command
        .get_arg_conflicts_with(arg)
        .iter()
        .map(|other| other.get_id().to_string())
        .collect();
    json!({
        "id": arg.get_id().as_str(),
        "long": arg.get_long(),
        "short": arg.get_short().map(String::from),
        "value_names": values,
        "positional": arg.is_positional(),
        "takes_value": arg.get_action().takes_values(),
        "repeatable": matches!(arg.get_action(), ArgAction::Append | ArgAction::Count),
        "required": arg.is_required_set(),
        "global": arg.is_global_set(),
        "defaults": defaults,
        "possible_values": possible,
        "conflicts_with": conflicts,
        "help": text(arg.get_help()),
        "long_help": text(arg.get_long_help()),
    })
}

/// One command and the commands under it. A built command carries the
/// global options down to every subcommand; they are listed once, on the
/// root.
fn command(command: &Command, root: bool) -> Value {
    let args: Vec<Value> = command
        .get_arguments()
        .filter(|a| !a.is_hide_set() && !BUILT_IN.contains(&a.get_id().as_str()))
        .filter(|a| root || !a.is_global_set())
        .map(|a| arg(command, a))
        .collect();
    let commands: Vec<Value> = command
        .get_subcommands()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
        .map(|c| self::command(c, false))
        .collect();
    json!({
        "name": command.get_name(),
        "path": command.get_bin_name().unwrap_or(command.get_name()),
        "usage": command.clone().render_usage().to_string(),
        "about": text(command.get_about()),
        "long_about": text(command.get_long_about()),
        "args": args,
        "commands": commands,
    })
}

fn reference() -> Value {
    let mut cli = Cli::command();
    // Building names each subcommand by its full path (`nakkash render`)
    // and carries the global options down.
    cli.build();
    command(&cli, true)
}

#[test]
fn the_cli_reference() {
    let text = serde_json::to_string_pretty(&reference()).expect("the reference is JSON");
    insta::with_settings!({ snapshot_suffix => std::env::consts::OS }, {
        insta::assert_snapshot!(text);
    });
}
