//! `nakkash probe`: answers one probe's request, read on stdin, on stdout
//! (D103). Hidden: `reduce` and `fuzz` start it in a child of their own.

use std::io::{Read, Write};
use std::process::ExitCode;

use nakkash_engine::{Diagnostic, Kind, Result};
use nakkash_fuzz::probe::{Request, observe};

/// Reads a `nakkash.Probe.1` request on stdin and prints what it observed.
pub fn run() -> Result<ExitCode> {
    let mut text = Vec::new();
    std::io::stdin()
        .read_to_end(&mut text)
        .map_err(|e| Diagnostic::new(Kind::Io, format!("reading the request: {e}")))?;
    let request: Request = serde_json::from_slice(&text).map_err(|e| {
        Diagnostic::syntax(format!("the request does not read: {e}"))
            .expected("a `nakkash.Probe.1` request on stdin")
    })?;
    let observed = observe(&request);
    let answer =
        serde_json::to_vec(&observed).map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
    let mut out = std::io::stdout().lock();
    out.write_all(&answer)
        .and_then(|()| out.flush())
        .map_err(|e| Diagnostic::new(Kind::Io, format!("writing the answer: {e}")))?;
    Ok(ExitCode::SUCCESS)
}
