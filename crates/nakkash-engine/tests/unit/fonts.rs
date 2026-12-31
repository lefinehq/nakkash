//! Unit tests for `src/fonts.rs`: the faces a scene asks for, scenes that
//! name a lock, and the judge that holds candidate files against stored
//! text.

use std::fs;
use std::path::PathBuf;

use nakkash_fonts::{Cache, Licence, Lock, LockedFont, Origin, Score, Sha256};
use nakkash_import::{ComposedLine, ComposedSegment};
use nakkash_scene::set_text;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::{Kind, Session};

/// The raster crate's fixture font, an OFL subset of Lato Black whose
/// PostScript name is `FixtureSans-Black`.
const FIXTURE: &[u8] =
    include_bytes!("../../../nakkash-raster/tests/fixtures/FixtureSans-Black.ttf");

const SCENE: &str = r#"{"nakkash":1,"dur":"1s","fonts":["scene.fonts.lock"],
"comps":{"card":{"size":"200x100","dur":"1s","layers":[{"id":"label","text":"Label","font":"InterVariable 20"}]}},
"layers":[{"id":"title","text":"AB\nBA","font":"FixtureSans-Black 40"},{"id":"card","comp":"card"}]}"#;

/// A fresh folder for `name`.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-engine-fonts-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn locked(bytes: &[u8]) -> LockedFont {
    LockedFont {
        postscript: "FixtureSans-Black".into(),
        family: "FixtureSans".into(),
        version: "Version 1.000".into(),
        licence: Licence::Ofl,
        source: Origin {
            repository: "owner/fixture".into(),
            reference: "1.0".into(),
            path: "FixtureSans-Black.ttf".into(),
        },
        sha256: Sha256::of(bytes),
        size: bytes.len() as u64,
    }
}

/// `SCENE` in a fresh folder with its lock beside it, and a cache that has
/// the locked file when `cached` is set.
fn locked_scene(name: &str, cached: bool) -> (Session, Cache) {
    locked_scene_of(name, SCENE, cached)
}

/// As [`locked_scene`], for the scene `text`.
fn locked_scene_of(name: &str, text: &str, cached: bool) -> (Session, Cache) {
    let dir = scratch(name);
    fs::write(dir.join("scene.json"), text).unwrap();
    Lock::new(vec![locked(FIXTURE)])
        .write(&lock_path(&dir.join("scene.json")))
        .unwrap();
    let cache = Cache::new(dir.join("cache"));
    if cached {
        cache.put(FIXTURE).unwrap();
    }
    let mut session = Session::open(dir.join("scene.json")).unwrap();
    session.set_font_cache(cache.clone());
    (session, cache)
}

#[test]
fn lists_the_fonts_a_scene_asks_for() {
    let session: Session = SCENE.parse().unwrap();
    assert_eq!(
        font_names(session.scene()),
        ["FixtureSans-Black", "InterVariable"]
    );
}

#[test]
fn a_lock_sets_text_from_the_cache() {
    let (session, _) = locked_scene("cached", true);
    assert!(
        session
            .fonts()
            .unwrap()
            .faces()
            .iter()
            .any(|f| f.postscript_name == "FixtureSans-Black")
    );
    assert!(session.graph().is_ok());
    assert_eq!(session.locks().len(), 1);
    let unlocked = session.unlocked_fonts().unwrap();
    assert!(
        !unlocked
            .faces()
            .iter()
            .any(|f| f.postscript_name == "FixtureSans-Black")
    );
}

#[test]
fn a_lock_whose_font_is_not_cached_names_the_fetch() {
    let (session, _) = locked_scene("uncached", false);
    let error = session.graph().unwrap_err();
    assert_eq!(error.kind, Kind::Missing);
    assert!(
        error.message.contains("nakkash fonts fetch"),
        "{}",
        error.message
    );
    assert_eq!(error.path_text().as_deref(), Some("fonts[0]"));
}

#[test]
fn a_lock_whose_font_has_changed_is_refused() {
    let (session, cache) = locked_scene("changed", true);
    fs::write(cache.font_path(&Sha256::of(FIXTURE)), b"not the font").unwrap();
    assert!(session.graph().unwrap_err().message.contains("has changed"));
}

#[test]
fn adds_a_fonts_entry_once_before_the_layers() {
    let mut scene: Value = serde_json::from_str(r#"{"nakkash":1,"dur":"1s","layers":[]}"#).unwrap();
    add_fonts_entry(&mut scene, "story.fonts.lock");
    add_fonts_entry(&mut scene, "story.fonts.lock");
    assert_eq!(
        scene.to_string(),
        r#"{"nakkash":1,"dur":"1s","fonts":["story.fonts.lock"],"layers":[]}"#
    );
    add_fonts_entry(&mut scene, "fonts/lato");
    assert_eq!(
        scene["fonts"],
        serde_json::json!(["story.fonts.lock", "fonts/lato"])
    );
}

#[test]
fn a_lock_is_named_after_its_scene() {
    assert_eq!(
        lock_path(Path::new("work/story.json")),
        Path::new("work/story.fonts.lock")
    );
}

/// The names of `asks`, as the scene writes them.
fn names(asks: &[FontAsk]) -> Vec<&str> {
    asks.iter().map(|ask| ask.name.as_str()).collect()
}

#[test]
fn lists_the_fonts_the_set_lacks() {
    let session: Session = SCENE.parse().unwrap();
    assert_eq!(
        names(&missing_fonts(session.scene(), &FontSet::builtin())),
        ["FixtureSans-Black"]
    );
}

#[test]
fn lists_every_face_the_text_asks_for_once_by_name_weight_and_slant() {
    let session: Session = r#"{"nakkash":1,"dur":"1s","layers":[
{"id":"a","text":"a","font":"IBM Plex Mono 56 500"},
{"id":"b","text":"b","font":"IBM Plex Mono 56 500"},
{"id":"c","text":"c","font":"IBM Plex Mono 56 500","style":{"italic":true}},
{"id":"d","text":"d","font":"IBM Plex Mono 56 300"},
{"id":"e","text":"e","font":"Inter Variable 20 700"}]}"#
        .parse()
        .unwrap();
    let asks: Vec<String> = font_asks(session.scene())
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        asks,
        [
            "IBM Plex Mono 300",
            "IBM Plex Mono 500",
            "IBM Plex Mono 500 italic",
            "Inter Variable 700"
        ]
    );
    // The built-in family has every weight; a family it lacks is missing at
    // each weight and slant the text asks for.
    assert_eq!(
        names(&missing_fonts(session.scene(), &FontSet::builtin())),
        ["IBM Plex Mono", "IBM Plex Mono", "IBM Plex Mono"]
    );
}

#[rstest]
#[case::its_postscript_name("FixtureSans-Black 40", true)]
#[case::its_family_weight("FixtureSans 40 900", true)]
#[case::another_weight("FixtureSans 40 500", false)]
fn a_face_of_the_family_at_another_weight_is_still_missing(#[case] font: &str, #[case] has: bool) {
    let session: Session = SCENE.replace("FixtureSans-Black 40", font).parse().unwrap();
    let mut fonts = FontSet::builtin();
    fonts.add_bytes(FIXTURE.to_vec(), "fixture").unwrap();
    assert_eq!(missing_fonts(session.scene(), &fonts).is_empty(), has);
}

#[test]
fn a_lock_adds_each_file_once_in_its_order() {
    let dir = scratch("add-locked");
    let cache = Cache::new(dir.join("cache"));
    cache.put(FIXTURE).unwrap();
    let mut other = locked(FIXTURE);
    other.postscript = "FixtureSans-Other".into();
    let mut fonts = FontSet::new();
    let lock = Lock::new(vec![locked(FIXTURE), other]);
    assert_eq!(add_locked(&mut fonts, &lock, &cache).unwrap(), 1);
    assert_eq!(fonts.faces()[0].postscript_name, "FixtureSans-Black");
    let empty = Cache::new(dir.join("empty"));
    let error = add_locked(&mut FontSet::new(), &lock, &empty).unwrap_err();
    assert_eq!(error.kind, Kind::Missing);
}

#[test]
fn a_lock_sets_a_family_asked_by_weight_in_the_face_it_pins() {
    let (session, _) = locked_scene_of(
        "by-family",
        &SCENE.replace("FixtureSans-Black 40", "FixtureSans 40 900"),
        true,
    );
    let fonts = session.fonts().unwrap();
    let asks = font_asks(session.scene());
    let ask = asks.iter().find(|a| a.name == "FixtureSans").unwrap();
    assert_eq!(
        fonts.faces()[fonts.lookup(ask).unwrap()].postscript_name,
        "FixtureSans-Black"
    );
    assert!(session.graph().is_ok());
}

#[test]
fn a_font_a_face_answers_to_by_its_own_names_is_not_fetched() {
    let session: Session = SCENE
        .replace("FixtureSans-Black 40", "fixturesans black 40")
        .parse()
        .unwrap();
    let mut fonts = FontSet::builtin();
    assert_eq!(
        names(&unnamed_fonts(session.scene(), &fonts)),
        ["fixturesans black"]
    );
    fonts.add_bytes(FIXTURE.to_vec(), "fixture").unwrap();
    // A render finds it by those names too.
    assert_eq!(
        names(&missing_fonts(session.scene(), &fonts)),
        Vec::<String>::new()
    );
    assert!(unnamed_fonts(session.scene(), &fonts).is_empty());
}

/// The title as the fixture font sets it, stored as a project stores it:
/// one glyph per character, the paragraph's end a space.
fn stored_title(scene: &Scene) -> StoredText {
    let text = StoredText {
        layer: nakkash_format::Address::written(None, "title".parse().unwrap()),
        lines: Vec::new(),
    };
    let mut fonts = FontSet::builtin();
    fonts.add_bytes(FIXTURE.to_vec(), "fixture").unwrap();
    let node = set_text(
        content_of(scene, &text).unwrap(),
        &mut Typesetter::new(fonts),
    )
    .unwrap();
    let layout = &node.layout;
    let lines = layout
        .lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let mut glyphs: Vec<u32> = layout
                .runs
                .iter()
                .filter(|run| run.line == i)
                .flat_map(|run| run.glyphs.iter().map(|g| g.id))
                .collect();
            glyphs.push(3);
            ComposedLine {
                origin: [0.0, line.baseline],
                baseline: line.baseline,
                segments: vec![ComposedSegment {
                    characters: line.characters + 1,
                    origin: [line.x, 0.0],
                    advances: Vec::new(),
                    width: line.width,
                    glyphs,
                    spaces: Vec::new(),
                }],
            }
        })
        .collect();
    StoredText { lines, ..text }
}

#[test]
fn the_judge_finds_the_file_a_layout_was_set_in() {
    let session: Session = SCENE.parse().unwrap();
    let scene = session.scene();
    let texts = [stored_title(scene)];
    let mut judge = LayoutJudge::new(scene, &texts, FontSet::builtin());
    let wanted = ["FixtureSans-Black".to_owned()];

    let right = judge
        .judge(&[FontFile {
            name: "fixture",
            bytes: FIXTURE,
        }])
        .unwrap();
    assert_eq!(right[0].fonts, wanted);
    let score = Score::of(&right, &wanted);
    assert!(score.is_exact(), "{score:?}");
    assert_eq!((score.lines.glyphs, score.lines.lines), (4, 2));

    // Another version: the same characters, other glyph ids.
    let mut moved = texts.clone();
    moved[0].lines[0].segments[0].glyphs[0] += 1;
    let mut judge = LayoutJudge::new(scene, &moved, FontSet::builtin());
    let other = Score::of(
        &judge
            .judge(&[FontFile {
                name: "fixture",
                bytes: FIXTURE,
            }])
            .unwrap(),
        &wanted,
    );
    assert_eq!(other.lines.glyphs_differ, 1);
    assert!(!other.is_exact());

    // No candidate has the face: the text is unset, and ranks last.
    let none = Score::of(&judge.judge(&[]).unwrap(), &wanted);
    assert_eq!(none.unset, 1);
    assert!(other.rank(&none).is_lt());
}
