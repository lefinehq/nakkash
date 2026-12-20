//! Unit tests for `src/includes.rs`: what a save writes, and where.

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

/// A fresh folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-includes-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("comps")).unwrap();
    dir
}

/// A scene with no file yet is written in canonical form.
#[test]
fn a_new_file_is_written_in_canonical_form() {
    let path = folder("new").join("scene.json");
    let raw = json!({"nakkash": 1, "layers": [{"id": "a"}]});
    assert_eq!(
        saved(&path, &raw).unwrap(),
        vec![(path, write_document(&raw))]
    );
}

/// A scene file is written over its text: what did not change keeps its
/// bytes.
#[test]
fn a_file_is_written_over_its_text() {
    let path = folder("over").join("scene.json");
    fs::write(&path, "{\n  \"nakkash\": 1,\n  \"layers\": []\n}\n").unwrap();
    let raw = json!({"nakkash": 2, "layers": []});
    let files = saved(&path, &raw).unwrap();
    assert_eq!(
        files,
        vec![(
            path,
            "{\n  \"nakkash\": 2,\n  \"layers\": []\n}\n".to_owned()
        )]
    );
}

/// A split scene goes back to its files: each included composition to the
/// file the scene names, one added by the edit to the scene file, and one
/// whose file is gone to a new file in canonical form; the scene's file is
/// written last.
#[test]
fn a_split_scene_goes_back_to_its_files() {
    let dir = folder("split");
    let path = dir.join("scene.json");
    fs::write(
        &path,
        "{\n  \"comps\": {\n    \"card\": {\"include\": \"comps/card.json\"},\n    \"gone\": {\"include\": \"comps/gone.json\"}\n  },\n  \"layers\": []\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("comps/card.json"),
        "{\n  \"size\": \"1x1\",\n  \"layers\": []\n}\n",
    )
    .unwrap();
    let raw = json!({"comps": {"card": {"size": "2x2", "layers": []},
                               "gone": {"size": "3x3", "layers": []},
                               "new": {"layers": []}},
                     "layers": []});
    let files = saved(&path, &raw).unwrap();
    let names: Vec<&Path> = files.iter().map(|(file, _)| file.as_path()).collect();
    assert_eq!(
        names,
        [
            dir.join("comps/card.json"),
            dir.join("comps/gone.json"),
            path.clone()
        ]
    );
    assert_eq!(files[0].1, "{\n  \"size\": \"2x2\",\n  \"layers\": []\n}\n");
    assert_eq!(files[1].1, write_document(&raw["comps"]["gone"]));
    assert_eq!(
        files[2].1,
        "{\n  \"comps\": {\n    \"card\": {\"include\": \"comps/card.json\"},\n    \"gone\": {\"include\": \"comps/gone.json\"},\n    \"new\": {\"layers\": []}\n  },\n  \"layers\": []\n}\n"
    );
}

/// A file that is no longer JSON has no text to write over, and the error
/// names it.
#[test]
fn a_file_that_is_not_json_is_named() {
    let dir = folder("broken");
    let path = dir.join("scene.json");
    fs::write(
        &path,
        "{\"comps\":{\"card\":{\"include\":\"comps/card.json\"}},\"layers\":[]}",
    )
    .unwrap();
    fs::write(dir.join("comps/card.json"), "{ not json").unwrap();
    let raw = json!({"comps": {"card": {"layers": []}}, "layers": []});
    let error = saved(&path, &raw).unwrap_err();
    assert_eq!(error.kind, Kind::Syntax);
    assert_eq!(
        error.path_text(),
        Some(dir.join("comps/card.json").display().to_string())
    );
    fs::write(&path, "{ not json").unwrap();
    assert_eq!(saved(&path, &raw).unwrap_err().kind, Kind::Syntax);
}
