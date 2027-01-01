//! A draft read back shows, at every frame, what the scene shows there, or
//! says that it does not.

use std::collections::BTreeMap;
use std::sync::Mutex;

use nakkash_audio::{Sound, wav};
use nakkash_raster::Image;
use nakkash_scene::Ease;
use rstest::rstest;

use super::*;

/// The clips of the video crate's own tests.
const CLIPS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-video/tests/fixtures"
);

/// A scene of `layers`, 400 by 200, 30 frames of a 30th of a second, in a
/// folder of its own with a picture, a clip and a sound.
struct Stage {
    dir: PathBuf,
}

impl Stage {
    fn new(name: &str) -> Stage {
        let dir = std::env::temp_dir().join(format!("nakkash-draft-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let picture = Image::new(80, 40, [200, 40, 40, 255].repeat(80 * 40)).unwrap();
        fs::write(dir.join("red.png"), picture.to_png().unwrap()).unwrap();
        fs::copy(format!("{CLIPS}/rgb.mov"), dir.join("rgb.mov")).unwrap();
        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let sound = Sound::interleaved(48_000, 1, &tone).unwrap();
        fs::write(dir.join("tone.wav"), wav::encode(&sound)).unwrap();
        Stage { dir }
    }

    fn session(&self, layers: &str, more: &str) -> Session {
        let scene = format!(
            r##"{{"nakkash":1,"size":"400x200","fps":30,"dur":"1s","bg":"#102030"{more},"layers":[{layers}]}}"##
        );
        Session::open_text(self.dir.join("scene.json"), scene).unwrap()
    }

    fn write(&self, session: &Session, options: &DraftOptions<'_>) -> Result<Written> {
        let out = self.dir.join("draft");
        let report = write_draft(session, &out, options)?;
        let read = |file: &str| -> Json {
            serde_json::from_slice(&fs::read(out.join(file)).unwrap()).unwrap()
        };
        assert_eq!(read(TIMELINES[0]), read(TIMELINES[1]));
        let json = read(TIMELINES[0]);
        Ok(Written {
            project: read(PROJECT),
            json,
            report,
            out,
        })
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// A draft read back.
struct Written {
    json: Json,
    project: Json,
    report: DraftReport,
    out: PathBuf,
}

/// Where a segment's picture stands at a frame, and how large it is.
#[derive(Debug)]
struct Shown {
    centre: [f64; 2],
    size: [f64; 2],
    turn: f64,
    opacity: f64,
}

impl Written {
    fn segments(&self, kind: &str) -> Vec<&Json> {
        self.json["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["type"] == kind)
            .flat_map(|t| t["segments"].as_array().unwrap())
            .collect()
    }

    fn material(&self, id: &Json) -> &Json {
        self.json["materials"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|pool| pool.as_array().unwrap())
            .find(|m| m["id"] == *id)
            .unwrap()
    }

    /// The segments of the media file called `name`.
    fn of_file(&self, name: &str) -> Vec<&Json> {
        self.segments("video")
            .into_iter()
            .chain(self.segments("audio"))
            .filter(|s| {
                let path = self.material(&s["material_id"])["path"].as_str().unwrap();
                path.ends_with(&format!("/{name}"))
            })
            .collect()
    }

    fn layer(&self, name: &str) -> &DraftLayer {
        self.report.layers.iter().find(|l| l.layer == name).unwrap()
    }

    /// `segment` at `frame`, as the editor plays it.
    fn shown(&self, segment: &Json, frame: usize) -> Shown {
        let value = |name: &str, still: &Json| {
            played(segment, name, frame).unwrap_or_else(|| still.as_f64().unwrap())
        };
        let clip = &segment["clip"];
        let across = value("KFTypeScaleX", &clip["scale"]["x"]);
        let down = match segment["uniform_scale"]["on"] == true {
            true => across,
            false => value("KFTypeScaleY", &clip["scale"]["y"]),
        };
        let material = self.material(&segment["material_id"]);
        let size = match material["width"].as_f64() {
            Some(width) => {
                let crop = |key: &str| material["crop"][key].as_f64().unwrap();
                let w = width * (crop("upper_right_x") - crop("upper_left_x"));
                let h = material["height"].as_f64().unwrap()
                    * (crop("lower_left_y") - crop("upper_left_y"));
                let fits = (400.0 / w).min(200.0 / h);
                [w * fits * across, h * fits * down]
            }
            None => [across, down],
        };
        Shown {
            centre: [
                200.0 + 200.0 * value("KFTypePositionX", &clip["transform"]["x"]),
                100.0 - 100.0 * value("KFTypePositionY", &clip["transform"]["y"]),
            ],
            size,
            turn: value("KFTypeRotation", &clip["rotation"]),
            // A text's is held by its material or by keys of its own.
            opacity: match material["width"].is_null() {
                true => value("KFTypeGlobalAlpha", &material["global_alpha"]),
                false => value("KFTypeAlpha", &clip["alpha"]),
            },
        }
    }
}

/// The value of the keys of `name` in `segment` at `frame` of the scene, or
/// `None` when it has none.
fn played(segment: &Json, name: &str, frame: usize) -> Option<f64> {
    let keys = segment["common_keyframes"]
        .as_array()?
        .iter()
        .find(|k| k["property_type"] == name)?["keyframe_list"]
        .as_array()?;
    let number = |v: &Json| v.as_f64().unwrap();
    let own = frame as f64 * 1e6 / 30.0 - number(&segment["target_timerange"]["start"]);
    let source = segment["source_timerange"]["start"].as_f64().unwrap_or(0.0);
    let now = source + own * number(&segment["speed"]);
    let time = |k: &Json| number(&k["time_offset"]);
    let value = |k: &Json| number(&k["values"][0]);
    let after = keys.partition_point(|k| time(k) <= now + 1.0);
    if after == 0 || after == keys.len() {
        return Some(value(&keys[after.saturating_sub(1)]));
    }
    let (a, b) = (&keys[after - 1], &keys[after]);
    let length = time(b) - time(a);
    let p = ((now - time(a)) / length).clamp(0.0, 1.0);
    let (out, into) = (&a["right_control"], &b["left_control"]);
    if a["curveType"] == "Line" || b["curveType"] == "Line" {
        return Some(value(a) + (value(b) - value(a)) * p);
    }
    let ease = Ease::Bezier {
        out: (number(&out["x"]) / length, number(&out["y"])),
        into: (-number(&into["x"]) / length, -number(&into["y"])),
    };
    Some(ease.sample(value(a), value(b), p))
}

/// A writer of clips that keeps what it was given.
#[derive(Default)]
struct Kept(std::sync::Arc<Mutex<BTreeMap<String, Vec<Vec<u8>>>>>);

struct KeptFile(
    std::sync::Arc<Mutex<BTreeMap<String, Vec<Vec<u8>>>>>,
    String,
);

impl ClipWriter for Kept {
    fn extension(&self) -> &str {
        "mov"
    }

    fn start(&self, path: &Path, _: ClipSpec) -> Result<Box<dyn ClipFile + Send>> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        fs::write(path, b"").unwrap();
        self.0.lock().unwrap().insert(name.clone(), Vec::new());
        Ok(Box::new(KeptFile(std::sync::Arc::clone(&self.0), name)))
    }
}

impl ClipFile for KeptFile {
    fn push(&mut self, pixels: &[u8]) -> Result<()> {
        let mut kept = self.0.lock().unwrap();
        kept.get_mut(&self.1).unwrap().push(pixels.to_vec());
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}

/// How far apart two angles are, in degrees.
fn apart(a: f64, b: f64) -> f64 {
    let turn = (a - b).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

#[rstest]
#[case::rests("rests", r#""at":"120 60""#)]
#[case::moves(
    "moves",
    r#""at":"100 100","anim":{"x":"60 -> 330 @0-20f in-out-cubic"}"#
)]
#[case::overshoots(
    "overshoots",
    r#""at":"200 100","anim":{"scale":"0.4 -> 1 @0-15f out-back"}"#
)]
#[case::turns(
    "turns",
    r#""at":"200 100","anim":{"rotate":"-30 -> 390 @3-27f in-out-sine"}"#
)]
#[case::fades(
    "fades",
    r#""at":"200 100","anim":{"opacity":"0 -> 1 @0-10f out-cubic"}"#
)]
#[case::one_side(
    "one-side",
    r#""at":"200 100","anim":{"scale-x":"1 -> 2 @5-25f in-out-cubic"}"#
)]
#[case::enters(
    "enters",
    r#""at":"200 100","span":"5f-25f","in":"fade-up 10f out-cubic","out":"fade 5f"}"#
)]
fn a_picture_stands_where_the_scene_has_it_at_every_frame(
    #[case] name: &str,
    #[case] motion: &str,
) {
    let stage = Stage::new(name);
    let motion = motion.trim_end_matches('}');
    let close = "}".repeat(motion.matches('{').count());
    let layer = format!(r#"{{"id":"red","image":"red.png","box":[80,40],{motion}{close}}}"#);
    let session = stage.session(&layer, "");
    let draft = stage.write(&session, &DraftOptions::default()).unwrap();
    assert_eq!(draft.layer("red").became, Became::Picture);
    assert_eq!(draft.layer("red").lost, Vec::<String>::new());
    let [segment] = draft.of_file("red.png")[..] else {
        panic!("one segment");
    };
    let start = segment["target_timerange"]["start"].as_f64().unwrap();
    let end = start + segment["target_timerange"]["duration"].as_f64().unwrap();
    let mut seen = 0;
    for frame in 0..30 {
        let state = session.frame(frame as f64).unwrap();
        let node = &state.nodes[0];
        let time = frame as f64 * 1e6 / 30.0;
        assert_eq!(
            node.visible(),
            time >= start - 1.0 && time < end - 1.0,
            "{frame}"
        );
        if !node.visible() {
            continue;
        }
        seen += 1;
        let shown = draft.shown(segment, frame);
        let centre = node.transform * node.own_box.center();
        let [a, b, c, d, ..] = node.transform.as_coeffs();
        let opacity = node.number(nakkash_format::property::Prop::OPACITY);
        assert!(
            (shown.centre[0] - centre.x).abs() < 0.3,
            "{frame}: {shown:?} {centre:?}"
        );
        assert!(
            (shown.centre[1] - centre.y).abs() < 0.3,
            "{frame}: {shown:?} {centre:?}"
        );
        assert!(
            (shown.size[0] - 80.0 * a.hypot(b)).abs() < 0.6,
            "{frame}: {shown:?}"
        );
        assert!(
            (shown.size[1] - 40.0 * c.hypot(d)).abs() < 0.6,
            "{frame}: {shown:?}"
        );
        assert!(
            apart(shown.turn, b.atan2(a).to_degrees()) < 0.6,
            "{frame}: {shown:?}"
        );
        assert!(
            (shown.opacity - opacity.clamp(0.0, 1.0)).abs() < 0.005,
            "{frame}: {shown:?}"
        );
    }
    assert!(seen > 10);
}

#[test]
fn a_smooth_move_takes_two_keys_of_one_curve() {
    let stage = Stage::new("two-keys");
    let layer = r#"{"id":"red","image":"red.png","box":[80,40],"at":"100 100",
        "anim":{"x":[[0,60,"cubic(.4,0,.2,1)"],["29f",330]]}}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("red").keys, 2);
    let keys = &draft.of_file("red.png")[0]["common_keyframes"];
    let first = &keys[0]["keyframe_list"][0];
    assert_eq!(first["curveType"], "FreeCurveInOut");
    assert!(first["right_control"]["x"].as_f64().unwrap() > 0.0);
}

#[test]
fn a_shape_becomes_one_clear_picture_that_moves() {
    let stage = Stage::new("shape");
    let layer = r##"{"id":"dot","rect":"60x60 r30","fill":"#E9C46A",
        "anim":{"x":"60 -> 330 @0-20f in-out-cubic"},"at":"100 100"}"##;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("dot").became, Became::DrawnPicture);
    let picture = Image::from_png(&fs::read(draft.out.join("media/dot.png")).unwrap()).unwrap();
    let middle = picture.pixel(picture.width() / 2, picture.height() / 2);
    assert_eq!(middle, Some([0xE9, 0xC4, 0x6A, 255]));
    assert_eq!(picture.pixel(0, 0).unwrap()[3], 0);
    let shown = draft.shown(draft.of_file("dot.png")[0], 29);
    assert!((shown.centre[0] - 330.0).abs() < 0.3, "{shown:?}");
    // A px of room on each side.
    assert!((shown.size[0] - 62.0).abs() < 0.3, "{shown:?}");
}

#[test]
fn a_text_stays_text_line_by_line_with_its_colours() {
    let stage = Stage::new("text");
    let layer = r##"{"id":"title","text":"Merhaba düny🌍a","runs":[{"range":[8,14],"fill":"#FF0000"}],
        "font":"Inter Variable 40 400","fill":"#FFFFFF","style":{"missing-glyphs":"box"},"at":"center center"}"##;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("title").became, Became::Text);
    let [segment] = draft.segments("text")[..] else {
        panic!("one text");
    };
    assert_eq!(segment["source_timerange"], Json::Null);
    let material = draft.material(&segment["material_id"]);
    let content: Json = serde_json::from_str(material["content"].as_str().unwrap()).unwrap();
    assert_eq!(content["text"], "Merhaba düny🌍a");
    let styles = content["styles"].as_array().unwrap();
    assert_eq!(styles[0]["range"], serde_json::json!([0, 8]));
    // The globe is two UTF-16 units.
    assert_eq!(styles[1]["range"], serde_json::json!([8, 15]));
    assert_eq!(
        styles[1]["fill"]["content"]["solid"]["color"],
        serde_json::json!([1.0, 0.0, 0.0])
    );
    let shown = draft.shown(segment, 0);
    assert!((shown.centre[0] - 200.0).abs() < 1.0, "{shown:?}");
    // The font goes along, and is where the text says.
    let path = styles[0]["font"]["path"].as_str().unwrap();
    let file = path.rsplit('/').next().unwrap();
    assert!(draft.out.join("fonts").join(file).is_file(), "{path}");
}

#[test]
fn a_text_in_capitals_is_written_in_those_of_its_language() {
    let stage = Stage::new("capitals");
    let layer = r##"{"id":"title","text":"iki ılık","font":"Inter Variable 40 400",
        "fill":"#FFFFFF","style":{"caps":"all","lang":"tr"},"at":"center center"}"##;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    let material = draft.material(&draft.segments("text")[0]["material_id"]);
    let content: Json = serde_json::from_str(material["content"].as_str().unwrap()).unwrap();
    assert_eq!(content["text"], "İKİ ILIK");
}

#[test]
fn the_opacity_of_a_text_is_its_materials_or_keys_of_its_own() {
    let stage = Stage::new("faded-text");
    let layers = r##"
        {"id":"in","text":"In","font":"Inter Variable 40","fill":"#FFFFFF","at":"100 100",
         "anim":{"opacity":"0 -> 1 @0-10f"}},
        {"id":"half","text":"Half","font":"Inter Variable 40","fill":"#FFFFFF","at":"300 100","opacity":0.5},
        {"id":"full","text":"Full","font":"Inter Variable 40","fill":"#FFFFFF","at":"200 40"}"##;
    let draft = stage
        .write(&stage.session(layers, ""), &DraftOptions::default())
        .unwrap();
    let texts = draft.segments("text");
    let of = |frame: usize| {
        let mut all: Vec<f64> = texts
            .iter()
            .map(|s| draft.shown(s, frame).opacity)
            .collect();
        all.sort_by(f64::total_cmp);
        all
    };
    let near = |is: Vec<f64>, want: [f64; 3]| {
        for (is, want) in is.iter().zip(want) {
            assert!((is - want).abs() < 0.01, "{is} for {want}");
        }
    };
    near(of(0), [0.0, 0.5, 1.0]);
    near(of(8), [0.5, 0.8, 1.0]);
    near(of(29), [0.5, 1.0, 1.0]);
    for text in &texts {
        assert_eq!(text["clip"]["alpha"], 1.0);
        assert_eq!(played(text, "KFTypeAlpha", 0), None);
    }
    // One that rests has no keys.
    let keyed = |s: &&&Json| played(s, "KFTypeGlobalAlpha", 0).is_some();
    assert_eq!(texts.iter().filter(keyed).count(), 1);
}

#[test]
fn a_sound_of_two_channels_keeps_its_gain() {
    let stage = Stage::new("stereo");
    let tone: Vec<f32> = (0..96_000).map(|i| (i as f32 * 0.02).sin() * 0.5).collect();
    let sound = Sound::interleaved(48_000, 2, &tone).unwrap();
    fs::write(stage.dir.join("wide.wav"), wav::encode(&sound)).unwrap();
    let layer = r#"{"id":"music","audio":"wide.wav"}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.of_file("wide.wav")[0]["volume"], 1.0);
}

#[test]
fn words_that_change_are_texts_one_after_another() {
    let stage = Stage::new("words");
    let layer = r##"{"id":"count","text":"3","font":"Inter Variable 40 400","fill":"#FFFFFF",
        "at":"center center","anim":{"text":[[0,"3"],["10f","2"],["20f","1"]]}}"##;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    let starts: Vec<i64> = draft
        .segments("text")
        .iter()
        .map(|s| s["target_timerange"]["start"].as_i64().unwrap())
        .collect();
    assert_eq!(starts, [0, 333_333, 666_666]);
}

#[test]
fn what_a_text_loses_is_listed() {
    let stage = Stage::new("lost");
    let layers = r##"{"id":"title","text":"Merhaba","font":"Inter Variable 40 800","fill":"#FFFFFF",
        "at":"center center","blend":"screen","fx":[{"gaussian-blur":4}],
        "in":"fade-up word 24px 10f out-cubic stagger 3f"},
        {"id":"over","rect":"400x200","fill":"#00000080","at":"center center"}"##;
    let draft = stage
        .write(&stage.session(layers, ""), &DraftOptions::default())
        .unwrap();
    let lost = draft.layer("title").lost.join("\n");
    for what in [
        "gaussian-blur",
        "animator",
        "screen",
        "below `over`",
        "weight 800",
    ] {
        assert!(lost.contains(what), "{what} in:\n{lost}");
    }
    let text = draft.report.to_string();
    assert!(text.contains("not carried over:"), "{text}");
}

#[test]
fn a_video_plays_its_own_file_from_the_same_moment_at_the_same_speed() {
    let stage = Stage::new("video");
    // Half a second into the scene, twice as fast.
    let layer = r#"{"id":"clip","video":"rgb.mov","box":[80,40],"at":"100 100",
        "span":"0-0.2s","offset":"-0.1s","stretch":0.5}"#;
    let session = stage.session(layer, "");
    let draft = stage.write(&session, &DraftOptions::default()).unwrap();
    assert_eq!(draft.layer("clip").became, Became::Video);
    let segment = draft.of_file("rgb.mov")[0];
    assert_eq!(segment["speed"], 2.0);
    assert_eq!(segment["volume"], 0.0);
    let state = session.frame(0.0).unwrap();
    let nakkash_scene::ContentState::Video { seconds, .. } = &state.nodes[0].content else {
        panic!("a video");
    };
    let start = segment["source_timerange"]["start"].as_i64().unwrap();
    assert!(
        (start as f64 / 1e6 - seconds).abs() < 1e-5,
        "{start} {seconds}"
    );
    // It is among the project's media, by the id its material names.
    let import = &draft.material(&segment["material_id"])["local_material_id"];
    let bins = draft.project["draft_materials"][0]["value"]
        .as_array()
        .unwrap();
    assert!(
        bins.iter()
            .any(|b| b["id"] == *import && b["metetype"] == "video")
    );
}

#[test]
fn a_hard_box_mask_crops_a_video() {
    let stage = Stage::new("crop");
    let layer = r#"{"id":"clip","video":"rgb.mov","box":[80,40],"at":"200 100","span":"0-0.1s",
        "mask":[{"mask":"M0,0 L40,0 L40,40 L0,40 Z"}]}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    let segment = draft.of_file("rgb.mov")[0];
    let crop = &draft.material(&segment["material_id"])["crop"];
    assert_eq!(crop["upper_right_x"], 0.5);
    let shown = draft.shown(segment, 0);
    assert!((shown.centre[0] - 180.0).abs() < 0.01, "{shown:?}");
    assert!((shown.size[0] - 40.0).abs() < 0.01, "{shown:?}");
    assert_eq!(draft.layer("clip").lost, Vec::<String>::new());
}

#[test]
fn a_round_mask_of_a_video_is_a_mask_to_look_at() {
    let stage = Stage::new("round");
    let layer = r#"{"id":"clip","video":"rgb.mov","box":[80,40],"at":"200 100","span":"0-0.1s",
        "mask":[{"mask":"M60,20 C60,31.0457 51.0457,40 40,40 C28.9543,40 20,31.0457 20,20 C20,8.9543 28.9543,0 40,0 C51.0457,0 60,8.9543 60,20 Z"}]}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    let mask = &draft.json["materials"]["common_mask"][0];
    assert_eq!(mask["resource_type"], "circle");
    let near = |key: &str, value: f64| {
        let is = mask["config"][key].as_f64().unwrap();
        assert!((is - value).abs() < 1e-3, "{key} {is}");
    };
    near("width", 0.5);
    near("height", 1.0);
    near("centerX", 0.0);
    let refs = draft.of_file("rgb.mov")[0]["extra_material_refs"]
        .as_array()
        .unwrap();
    assert!(refs.contains(&mask["id"]));
    assert!(draft.layer("clip").check.is_empty());
}

#[test]
fn a_box_with_round_corners_is_a_mask_of_its_own_form() {
    let stage = Stage::new("rounded");
    // The clip is 80 x 40; its corners are arcs of 10 px, drawn as cubics.
    let layer = r#"{"id":"clip","video":"rgb.mov","box":[80,40],"at":"100 100","mask":[{"mask":
        "M10,0 L70,0 C75.523,0 80,4.477 80,10 L80,30 C80,35.523 75.523,40 70,40 L10,40 C4.477,40 0,35.523 0,30 L0,10 C0,4.477 4.477,0 10,0 Z"}]}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    let mask = &draft.json["materials"]["common_mask"][0];
    assert_eq!(mask["resource_type"], "rectangle");
    let corner = mask["config"]["roundCorner"].as_f64().unwrap();
    assert!((corner - 0.5).abs() < 0.01, "{corner}");
    assert!(draft.layer("clip").lost.is_empty());
    assert!(draft.layer("clip").check.is_empty());
}

#[test]
fn letter_spacing_is_a_share_of_the_line_and_ends_with_the_last_letter() {
    let stage = Stage::new("spaced");
    let text = |tracking: u32| {
        format!(
            r##"{{"id":"t","text":"Wide","font":"Inter Variable 40","fill":"#FFFFFF",
                "style":{{"tracking":{tracking}}},"at":"center center"}}"##
        )
    };
    let draft = stage
        .write(&stage.session(&text(200), ""), &DraftOptions::default())
        .unwrap();
    let segment = draft.segments("text")[0];
    let spacing = draft.material(&segment["material_id"])["letter_spacing"]
        .as_f64()
        .unwrap();
    // The line of the font is 1.21 em high.
    assert!((spacing - 0.2 / 1.21).abs() < 0.001, "{spacing}");
    // Its layer is centred with the 8 px behind the last letter.
    let shown = draft.shown(segment, 0);
    assert!((shown.centre[0] - 196.0).abs() < 0.3, "{shown:?}");
    assert!(draft.layer("t").check.is_empty());
}

#[test]
fn a_sound_is_its_own_file_with_its_gain_as_keys() {
    let stage = Stage::new("sound");
    let layer =
        r#"{"id":"music","audio":"tone.wav","offset":"0.2s","anim":{"volume":"0 -> 1 @0-10f"}}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("music").became, Became::Sound);
    let segment = draft.of_file("tone.wav")[0];
    assert_eq!(segment["target_timerange"]["start"], 200_000);
    assert_eq!(segment["clip"], Json::Null);
    // Its keys start at 0, and it is not muted. One channel is 3 dB up.
    assert_eq!(segment["volume"], 1.0);
    let whole = std::f64::consts::SQRT_2;
    let half = played(segment, "KFTypeVolume", 11).unwrap();
    assert!((half - 0.5 * whole).abs() < 0.01, "{half}");
    let end = played(segment, "KFTypeVolume", 25).unwrap();
    assert!((end - whole).abs() < 0.01, "{end}");
}

#[test]
fn a_composition_opens_into_its_layers_where_they_stand() {
    let stage = Stage::new("comp");
    let more = r##","comps":{"card":{"size":"200x100","dur":"1s","bg":"#FFFFFF","layers":[
        {"id":"red","image":"red.png","box":[80,40],"at":"center center"}]}}"##;
    let layer = r#"{"id":"card","comp":"card","at":"100 100","anim":{"x":"100 -> 300 @0-29f"}}"#;
    let draft = stage
        .write(&stage.session(layer, more), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("card").became, Became::DrawnPicture);
    assert_eq!(draft.layer("card/red").became, Became::Picture);
    let shown = draft.shown(draft.of_file("red.png")[0], 29);
    assert!((shown.centre[0] - 300.0).abs() < 0.3, "{shown:?}");
    assert_eq!(draft.layer("card/red").lost, Vec::<String>::new());
}

#[test]
fn a_layer_its_composition_cuts_says_so() {
    let stage = Stage::new("cut");
    let more = r##","comps":{"card":{"size":"200x100","dur":"1s","layers":[
        {"id":"red","image":"red.png","box":[80,40],"at":"190 50"}]}}"##;
    let layer = r#"{"id":"card","comp":"card","at":"100 100"}"#;
    let draft = stage
        .write(&stage.session(layer, more), &DraftOptions::default())
        .unwrap();
    assert!(draft.layer("card/red").lost[0].contains("edge of its composition"));
}

#[test]
fn what_only_a_drawing_shows_is_drawn_as_the_scene_draws_it() {
    let stage = Stage::new("clip");
    let layers = r##"{"id":"below","rect":"400x200","fill":"#FFFFFF","at":"center center"},
        {"id":"grows","shapes":[{"rect":[100,40]},
          {"trim":1,"anim":{"end":"0 -> 1 @0-29f"}},{"stroke":"#FF0000","width":12}],"at":"200 100","opacity":0.5}"##;
    let session = stage.session(layers, "");
    let kept = Kept::default();
    let options = DraftOptions {
        clips: Some(&kept),
        ..DraftOptions::default()
    };
    let draft = stage.write(&session, &options).unwrap();
    assert_eq!(draft.layer("grows").became, Became::DrawnClip);
    let clips = kept.0.lock().unwrap();
    let frames = &clips["grows.mov"];
    assert_eq!(frames.len(), 30);
    // Laid over white, its colours times its alpha are what the scene draws.
    let whole = session.render(29.0).unwrap();
    for (own, scene) in frames[29]
        .chunks_exact(4)
        .zip(whole.pixels().chunks_exact(4))
    {
        for channel in 0..3 {
            let laid = f64::from(own[channel]) + 255.0 - f64::from(own[3]);
            assert!(
                (laid - f64::from(scene[channel])).abs() <= 2.0,
                "{own:?} {scene:?}"
            );
        }
    }
}

#[test]
fn without_a_clip_writer_what_needs_one_is_listed() {
    let stage = Stage::new("no-clips");
    let layer = r##"{"id":"turns","rect":"100x40","fill":"#FF0000","at":"200 100","3d":true,
        "anim":{"rotate-y":"0 -> 90 @0-29f"}}"##;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("turns").became, Became::LeftOut);
    assert!(draft.layer("turns").lost[0].contains("macOS"));
    assert_eq!(draft.report.losses().count(), 1);
}

#[test]
fn a_layer_may_be_drawn_instead_of_carried_over() {
    let stage = Stage::new("draw");
    let layer = r##"{"id":"title","text":"Merhaba","font":"Inter Variable 40 800",
        "fill":"#FFFFFF","at":"center center"}"##;
    let options = |name: &str| DraftOptions {
        draw: vec![name.to_owned()],
        ..DraftOptions::default()
    };
    let session = stage.session(layer, "");
    let wrong = stage.write(&session, &options("caption")).err().unwrap();
    assert!(wrong.to_string().contains("title"), "{wrong}");
    assert!(!stage.dir.join("draft").exists());
    let draft = stage.write(&session, &options("title")).unwrap();
    assert_eq!(draft.layer("title").became, Became::DrawnPicture);
    assert_eq!(draft.segments("text").len(), 0);
}

#[test]
fn a_draft_never_overwrites_a_folder() {
    let stage = Stage::new("exists");
    let session = stage.session(r#"{"id":"red","image":"red.png","box":[80,40]}"#, "");
    fs::create_dir(stage.dir.join("draft")).unwrap();
    let error = stage
        .write(&session, &DraftOptions::default())
        .err()
        .unwrap();
    assert_eq!(error.kind, Kind::Conflict);
}

#[test]
fn the_first_track_has_no_gap_and_the_ids_are_all_different() {
    let stage = Stage::new("track");
    let layers = r#"{"id":"a","image":"red.png","box":[80,40],"span":"10f-20f"},
        {"id":"b","image":"red.png","box":[80,40],"span":"20f-30f"}"#;
    let draft = stage
        .write(&stage.session(layers, ""), &DraftOptions::default())
        .unwrap();
    let main = &draft.json["tracks"][0]["segments"];
    assert_eq!(main.as_array().unwrap().len(), 1);
    assert_eq!(main[0]["target_timerange"]["duration"], 1_000_000);
    // One file is imported once, beside the background.
    let bin = draft.project["draft_materials"][0]["value"]
        .as_array()
        .unwrap();
    assert_eq!(bin.len(), 2);
    // Two that never meet share a track.
    assert_eq!(
        draft.json["tracks"][1]["segments"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let mut ids = Vec::new();
    collect_ids(&draft.json, &mut ids);
    let all = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all);
}

#[test]
fn a_move_that_starts_and_ends_slowly_takes_three_keys() {
    let stage = Stage::new("three-keys");
    let layer = r#"{"id":"red","image":"red.png","box":[80,40],"at":"100 100",
        "anim":{"x":"60 -> 330 @0-29f in-out-cubic"}}"#;
    let draft = stage
        .write(&stage.session(layer, ""), &DraftOptions::default())
        .unwrap();
    assert_eq!(draft.layer("red").keys, 3);
}

/// Every `id` in `json` that is not empty.
fn collect_ids(json: &Json, ids: &mut Vec<String>) {
    match json {
        Json::Object(map) => {
            if let Some(Json::String(id)) = map.get("id").filter(|id| **id != "") {
                ids.push(id.clone());
            }
            map.values().for_each(|v| collect_ids(v, ids));
        }
        Json::Array(list) => list.iter().for_each(|v| collect_ids(v, ids)),
        _ => {}
    }
}
