//! `nakkash reduce` and `nakkash probe` ([D103]): a scene reduced through
//! probes in children of this binary to the smallest one that keeps a
//! predicate, written as a case; a probe answered on stdout; a region
//! localised against a reference.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn nakkash(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .env_remove("NAKKASH_LOG")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run nakkash")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("reduce")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch");
    dir
}

/// A title past the right edge among layers that have nothing to do with
/// it.
fn scene() -> Value {
    json!({"nakkash": 1, "size": "320x180", "fps": 10, "dur": "10f", "bg": "#202020", "layers": [
        {"id": "plate", "rect": "300x40", "fill": "#3A4470", "at": "center 150", "fx": [{"glow": 12}]},
        {"id": "rig", "pivot": true, "position": [160, 90], "anim": {"rotate": [[0, 0], [9, 10]]}},
        {"id": "dot", "shapes": [{"ellipse": [10, 10]}, {"fill": "#FFFFFF"}], "parent": "rig"},
        {"id": "title", "text": "Away past the edge", "font": "Inter Variable 20 700", "fill": "#FFFFFF", "position": [600, 40]}
    ]})
}

#[test]
fn reduces_to_the_layer_the_finding_is_on_and_writes_a_case() {
    let dir = scratch("finding");
    fs::write(dir.join("scene.json"), scene().to_string()).unwrap();
    let out = nakkash(
        &dir,
        &[
            "reduce",
            "scene.json",
            "--out",
            "case",
            "--frames",
            "0,5",
            "finding",
            "offscreen",
            "--layer",
            "title",
        ],
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("signature: finding offscreen title"),
        "{text}"
    );
    let reduced: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("case/scene.json")).unwrap()).unwrap();
    let ids: Vec<&str> = reduced["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["title"]);
    let case: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("case/case.json")).unwrap()).unwrap();
    assert_eq!(case["schema"], json!("nakkash.Case.1"));
    assert_eq!(case["status"], json!("open"));
    assert_eq!(case["frames"], json!([0]));
    assert!(case["reduction"]["tests"].as_u64().unwrap() > 0);
    assert!(!dir.join("case/work").exists());
}

#[test]
fn a_predicate_that_does_not_hold_on_the_input_is_refused() {
    let dir = scratch("refused");
    fs::write(dir.join("scene.json"), scene().to_string()).unwrap();
    let out = nakkash(
        &dir,
        &[
            "reduce",
            "scene.json",
            "--out",
            "case",
            "finding",
            "offscreen",
            "--layer",
            "plate",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not hold on the input"));
    assert!(!dir.join("case").exists());
}

#[test]
fn a_region_needs_four_numbers() {
    let dir = scratch("rect");
    fs::write(dir.join("scene.json"), scene().to_string()).unwrap();
    let out = nakkash(
        &dir,
        &[
            "reduce",
            "scene.json",
            "--out",
            "case",
            "localise",
            "ref.png",
            "--rect",
            "1,2,3",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("3 numbers for a region"));
}

#[test]
fn a_probe_answers_its_request_on_stdout() {
    let dir = scratch("probe");
    let request = json!({"schema": "nakkash.Probe.1", "scene": scene(), "path": dir.join("scene.json"), "asks": ["check", {"digests": {"frames": [0]}}]});
    let mut child = Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .arg("probe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let observed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(observed["schema"], json!("nakkash.Observed.1"));
    let findings = observed["answers"][0]["check"]["findings"]
        .as_array()
        .unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["rule"] == json!("offscreen") && f["layer"] == json!("title"))
    );
    assert!(
        observed["answers"][1]["digests"]["digests"][0]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
}

#[test]
fn a_probe_refuses_what_is_not_a_request() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .arg("probe")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"{}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("the request does not read"));
}

#[test]
fn a_region_is_localised_against_a_reference() {
    let dir = scratch("localise");
    let mut reference = scene();
    reference["layers"][0]["fill"] = json!("#FFFFFF");
    fs::write(dir.join("reference.json"), reference.to_string()).unwrap();
    fs::write(dir.join("scene.json"), scene().to_string()).unwrap();
    let out = nakkash(
        &dir,
        &["render", "reference.json", "--frame", "0", "--out", "ref"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = nakkash(
        &dir,
        &[
            "reduce",
            "scene.json",
            "--out",
            "loc",
            "localise",
            "ref/frame-00000.png",
            "--rect",
            "20,140,40,20",
        ],
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let localised: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("loc/localised.json")).unwrap()).unwrap();
    assert_eq!(localised["schema"], json!("nakkash.Localised.1"));
    assert_eq!(localised["nodes"][0]["at"], json!("/layers/0"), "{text}");
    assert!(text.contains("limit: "), "{text}");
}
