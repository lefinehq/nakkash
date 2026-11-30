//! Unit tests for `src/fetch/releases.rs`: listings, the files that may hold
//! each face asked for, and download addresses.

use nakkash_text::Slant;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

fn file(path: &str) -> RemoteFile {
    RemoteFile {
        path: path.into(),
        sha256: None,
        postscript: None,
    }
}

fn ask(name: &str, weight: f32) -> FontAsk {
    FontAsk {
        name: name.into(),
        weight,
        slant: Slant::Normal,
    }
}

/// The paths of each flavour's files, ask by ask.
fn paths(picks: &[Pick]) -> Vec<Vec<(usize, Vec<String>)>> {
    picks
        .iter()
        .map(|pick| {
            pick.iter()
                .map(|(i, files)| (*i, files.iter().map(|f| f.path.clone()).collect()))
                .collect()
        })
        .collect()
}

#[test]
fn reads_the_files_of_a_metadata_file() {
    let text = r#"name: "Montserrat"
fonts {
  name: "Montserrat"
  filename: "Montserrat[wght].ttf"
  post_script_name: "Montserrat-Thin"
}
fonts {
  filename: "Montserrat-Italic[wght].ttf"
  post_script_name: "Montserrat-ThinItalic"
}
axes {
  tag: "wght"
}
source {
  files {
    filename: "not-a-font"
  }
}
"#;
    assert_eq!(
        metadata_files(text),
        [
            (
                "Montserrat[wght].ttf".into(),
                Some("Montserrat-Thin".into())
            ),
            (
                "Montserrat-Italic[wght].ttf".into(),
                Some("Montserrat-ThinItalic".into())
            ),
        ]
    );
}

#[test]
fn a_flavour_offers_the_files_named_for_each_postscript_name() {
    let files = [
        file("otf/Montserrat-ExtraBold.otf"),
        file("otf/Montserrat-Medium.otf"),
        file("ttf/Montserrat-ExtraBold.ttf"),
        file("variable/Montserrat[wght].ttf"),
        file("variable/Montserrat-Italic[wght].ttf"),
    ];
    let asks = [
        ask("Montserrat-ExtraBold", 400.0),
        ask("Montserrat-MediumItalic", 400.0),
    ];
    let s = |p: &str| p.to_owned();
    assert_eq!(
        paths(&Release::candidates(&files, &asks)),
        [
            vec![(0, vec![s("otf/Montserrat-ExtraBold.otf")])],
            vec![(0, vec![s("ttf/Montserrat-ExtraBold.ttf")])],
            vec![
                (0, vec![s("variable/Montserrat[wght].ttf")]),
                (1, vec![s("variable/Montserrat-Italic[wght].ttf")]),
            ],
        ]
    );
}

#[test]
fn a_family_asks_for_every_file_of_it_statics_first_in_path_order() {
    let files = [
        file("ofl/plex/IBMPlexMono[wght].ttf"),
        file("ofl/plex/IBMPlexMono-Medium.ttf"),
        file("ofl/plex/IBMPlexMono-Bold.ttf"),
        file("ofl/plex/IBMPlexSans-Medium.ttf"),
    ];
    let s = |p: &str| p.to_owned();
    assert_eq!(
        paths(&Release::candidates(&files, &[ask("IBM Plex Mono", 500.0)])),
        [vec![(
            0,
            vec![
                s("ofl/plex/IBMPlexMono-Bold.ttf"),
                s("ofl/plex/IBMPlexMono-Medium.ttf"),
                s("ofl/plex/IBMPlexMono[wght].ttf"),
            ]
        )]]
    );
}

#[rstest]
#[case::static_file("IBMPlexMono-Medium.ttf", "IBM Plex Mono", true)]
#[case::another_family("IBMPlexSans-Medium.ttf", "IBM Plex Mono", false)]
#[case::variable("JetBrainsMono[wght].ttf", "JetBrains Mono", true)]
#[case::variable_italic("Inter-Italic[opsz,wght].ttf", "Inter", true)]
#[case::variable_mark("InterVariable.ttf", "Inter", true)]
#[case::variable_mark_in_the_family("InterVariable[opsz,wght].ttf", "Inter Variable", true)]
#[case::variable_mark_alone("folder/Variable.ttf", "", false)]
#[case::in_another_case("lato-black.ttf", "Lato", true)]
fn a_file_name_says_its_family(#[case] path: &str, #[case] family: &str, #[case] of: bool) {
    assert_eq!(file(path).is_of(family), of);
}

#[test]
fn a_family_offers_the_files_of_its_first_flavour() {
    let files = [
        file("ttf/Lato-Black.ttf"),
        file("otf/Lato-Regular.otf"),
        file("otf/Lato-Black.otf"),
        file("otf/Other-Black.otf"),
    ];
    let offered: Vec<String> = Release::family_files(&files, "Lato")
        .into_iter()
        .map(|f| f.path)
        .collect();
    assert_eq!(offered, ["otf/Lato-Black.otf", "otf/Lato-Regular.otf"]);
    assert!(Release::family_files(&files, "Nope").is_empty());
}

#[test]
fn urls_escape_what_paths_may_hold() {
    let origin = |repository: &str, reference: &str, path: &str| Origin {
        repository: repository.into(),
        reference: reference.into(),
        path: path.into(),
    };
    assert_eq!(
        url(&origin(
            "google/fonts",
            "abc",
            "ofl/montserrat/Montserrat[wght].ttf"
        )),
        "https://raw.githubusercontent.com/google/fonts/abc/ofl/montserrat/Montserrat%5Bwght%5D.ttf"
    );
    assert_eq!(
        url(&origin(
            "JulietaUla/Montserrat",
            "v3.100",
            "otf/Montserrat-ExtraBold.otf"
        )),
        "https://raw.githubusercontent.com/JulietaUla/Montserrat/v3.100/otf/Montserrat-ExtraBold.otf"
    );
}
