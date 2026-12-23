//! Unit tests for `src/commands/bench.rs`.

use super::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

#[rstest]
#[case::plain(r#"{"tokens":1200,"steps":7}"#, (Some(1200), Some(7)))]
#[case::usage_and_turns(
    r#"{"type":"result","num_turns":12,"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":100}}"#,
    (Some(115), Some(12))
)]
#[case::last_line_only("{\"tokens\":1}\ndone\n", (None, None))]
#[case::blank_lines_after("{\"steps\":3}\n\n", (None, Some(3)))]
#[case::no_json("wrote scene.json", (None, None))]
fn an_agent_reports_its_cost_on_its_last_line(
    #[case] log: &str,
    #[case] cost_of: (Option<u64>, Option<u64>),
) {
    assert_eq!(cost(log), cost_of);
}

#[test]
fn briefs_are_listed_by_folder_then_name() {
    let root = std::env::temp_dir().join(format!("nakkash-bench-list-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("ads")).unwrap();
    fs::create_dir_all(root.join("social")).unwrap();
    for file in [
        "ads/02-b.md",
        "ads/01-a.md",
        "social/01-c.md",
        "top.md",
        "ads/notes.txt",
    ] {
        fs::write(root.join(file), "# brief").unwrap();
    }
    let ids: Vec<String> = list(&root).unwrap().iter().map(Brief::id).collect();
    assert_eq!(ids, ["ads/01-a", "ads/02-b", "social/01-c", "top"]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_summary_names_what_happened() {
    let record = json!({"agent_seconds": 12.5, "timed_out": false, "steps": 4, "tokens": 900,
        "scene": true, "errors": 1, "warnings": 2, "render_seconds": 3.25});
    assert_eq!(
        summary("ads/01-a", &record),
        "ads/01-a  agent 12.5s  4 steps  900 tokens  E1 W2  render 3.25s"
    );
    let missing = json!({"agent_seconds": 1, "timed_out": true, "scene": false});
    assert_eq!(
        summary("ads/01-a", &missing),
        "ads/01-a  agent 1s  timed out  no scene"
    );
}

#[rstest]
#[case::joined(
    "rendering\n{\"render_seconds\":1.5,\"valid\":true}\n",
    json!({"brief": "a", "tokens": 7, "render_seconds": 1.5, "valid": true})
)]
#[case::bench_fields_kept(
    r#"{"brief":"other","tokens":1,"valid":false}"#,
    json!({"brief": "a", "tokens": 7, "valid": false})
)]
#[case::not_an_object(
    "rendered video.mp4",
    json!({"brief": "a", "tokens": 7, "measure_error": "its last line of output is not a JSON object"})
)]
#[case::empty_output(
    "   \n",
    json!({"brief": "a", "tokens": 7, "measure_error": "its last line of output is not a JSON object"})
)]
fn a_measure_joins_the_fields_of_its_last_line(#[case] log: &str, #[case] joined: Value) {
    let mut record = json!({"brief": "a", "tokens": 7})
        .as_object()
        .unwrap()
        .clone();
    join_measured(&mut record, log);
    assert_eq!(Value::Object(record), joined);
}

#[test]
fn a_measured_summary_names_its_render_and_check() {
    let record = json!({"agent_seconds": 3, "timed_out": false, "tokens": 40, "measure_exit": 0,
        "render_seconds": 2.5, "valid": true});
    assert_eq!(
        summary("top", &record),
        "top  agent 3s  40 tokens  render 2.5s  valid"
    );
    let broken = json!({"agent_seconds": 3, "timed_out": false, "measure_exit": 1,
        "measure_error": "its last line of output is not a JSON object"});
    assert_eq!(
        summary("top", &broken),
        "top  agent 3s  measure error: its last line of output is not a JSON object"
    );
    let timed_out = json!({"agent_seconds": 3, "timed_out": false, "measure_exit": null,
        "measure_timed_out": true});
    assert_eq!(
        summary("top", &timed_out),
        "top  agent 3s  measure timed out"
    );
}

#[test]
fn a_bench_with_a_measure_records_what_it_reports_and_skips_its_own_check() {
    let root = std::env::temp_dir().join(format!("nakkash-bench-measure-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (briefs, out) = (root.join("briefs"), root.join("out"));
    fs::create_dir_all(&briefs).unwrap();
    fs::write(briefs.join("top.md"), "# brief\n- Length: 2 s\n").unwrap();
    let agent = r#"printf 'x' > index.html; printf '{"tokens":5,"steps":1}\n'"#;
    let measure = r#"grep -q 'Length: 2 s' "$NAKKASH_BRIEF" && test -f index.html && printf 'drawing\n{"render_seconds":1.5,"valid":true,"brief":"other"}\n'"#;
    run(&briefs, agent, Some(measure), &out, Duration::from_secs(60)).unwrap();
    let line = fs::read_to_string(out.join(RESULTS)).unwrap();
    let record: Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(record["brief"], "top");
    assert_eq!(record["tokens"], 5);
    assert_eq!(record["render_seconds"], 1.5);
    assert_eq!(record["valid"], true);
    assert_eq!(record["measure_exit"], 0);
    assert_eq!(record.get("scene"), None);
    fs::remove_dir_all(&root).unwrap();
}
