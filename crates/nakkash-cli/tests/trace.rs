//! `nakkash trace`: the shipped example traces to the scene shipped beside
//! it, byte for byte, the scene passes `check`, the report measures it, and
//! a bad option is refused before any work.

mod support;

use std::fs;
use std::path::PathBuf;

use support::{arg, nakkash, scratch, stderr, stdout};

/// The example picture and the scene traced from it, under `examples/trace/`.
fn example(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/trace")
        .join(file)
}

#[test]
fn the_example_traces_to_the_scene_shipped_beside_it() {
    let dir = scratch("trace-example");
    let out = dir.join("mug.json");
    let run = nakkash(&["trace", arg(&example("mug.png")), "-o", arg(&out)]);
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    assert!(stdout(&run).starts_with("wrote "), "{}", stdout(&run));
    let written = fs::read_to_string(&out).expect("the scene was written");
    let shipped = fs::read_to_string(example("mug.traced.json")).expect("the shipped scene");
    assert!(
        written == shipped,
        "the trace changed: write it again with `nakkash trace examples/trace/mug.png -o examples/trace/mug.traced.json`"
    );
    let check = nakkash(&["check", arg(&out)]);
    assert_eq!(check.status.code(), Some(0), "{}", stdout(&check));
}

#[test]
fn the_report_measures_the_trace_against_the_picture() {
    let dir = scratch("trace-report");
    let out = dir.join("mug.json");
    let run = nakkash(&[
        "trace",
        arg(&example("mug.png")),
        "-o",
        arg(&out),
        "--report",
        "--json",
    ]);
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    let summary: serde_json::Value = serde_json::from_str(&stdout(&run)).expect("JSON");
    let report = &summary["report"];
    assert!(
        report["ink_iou"].as_f64().expect("an ink IoU") > 0.9,
        "{report}"
    );
    assert!(
        report["fill_delta_e"].as_f64().expect("a ΔE") < 1.0,
        "{report}"
    );
    let layers: Vec<&str> = summary["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .filter_map(|l| l.as_str())
        .collect();
    assert!(
        layers.contains(&"ink") && layers.contains(&"dark-fill"),
        "{layers:?}"
    );
    assert_eq!(layers.last(), Some(&"ink"), "the ink is on top");
}

#[test]
fn a_bad_option_is_refused_before_any_work() {
    let dir = scratch("trace-refused");
    let out = dir.join("never.json");
    for (flag, value, place) in [
        ("--palette", "#FFF,red", "palette"),
        ("--ink", "darkest", "ink"),
        ("--tolerance", "0", "tolerance"),
    ] {
        let run = nakkash(&[
            "trace",
            arg(&example("mug.png")),
            "-o",
            arg(&out),
            flag,
            value,
        ]);
        assert_eq!(run.status.code(), Some(2), "{flag} {value}");
        assert!(stderr(&run).contains(place), "{}", stderr(&run));
        assert!(!out.exists(), "nothing written for {flag} {value}");
    }
}
