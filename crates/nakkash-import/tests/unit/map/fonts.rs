//! Unit tests for `src/map/fonts.rs`: naming a font by its face's own name,
//! substituting a font the import was not given, and reporting both.

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;
use crate::format::Layered;
use crate::map::{Finding, Options, import};
use crate::test_support::sample_project;

/// The sample project imported, its title set in `Inter-Bold`.
fn imported() -> Import {
    import(&sample_project(), &Options::default()).expect("the sample imports")
}

/// One substitution.
fn swap(from: &str, to: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(from.to_owned(), to.to_owned())])
}

#[test]
fn the_import_lists_every_font_with_where_it_is_used() {
    let import = imported();
    let fonts: Vec<(&str, usize)> = import
        .fonts
        .iter()
        .map(|(font, places)| (font.as_str(), places.len()))
        .collect();
    assert_eq!(fonts, [("Inter-Bold", 1)]);
}

#[test]
fn a_substituted_font_is_written_and_reported_where_it_is_used() {
    let mut import = imported();
    let at = import.fonts["Inter-Bold"].clone();
    import
        .substitute_fonts(&swap("Inter-Bold", "InterVariable-Bold"))
        .expect("the scene stays valid");
    assert_eq!(import.json["layers"][1]["font"], "InterVariable-Bold 44");
    let title = &import.document.scene().root.layers[1];
    let nakkash_format::Content::Text(text) = &title.content else {
        panic!("the title is text");
    };
    assert_eq!(text.base.font.family, "InterVariable-Bold");
    let substituted: Vec<Finding> = import
        .mapping
        .unsupported
        .iter()
        .filter(|f| f.what.starts_with("missing fonts"))
        .cloned()
        .collect();
    assert_eq!(
        substituted,
        at.iter()
            .map(|at| Finding {
                at: at.clone(),
                what: "missing fonts, substituted (`Inter-Bold → InterVariable-Bold`)".into(),
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        import.fonts.keys().collect::<Vec<_>>(),
        ["InterVariable-Bold"]
    );
    assert!(import.mapping.to_string().contains(&format!(
        "missing fonts, substituted (`Inter-Bold → InterVariable-Bold`) (1): {}",
        at[0]
    )));
}

#[test]
fn characters_without_a_glyph_are_boxes_and_reported() {
    let mut import = imported();
    let before = import.json.clone();
    import.box_missing_glyphs(|_, _| Vec::new()).expect("valid");
    assert_eq!(import.json, before);
    let many: Vec<char> = ('ก'..='ท').collect();
    let first: String = many[..16].iter().collect();
    import
        .box_missing_glyphs(|_, layer| match layer.to_string().as_str() {
            "title" => many.clone(),
            other => panic!("only the title is text, not {other}"),
        })
        .expect("valid");
    assert_eq!(import.json["layers"][1]["style"]["missing-glyphs"], "box");
    let finding = import.mapping.unsupported.last().expect("a finding");
    assert_eq!(finding.at, "title");
    assert_eq!(
        finding.what,
        format!("characters its font has no glyph for, drawn as boxes (`{first}` and 7 more)")
    );
}

#[test]
fn a_font_the_scene_does_not_use_or_keeps_changes_nothing() {
    let before = imported();
    for substitutes in [
        swap("Other-Bold", "InterVariable-Bold"),
        swap("Inter-Bold", "Inter-Bold"),
    ] {
        let mut import = imported();
        import.substitute_fonts(&substitutes).expect("valid");
        assert_eq!(import.json, before.json);
        assert_eq!(import.mapping, before.mapping);
        import.rename_fonts(&substitutes).expect("valid");
        assert_eq!(import.json, before.json);
        assert_eq!(import.mapping, before.mapping);
    }
}

#[test]
fn a_font_named_by_another_name_of_its_face_is_renamed_and_listed_not_counted() {
    let mut import = imported();
    let unsupported = import.mapping.unsupported.clone();
    import
        .rename_fonts(&swap("Inter-Bold", "InterVariable-Bold"))
        .expect("the scene stays valid");
    assert_eq!(import.json["layers"][1]["font"], "InterVariable-Bold 44");
    let title = &import.document.scene().root.layers[1];
    let nakkash_format::Content::Text(text) = &title.content else {
        panic!("the title is text");
    };
    assert_eq!(text.base.font.family, "InterVariable-Bold");
    assert_eq!(import.mapping.unsupported, unsupported);
    assert_eq!(
        import.mapping.renamed_fonts,
        swap("Inter-Bold", "InterVariable-Bold")
    );
    assert_eq!(
        import.fonts.keys().collect::<Vec<_>>(),
        ["InterVariable-Bold"]
    );
    assert!(import.mapping.to_string().contains(
        "  fonts under another name of their face: `Inter-Bold` is `InterVariable-Bold`\n"
    ));
    let json = serde_json::to_value(&import.mapping).expect("a report");
    assert_eq!(json["renamed_fonts"]["Inter-Bold"], "InterVariable-Bold");
}

#[test]
fn a_report_without_renamed_fonts_leaves_them_out() {
    let json = serde_json::to_value(&imported().mapping).expect("a report");
    assert!(json.get("renamed_fonts").is_none());
    assert!(!imported().mapping.to_string().contains("another name"));
}

/// `layer` once a face stands in for its font `missing`.
fn outlines_after(layer: Json, missing: &str) -> Json {
    let mut layer = layer;
    outlines_in_layer(&mut layer, &BTreeMap::from([(missing, "Stand-In")]));
    layer
}

#[test]
fn a_stand_in_is_not_drawn_in_the_missing_fonts_outline_format() {
    let mut import = imported();
    assert_eq!(import.json["layers"][1]["style"]["outlines"], "truetype");
    let mut renamed = imported();
    renamed
        .rename_fonts(&swap("Inter-Bold", "InterVariable-Bold"))
        .expect("valid");
    assert_eq!(renamed.json["layers"][1]["style"]["outlines"], "truetype");
    import
        .substitute_fonts(&swap("Inter-Bold", "InterVariable-Bold"))
        .expect("valid");
    assert_eq!(import.json["layers"][1]["style"]["outlines"], Json::Null);
}

#[test]
fn each_run_keeps_the_outline_format_of_its_own_font() {
    let layer = json!({
        "font": "Gone 40", "style": {"outlines": "cff"},
        "runs": [
            {"range": [0, 1], "tracking": 5},
            {"range": [1, 2], "font": "Kept 40"},
            {"range": [2, 3], "font": "Kept 40", "outlines": "truetype"},
        ],
    });
    assert_eq!(
        outlines_after(layer.clone(), "Gone"),
        json!({
            "font": "Gone 40",
            "runs": [
                {"range": [0, 1], "tracking": 5},
                {"range": [1, 2], "font": "Kept 40", "outlines": "cff"},
                {"range": [2, 3], "font": "Kept 40", "outlines": "truetype"},
            ],
        })
    );
    assert_eq!(
        outlines_after(layer, "Kept"),
        json!({
            "font": "Gone 40", "style": {"outlines": "cff"},
            "runs": [
                {"range": [0, 1], "tracking": 5},
                {"range": [1, 2], "font": "Kept 40", "outlines": "font"},
                {"range": [2, 3], "font": "Kept 40", "outlines": "font"},
            ],
        })
    );
}

#[test]
fn a_size_given_by_the_line_is_made_the_fonts_em_once_the_font_is_known() {
    let project = sample_project();
    let mut import = Layered {
        text_size: TextSize::Line,
        embedded: std::borrow::Cow::Borrowed(&[]),
        effects: crate::format::EffectSpace::Placed,
        ..Layered::of(&project)
    }
    .import(&Options::default())
    .expect("the sample imports");
    let title = |import: &Import| import.json["layers"][1].clone();
    let [before, tracking] = [title(&import)["font"].clone(), json!(20)];
    assert_eq!(before, "Inter-Bold 44");
    import.json["layers"][1]["style"]["tracking"] = tracking;
    import.json["layers"][1]["runs"] = json!([
        { "range": [0, 1], "font": "Tall 60", "tracking": 10 },
        { "range": [1, 2], "tracking": 40 },
        { "range": [2, 3], "font": "Unknown 60", "tracking": 40 },
    ]);
    let line = |name: &str| match name {
        "Inter-Bold" => Some(Line {
            ascent: 0.85,
            descent: 0.25,
        }),
        "Tall" => Some(Line {
            ascent: 1.0,
            descent: 0.5,
        }),
        _ => None,
    };
    import.size_by_line(line).expect("the scene stays valid");
    let sized = title(&import);
    assert_eq!(sized["font"], "Inter-Bold 40");
    assert_eq!(sized["style"]["tracking"], 22);
    assert_eq!(
        sized["runs"],
        json!([
            { "range": [0, 1], "font": "Tall 40", "tracking": 15 },
            { "range": [1, 2], "tracking": 44 },
            { "range": [2, 3], "font": "Unknown 60", "tracking": 40 },
        ])
    );
    // Sizes are ems now.
    import.size_by_line(line).expect("nothing to do");
    assert_eq!(title(&import), sized);
}

#[test]
fn a_size_that_is_the_fonts_em_stays() {
    let mut import = imported();
    let before = import.json.clone();
    import
        .size_by_line(|_| {
            Some(Line {
                ascent: 1.0,
                descent: 1.0,
            })
        })
        .expect("nothing to do");
    assert_eq!(import.json, before);
}

#[test]
fn a_text_that_hangs_by_the_top_of_its_line_is_moved_as_its_font_says() {
    let hung = |by: f64, whole: bool, line: fn(&str) -> Option<Line>| {
        let mut import = imported();
        import.text_size = TextSize::Line;
        let title = import.json["layers"][1]["id"].as_str().expect("an id");
        let title: Id = title.parse().expect("an id");
        import.json["layers"][1]["font"] = json!("Inter-Bold 44");
        import.json["layers"][1]["anchor"] = json!([3, 10]);
        import.hung = [(
            Address::written(None, title),
            Hang {
                by,
                whole,
                moves: false,
                round: false,
                aside: 0.0,
            },
        )]
        .into();
        import.size_by_line(line).expect("the scene stays valid");
        // What is measured of it is told how far its anchor was moved.
        let anchor = &import.json["layers"][1]["anchor"];
        let down = anchor[1].as_f64().expect("a number") - 10.0;
        let settled = import.settled.values().next().expect("one that moved");
        assert!(settled[0] == 0.0 && (settled[1] - down).abs() < 1e-9);
        anchor.clone()
    };
    let known = |_: &str| {
        Some(Line {
            ascent: 0.85,
            descent: 0.25,
        })
    };
    // An em, 40 px, less the quarter of it below the foot.
    assert_eq!(hung(1.0, false, known), json!([3, -20]));
    assert_eq!(hung(0.5, false, known), json!([3, -5]));
    // The same quarter in a line of 1.2 where the font is not at hand.
    assert_eq!(hung(1.0, false, |_| None), json!([3, -17.5]));
    // By the whole of its lines, from their top or their bottom.
    assert_eq!(hung(1.0, true, known), json!([3, -24]));
    assert_eq!(hung(0.0, true, known), json!([3, 20]));
}

#[test]
fn a_circle_is_as_much_smaller_as_the_text_hangs_inside_it() {
    let mut layer = json!({
        "mask": [{"mask": "M0,40 C-20,40 -40,20 -40,0", "id": "ring", "mode": "none"}],
        "style": {"path": "ring", "path-margins": [10, 0]},
    });
    let layer = layer.as_object_mut().expect("a layer");
    assert!(drawn_in(layer, 10.0));
    assert_eq!(
        layer["mask"][0]["mask"],
        json!("M0,30 C-15,30 -30,15 -30,0")
    );
    assert_eq!(layer["style"]["path-margins"], json!([7.5, 0]));
    // Not past its own middle, nor where nothing is drawn around.
    assert!(!drawn_in(layer, 30.0));
    layer.remove("mask");
    assert!(!drawn_in(layer, 1.0));
}

#[test]
fn what_a_text_hangs_by_moves_it_as_its_font_says() {
    let keys = |down: f64| json!([{"t": 0, "v": [0, 0]}, {"t": "1s", "v": [0, down]}]);
    let mut layer = json!({"animate": [
        {"animator": [], "anim": {"position": keys(7.0)}},
        {"animator": [], "anim": {"position": keys(50.0)}},
    ]});
    let layer = layer.as_object_mut().expect("a layer");
    hang_by(layer, 0.8);
    // Only the last of what moves it.
    assert_eq!(layer["animate"][0]["anim"]["position"], keys(7.0));
    assert_eq!(layer["animate"][1]["anim"]["position"][1]["v"][1], 40.0);
}
