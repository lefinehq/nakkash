//! `nakkash check`: print a scene's check report, as human lines or JSON,
//! optionally applying safe `fix:` edits first ([D367]).
//!
//! [D367]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D367-native-contact-sheets-scaled-previews-and-structured-check.md

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

use nakkash_engine::{CheckMeasure, Report, Result, Session, Violation};
use serde_json::{Value as Json, json};

use super::print_new;

/// Options for checking a standalone scene.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options<'a> {
    /// Earlier version of the scene to diff findings against.
    pub baseline: Option<&'a Path>,
    /// Emit structured JSON instead of plain lines.
    pub json: bool,
    /// Apply every reported `fix:` line in place and re-check.
    pub fix: bool,
}

/// Checks the scene file, with the pixel gates after the scene's rules;
/// exits 1 when the report has an error line. A template's own values
/// that break its slots' contracts are printed first, as warnings. With a
/// `baseline`, only what the baseline does not already have is printed and
/// counted. With `fix`, safe `fix:` lines are applied via `Session::edit`
/// and saved before printing the final report.
pub fn run(path: &Path, options: Options<'_>) -> Result<ExitCode> {
    let mut session = Session::open(path)?;
    let own_problems: Vec<String> = nakkash_engine::instance::own_problems(&session)
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    if !options.json {
        for problem in &own_problems {
            println!("{problem}");
        }
    }

    let base = options.baseline.map(full).transpose()?.unwrap_or_default();
    let mut report = session.full_check()?;

    let mut applied: Vec<String> = Vec::new();
    let mut skipped: Vec<Json> = Vec::new();
    if options.fix {
        let mut seen = BTreeSet::new();
        let fixes: Vec<String> = report
            .violations
            .iter()
            .filter_map(|v| v.fix.as_ref())
            .filter(|line| seen.insert((*line).clone()))
            .cloned()
            .collect();
        for line in fixes {
            match session.edit(&line) {
                Ok(_) => applied.push(line),
                Err(err) => skipped.push(json!({
                    "fix": line,
                    "error": err.to_string(),
                })),
            }
        }
        if !applied.is_empty() {
            session.save()?;
            report = session.full_check()?;
        }
        if !options.json {
            if !applied.is_empty() {
                println!("FIXED {} edit(s): {}", applied.len(), applied.join(" | "));
            }
            if !skipped.is_empty() {
                println!("SKIPPED {} fix(es)", skipped.len());
            }
        }
    }

    if options.json {
        let known = report.since(&base);
        let error_count = report
            .violations
            .iter()
            .filter(|v| v.severity == nakkash_engine::Severity::Error)
            .count();
        let warning_count = report.violations.len() - error_count;
        let out = json!({
            "scene": path.display().to_string(),
            "ok": !report.has_errors(),
            "passed": report.passed,
            "known": known,
            "error_count": error_count,
            "warning_count": warning_count,
            "own_problems": own_problems,
            "applied_fixes": applied,
            "skipped_fixes": skipped,
            "violations": report.violations.iter().map(violation_json).collect::<Vec<_>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&out).expect("JSON writes")
        );
        return Ok(if report.has_errors() {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        });
    }

    Ok(print_new(report, &base))
}

/// The scene's rules, then its pixel gates.
fn full(path: &Path) -> Result<Report> {
    Session::open(path)?.full_check()
}

/// Serializes one check [`Violation`] into a compact structured JSON object.
fn violation_json(v: &Violation) -> Json {
    let (value, limit, unit) = match v.measure {
        CheckMeasure::Overshoot(px) => (Some(px), Some(0.0), Some("px".to_owned())),
        CheckMeasure::Above { value, limit, unit } => {
            (Some(value), Some(limit), Some(unit.to_string()))
        }
        CheckMeasure::Below { value, limit, unit } => {
            (Some(value), Some(limit), Some(unit.to_string()))
        }
        CheckMeasure::Pin(_) => (None, None, None),
    };
    json!({
        "severity": v.severity.to_string(),
        "code": v.code.to_string(),
        "layer": v.address.to_string(),
        "first_frame": v.first_frame,
        "last_frame": v.last_frame,
        "measure": v.measure.to_string(),
        "value": value,
        "limit": limit,
        "unit": unit,
        "with": v.with.as_ref().map(ToString::to_string),
        "copies": v.copies.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "fix": v.fix,
        "line": v.to_string(),
    })
}
