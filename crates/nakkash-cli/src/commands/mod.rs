//! The commands behind the `nakkash` binary; each one opens a
//! [`Session`](nakkash_engine::Session) and prints what it returns.

pub mod at;
pub mod batch;
pub mod bench;
pub mod brief;
pub mod captions;
pub mod check;
pub mod codecs;
pub mod compact;
pub mod diff;
pub mod edit;
pub mod export;
pub mod fidelity;
pub mod fonts;
pub mod frames;
pub mod fuzz;
pub mod import;
pub mod inspect;
pub mod instance;
#[cfg(feature = "ml")]
pub mod ml;
pub mod probe;
pub mod reduce;
pub mod render;
pub mod roles;
pub mod skill;
pub mod slots;
pub mod trace;
pub mod vary;

use std::process::ExitCode;

use nakkash_engine::{Code, Report, Violation};

/// Which measurements are listed line by line. What is broken always is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Listed {
    /// None: they are only counted.
    #[default]
    Broken,
    /// All of them.
    All,
    /// Those of these rules.
    Rules(Vec<Code>),
}

impl Listed {
    /// Whether `found` is listed.
    pub fn lists(&self, found: &Violation) -> bool {
        found.broken()
            || match self {
                Listed::Broken => false,
                Listed::All => true,
                Listed::Rules(rules) => rules.contains(&found.code),
            }
    }

    /// Takes out of `report` the measurements that are not listed.
    pub fn split(&self, report: &mut Report) -> Report {
        let (kept, rest) = std::mem::take(&mut report.violations)
            .into_iter()
            .partition(|v| self.lists(v));
        report.violations = kept;
        Report {
            violations: rest,
            passed: 0,
        }
    }
}

/// Prints `report` as a scene checked for itself is told
/// ([`Report::told`]): what is broken, the measurements `listed`, and one
/// `MEASURED` line counting those that are not. What `base`, the report of
/// an earlier version of the scene, already has is counted on a `KNOWN`
/// line. Exits 1 only when something is broken.
pub fn print_told(report: Report, base: &Report, listed: &Listed) -> ExitCode {
    let mut report = report.told();
    let known = report.since(base);
    if known > 0 {
        println!("KNOWN {known}");
    }
    let rest = listed.split(&mut report);
    for v in &report.violations {
        println!("{v}");
    }
    if !rest.violations.is_empty() {
        let counts: Vec<String> = rest
            .counts()
            .iter()
            .map(|(code, n)| format!("{code} {n}"))
            .collect();
        println!(
            "MEASURED {}: {}; list them with --measure",
            rest.violations.len(),
            counts.join(", ")
        );
    }
    println!("OK {}", report.passed);
    if report.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Prints what `report` found that `base`, the report of an earlier version
/// of the scene, does not already have, after a line `KNOWN 3` counting what
/// it left out when that is any; exits 1 when what is printed has an error
/// line. An empty `base` prints the whole report.
pub fn print_new(mut report: Report, base: &Report) -> ExitCode {
    let known = report.since(base);
    if known > 0 {
        println!("KNOWN {known}");
    }
    println!("{report}");
    if report.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
