//! The `nakkash` command-line binary.

use std::process::ExitCode;

/// Big blocks go back to the system when freed, so the memory budget's
/// grids let go leave the process (D90).
#[global_allocator]
static ALLOCATOR: nakkash_machine::GivesBack = nakkash_machine::GivesBack;

fn main() -> ExitCode {
    nakkash_cli::run()
}
