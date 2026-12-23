//! The `nakkash` command-line binary.

use std::process::ExitCode;

/// Big blocks go back to the system when freed, so the memory budget's
/// grids let go leave the process (D90).
#[global_allocator]
static ALLOCATOR: nakkash_machine::GivesBack = nakkash_machine::GivesBack;

fn main() -> ExitCode {
    nakkash_cli::run()
}

/// The command reference the documentation site renders, as a snapshot of
/// the default build's tree on each platform CI tests.
#[cfg(all(
    test,
    not(feature = "ml"),
    any(target_os = "linux", target_os = "macos")
))]
#[path = "../tests/unit/reference.rs"]
mod reference;
