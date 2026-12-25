//! Unit tests for `src/fetch/resolve.rs`: faces asked for by PostScript name
//! or by family, weight and slant, found in releases the cache already
//! keeps, so no test reaches the network.

use std::path::PathBuf;

use nakkash_text::{Slant, name_key};
use pretty_assertions::assert_eq;
use rstest::rstest;
use skrifa::raw::{FontRef, TableProvider, TopLevelTable};

use super::*;
use crate::cache::write_whole;
use crate::fetch::sources::GOOGLE_FONTS;

/// The raster crate's fixture font, an OFL subset of Lato Black: family
/// `FixtureSans`, PostScript name `FixtureSans-Black`, weight 900.
const FIXTURE: &[u8] =
    include_bytes!("../../../../nakkash-raster/tests/fixtures/FixtureSans-Black.ttf");

/// The built-in Inter, upright: family `Inter Variable`, a weight axis from
/// 100 to 900 with a named instance at each hundred.
const INTER: &[u8] = include_bytes!("../../../../nakkash-text/fonts/InterVariable.ttf");

/// The built-in Inter's italic.
const INTER_ITALIC: &[u8] =
    include_bytes!("../../../../nakkash-text/fonts/InterVariable-Italic.ttf");

/// The fixture as its family's light face: `FixtureSans-Light`, weight 300.
/// Its names say `Light` where they said `Black`, a word as long, so the
/// `name` table keeps its layout.
fn light() -> Vec<u8> {
    let utf16 =
        |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let (black, light) = (utf16("Black"), utf16("Light"));
    let mut bytes = FIXTURE.to_vec();
    let mut at = 0;
    while let Some(found) = bytes[at..].windows(black.len()).position(|w| w == black) {
        bytes[at + found..at + found + black.len()].copy_from_slice(&light);
        at += found + black.len();
    }
    let font = FontRef::new(FIXTURE).expect("the fixture is a font");
    let os2 = font
        .table_directory
        .table_records()
        .iter()
        .find(|record| record.tag() == skrifa::raw::tables::os2::Os2::TAG)
        .expect("the fixture has an OS/2 table");
    // usWeightClass is the third field: after the version and the average width.
    let weight = os2.offset() as usize + 4;
    bytes[weight..weight + 2].copy_from_slice(&300u16.to_be_bytes());
    assert_eq!(font.os2().map(|t| t.us_weight_class()).ok(), Some(900));
    bytes
}

/// One commit of a Google Fonts folder and the files it lists.
struct Commit<'a> {
    sha: &'a str,
    files: Vec<(&'a str, Vec<u8>)>,
}

/// A temporary cache removed when dropped, even if a test panics.
struct TempCache(Cache);

impl std::ops::Deref for TempCache {
    type Target = Cache;

    fn deref(&self) -> &Cache {
        &self.0
    }
}

impl Drop for TempCache {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.root());
    }
}

/// A cache that keeps, for each family `(prefix, folder, commits)`, the
/// listing of the folder's commits (newest first), each commit's
/// `METADATA.pb`, and its files: what a fetch reads, so it reads it all
/// from the cache. The sources name each family's folder.
fn offline(name: &str, families: &[(&str, &str, Vec<Commit<'_>>)]) -> (TempCache, Sources) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "nakkash-fonts-resolve-{name}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let cache = TempCache(Cache::new(root));
    let http = Http::new(cache.0.clone());
    let keep = |url: &str, body: &[u8]| write_whole(&http.kept("GET", url), body).unwrap();
    let mut listed = Vec::new();
    for (prefix, folder, commits) in families {
        listed.push(serde_json::json!({"prefix": prefix, "sources": [{"google": folder}]}));
        let history: Vec<_> = commits
            .iter()
            .enumerate()
            .map(|(i, commit)| {
                let date = format!("2026-01-{:02}T00:00:00Z", 28 - i);
                serde_json::json!({"sha": commit.sha, "commit": {"committer": {"date": date}}})
            })
            .collect();
        keep(
            &format!(
                "https://api.github.com/repos/{GOOGLE_FONTS}/commits?path={folder}&per_page=100&page=1"
            ),
            serde_json::to_string(&history).unwrap().as_bytes(),
        );
        for commit in commits {
            let mut metadata = String::new();
            for (file, bytes) in &commit.files {
                metadata.push_str(&format!("fonts {{\n  filename: \"{file}\"\n}}\n"));
                let url = releases::url(&Origin {
                    repository: GOOGLE_FONTS.into(),
                    reference: commit.sha.into(),
                    path: format!("{folder}/{file}"),
                });
                let hash = cache.put(bytes).unwrap();
                http.note(&url, &hash.to_string()).unwrap();
            }
            keep(
                &format!(
                    "https://raw.githubusercontent.com/{GOOGLE_FONTS}/{}/{folder}/METADATA.pb",
                    commit.sha
                ),
                metadata.as_bytes(),
            );
        }
    }
    let sources = serde_json::json!({ "families": listed }).to_string();
    (cache, Sources::parse(&sources).unwrap())
}

/// A static family of two faces, Black and Light, and a variable one, upright
/// and italic, each in one commit of its own folder.
fn families(name: &str) -> (TempCache, Sources) {
    offline(
        name,
        &[
            (
                "FixtureSans",
                "ofl/fixturesans",
                vec![Commit {
                    sha: "f1xture0000",
                    files: vec![
                        ("FixtureSans-Black.ttf", FIXTURE.to_vec()),
                        ("FixtureSans-Light.ttf", light()),
                    ],
                }],
            ),
            (
                "InterVariable",
                "ofl/intervariable",
                vec![Commit {
                    sha: "1nter000000",
                    files: vec![
                        ("InterVariable[opsz,wght].ttf", INTER.to_vec()),
                        ("InterVariable-Italic[opsz,wght].ttf", INTER_ITALIC.to_vec()),
                    ],
                }],
            ),
        ],
    )
}

fn ask(name: &str, weight: f32, slant: Slant) -> FontAsk {
    FontAsk {
        name: name.into(),
        weight,
        slant,
    }
}

/// Resolves `asks` from `cache` and `sources`, without evidence.
fn resolve(cache: &Cache, sources: &Sources, asks: Vec<FontAsk>) -> Resolution {
    Fetcher::new(cache.clone(), sources.clone())
        .resolve(Request {
            fonts: asks,
            judge: None,
            release: None,
        })
        .unwrap()
}

/// The faces a render finds for `asks` when the scene names `lock`: the
/// lock's files from `cache` in the order a render loads them
/// ([`Lock::files`]), and the file each face is in. A render has the
/// built-in faces before them, but a fetch is only asked for faces those
/// lack; the built-in Inter stands here for a family they lack.
fn rendered(lock: &Lock, cache: &Cache, asks: &[FontAsk]) -> Vec<(String, PathBuf)> {
    let mut fonts = FontSet::new();
    let mut ends = Vec::new();
    for font in lock.files() {
        fonts
            .add_bytes(cache.load(font).unwrap(), &font.postscript)
            .unwrap();
        ends.push((fonts.faces().len(), PathBuf::from(&font.source.path)));
    }
    asks.iter()
        .map(|ask| {
            let index = fonts.lookup(ask).unwrap();
            let file = ends.iter().find(|(end, _)| index < *end).unwrap();
            (fonts.faces()[index].postscript_name.clone(), file.1.clone())
        })
        .collect()
}

#[rstest]
#[case::a_static_family_by_weight(
    ask("FixtureSans", 300.0, Slant::Normal),
    "FixtureSans-Light",
    "ofl/fixturesans/FixtureSans-Light.ttf"
)]
#[case::another_weight_of_it(
    ask("FixtureSans", 900.0, Slant::Normal),
    "FixtureSans-Black",
    "ofl/fixturesans/FixtureSans-Black.ttf"
)]
#[case::a_variable_family_by_weight(
    ask("Inter Variable", 500.0, Slant::Normal),
    "InterVariable-Medium",
    "ofl/intervariable/InterVariable[opsz,wght].ttf"
)]
#[case::its_italic(
    ask("inter variable", 700.0, Slant::Italic),
    "InterVariableItalic-Bold",
    "ofl/intervariable/InterVariable-Italic[opsz,wght].ttf"
)]
#[case::a_postscript_name(
    ask("FixtureSans-Black", 400.0, Slant::Normal),
    "FixtureSans-Black",
    "ofl/fixturesans/FixtureSans-Black.ttf"
)]
#[case::a_postscript_name_of_an_instance(
    ask("InterVariable-Bold", 400.0, Slant::Normal),
    "InterVariable-Bold",
    "ofl/intervariable/InterVariable[opsz,wght].ttf"
)]
#[case::a_file_named_in_another_case(
    ask("FixtureSans-black", 400.0, Slant::Normal),
    "FixtureSans-Black",
    "ofl/fixturesans/FixtureSans-Black.ttf"
)]
#[case::an_instance_whose_style_is_spelt_otherwise(
    ask("InterVariable-Semibold", 400.0, Slant::Normal),
    "InterVariable-SemiBold",
    "ofl/intervariable/InterVariable[opsz,wght].ttf"
)]
#[case::an_instance_whose_style_is_two_words(
    ask("InterVariable-Extra Bold", 400.0, Slant::Normal),
    "InterVariable-ExtraBold",
    "ofl/intervariable/InterVariable[opsz,wght].ttf"
)]
fn finds_a_face_as_a_render_asks_for_it(
    #[case] ask: FontAsk,
    #[case] face: &str,
    #[case] path: &str,
) {
    let (cache, sources) = families(&format!("finds-{}", name_key(face)));
    let resolution = resolve(&cache, &sources, vec![ask.clone()]);
    assert_eq!(resolution.unresolved, []);
    let locked = resolution.lock.get(face).expect("the face is locked");
    assert_eq!(locked.source.path, path);
    assert_eq!(locked.licence, crate::Licence::Ofl);
    // The render sets the text in the face locked, from the file locked.
    assert_eq!(
        rendered(&resolution.lock, &cache, &[ask]),
        [(face.to_owned(), PathBuf::from(path))]
    );
}

#[test]
fn a_fetched_lock_is_the_face_a_render_then_picks() {
    let (cache, sources) = families("render");
    let asks = vec![
        ask("FixtureSans", 300.0, Slant::Normal),
        ask("FixtureSans-Black", 400.0, Slant::Normal),
        ask("Inter Variable", 500.0, Slant::Normal),
        ask("Inter Variable", 900.0, Slant::Italic),
    ];
    let resolution = resolve(&cache, &sources, asks.clone());
    assert_eq!(resolution.unresolved, []);
    let families: Vec<&str> = resolution
        .choices
        .iter()
        .map(|c| c.family.as_str())
        .collect();
    assert_eq!(families, ["FixtureSans", "InterVariable"]);
    let locked: Vec<&str> = resolution
        .lock
        .fonts
        .iter()
        .map(|f| f.postscript.as_str())
        .collect();
    assert_eq!(
        locked,
        [
            "FixtureSans-Black",
            "FixtureSans-Light",
            "InterVariable-Medium",
            "InterVariableItalic-Black"
        ]
    );
    for (face, path) in rendered(&resolution.lock, &cache, &asks) {
        let entry = resolution
            .lock
            .get(&face)
            .expect("the face a render sets is locked");
        assert_eq!(PathBuf::from(&entry.source.path), path);
    }
}

#[test]
fn of_several_files_that_hold_a_face_the_first_flavour_and_path_wins() {
    let (cache, sources) = offline(
        "order",
        &[(
            "InterVariable",
            "ofl/intervariable",
            vec![Commit {
                sha: "0d0d0d0d0d0",
                files: vec![
                    ("variable/InterVariable[opsz,wght].ttf", INTER.to_vec()),
                    ("static/InterVariable[opsz,wght].ttf", INTER.to_vec()),
                    ("static/InterVariable-Copy[opsz,wght].ttf", INTER.to_vec()),
                ],
            }],
        )],
    );
    let resolution = resolve(
        &cache,
        &sources,
        vec![ask("Inter Variable", 600.0, Slant::Normal)],
    );
    let locked = resolution.lock.get("InterVariable-SemiBold").unwrap();
    assert_eq!(
        locked.source.path,
        "ofl/intervariable/static/InterVariable-Copy[opsz,wght].ttf"
    );
    assert_eq!(resolution.choices[0].candidates, 1, "the same files once");
}

#[rstest]
#[case::a_weight_the_static_family_lacks(ask("FixtureSans", 500.0, Slant::Normal))]
#[case::a_weight_past_the_axis(ask("Inter Variable", 950.0, Slant::Normal))]
#[case::a_postscript_name_no_file_is_named_for(ask("FixtureSans-Bold", 400.0, Slant::Normal))]
fn a_face_not_found_says_what_the_family_offers(#[case] ask: FontAsk) {
    let (cache, sources) = families(&format!("offers-{}", name_key(&ask.to_string())));
    let resolution = resolve(&cache, &sources, vec![ask.clone()]);
    assert_eq!(resolution.lock.fonts, []);
    assert_eq!(resolution.unresolved.len(), 1);
    let unresolved = &resolution.unresolved[0];
    assert_eq!(unresolved.font, ask.to_string());
    assert_eq!(unresolved.why.kind, Kind::UnknownName);
    let offered = unresolved.why.expected.as_deref().unwrap_or_default();
    let family = Sources::prefix(&ask.name);
    assert!(offered.contains(&format!("{family}-")), "{offered}");
}

#[test]
fn not_found_messages() {
    let (cache, sources) = families("messages");
    let resolution = resolve(
        &cache,
        &sources,
        vec![
            ask("FixtureSans", 500.0, Slant::Normal),
            ask("FixtureSans-Bold", 400.0, Slant::Normal),
            ask("Inter Variable", 950.0, Slant::Normal),
            ask("Inter Variable", 400.0, Slant::Oblique),
        ],
    );
    let lines: Vec<String> = resolution
        .unresolved
        .iter()
        .map(|face| format!("{}: {}", face.font, face.why))
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

#[test]
fn a_face_some_files_hold_is_found_where_others_are_not() {
    let (cache, sources) = families("partly");
    let resolution = resolve(
        &cache,
        &sources,
        vec![
            ask("FixtureSans", 300.0, Slant::Normal),
            ask("FixtureSans", 500.0, Slant::Normal),
        ],
    );
    assert!(resolution.lock.get("FixtureSans-Light").is_some());
    let fonts: Vec<&str> = resolution
        .unresolved
        .iter()
        .map(|u| u.font.as_str())
        .collect();
    assert_eq!(fonts, ["FixtureSans 500"]);
}

#[test]
fn an_unresolved_face_reports_as_its_text() {
    let unresolved = Unresolved {
        font: "IBM Plex Mono 950".into(),
        why: Diagnostic::new(Kind::Missing, "no such weight").expected("one of its faces"),
    };
    assert_eq!(
        serde_json::to_value(&unresolved).unwrap(),
        serde_json::json!({
            "font": "IBM Plex Mono 950",
            "why": "no such weight; expected one of its faces"
        })
    );
}

/// The fixture's light copy is the fixture under other names and weight.
#[test]
fn the_light_copy_is_a_face_of_the_family() {
    let mut fonts = FontSet::new();
    fonts.add_bytes(light(), "light").unwrap();
    let face = &fonts.faces()[0];
    assert_eq!(
        (
            face.postscript_name.as_str(),
            face.family.as_str(),
            face.weight
        ),
        ("FixtureSans-Light", "FixtureSans", 300.0)
    );
}

#[test]
fn a_weight_the_newest_release_lacks_is_not_looked_for_further_back() {
    let commits = |light: Vec<u8>| {
        vec![
            Commit {
                sha: "newer000000",
                files: vec![("FixtureSans-Black.ttf", FIXTURE.to_vec())],
            },
            Commit {
                sha: "older000000",
                files: vec![("FixtureSans-Light.ttf", light)],
            },
        ]
    };
    let (cache, sources) = offline(
        "lacking",
        &[("FixtureSans", "ofl/fixturesans", commits(light()))],
    );
    let resolution = resolve(
        &cache,
        &sources,
        vec![
            ask("FixtureSans", 900.0, Slant::Normal),
            ask("FixtureSans", 300.0, Slant::Normal),
        ],
    );
    assert_eq!(
        resolution.choices[0].release,
        "google/fonts 2026-01-28 newer00"
    );
    let fonts: Vec<&str> = resolution
        .unresolved
        .iter()
        .map(|u| u.font.as_str())
        .collect();
    assert_eq!(fonts, ["FixtureSans 300"]);
    // A PostScript name no file of the newest release had is looked for further back.
    let resolution = resolve(
        &cache,
        &sources,
        vec![ask("FixtureSans-Light", 400.0, Slant::Normal)],
    );
    assert_eq!(resolution.unresolved, []);
    assert_eq!(
        resolution.choices[0].release,
        "google/fonts 2026-01-27 older00"
    );
}
