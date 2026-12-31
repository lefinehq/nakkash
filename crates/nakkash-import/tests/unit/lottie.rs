//! Unit tests for `src/lottie.rs`.

use std::io::Write as _;

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;
use serde_json::json;
use zip::write::SimpleFileOptions;

use super::test_support::full;
use super::*;
use crate::format::recognise;
use crate::map::Options;

/// An archive of `files`.
fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("an entry");
        writer.write_all(bytes).expect("written");
    }
    writer.finish().expect("an archive").into_inner()
}

/// The animation of the tests as a file.
fn plain() -> Vec<u8> {
    full().to_string().into_bytes()
}

#[test]
fn a_file_is_known_by_what_it_holds() {
    let known = |file: &[u8]| recognise(file).map(Format::extension);
    assert_eq!(known(&plain()), Some(".lottie"));
    let marked = [b"\xEF\xBB\xBF \n".as_slice(), &plain()].concat();
    assert_eq!(known(&marked), Some(".lottie"));
    let packed = archive(&[("manifest.json", b"{}"), ("animations/a.json", &plain())]);
    assert_eq!(known(&packed), Some(".lottie"));
    assert_eq!(known(br#"{"nakkash":1,"op":1,"layers":[]}"#), None);
    assert_eq!(known(br#"{"name":"a package"}"#), None);
    assert_eq!(known(&archive(&[("manifest.json", b"{}")])), None);
}

#[test]
fn a_damaged_file_says_what_is_wrong() {
    let mut cut = plain();
    cut.truncate(cut.len() / 2);
    let error = recognise(&cut).expect("known by its keys").open(&cut);
    let error = error.expect_err("an error");
    assert_eq!(error.kind, Failure::Invalid);
    assert!(error.message.contains("does not read"), "{}", error.message);
}

#[test]
fn an_archive_gives_its_animations_in_the_order_it_lists() {
    let manifest = json!({"animations": [{"id": "second"}, {"id": "first"}]}).to_string();
    let named = |name: &str| {
        let mut file = full();
        file["nm"] = name.into();
        file.to_string().into_bytes()
    };
    let packed = archive(&[
        ("manifest.json", manifest.as_bytes()),
        ("a/first.json", &named("one")),
        ("a/second.json", &named("two")),
        ("t/dark.json", b"{}"),
    ]);
    let file = read(&packed).expect("a file");
    let names: Vec<_> = file.animations.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["two", "one"]);
    let noted = &file.animations[0].problems;
    assert!(
        noted.iter().any(|p| p.what.starts_with("themes")),
        "{noted:?}"
    );
}

#[rstest]
#[case::in_its_folder("i/photo.png")]
#[case::where_the_asset_says("images/photo.png")]
fn an_archive_gives_the_pictures_it_holds(#[case] place: &str) {
    let mut file = full();
    file["assets"][1] = json!({"id": "photo", "w": 4, "h": 4, "u": "images/", "p": "photo.png"});
    let file = file.to_string();
    let packed = archive(&[("animations/a.json", file.as_bytes()), (place, b"pixels")]);
    let read = read(&packed).expect("a file");
    let inside: Vec<_> = read
        .embedded
        .iter()
        .map(|f| (f.name.as_str(), f.bytes.as_slice()))
        .collect();
    assert_eq!(inside, [("photo.png", b"pixels".as_slice())]);
}

#[test]
fn a_picture_written_in_the_file_gets_a_name() {
    let read = read(&plain()).expect("a file");
    assert_eq!(read.embedded[0].name, "photo.png");
    let AssetKind::File { path, .. } = &read.animations[0].assets[1].kind else {
        panic!("not a file");
    };
    assert_eq!(path, "photo.png");
}

#[test]
fn a_name_inside_is_a_plain_file_name_no_other_has() {
    let mut inside = Inside::default();
    let mut add = |name: &str, byte: u8| inside.add(name, vec![byte], false).expect("kept");
    assert_eq!(add("../../a b.png", 1), "a_b.png");
    assert_eq!(add("x/A_B.png", 2), "A_B-2.png");
    assert_eq!(add("..", 3), "file");
    // The same bytes are one file.
    assert_eq!(add("other.png", 1), "a_b.png");
}

#[test]
fn a_file_prints_as_a_tree_with_what_it_counts() {
    let file = read(&plain()).expect("a file");
    let tree = file.to_string();
    for line in [
        "animation \"Card\" version 5.7.4 200x100, 30 fps, frames 0-60",
        "  slot \"ink\"",
        "  shapes \"Drawn\" #2, frames 0-60, in #3, matte 1, keyed p",
        "    effect \"Shadow\"",
        "  text \"Title\" #4, frames 0-60 \"aa\\na\" in Own-Bold 20",
        "  asset \"photo\", 4x4 \"photo.png\"",
    ] {
        assert!(tree.lines().any(|found| found == line), "{line}\n{tree}");
    }
    let report = file.report();
    assert_eq!(report.layers["shapes"], 2);
    assert_eq!(report.effects["ADBE Bulge"], 1);
}

/// Reads, prints, counts and imports `bytes`, whatever is in it.
fn use_up(bytes: &[u8]) {
    if let Ok(file) = read(bytes) {
        let _ = file.to_string();
        let _ = file.report().to_string();
        let _ = file.model().expect("JSON");
        let _ = file.layered().import(&Options::default());
    }
}

/// Puts `put` in place of the `at`th value of `json`, counted as they are met.
fn replace(json: &mut Json, at: &mut usize, put: &Json) {
    if *at == 0 {
        *json = put.clone();
        *at = usize::MAX;
        return;
    }
    *at -= 1;
    let inner: Vec<&mut Json> = match json {
        Json::Array(list) => list.iter_mut().collect(),
        Json::Object(object) => object.values_mut().collect(),
        _ => return,
    };
    for value in inner {
        if *at == usize::MAX {
            return;
        }
        replace(value, at, put);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    /// Whatever is done to a file's bytes, reading it ends.
    #[test]
    fn a_damaged_file_never_panics(
        cuts in prop::collection::vec((any::<prop::sample::Index>(), 0_usize..40, "[-0-9a-zA-Z{}\\[\\]:,\" ]{0,8}"), 1..5),
    ) {
        let mut file = plain();
        for (at, length, put) in cuts {
            let at = at.index(file.len());
            let end = (at + length).min(file.len());
            file.splice(at..end, put.into_bytes());
        }
        use_up(&file);
    }

    /// Values no file has, wherever a file has one.
    #[test]
    fn wild_values_never_panic(
        places in prop::collection::vec(0_usize..420, 1..6),
        put in prop::sample::select(vec![
            json!(null), json!(-1), json!(0), json!(1e300), json!(-1e300), json!(1e-300),
            json!([]), json!({}), json!("inner"), json!([[]]), json!([{"t": 0}]), json!(true),
        ]),
    ) {
        let mut file = full();
        for mut at in places {
            replace(&mut file, &mut at, &put);
        }
        use_up(file.to_string().as_bytes());
    }
}
