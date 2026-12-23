//! Unit tests for `src/prproj.rs`: whole projects written in memory, read,
//! printed and imported, and files that are damaged or made to do harm.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use serde_json::json;

use super::test_support::{File, Settings, element, full, gzip, link};
use super::*;
use crate::map::{Import, Options};

/// `file` imported as a scene.
fn imported(file: &File) -> Import {
    file.read()
        .layered()
        .import(&Options::default())
        .expect("a scene")
}

#[test]
fn prints_a_project_as_a_tree() {
    insta::assert_snapshot!(format!("{}{}", full().read(), full().read().report()));
}

#[test]
fn imports_a_project_as_a_scene() {
    let import = imported(&full());
    let scene = nakkash_format::write_document(&import.json);
    insta::assert_snapshot!(format!("{scene}\n{}", import.mapping));
}

#[test]
fn a_graphic_with_an_empty_text_is_a_scene() {
    let mut file = File::default();
    let words = file.blob(1, &test_support::spelled("{\"mTextParam\":{}}"));
    let text = file.component("EX.ADBE Text", &[words]);
    let graphic = file.graphic([20, 10]);
    let clip = file.clip(
        "Title",
        graphic,
        [0.0, 1.0],
        Settings {
            components: vec![text],
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    imported(&file);
}

#[test]
fn a_file_reads_compressed_or_not() {
    let file = full();
    assert_eq!(read(&file.bytes()).expect("compressed"), file.read());
    for bytes in [file.bytes(), file.xml().into_bytes()] {
        let format = crate::format::recognise(&bytes).expect("a format");
        assert_eq!(format.extension(), ".prproj");
    }
}

#[test]
fn a_file_cut_short_is_an_error() {
    let bytes = full().bytes();
    let error = read(&bytes[..bytes.len() / 2]).expect_err("cut short");
    assert_eq!(error.kind, Kind::Invalid);
    let xml = full().xml();
    let error = read(&gzip(&xml.as_bytes()[..xml.len() / 2])).expect_err("cut short");
    assert!(
        error.message.starts_with("the file's XML does not read"),
        "{}",
        error.message
    );
}

#[test]
fn what_is_no_project_says_what_it_is() {
    let error = read(b"<Other/>").expect_err("another root");
    assert_eq!(error.message, "the file's XML is a `Other`, not a project");
    let error = read(b"<PremiereData Version=\"3\"/>").expect_err("nothing in it");
    assert_eq!(error.kind, Kind::Missing);
}

#[test]
fn a_sequence_that_shows_itself_is_drawn_as_nothing_there() {
    let mut file = File::default();
    let (a, b) = (file.nested("a"), file.nested("b"));
    let shows_b = file.clip("B", b, [0.0, 1.0], Settings::default());
    let shows_a = file.clip("A", a, [0.0, 1.0], Settings::default());
    let on_a = file.track(1, &[shows_b], &[], "");
    let on_b = file.track(1, &[shows_a], &[], "");
    file.sequence("a", "A", [20, 10], &[on_a], &[]);
    file.sequence("b", "B", [20, 10], &[on_b], &[]);
    let import = file
        .read()
        .layered()
        .import(&Options {
            comp: Some("A".into()),
            ..Options::default()
        })
        .expect("a scene");
    assert!(
        import
            .mapping
            .unsupported
            .iter()
            .any(|found| found.what == "a sequence that shows itself (drawn as nothing here)"),
        "{}",
        import.mapping
    );
}

#[test]
fn a_sequence_shown_in_part_is_not_a_scene_of_its_own() {
    let mut file = File::default();
    let still = file.media("a.png", [20, 10], 0.0);
    let cameras: Vec<u32> = (1..=2)
        .map(|id| {
            let clip = file.clip("a", still, [0.0, 1.0], Settings::default());
            file.track(id, &[clip], &[], "")
        })
        .collect();
    file.sequence("cameras", "Cameras", [20, 10], &cameras, &[]);
    file.sequence("talk", "Talk", [20, 10], &[], &[]);
    let (cameras, talk) = (file.nested("cameras"), file.nested("talk"));
    let cut = Settings {
        clip: element("IsMulticam", "true"),
        ..Settings::default()
    };
    let cut = file.clip("cut", cameras, [0.0, 1.0], cut);
    let heard = file.heard("Talk", talk, [0.0, 1.0], Settings::default());
    let video = file.track(1, &[cut], &[], "");
    let audio = file.track(2, &[heard], &[], "");
    file.sequence("main", "Main", [20, 10], &[video], &[audio]);
    // `imported` names no sequence: it takes the only one no other shows.
    let scene = imported(&file).json.to_string();
    for part in ["cameras-camera-1", "talk-sound"] {
        assert!(scene.contains(part), "{scene}");
    }
}

#[test]
fn objects_shared_without_end_are_an_error() {
    // Each clip of 3,000 has a chain of the same 3,000 effects.
    let mut file = File::default();
    let source = file.media("a.mov", [10, 10], 1.0);
    let effect = file.component("EX.ADBE Invert", &[]);
    let chain = file.add(
        "VideoComponentChain",
        element(
            "ComponentChain",
            element("Components", link("Component", effect).repeat(3000)),
        ),
    );
    let clip = file.add("VideoClip", element("Clip", link("Source", source)));
    let sub = file.add("SubClip", link("Clip", clip));
    let item = file.add(
        "VideoClipTrackItem",
        format!(
            "<ClipTrackItem><ComponentOwner>{}</ComponentOwner><TrackItem><End>1000000000</End></TrackItem>{}</ClipTrackItem>",
            link("Components", chain),
            link("SubClip", sub)
        ),
    );
    file.main(&vec![item; 3000]);
    let error = read(file.xml().as_bytes()).expect_err("nine million effects");
    assert!(
        error.message.contains("link to one another more than"),
        "{}",
        error.message
    );
}

#[test]
fn a_value_shared_without_end_is_an_error() {
    // One text of a megabyte, named by its hash 3,000 times.
    let mut file = File::default();
    let words = "x".repeat(1 << 19);
    let json = format!("{{\"mTextParam\":{{\"mStyleSheet\":{{\"mText\":\"{words}\"}}}}}}");
    let blob = test_support::packed(&test_support::spelled(&json));
    file.raw(&format!(
        "<Kept ObjectID=\"kept\"><V BinaryHash=\"h\">{blob}</V></Kept>"
    ));
    let param = file.add(
        "ArbVideoComponentParam",
        "<ParameterID>1</ParameterID><StartKeyframeValue BinaryHash=\"h\"/>",
    );
    let text = file.component("EX.ADBE Text", &vec![param; 3000]);
    let graphic = file.graphic([20, 10]);
    let clip = file.clip(
        "Title",
        graphic,
        [0.0, 1.0],
        Settings {
            components: vec![text],
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let error = read(file.xml().as_bytes()).expect_err("gigabytes of text");
    assert!(
        error.message.contains("link to one another more than"),
        "{}",
        error.message
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    /// Whatever is done to a project's XML, reading it, printing it and
    /// importing it end in a scene or an error.
    #[test]
    fn a_damaged_project_never_panics(
        cuts in prop::collection::vec((any::<prop::sample::Index>(), 0_usize..40, "[-0-9a-zA-Z<>/.,:;=\" ]{0,8}"), 1..5),
        comp in prop::sample::select(vec!["Main", "Inner"]),
    ) {
        let mut xml = full().xml().into_bytes();
        for (at, length, put) in cuts {
            let at = at.index(xml.len());
            let end = (at + length).min(xml.len());
            xml.splice(at..end, put.into_bytes());
        }
        if let Ok(project) = read(&xml) {
            let _ = project.to_string();
            let _ = project.report().to_string();
            let _ = project.layered().import(&Options { comp: Some(comp.into()), ..Options::default() });
        }
    }

    /// Numbers no project has, wherever a project has one.
    #[test]
    fn wild_numbers_never_panic(
        at in any::<prop::sample::Index>(),
        wild in prop::sample::select(vec![
            "-1", "0", "9223372036854775807", "-9223372036854775808", "4294967295", "1e308", "NaN", "inf", "true", "",
        ]),
    ) {
        let xml = full().xml();
        let numbers: Vec<_> = xml
            .match_indices('>')
            .filter_map(|(i, _)| {
                let rest = &xml[i + 1..];
                let length = rest.find(['<', ',', ':'])?;
                (length > 0 && rest[..length].parse::<f64>().is_ok()).then_some(i + 1..i + 1 + length)
            })
            .collect();
        let mut wilder = xml.clone();
        wilder.replace_range(numbers[at.index(numbers.len())].clone(), wild);
        if let Ok(project) = read(wilder.as_bytes()) {
            let _ = project.to_string();
            let import = project.layered().import(&Options { comp: Some("Main".into()), ..Options::default() });
            if let Err(error) = import {
                prop_assert!(!error.message.contains("the format rejects"), "{}", error.message);
            }
        }
    }
}

#[test]
fn a_grade_reads_the_data_its_effect_keeps() {
    let wheels = |strength: f64| {
        let wheel = [0.0, 0.5, strength].map(f64::to_le_bytes).concat();
        wheel.repeat(4)
    };
    let graded = |strength: f64| {
        let mut file = File::default();
        let params = [
            file.still(5, 7, "0"),
            // What newer files keep of a correction by itself.
            file.still(121, 10, "-1."),
            file.still(124, 10, "false"),
            // No path, and no element for it.
            file.add("ArbVideoComponentParam", "<ParameterID>4</ParameterID>"),
            file.add("ArbVideoComponentParam", "<ParameterID>24</ParameterID>"),
            file.still(11, 8, "0.5"),
            file.still(12, 8, "-20."),
            file.blob(47, &wheels(strength)),
            file.still(51, 8, "-1."),
        ];
        let effect = file.component("EX.ADBE Lumetri", &params);
        let source = file.media("a.mov", [200, 100], 10.0);
        let clip = file.clip(
            "a",
            source,
            [0.0, 2.0],
            Settings {
                components: vec![effect],
                ..Settings::default()
            },
        );
        file.main(&[clip]);
        let import = file
            .read()
            .layered()
            .import(&Options {
                plain: true,
                ..Options::default()
            })
            .expect("imports");
        let what: Vec<String> = import
            .mapping
            .unsupported
            .iter()
            .map(|finding| finding.what.clone())
            .filter(|what| !what.contains("footage"))
            .collect();
        (import.json["layers"][0]["fx"].clone(), what)
    };
    let fx = json!([
        {"grade": 0.5, "contrast": -0.2},
        {"vignette": 0.256, "falloff": "frame"}
    ]);
    assert_eq!(graded(0.0), (fx.clone(), vec![]));
    assert_eq!(
        graded(0.2),
        (
            fx,
            vec!["colour wheels of shadows, midtones and highlights".to_owned()]
        )
    );
}
