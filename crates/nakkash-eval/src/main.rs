//! `nakkash-eval`, the evaluator's command line (Plan B): each subcommand
//! is a module of the library. It prints its progress to stderr and, with
//! `--json`, its final report as one JSON line on stdout. It exits 0 when
//! it reached its result, 30 when it refused its input (a tree, binary or
//! record that is not what it names), and 1 when it failed.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nakkash_eval::rules::Rules;
use nakkash_format::{Diagnostic, Kind, Result};

/// Judge a candidate tree against a base record, drawing only the frames
/// a change can reach.
#[derive(Parser)]
#[command(name = "nakkash-eval", version)]
struct Cli {
    /// Print the final report as one JSON line on stdout.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

/// The evaluator's subcommands.
#[derive(Subcommand)]
enum Command {
    /// Print the rules this evaluator was built with, as JSON.
    Rules,
}

/// The exit code of a run that refused its input.
const REFUSED: u8 = 30;

/// The exit code of a run that failed: `REFUSED` for input that is not
/// what it names, 1 otherwise.
fn failed(error: &Diagnostic) -> ExitCode {
    match error.kind {
        Kind::Io => ExitCode::FAILURE,
        _ => ExitCode::from(REFUSED),
    }
}

/// Runs `command`.
fn run(command: Command, json: bool) -> Result<()> {
    match command {
        Command::Rules => {
            let rules = Rules::compiled()?;
            let text = match json {
                true => serde_json::to_string(&rules),
                false => serde_json::to_string_pretty(&rules),
            };
            println!(
                "{}",
                text.map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?
            );
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command, cli.json) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nakkash-eval: {error}");
            failed(&error)
        }
    }
}
