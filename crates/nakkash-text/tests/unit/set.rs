//! Unit tests for `src/set.rs`.

use std::path::PathBuf;

use nakkash_format::Kind;
use rstest::rstest;

use super::*;
use crate::test_support::with_names;

/// A fresh, empty folder under the system's temporary folder.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-text-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[rstest]
#[case::postscript(FontQuery::PostScript("InterVariable-Bold".into()), "InterVariable-Bold")]
#[case::family(
    FontQuery::Family { family: "Inter Variable".into(), weight: 700.0, slant: Slant::Normal },
    "InterVariable-Bold"
)]
#[case::family_any_case(
    FontQuery::Family { family: "inter variable".into(), weight: 300.0, slant: Slant::Italic },
    "InterVariableItalic-Light"
)]
fn finds_a_face_by_name_or_family(#[case] query: FontQuery, #[case] expected: &str) {
    assert_eq!(
        FontSet::builtin().find(&query).unwrap().postscript_name,
        expected
    );
}

#[rstest]
#[case::postscript(FontQuery::PostScript("Inter-Bold".into()))]
#[case::weight(FontQuery::Family { family: "Inter Variable".into(), weight: 650.0, slant: Slant::Normal })]
#[case::slant(FontQuery::Family { family: "Inter Variable".into(), weight: 400.0, slant: Slant::Oblique })]
#[case::empty_set(FontQuery::PostScript("InterVariable".into()))]
fn a_face_that_is_not_there_is_never_replaced(#[case] query: FontQuery) {
    let set = match &query {
        FontQuery::PostScript(name) if name == "InterVariable" => FontSet::new(),
        _ => FontSet::builtin(),
    };
    let error = set.find(&query).unwrap_err();
    assert_eq!(error.kind, Kind::UnknownName);
    assert!(error.message.contains(&query.to_string()));
}

#[test]
fn queries_print_as_their_parts() {
    let query = FontQuery::Family {
        family: "Lato".into(),
        weight: 900.0,
        slant: Slant::Italic,
    };
    assert_eq!(query.to_string(), "Lato 900 Italic");
    assert_eq!(
        FontQuery::PostScript("Lato-Black".into()).to_string(),
        "Lato-Black"
    );
}

#[test]
fn the_builtin_set_is_inter() {
    let set = FontSet::builtin();
    assert_eq!(set.faces().len(), 18);
    let mut own = FontSet::new();
    assert_eq!(
        own.add_bytes(BUILTIN[1].1.to_vec(), BUILTIN[1].0).unwrap(),
        9
    );
    assert_eq!(
        own.position(&FontQuery::PostScript("InterVariableItalic".into()))
            .unwrap(),
        3
    );
}

#[test]
fn a_folder_adds_its_fonts_in_path_order() {
    let dir = scratch("folder");
    std::fs::create_dir_all(dir.join("b")).unwrap();
    std::fs::write(dir.join("b/upright.TTF"), BUILTIN[0].1).unwrap();
    std::fs::write(dir.join("a-italic.ttf"), BUILTIN[1].1).unwrap();
    std::fs::write(dir.join("readme.txt"), "not a font").unwrap();
    std::fs::write(dir.join("noextension"), "not a font").unwrap();
    let mut set = FontSet::new();
    assert_eq!(set.add_folder(&dir).unwrap(), 18);
    assert_eq!(set.faces()[0].postscript_name, "InterVariableItalic-Thin");
    assert_eq!(set.faces()[9].postscript_name, "InterVariable-Thin");
    std::fs::write(dir.join("broken.otf"), "not a font").unwrap();
    let error = FontSet::new().add_folder(&dir).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_cannot_be_read_is_an_io_error() {
    let dir = scratch("missing");
    let mut set = FontSet::new();
    assert_eq!(
        set.add_file(&dir.join("gone.ttf")).unwrap_err().kind,
        Kind::Io
    );
    assert_eq!(
        set.add_folder(&dir.join("gone")).unwrap_err().kind,
        Kind::Io
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[rstest]
#[case("a.ttf", true)]
#[case("a.OTF", true)]
#[case("a.ttc", true)]
#[case("a.otc", true)]
#[case("a.woff2", false)]
#[case("ttf", false)]
fn font_files_are_known_by_extension(#[case] path: &str, #[case] font: bool) {
    assert_eq!(is_font_file(Path::new(path)), font);
}

/// A set of the fixture under each of `faces`, a PostScript name and a
/// family with `Regular` legacy style each, in that order.
fn named_set(faces: &[(&str, &str)]) -> FontSet {
    let mut set = FontSet::new();
    for (postscript, family) in faces {
        let bytes = with_names(&[(1, family), (2, "Regular"), (6, postscript)]);
        set.add_bytes(bytes, postscript).expect("a font");
    }
    set
}

#[rstest]
#[case::exactly("BrandSans-Regular", Some("BrandSans-Regular"))]
#[case::in_another_case("brandsans-regular", Some("BrandSans-Regular"))]
#[case::by_its_family("BrandSans", Some("BrandSans-Regular"))]
#[case::another_style("BrandSans-Bold", None)]
#[case::another_family("OtherSans", None)]
fn a_face_is_named_by_its_own_names(#[case] name: &str, #[case] face: Option<&str>) {
    let set = named_set(&[("BrandSans-Regular", "Brand Sans")]);
    assert_eq!(set.named(name).map(|f| f.postscript_name.as_str()), face);
}

#[test]
fn a_postscript_name_wins_over_an_earlier_face_that_answers_to_it() {
    let set = named_set(&[
        ("BrandSans-Regular", "Brand Sans"),
        ("Brand-Sans", "Brand Sans Old"),
        ("BrandSans", "Brand Sans Legacy"),
    ]);
    assert_eq!(set.named("BrandSans").unwrap().family, "Brand Sans Legacy");
    // Of the faces that only answer to a name, the first added.
    assert_eq!(
        set.named("brand sans").unwrap().postscript_name,
        "BrandSans-Regular"
    );
}

#[rstest]
#[case::by_postscript_name_at_any_weight(
    "InterVariable-Bold",
    100.0,
    Slant::Normal,
    "InterVariable-Bold"
)]
#[case::by_family_weight_and_slant("Inter Variable", 500.0, Slant::Normal, "InterVariable-Medium")]
#[case::italic("inter variable", 900.0, Slant::Italic, "InterVariableItalic-Black")]
fn a_lookup_finds_the_face_a_render_sets(
    #[case] name: &str,
    #[case] weight: f32,
    #[case] slant: Slant,
    #[case] face: &str,
) {
    let set = FontSet::builtin();
    let ask = FontAsk {
        name: name.into(),
        weight,
        slant,
    };
    let found = set.lookup(&ask).unwrap();
    assert_eq!(set.faces()[found].postscript_name, face);
    assert_eq!(found, set.position(&ask.query(&set)).unwrap());
}

#[test]
fn faces_added_from_another_set_come_after_the_ones_there_are() {
    let mut set = named_set(&[("BrandSans-Black", "Brand Sans")]);
    set.extend(FontSet::builtin().faces().iter().cloned());
    assert_eq!(set.faces().len(), 19);
    assert_eq!(set.faces()[0].postscript_name, "BrandSans-Black");
    assert_eq!(set.faces()[1].postscript_name, "InterVariable-Thin");
}

#[rstest]
#[case::a_weight_the_family_lacks("Inter Variable", 950.0, Slant::Normal)]
#[case::a_slant_the_family_lacks("Inter Variable", 400.0, Slant::Oblique)]
#[case::a_static_family("Brand Sans", 400.0, Slant::Normal)]
fn a_family_without_the_face_lists_its_faces(
    #[case] family: &str,
    #[case] weight: f32,
    #[case] slant: Slant,
) {
    let mut set = named_set(&[("BrandSans-Black", "Brand Sans")]);
    set.extend(FontSet::builtin().faces().iter().cloned());
    let error = set
        .lookup(&FontAsk {
            name: family.into(),
            weight,
            slant,
        })
        .unwrap_err();
    assert_eq!(error.kind, Kind::UnknownName);
    let expected = error.expected.as_deref().unwrap_or_default();
    let others = set
        .faces()
        .iter()
        .filter(|f| !f.family.eq_ignore_ascii_case(family));
    for face in others {
        assert!(!expected.contains(&face.postscript_name), "{expected}");
    }
}

#[test]
fn lookup_error_messages() {
    let mut set = named_set(&[("BrandSans-Black", "Brand Sans")]);
    set.extend(FontSet::builtin().faces().iter().cloned());
    let ask = |name: &str, weight: f32, slant: Slant| FontAsk {
        name: name.into(),
        weight,
        slant,
    };
    let report: Vec<String> = [
        ("a static family", ask("Brand Sans", 500.0, Slant::Normal)),
        (
            "a variable family",
            ask("Inter Variable", 950.0, Slant::Normal),
        ),
        ("a slant", ask("Inter Variable", 400.0, Slant::Oblique)),
        ("no such family", ask("Nope Sans", 400.0, Slant::Normal)),
    ]
    .iter()
    .map(|(case, ask)| format!("{case}: {}", set.lookup(ask).unwrap_err()))
    .collect();
    insta::assert_snapshot!(report.join("\n"));
}

#[rstest]
#[case::its_family("Inter Variable", true)]
#[case::in_another_case("INTER VARIABLE", true)]
#[case::without_its_space("InterVariable", true)]
#[case::no_name("", false)]
#[case::a_postscript_name("InterVariable-Bold", false)]
#[case::another_family("Inter", false)]
fn a_set_knows_its_families(#[case] family: &str, #[case] has: bool) {
    assert_eq!(FontSet::builtin().has_family(family), has);
}
