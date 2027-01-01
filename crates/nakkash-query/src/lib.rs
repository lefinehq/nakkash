//! Answers questions about an evaluated scene with numbers instead of frames: [`check`]
//! runs the standard rules, [`at`] says where things are at one moment.

mod at;
mod check;
mod fix;
mod intent;
mod report;
mod rules;

pub use at::at;
pub use check::{Checked, changed_layers, check, check_on};
pub use intent::{intended, rule_of};
pub use report::{Code, Known, Measure, NoSound, Report, Severity, Unit, Unseen, Violation};
