//! Unit tests for `src/campaign/mod.rs`: a run in this process runs the
//! cases it is asked for and reports them, falls back to unguided without
//! a coverage build, hands a violation to the reduction and files it once
//! per signature, and refuses to run with no relation.

use serde_json::json;

use super::*;
use crate::compare::View;
use crate::relation::{Other, Rule, Test, named};
use crate::support::scratch;

/// Settings for `cases` small cases in this process, judged by `relation`.
fn settings(cases: u64, relation: &'static Relation) -> Settings {
    Settings {
        seconds: None,
        cases: Some(cases),
        jobs: 2,
        production: 1,
        config: Config {
            frames: 3,
            layers: (1, 2),
            comp_layers: (1, 1),
            comps: 0,
            properties: 0.05,
        },
        relations: vec![relation],
        reductions: 1,
        sample_seconds: 0.0,
        ..Settings::default()
    }
}

/// Probes in this process, with no coverage build.
fn in_process() -> Probes {
    Probes {
        plain: Runner::InProcess,
        coverage: None,
    }
}

/// The scene with a white-stroked star laid over it.
fn with_a_star(scene: &Value) -> Option<Other> {
    let mut other = scene.clone();
    let star = json!({"id": "added-star", "shapes": [{"star": 1}, {"stroke": "#FFFFFF"}]});
    other.get_mut("layers")?.as_array_mut()?.push(star);
    Some(Other {
        scene: other,
        view: View::Same,
    })
}

/// A relation every scene breaks: a star laid over it draws the same.
static BREAKS: Relation = Relation {
    name: "always-breaks",
    test: Test::Pixels(with_a_star),
    rule: Rule::Exact,
    reason: "a test relation every scene breaks",
};

#[test]
fn a_run_runs_the_cases_asked_and_reports_them() {
    let out = scratch("campaign-run");
    let rest = named("rest-explicit").unwrap();
    let report = run(&settings(4, rest), &in_process(), &out).unwrap();
    let stats = &report.stats;
    assert_eq!(report.stop, Stop::Cases);
    assert_eq!(stats.cases, 4);
    assert_eq!(stats.generated + stats.mutated, 4);
    assert_eq!(stats.probes, 4);
    assert_eq!(stats.judged + stats.failed + stats.stopped, 4, "{stats:?}");
    assert!(stats.keys > 0);
    // Unguided, every answered case is offered to the reservoir, written
    // as scene files.
    assert!(!report.guided && !report.counted);
    assert_eq!(
        stats.corpus,
        fs::read_dir(out.join("corpus")).unwrap().count()
    );
    assert!(stats.corpus > 0);
    // The timeline ends at the last case; the work folder is gone.
    assert_eq!(report.timeline.last().unwrap().cases, 4);
    let judgements = report.judgements["rest-explicit"];
    assert_eq!(judgements.judged, stats.judged);
    assert_eq!(judgements.unresolved, stats.unresolved);
    assert!(!out.join("work").exists());
    let written: Report =
        serde_json::from_str(&fs::read_to_string(out.join(REPORT)).unwrap()).unwrap();
    assert_eq!(written, report);
}

#[test]
fn a_run_without_a_coverage_build_is_unguided_whatever_it_asks() {
    let out = scratch("campaign-unguided");
    let rest = named("rest-explicit").unwrap();
    let asked = Settings {
        guided: true,
        ..settings(1, rest)
    };
    let report = run(&asked, &in_process(), &out).unwrap();
    assert!(!report.guided);
}

#[test]
fn a_violation_is_reduced_filed_once_and_its_later_cases_counted() {
    let out = scratch("campaign-violation");
    let asked = Settings {
        jobs: 1,
        ..settings(3, &BREAKS)
    };
    let report = run(&asked, &in_process(), &out).unwrap();
    let seen = report.seen["relation always-breaks"];
    assert_eq!(seen.reductions, 1);
    assert_eq!(seen.cases, report.stats.violations);
    assert!(report.stats.violations >= 1, "{:?}", report.stats);
    assert_eq!(report.stats.reductions, 1);
    assert_eq!(
        report.judgements["always-breaks"].violated,
        report.stats.violations
    );
    // One finding, reduced, a case a test replays.
    let [finding] = report.findings.as_slice() else {
        panic!("{:?}", report.findings)
    };
    assert!(finding.reduced, "{finding:?}");
    assert_eq!(finding.signature, "relation always-breaks");
    let folder = out.join("findings").join(finding.folder.as_ref().unwrap());
    let case = crate::case::read(&folder).unwrap();
    assert_eq!(
        case.case.predicate,
        Spec::Relation {
            name: "always-breaks".to_owned()
        }
    );
    // Reduced to no more layers than it started with.
    let layers = case.scene["layers"].as_array().map_or(0, Vec::len);
    assert!(layers <= 2, "{}", case.scene);
}

#[test]
fn a_run_with_no_relation_is_refused() {
    let rest = named("rest-explicit").unwrap();
    let none = Settings {
        relations: Vec::new(),
        ..settings(1, rest)
    };
    let error = run(&none, &in_process(), &scratch("campaign-none")).unwrap_err();
    assert!(error.message.contains("no relation"), "{error}");
}

#[test]
fn every_case_and_seed_draws_apart() {
    let seeds: std::collections::BTreeSet<u64> = (0..3)
        .flat_map(|seed| (0..100).map(move |n| case_seed(seed, n)))
        .collect();
    assert_eq!(seeds.len(), 300);
}
