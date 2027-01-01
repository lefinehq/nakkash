//! `nakkash check`: print a scene's check report, as human lines or JSON,
//! optionally applying safe `fix:` edits first ([D367]).
//!
//! [D367]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D367-native-contact-sheets-scaled-previews-and-structured-check.md

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use nakkash_engine::{CheckMeasure, Diagnostic, Report, Result, Session, Violation, repeated_keys};
use serde_json::{Value as Json, json};

use super::{Listed, print_told};

/// Options for checking a standalone scene.
#[derive(Debug, Clone, Default)]
pub struct Options<'a> {
    /// Earlier version of the scene to diff findings against.
    pub baseline: Option<&'a Path>,
    /// Emit structured JSON instead of plain lines.
    pub json: bool,
    /// Apply the edit of every finding that is listed and re-check.
    pub fix: bool,
    /// Which measurements to list. When not given, none on its own, and
    /// with a baseline all that the baseline does not have.
    pub measure: Option<Listed>,
}

/// Checks the scene file, with the pixel gates after the scene's rules, and
/// prints what is broken; exits 1 when something is. What was measured is
/// counted, or listed when asked for. Keys the file writes more than once
/// in one object ([D532]), then a template's own values
/// that break its slots' contracts, are printed first, as warnings. With a
/// `baseline`, only what the baseline does not already have is printed and
/// counted. With `fix`, the edits of what is listed are applied via
/// `Session::edit` and saved before printing the final report.
///
/// [D532]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D532-check-tells-a-key-written-twice.md
pub fn run(path: &Path, options: Options<'_>) -> Result<ExitCode> {
    let mut session = Session::open(path)?;
    // Read before `--fix` writes the file, which drops what was lost.
    let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
    let repeated: Vec<String> = repeated_keys(&text)
        .iter()
        .map(ToString::to_string)
        .collect();
    let own_problems: Vec<String> = nakkash_engine::instance::own_problems(&session)
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    if !options.json {
        for key in &repeated {
            println!("W {key}");
        }
        for problem in &own_problems {
            println!("{problem}");
        }
    }

    let base = options.baseline.map(full).transpose()?.unwrap_or_default();
    let mut report = session.full_check()?;
    let listed = options.measure.unwrap_or(match options.baseline {
        Some(_) => Listed::All,
        None => Listed::Broken,
    });

    let mut applied: Vec<String> = Vec::new();
    let mut skipped: Vec<Json> = Vec::new();
    if options.fix {
        let mut seen = BTreeSet::new();
        let fixes: Vec<String> = report
            .violations
            .iter()
            .filter(|v| listed.lists(v))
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
        let mut report = report.told();
        let known = report.since(&base);
        let chosen = Report {
            violations: (report.violations.iter().filter(|v| !v.broken()).cloned()).collect(),
            passed: 0,
        };
        let counts: serde_json::Map<String, Json> = chosen
            .counts()
            .into_iter()
            .map(|(code, n)| (code.to_string(), json!(n)))
            .collect();
        listed.split(&mut report);
        let (broken, measured): (Vec<&Violation>, Vec<&Violation>) =
            report.violations.iter().partition(|v| v.broken());
        let error_count = broken
            .iter()
            .filter(|v| v.severity == nakkash_engine::Severity::Error)
            .count();
        let out = json!({
            "scene": path.display().to_string(),
            "ok": !report.has_errors(),
            "passed": report.passed,
            "known": known,
            "error_count": error_count,
            "warning_count": broken.len() - error_count,
            "own_problems": own_problems,
            "repeated_keys": repeated,
            "applied_fixes": applied,
            "skipped_fixes": skipped,
            "violations": broken.into_iter().map(violation_json).collect::<Vec<_>>(),
            "measured": counts,
            "measurements": measured.into_iter().map(violation_json).collect::<Vec<_>>(),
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

    Ok(print_told(report, &base, &listed))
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
        CheckMeasure::Pin(_) | CheckMeasure::Unseen(_) | CheckMeasure::NoSound(_) => {
            (None, None, None)
        }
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
