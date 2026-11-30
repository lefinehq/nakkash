//! The variants example in `examples/advanced/variants/`: its batch makes
//! every variant. That every scene of the folder passes `nakkash check`, and
//! that the batch checks every variant, is held in `examples.rs`, with every
//! other shipped example.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use pretty_assertions::assert_eq;

const ADVANCED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/advanced");

/// The batch file of the variants example, which is not a scene.
const BATCH: &str = "variants/batch.json";

fn nakkash(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nakkash"))
        .env_remove("NAKKASH_LOG")
        .args(args)
        .output()
        .expect("run nakkash")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn the_variants_batch_renders_every_variant() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("examples-advanced-batch");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create the scratch folder");

    // The example's own batch, with the master named where it lies and two
    // frames a variant, so the test renders quickly.
    let text = fs::read_to_string(format!("{ADVANCED}/{BATCH}")).expect("read the batch");
    let mut batch: serde_json::Value = serde_json::from_str(&text).expect("a JSON batch");
    batch["master"] = format!("{ADVANCED}/variants/master.json").into();
    batch["out"] = "out".into();
    for variant in batch["variants"].as_array_mut().expect("variants") {
        variant["render"] = serde_json::json!({"frames": "0-1"});
    }
    let manifest = dir.join("batch.json");
    fs::write(&manifest, batch.to_string()).expect("write the batch");

    let out = nakkash(&["batch", manifest.to_str().expect("utf-8 path"), "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let made: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("JSON");
    let made = made.as_array().expect("one outcome a variant");
    assert_eq!(made.len(), 4);
    for variant in made {
        assert_eq!(variant["outcome"], "rendered", "{variant}");
        let id = variant["id"].as_str().expect("an id");
        assert!(dir.join(format!("out/{id}.mp4")).exists(), "{id}");
    }
}
