//! Unit tests for `src/import.rs`.

use tracing_subscriber::layer::SubscriberExt;

use super::*;
use crate::Kind;
use crate::telemetry::timing::Timings;
use crate::test_support::with_subscriber;

/// A chunk with `tag` and `body` (of even length).
fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len()).expect("a small body");
    [tag.as_slice(), &size.to_be_bytes(), body].concat()
}

/// The smallest project: a file version and an empty root folder.
fn empty_project() -> Vec<u8> {
    let head = chunk(
        b"head",
        &[0, 94, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    let fold = chunk(b"LIST", b"Fold");
    chunk(b"RIFX", &[b"Egg!".as_slice(), &head, &fold].concat())
}

/// A file holding `bytes` in a fresh directory of its own.
fn scratch_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-engine-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    let path = dir.join("project.aep");
    fs::write(&path, bytes).expect("write project");
    path
}

#[test]
fn reads_a_project_in_the_read_and_decode_steps() {
    let path = scratch_file("import", &empty_project());
    let timings = Timings::default();
    let project = with_subscriber(tracing_subscriber::registry().with(timings.layer()), || {
        import(&path)
    })
    .expect("a project");
    assert_eq!(project.version.to_string(), "94.9");
    assert!(project.items.is_empty());
    let steps: Vec<String> = timings.steps().into_iter().map(|(name, _)| name).collect();
    assert_eq!(steps, ["read", "decode"]);
}

#[test]
fn reports_a_missing_file_and_a_file_that_is_not_a_project() {
    let missing = import("/no/such/project.aep").unwrap_err();
    assert_eq!(missing.kind, Kind::Io);
    let path = scratch_file("not-a-project", b"{\"nakkash\":1}");
    let error = import(&path).unwrap_err();
    assert_eq!(
        (error.kind, error.expected.as_deref()),
        (
            Kind::Invalid,
            Some(
                "one of these: `.aep`, `.drp`, `.drfx`, `.mogrt`, `.prproj`, `.fcpxml`, `.motn`, `.moti`, \
                 `.moef`, `.motr`, `.comp`, `.setting`, `.lottie`, `.json`"
            )
        )
    );
}

/// A committed fixture whose one text layer is set in `BritannicBold`, a
/// font the tests are not given.
const TEXT_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-import/tests/fixtures/Property-01.aep"
);

/// The fixture's first composition imported, without substitutes.
fn imported_text() -> Import {
    let project = import(TEXT_FIXTURE).expect("the fixture decodes");
    let comp = project.items.iter().find_map(|item| match item.kind {
        nakkash_import::ItemKind::Composition(_) => Some(item.name.clone()),
        _ => None,
    });
    let options = Options {
        comp,
        fonts: Vec::new(),
        ..Default::default()
    };
    import_scene(TEXT_FIXTURE, &options, None).expect("the fixture imports")
}

#[test]
fn a_missing_font_is_substituted_reported_and_drawn() {
    let mut import = imported_text();
    let unset = nakkash_format::write_document(&import.json)
        .parse::<crate::Session>()
        .expect("a scene")
        .check()
        .unwrap_err();
    assert_eq!(unset.kind, Kind::UnknownName);
    substitute_fonts(&mut import, &FontSet::builtin()).expect("substituted");
    let layer = import.json["layers"]
        .as_array()
        .and_then(|layers| layers.iter().find(|l| l["text"].is_string()))
        .expect("a text layer");
    assert_eq!(layer["font"], "InterVariable-Bold 185");
    let what: Vec<&str> = import
        .mapping
        .unsupported
        .iter()
        .map(|finding| finding.what.as_str())
        .collect();
    assert_eq!(
        what,
        ["missing fonts, substituted (`BritannicBold → InterVariable-Bold`)"]
    );
    let session: crate::Session = nakkash_format::write_document(&import.json)
        .parse()
        .expect("a scene");
    session.check().expect("the text is set");
}

#[test]
fn a_font_the_set_has_is_kept() {
    let mut import = imported_text();
    let mut fonts = FontSet::builtin();
    fonts
        .add_bytes(
            include_bytes!("../../../nakkash-raster/tests/fixtures/FixtureSans-Black.ttf").to_vec(),
            "fixture",
        )
        .expect("a font");
    import
        .substitute_fonts(&BTreeMap::from([(
            "BritannicBold".to_owned(),
            "FixtureSans-Black".to_owned(),
        )]))
        .expect("substituted");
    let before = import.json.clone();
    substitute_fonts(&mut import, &fonts).expect("nothing to do");
    assert_eq!(import.json, before);
}

#[test]
fn a_font_named_by_another_name_of_a_face_is_renamed_not_substituted() {
    let mut import = imported_text();
    let mut fonts = FontSet::builtin();
    fonts
        .add_bytes(
            include_bytes!("../../../nakkash-raster/tests/fixtures/FixtureSans-Black.ttf").to_vec(),
            "fixture",
        )
        .expect("a font");
    // The project's font as an earlier build of the fixture might name it.
    import
        .rename_fonts(&BTreeMap::from([(
            "BritannicBold".to_owned(),
            "FixtureSans-black".to_owned(),
        )]))
        .expect("renamed");
    import.mapping.renamed_fonts.clear();
    substitute_fonts(&mut import, &fonts).expect("renamed");
    let layer = import.json["layers"]
        .as_array()
        .and_then(|layers| layers.iter().find(|l| l["text"].is_string()))
        .expect("a text layer");
    assert_eq!(layer["font"], "FixtureSans-Black 185");
    assert!(import.mapping.unsupported.is_empty());
    assert_eq!(
        import.mapping.renamed_fonts,
        BTreeMap::from([(
            "FixtureSans-black".to_owned(),
            "FixtureSans-Black".to_owned()
        )])
    );
}

/// A committed fixture with one still footage layer, `Heart-80.png`, whose
/// stored path is on its author's machine, under `…/assets/Images/`.
const FOOTAGE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-import/tests/fixtures/Benchmark.aep"
);

/// The footage fixture copied into a fresh folder, with an 80x80 picture
/// at each of `pictures` beside it; returns the copy's path.
fn footage_project(name: &str, pictures: &[&str]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-engine-footage-import-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let project = dir.join("template/Benchmark.aep");
    fs::create_dir_all(project.parent().unwrap()).expect("create the project folder");
    fs::copy(FOOTAGE_FIXTURE, &project).expect("copy the fixture");
    let png = nakkash_raster::Image::new(80, 80, [200, 20, 60, 255].repeat(80 * 80))
        .unwrap()
        .to_png()
        .unwrap();
    for picture in pictures {
        let path = project.with_file_name(picture);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &png).unwrap();
    }
    project
}

/// The imported layer whose id is `id`.
fn layer<'j>(import: &'j Import, id: &str) -> &'j serde_json::Value {
    import.json["layers"]
        .as_array()
        .and_then(|layers| layers.iter().find(|l| l["id"] == id))
        .expect("the layer")
}

/// Options that leave the slots of D77 out, so the footage is written as
/// mapped.
fn plain() -> Options {
    Options {
        plain: true,
        ..Options::default()
    }
}

#[test]
fn still_footage_found_beside_the_project_becomes_an_image_layer() {
    // A copy elsewhere shares less of the stored path, so it loses.
    let project = footage_project("found", &["Images/Heart-80.png", "spare/Heart-80.png"]);
    let scene = project
        .parent()
        .unwrap()
        .with_file_name("out")
        .join("scene.json");
    fs::create_dir_all(scene.parent().unwrap()).unwrap();
    let mut import = import_scene(&project, &plain(), Some(&scene)).expect("imports");
    let heart = layer(&import, "heart-80-png");
    assert_eq!(heart["image"], "../template/Images/Heart-80.png");
    assert_eq!(heart["box"], serde_json::json!([80, 80]));
    assert!(heart.get("pivot").is_none());
    assert_eq!(import.mapping.counts["footage: image"].mapped, 1);
    assert!(
        import
            .mapping
            .unsupported
            .iter()
            .all(|finding| !finding.what.contains("footage")),
        "{:?}",
        import.mapping.unsupported
    );
    // Saved where it was meant to be, the scene draws the picture.
    substitute_fonts(&mut import, &FontSet::builtin()).expect("substituted");
    fs::write(&scene, nakkash_format::write_document(&import.json)).unwrap();
    let session = crate::Session::open(&scene).expect("a scene");
    let frame = session.display_list(0.0).expect("a frame");
    let drawn = frame.nodes.iter().any(|node| {
        matches!(node, nakkash_raster::Node::Layer(layer)
            if matches!(layer.children.as_slice(), [nakkash_raster::Node::Image(image)]
                if (image.picture.width(), image.picture.height()) == (80, 80)))
    });
    assert!(drawn, "{frame:?}");
}

#[test]
fn still_footage_that_cannot_be_found_is_reported_with_its_file() {
    let project = footage_project("missing", &[]);
    let import = import_scene(&project, &plain(), None).expect("imports");
    // An image layer with no file yet, its box kept for one a variant gives.
    let heart = layer(&import, "heart-80-png");
    assert_eq!(heart["image"], serde_json::Value::Null, "{heart}");
    assert_eq!(heart["box"], serde_json::json!([80, 80]));
    let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
    assert!(
        what.contains(&"image footage it cannot find (drawn as nothing)"),
        "{what:?}"
    );
    // The report names the file to look for, whatever became of it.
    let lost: Vec<_> = import
        .mapping
        .media
        .iter()
        .filter(|media| media.why.is_some())
        .collect();
    let [heart, ..] = lost.as_slice() else {
        panic!("{:?}", import.mapping.media)
    };
    let path = heart.path.as_deref().expect("a stored path");
    assert!(path.ends_with("Heart-80.png"), "{path}");
    assert_eq!((heart.size, &heart.file), (Some([80, 80]), &None));
    let line = format!("{path} (image, 80x80): image footage it cannot find");
    let printed = import.mapping.to_string();
    assert!(printed.contains(&line), "{printed}");
}

#[test]
fn vector_footage_becomes_an_image_layer_reporting_what_it_cannot_draw() {
    // The fixture's 80x80 still, as vector footage under its picture's name.
    let project = footage_project("vector", &[]);
    let file = project.with_file_name("Images/Heart-80.png");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let heart = crate::test_support::pdf(
        80,
        80,
        "",
        "/ExtGState << /G0 << /OP true >> >>",
        "/G0 gs 1 0 0 rg 10 10 60 60 re f",
    );
    fs::write(&file, heart).unwrap();
    let import = import_scene(&project, &plain(), None).expect("imports");
    let layer = layer(&import, "heart-80-png");
    assert!(layer["image"].as_str().unwrap().ends_with("Heart-80.png"));
    assert_eq!(layer["box"], serde_json::json!([80, 80]));
    // The page is the footage's size: no crop, and drawn into a picture.
    assert!(layer.get("crop").is_none() && layer.get("continuous").is_none());
    let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
    assert!(
        what.contains(&"vector footage: overprinting (drawn as if off)"),
        "{what:?}"
    );
}

#[test]
fn vector_footage_that_cannot_be_read_is_reported_by_its_format() {
    let project = footage_project("vector-broken", &[]);
    let file = project.with_file_name("Images/Heart-80.png");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "%PDF-1.7\nno objects").unwrap();
    let import = import_scene(&project, &plain(), None).expect("imports");
    assert_eq!(
        layer(&import, "heart-80-png")["image"],
        serde_json::Value::Null
    );
    let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
    assert!(
        what.contains(&"vector footage in PDF it cannot read (drawn as nothing)"),
        "{what:?}"
    );
}

/// An import of the scene `json`, as the map writes one.
fn import_of(json: &str) -> Import {
    let json: serde_json::Value = serde_json::from_str(json).expect("json");
    Import {
        document: nakkash_format::parse_document(&json.to_string()).expect("a scene"),
        json,
        mapping: nakkash_import::map::Mapping::default(),
        texts: Vec::new(),
        fonts: std::collections::BTreeMap::new(),
        text_size: nakkash_import::format::TextSize::Em,
        sources: nakkash_import::map::Sources::default(),
        unmeasured: Vec::new(),
        embedded: Vec::new(),
        hung: std::collections::BTreeMap::new(),
        aside: Default::default(),
        settled: Default::default(),
    }
}

/// An ask for layer `layer` of the comp with item id 1, at `time`.
fn unmeasured(layer: u32, time: f64, at: Option<&str>, settled: bool) -> Unmeasured {
    Unmeasured {
        ask: nakkash_import::bake::Ask {
            comp: 1,
            layer,
            time,
            extents: false,
        },
        layer: at.map(|id| nakkash_format::Address::written(Some("card"), id.parse().unwrap())),
        settled,
    }
}

#[test]
fn a_pass_measures_settled_layers_first() {
    let asks = [
        unmeasured(1, 0.0, Some("a"), false),
        unmeasured(2, 0.0, Some("b"), true),
    ];
    let picked: Vec<u32> = to_measure(&asks).iter().map(|u| u.ask.layer).collect();
    assert_eq!(picked, [2]);
    let picked: Vec<u32> = to_measure(&asks[..1]).iter().map(|u| u.ask.layer).collect();
    assert_eq!(picked, [1], "when none has settled, each as it draws now");
}

#[test]
fn rectangles_are_measured_in_the_scene_the_import_wrote() {
    let import = import_of(
        r#"{"nakkash":1,"dur":"1s","fps":10,
            "comps":{"card":{"size":"200x100","dur":"1s","layers":[
              {"id":"title","text":"Hey"},{"id":"plate","rect":"30x20"}]}},
            "layers":[{"id":"c","comp":"card"}]}"#,
    );
    let asks = [
        unmeasured(1, 0.5, Some("title"), true),
        unmeasured(2, 0.5, Some("plate"), true),
        unmeasured(3, 0.5, None, true),
        unmeasured(4, 0.5, Some("gone"), true),
    ];
    let mut layouts = nakkash_import::bake::Layouts::default();
    measure(
        &import,
        &asks.iter().collect::<Vec<_>>(),
        &FontSet::builtin(),
        &mut layouts,
    );
    let title = layouts.get(&asks[0].ask).unwrap().clone().unwrap();
    assert!(
        title[0] > 0.0 && title[1] < 0.0 && title[2] > 20.0 && title[3] > 10.0,
        "{title:?}"
    );
    assert_eq!(layouts.get(&asks[1].ask), Some(&Ok([0.0, 0.0, 30.0, 20.0])));
    assert_eq!(
        layouts.get(&asks[2].ask),
        Some(&Err("the scene leaves the layer out".into()))
    );
    assert_eq!(
        layouts.get(&asks[3].ask),
        Some(&Err("the scene has no such layer".into()))
    );
}

#[test]
fn measure_pass_updates_provisional_fit_before_measuring_content_rect() {
    let fonts = FontSet::builtin();
    let ask_item = unmeasured(1, 0.5, Some("title"), true);
    let ask = ask_item.ask;
    let unfitted = import_of(
        r#"{"nakkash":1,"size":"400x200","dur":"1s","fps":10,
            "comps":{"card":{"size":"400x200","dur":"1s","layers":[
              {"id":"title","text":"free","font":"InterVariable 100"}]}},
            "layers":[{"id":"c","comp":"card"}]}"#,
    );
    let mut expected_layouts = nakkash_import::bake::Layouts::default();
    measure(&unfitted, &[&ask_item], &fonts, &mut expected_layouts);
    let expected = expected_layouts.get(&ask).unwrap().clone().unwrap();

    let mut import = import_of(
        r#"{"nakkash":1,"size":"400x200","dur":"1s","fps":10,
            "comps":{"card":{"size":"400x200","dur":"1s","layers":[
              {"id":"title","text":"free","font":"InterVariable 100","fit":"shrink 100x120"}]}},
            "layers":[{"id":"c","comp":"card"}]}"#,
    );
    let mut typesetter = Typesetter::new(fonts.clone());
    let fitted_graph = nakkash_scene::compile(import.document.scene(), &mut typesetter).unwrap();
    let shrunk_rect = nakkash_scene::content_rects(
        &fitted_graph,
        &[(ask_item.layer.clone().unwrap(), ask.time, ask.extents)],
    )[0]
    .unwrap();
    let shrunk = [
        shrunk_rect.x0,
        shrunk_rect.y0,
        shrunk_rect.width(),
        shrunk_rect.height(),
    ];
    assert!(
        shrunk[2] < expected[2] && shrunk[3] < expected[3],
        "provisional fit shrinks text: shrunk={shrunk:?}, expected={expected:?}"
    );

    import.unmeasured = vec![ask_item];
    let mut layouts = nakkash_import::bake::Layouts::default();
    assert!(measure_pass(&mut import, &fonts, &mut layouts).unwrap());
    let actual = layouts.get(&ask).unwrap().clone().unwrap();
    for (a, e) in actual.iter().zip(expected) {
        assert!(
            (a - e).abs() < 1e-6,
            "actual={actual:?}, expected={expected:?}"
        );
    }
    assert_ne!(
        import.json["comps"]["card"]["layers"][0]["fit"],
        "shrink 100x120"
    );
}

#[test]
fn measure_pass_widens_box_for_stored_breaks_before_measuring_content_rect() {
    use nakkash_import::{ComposedLine, ComposedSegment};
    let fonts = FontSet::builtin();
    let ask_item = unmeasured(1, 0.0, Some("label"), true);
    let ask = ask_item.ask;
    let mut import = import_of(
        r#"{"nakkash":1,"size":"400x200","dur":"1s","fps":10,
            "comps":{"card":{"size":"400x200","dur":"1s","layers":[
              {"id":"label","text":"Let’s in Touch","font":"InterVariable-Medium 32",
               "style":{"align":"center"},"box":[-102.5,-30,205,120],"fit":"shrink"}]}},
            "layers":[{"id":"c","comp":"card"}]}"#,
    );
    import.texts = vec![nakkash_import::map::StoredText {
        layer: nakkash_format::Address::written(Some("card"), "label".parse().unwrap()),
        lines: vec![ComposedLine {
            origin: [0.0, 0.0],
            baseline: 0.0,
            segments: vec![ComposedSegment {
                characters: 15,
                origin: [-102.5, 0.0],
                advances: Vec::new(),
                width: 205.0,
                glyphs: Vec::new(),
                spaces: Vec::new(),
            }],
        }],
    }];
    let mut unwidened_layouts = nakkash_import::bake::Layouts::default();
    measure(&import, &[&ask_item], &fonts, &mut unwidened_layouts);
    let unwidened = unwidened_layouts.get(&ask).unwrap().clone().unwrap();
    assert!(
        unwidened[3] > 40.0,
        "expected wrapped 2-line box: {unwidened:?}"
    );

    import.unmeasured = vec![ask_item.clone()];
    let mut layouts = nakkash_import::bake::Layouts::default();
    assert!(measure_pass(&mut import, &fonts, &mut layouts).unwrap());
    let actual = layouts.get(&ask).unwrap().clone().unwrap();
    assert!(
        actual[3] < 40.0 && actual[3] < unwidened[3],
        "expected single-line rect after widening: actual={actual:?}, unwidened={unwidened:?}"
    );
    let mut check_layouts = nakkash_import::bake::Layouts::default();
    measure(&import, &[&ask_item], &fonts, &mut check_layouts);
    assert_eq!(Some(&Ok(actual)), check_layouts.get(&ask));
}

#[test]
fn measure_pass_returns_false_when_nothing_is_unmeasured() {
    let mut import = import_of(r#"{"nakkash":1,"dur":"1s","layers":[]}"#);
    let mut layouts = nakkash_import::bake::Layouts::default();
    assert!(!measure_pass(&mut import, &FontSet::builtin(), &mut layouts).unwrap());
    assert!(layouts.is_empty());
}

#[test]
fn nothing_unmeasured_imports_nothing_again() {
    let mut import = import_of(r#"{"nakkash":1,"dur":"1s","layers":[]}"#);
    let before = import.json.clone();
    measure_layouts(
        "no such project.aep",
        &Options::default(),
        None,
        &mut import,
        &FontSet::builtin(),
    )
    .expect("the project is not read");
    assert_eq!(import.json, before);
}

/// Box text the project laid out on one line, in a box its substitute is
/// too wide for and tall enough for two lines, so its fit shrinks nothing:
/// `Let’s in Touch` breaks after `Let’s in ` (9 of its 15 characters, its
/// paragraph's end counted), as in #304, until the box widens about its
/// centre, the type at its size.
#[test]
fn a_box_widens_to_keep_the_lines_the_project_laid_out() {
    use nakkash_import::{ComposedLine, ComposedSegment};
    let mut import = import_of(
        r#"{"nakkash":1,"dur":"1s","fps":10,"size":"400x200","layers":[
            {"id":"label","text":"Let’s in Touch","font":"InterVariable-Medium 32",
             "style":{"align":"center"},"box":[-102.5,-30,205,120],"fit":"shrink"}]}"#,
    );
    import.texts = vec![nakkash_import::map::StoredText {
        layer: nakkash_format::Address::written(None, "label".parse().unwrap()),
        lines: vec![ComposedLine {
            origin: [0.0, 0.0],
            baseline: 0.0,
            segments: vec![ComposedSegment {
                characters: 15,
                origin: [-102.5, 0.0],
                advances: Vec::new(),
                width: 205.0,
                glyphs: Vec::new(),
                spaces: Vec::new(),
            }],
        }],
    }];
    let breaks = |import: &Import| -> Vec<usize> {
        let session: crate::Session = import.json.to_string().parse().unwrap();
        let geometry = session.text_geometry(&import.texts).unwrap();
        geometry.texts[0]
            .lines
            .iter()
            .filter_map(|line| line.ours.as_ref().map(|ours| ours.characters))
            .collect()
    };
    assert_eq!(breaks(&import), [9, 6], "the lines #304 reports");
    measure_fits(&mut import, &FontSet::builtin()).unwrap();
    assert_eq!(breaks(&import), [15]);
    let widened: Vec<f64> = import.json["layers"][0]["box"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect();
    let [left, top, width, height] = widened[..] else {
        panic!("{widened:?}");
    };
    assert!(width > 205.0 && width < 205.0 * 1.1, "{width}");
    assert!(
        (left + width / 2.0).abs() < 0.01,
        "about its centre: {left}"
    );
    assert_eq!((top, height), (-30.0, 120.0));
}

#[test]
fn a_folder_that_stands_for_a_project_is_read_as_the_project_in_it() {
    let xml = b"<fcpxml version=\"1.13\"><resources><format id=\"r1\" frameDuration=\"1/25s\" \
        width=\"20\" height=\"10\"/></resources><project name=\"Main\"><sequence format=\"r1\">\
        <spine/></sequence></project></fcpxml>";
    let file = scratch_file("bundle", xml);
    let bundle = file.with_file_name("cut.fcpxmld");
    fs::create_dir(&bundle).expect("a folder");
    let empty = open(&bundle).expect_err("nothing in it");
    assert_eq!(empty.kind, Kind::Io);
    fs::rename(&file, bundle.join("Info.fcpxml")).expect("the project in it");
    let project = open(&bundle).expect("a project").to_string();
    assert!(
        project.contains("sequence \"Main\" 20x10, 25 fps"),
        "{project}"
    );
}

#[test]
fn a_text_of_a_composition_of_nodes_is_sized_by_the_font_it_gets() {
    let comp = std::env::temp_dir().join(format!("nakkash-line-{}.comp", std::process::id()));
    let text = "Composition { Tools = ordered() {
        T = TextPlus { Inputs = { StyledText = Input { Value = \"One\" },
            Font = Input { Value = \"Missing Sans\" }, Style = Input { Value = \"Bold\" },
            Size = Input { Value = 0.1 }, CharacterSpacing = Input { Value = 1.1 } } },
        Out = Saver { Inputs = { Input = Input { SourceOp = \"T\", Source = \"Output\" } } } } }";
    fs::write(&comp, text).expect("a file");
    let mut import = import_scene(&comp, &Options::default(), None).expect("imports");
    let _ = fs::remove_file(&comp);
    assert_eq!(import.json["layers"][0]["font"], "MissingSans-Bold 153.6");
    let fonts = FontSet::builtin();
    substitute_fonts(&mut import, &fonts).expect("substituted");
    // A line of 0.8 * 0.1 * 1920 px, in the face that stands in.
    let layer = &import.json["layers"][0];
    let (name, size) = layer["font"]
        .as_str()
        .and_then(|font| font.split_once(' '))
        .expect("a font");
    let size: f64 = size.parse().expect("a size");
    let [ascent, descent] = fonts.named(name).and_then(Face::line).expect("a line");
    let line = ascent + descent;
    assert!((size * line - 153.6).abs() < 1e-3, "{size} by {line}");
    let tracking = layer["style"]["tracking"].as_f64().expect("a tracking");
    assert!((tracking * size / 1000.0 - 19.2).abs() < 1e-3, "{tracking}");
}

#[test]
fn a_text_with_a_character_no_font_has_is_still_drawn() {
    let words = "TextPlus { Inputs = { StyledText = Input { Value = \"go 日\" } } }";
    let file = scratch_file(
        "glyphs",
        format!(
            "Composition {{ Tools = {{ T = {words}, \
             Out = Saver {{ Inputs = {{ Input = Input {{ SourceOp = \"T\" }} }} }} }} }}"
        )
        .as_bytes(),
    );
    let scene = file.with_file_name("scene.json");
    let mut import = import_scene(&file, &plain(), Some(&scene)).expect("imports");
    substitute_fonts(&mut import, &FontSet::builtin()).expect("substituted");
    let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
    let boxes = "characters its font has no glyph for, drawn as boxes (`日`)";
    assert!(what.contains(&boxes), "{what:?}");
    fs::write(&scene, nakkash_format::write_document(&import.json)).unwrap();
    let session = crate::Session::open(&scene).expect("a scene");
    session.display_list(0.0).expect("a frame");
}

#[test]
fn an_expression_reads_the_size_a_text_is_set_in() {
    let file = scratch_file(
        "edges",
        b"Composition { Tools = {
            T = TextPlus { Inputs = { StyledText = Input { Value = \"One\" },
                Size = Input { Value = 0.1 } } },
            B = Background { Inputs = { Width = Input { Value = 1920 }, Height = Input { Value = 1080 },
                EffectMask = Input { SourceOp = \"R\", Source = \"Mask\" } } },
            R = RectangleMask { Inputs = { Height = Input { Value = 0.1 }, Width = Input { Value = 0.125,
                Expression = \"(T.Output.DataWindow[3] - T.Output.DataWindow[1]) / T.Output.Width\" } } },
            K = BezierSpline { KeyFrames = { [3] = { 0 }, [9] = { 1 } } },
            M = Merge { Inputs = { Background = Input { SourceOp = \"B\" },
                Blend = Input { SourceOp = \"K\", Source = \"Value\" },
                Foreground = Input { SourceOp = \"T\" } } },
            Out = Saver { Inputs = { Input = Input { SourceOp = \"M\" } } } } }",
    );
    let fonts = FontSet::builtin();
    // A text that may be replaced is measured as written too, whose `fit` is
    // not known yet.
    for options in [plain(), Options::default()] {
        let mut import = import_scene(&file, &options, None).expect("imports");
        assert_eq!(import.unmeasured.len(), 1, "{:?}", import.unmeasured);
        substitute_fonts(&mut import, &fonts).expect("substituted");
        measure_layouts(&file, &options, None, &mut import, &fonts).expect("measured");
        assert!(import.unmeasured.is_empty(), "{:?}", import.unmeasured);
        let what: Vec<&str> = import.mapping.by_what().into_keys().collect();
        assert!(
            !what.iter().any(|w| w.contains("size of a text")),
            "{what:?}"
        );
        // As wide as the letters and a px on each side, 245 px, and not the 240
        // kept in the file.
        let mask = import.json["layers"][0]["mask"][0]["mask"].as_str();
        assert!(
            mask.is_some_and(|m| m.starts_with("M1082.5,486 ")),
            "{mask:?}"
        );
    }
    let _ = fs::remove_file(&file);
}
