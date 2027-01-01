//! Unit tests for `src/validate.rs`: the rules beyond the JSON shape, and
//! the defaults.

use crate::address::ID_RULE;
use crate::anim::KeyValue;
use crate::parse_document;
use crate::shorthand::{Coord, Position};
use crate::units::{Color, Size, Time};
use crate::{Content, Document, ImageContent, MediaAlpha, MediaFit, VideoContent};
use crate::{Diagnostic, Kind};

fn doc(json: &str) -> Document {
    parse_document(json).unwrap()
}

fn err(json: &str) -> Diagnostic {
    parse_document(json).unwrap_err()
}

/// The kind and path of the error of `json`.
fn fails(json: &str) -> (Kind, Option<String>) {
    let e = err(json);
    (e.kind, e.path_text())
}

/// `(kind, Some(path))`, to compare with [`fails`].
fn at(kind: Kind, path: &str) -> (Kind, Option<String>) {
    (kind, Some(path.to_owned()))
}

/// A scene whose layers are `layers`.
fn scene(layers: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s","layers":[{layers}]}}"#)
}

#[test]
fn parses_minimal_scene_with_defaults() {
    let d = doc(r#"{"nakkash":1,"dur":"2s","layers":[{"id":"a","rect":"10x10"}]}"#);
    assert_eq!(d.scene().root.fps, 30.0);
    assert_eq!(
        d.scene().root.size,
        Size {
            width: 1920,
            height: 1080
        }
    );
    assert_eq!(
        d.scene().root.background,
        Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255
        }
    );
    assert_eq!(d.scene().root.layers[0].fill, [1.0; 4]);
    assert_eq!(
        d.scene().root.layers[0].at,
        Position {
            x: Coord::Center,
            y: Coord::Center
        }
    );
    assert!(d.scene().root.layers[0].enter.is_none());
}

#[test]
fn text_layer_gets_the_default_font() {
    let d = doc(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","text":"Hi"}]}"#);
    match &d.scene().root.layers[0].content {
        Content::Text(text) => {
            assert_eq!(text.text, "Hi");
            let font = &text.first_style().font;
            assert_eq!(font.family, "Inter Variable");
            assert_eq!(font.size, 48.0);
            assert_eq!(font.weight, 400);
        }
        other => panic!("expected text, got {other:?}"),
    }
}

#[test]
fn size_fps_and_bg_overrides_reach_the_scene() {
    let d = doc(r##"{"nakkash":1,"size":"720p","fps":60,"dur":"1s","bg":"#102030","layers":[]}"##);
    assert_eq!(
        d.scene().root.size,
        Size {
            width: 1280,
            height: 720
        }
    );
    assert_eq!(d.scene().root.fps, 60.0);
    assert_eq!(
        d.scene().root.background,
        Color {
            r: 0x10,
            g: 0x20,
            b: 0x30,
            a: 255
        }
    );
}

#[test]
fn version_must_be_one() {
    let e = err(r#"{"nakkash":2,"dur":"1s","layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Invalid, Some("nakkash"))
    );
    assert_eq!(e.expected.as_deref(), Some("`1`"));
}

#[test]
fn version_under_its_old_name_is_reported_where_it_is_written() {
    let e = err(r#"{"motion":2,"dur":"1s","layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Invalid, Some("motion"))
    );
}

#[test]
fn fps_tells_a_wrong_type_from_a_bound() {
    let fps = |v: &str| {
        fails(&format!(
            r#"{{"nakkash":1,"dur":"1s","fps":{v},"layers":[]}}"#
        ))
    };
    assert_eq!(fps(r#""x""#), at(Kind::WrongType, "fps"));
    assert_eq!(fps("true"), at(Kind::WrongType, "fps"));
    assert_eq!(fps("0"), at(Kind::OutOfRange, "fps"));
    assert_eq!(fps("-1"), at(Kind::OutOfRange, "fps"));
}

#[test]
fn shorthand_failures_keep_their_path_and_expected_form() {
    let e = err(r#"{"nakkash":1,"dur":"soon","layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Syntax, Some("dur"))
    );
    assert_eq!(
        e.expected,
        "soon".parse::<Time>().unwrap_err().expected,
        "the shorthand's own form"
    );
    assert_eq!(
        fails(r#"{"nakkash":1,"dur":"1s","size":"huge","layers":[]}"#),
        at(Kind::UnknownName, "size")
    );
    assert_eq!(
        fails(&scene(r#"{"id":"a","rect":"1x1","fill":"red"}"#)),
        at(Kind::Syntax, "a.fill")
    );
}

#[test]
fn a_layer_draws_exactly_one_content() {
    let neither = err(&scene(r#"{"id":"a"}"#));
    let both = err(&scene(r#"{"id":"a","rect":"1x1","text":"x"}"#));
    assert_eq!((neither.kind, both.kind), (Kind::Missing, Kind::Conflict));
    // The fix is the same, so the message and the form are too.
    assert_eq!(both.message, neither.message);
    assert_eq!(both.expected, neither.expected);
    // The second content key is the one to remove.
    assert_eq!(both.path_text().as_deref(), Some("a.rect"));
    assert_eq!(neither.path_text().as_deref(), Some("a"));
}

#[test]
fn font_only_applies_to_text() {
    assert_eq!(
        fails(&scene(r#"{"id":"a","rect":"1x1","font":"Inter 9"}"#)),
        at(Kind::Conflict, "a.font")
    );
}

#[test]
fn an_image_layer_names_its_file_and_fills_its_box() {
    let d = doc(&scene(
        r#"{"id":"a","image":"photos/beach.jpg","box":[192,108]},{"id":"b","image":"/abs/b.png","box":[-8,-4,16,8]}"#,
    ));
    let image = |i: usize| match &d.scene().root.layers[i].content {
        Content::Image(image) => image.clone(),
        other => panic!("not an image: {other:?}"),
    };
    assert_eq!(
        image(0),
        ImageContent {
            path: Some("photos/beach.jpg".into()),
            frame: kurbo::Rect::new(0.0, 0.0, 192.0, 108.0),
            crop: None,
            fit: MediaFit::Fill,
            alpha: MediaAlpha::Straight,
            continuous: false,
        }
    );
    assert_eq!(image(1).path.as_deref(), Some("/abs/b.png"));
    assert_eq!(image(1).frame, kurbo::Rect::new(-8.0, -4.0, 8.0, 4.0));
}

#[test]
fn an_image_may_show_a_part_of_its_picture_and_draw_vectors_continuously() {
    let d = doc(&scene(
        r#"{"id":"a","image":"logo.ai","box":[444,662],"crop":[738,209,444,662],"continuous":true}"#,
    ));
    let Content::Image(image) = &d.scene().root.layers[0].content else {
        panic!("an image");
    };
    assert_eq!(
        image.crop,
        Some(kurbo::Rect::new(738.0, 209.0, 1182.0, 871.0))
    );
    assert!(image.continuous);
}

#[test]
fn a_crop_needs_an_area_and_an_image() {
    let flat = err(&scene(
        r#"{"id":"a","image":"a.png","box":[4,4],"crop":[0,0,0,4]}"#,
    ));
    assert_eq!(
        (flat.kind, flat.path_text().as_deref()),
        (Kind::Invalid, Some("a.crop"))
    );
    for key in [r#""crop":[0,0,4,4]"#, r#""continuous":true"#] {
        let elsewhere = err(&scene(&format!(r#"{{"id":"a","rect":"4x4",{key}}}"#)));
        assert_eq!(elsewhere.kind, Kind::Conflict, "{key}: {elsewhere}");
    }
}

#[test]
fn a_composition_may_be_drawn_where_it_lands() {
    let scene = |more: &str| {
        let text = format!(
            r#"{{"nakkash":1,"size":"9x9","fps":30,"dur":"1s","comps":{{"c":{{"size":"9x9","dur":"1s","layers":[]}}}},
                "layers":[{{"id":"a","comp":"c"{more}}}]}}"#
        );
        doc(&text).scene().clone()
    };
    assert!(drawn(&scene(r#","continuous":true"#).root.layers[0]).continuous);
    assert!(!drawn(&scene("").root.layers[0]).continuous);
}

#[test]
fn an_image_needs_a_path_and_a_box() {
    let missing = err(&scene(r#"{"id":"a","image":"a.png"}"#));
    assert_eq!(
        (missing.kind, missing.path_text().as_deref()),
        (Kind::Missing, Some("a"))
    );
    assert_eq!(
        missing.expected.as_deref(),
        Some(r#"the picture's size in px, e.g. "box":[1920,1080]"#)
    );
    let empty = err(&scene(r#"{"id":"a","image":" ","box":[1,1]}"#));
    assert_eq!(
        (empty.kind, empty.path_text().as_deref()),
        (Kind::Invalid, Some("a.image"))
    );
    assert!(empty.expected.is_some());
    assert_eq!(
        fails(&scene(r#"{"id":"a","image":"a.png","box":[0,1]}"#)),
        at(Kind::Invalid, "a.box")
    );
    assert_eq!(
        fails(&scene(r#"{"id":"a","image":3,"box":[1,1]}"#)),
        at(Kind::WrongType, "a.image")
    );
}

#[test]
fn an_image_or_video_layer_fits_its_picture_as_its_fit_says() {
    let d = doc(&scene(
        r#"{"id":"a","image":"a.png","box":[4,4],"fit":"contain"},{"id":"b","video":"b.mov","box":[4,4],"fit":"cover"},{"id":"c","image":"c.png","box":[4,4],"fit":"fill"},{"id":"d","video":"d.mov","box":[4,4]}"#,
    ));
    let fit = |i: usize| match &d.scene().root.layers[i].content {
        Content::Image(image) => image.fit,
        Content::Video(video) => video.fit,
        other => panic!("not an image or a video: {other:?}"),
    };
    assert_eq!(
        [fit(0), fit(1), fit(2), fit(3)],
        [
            MediaFit::Contain,
            MediaFit::Cover,
            MediaFit::Fill,
            MediaFit::Fill
        ]
    );
}

#[test]
fn a_fit_is_one_of_three_and_only_on_an_image_or_a_video() {
    let unknown = err(&scene(
        r#"{"id":"a","image":"a.png","box":[4,4],"fit":"stretch"}"#,
    ));
    assert_eq!(
        (unknown.kind, unknown.path_text().as_deref()),
        (Kind::UnknownName, Some("a.fit"))
    );
    assert_eq!(
        unknown.expected.as_deref(),
        Some("one of `fill`, `contain`, `cover`")
    );
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","video":"a.mov","box":[4,4],"fit":"Cover"}"#
        )),
        at(Kind::UnknownName, "a.fit")
    );
    assert_eq!(
        fails(&scene(r#"{"id":"a","video":"a.mov","box":[4,4],"fit":1}"#)),
        at(Kind::WrongType, "a.fit")
    );
    for layer in [
        r#"{"id":"a","rect":"4x4","fit":"cover"}"#,
        r#"{"id":"a","audio":"a.mp3","fit":"cover"}"#,
        r#"{"id":"a","pivot":true,"fit":"contain"}"#,
        r##"{"id":"a","fx":[{"fill":"#FFFFFF"}],"fit":"contain"}"##,
    ] {
        assert_eq!(fails(&scene(layer)), at(Kind::Conflict, "a.fit"), "{layer}");
    }
}

#[test]
fn an_image_or_video_layer_may_have_no_file_yet() {
    let d = doc(&scene(
        r#"{"id":"a","image":null,"box":[40,20],"fit":"contain"},{"id":"b","video":null,"box":[-8,-4,16,8]},{"id":"c","rect":"4x4","parent":"a","matte":"b"}"#,
    ));
    let layers = &d.scene().root.layers;
    assert_eq!(
        layers[0].content,
        Content::Image(ImageContent {
            path: None,
            frame: kurbo::Rect::new(0.0, 0.0, 40.0, 20.0),
            crop: None,
            fit: MediaFit::Contain,
            alpha: MediaAlpha::Straight,
            continuous: false,
        })
    );
    assert_eq!(
        layers[1].content,
        Content::Video(VideoContent {
            path: None,
            frame: kurbo::Rect::new(-8.0, -4.0, 8.0, 4.0),
            fit: MediaFit::Fill,
            alpha: MediaAlpha::Straight,
            frame_rate: 30.0,
            cutout: None,
            tracks: Vec::new(),
        })
    );
    // With no file, it still needs its box, and is still one content.
    assert_eq!(
        fails(&scene(r#"{"id":"a","image":null}"#)),
        at(Kind::Missing, "a")
    );
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","video":null,"rect":"4x4","box":[4,4]}"#
        )),
        at(Kind::Conflict, "a.video")
    );
}

#[test]
fn an_image_or_video_layer_interprets_its_alpha_channel() {
    let d = doc(&scene(
        r##"{"id":"a","image":"a.png","box":[4,4],"alpha":"straight"},{"id":"b","video":"b.mov","box":[4,4],"alpha":"premultiplied"},{"id":"c","image":"c.png","box":[4,4],"alpha":"premultiplied #F80"},{"id":"d","video":"d.mov","box":[4,4],"alpha":"premultiplied #112233"},{"id":"e","image":null,"box":[4,4],"alpha":"ignore"},{"id":"f","video":null,"box":[4,4]}"##,
    ));
    let alpha = |i: usize| match &d.scene().root.layers[i].content {
        Content::Image(image) => image.alpha,
        Content::Video(video) => video.alpha,
        other => panic!("not an image or a video: {other:?}"),
    };
    assert_eq!(
        [alpha(0), alpha(1), alpha(2), alpha(3), alpha(4), alpha(5)],
        [
            MediaAlpha::Straight,
            MediaAlpha::Premultiplied([0, 0, 0]),
            MediaAlpha::Premultiplied([0xFF, 0x88, 0x00]),
            MediaAlpha::Premultiplied([0x11, 0x22, 0x33]),
            MediaAlpha::Ignore,
            MediaAlpha::Straight,
        ]
    );
}

#[test]
fn alpha_rejects_bad_modes_matte_colours_and_other_layers() {
    let unknown = err(&scene(
        r#"{"id":"a","image":"a.png","box":[4,4],"alpha":"associated"}"#,
    ));
    assert_eq!(
        (unknown.kind, unknown.path_text().as_deref()),
        (Kind::UnknownName, Some("a.alpha"))
    );
    for value in [
        r#""straight #000000""#,
        r#""ignore #FFFFFF""#,
        r##""premultiplied #11223344""##,
        r##""premultiplied #12""##,
        r#""premultiplied white""#,
    ] {
        let e = err(&scene(&format!(
            r#"{{"id":"a","video":"a.mov","box":[4,4],"alpha":{value}}}"#
        )));
        assert_eq!(
            (e.kind, e.path_text().as_deref()),
            (Kind::Syntax, Some("a.alpha")),
            "{value}: {e}"
        );
    }
    for layer in [
        r#"{"id":"a","rect":"4x4","alpha":"ignore"}"#,
        r#"{"id":"a","pivot":true,"alpha":"premultiplied"}"#,
    ] {
        assert_eq!(
            fails(&scene(layer)),
            at(Kind::Conflict, "a.alpha"),
            "{layer}"
        );
    }
}

#[test]
fn a_fit_places_the_picture_inside_the_box() {
    use kurbo::Rect;
    let square = Rect::new(0.0, 0.0, 100.0, 100.0);
    let wide = Rect::new(0.0, 0.0, 200.0, 100.0);
    // Contain: the whole picture, as large as fits, centred.
    let contain = MediaFit::Contain.place(wide, square);
    assert_eq!(contain.shown, wide);
    assert_eq!(contain.rect, Rect::new(0.0, 25.0, 100.0, 75.0));
    // Cover: the middle of the picture, over the whole box.
    let cover = MediaFit::Cover.place(wide, square);
    assert_eq!(cover.shown, Rect::new(50.0, 0.0, 150.0, 100.0));
    assert_eq!(cover.rect, square);
    // Fill: all of it over all of the box.
    let fill = MediaFit::Fill.place(wide, square);
    assert_eq!((fill.shown, fill.rect), (wide, square));
    // A crop's proportions are what counts, and where it lies.
    let crop = Rect::new(10.0, 20.0, 30.0, 30.0);
    let tall_box = Rect::new(-10.0, -40.0, 10.0, 40.0);
    assert_eq!(
        MediaFit::Contain.place(crop, tall_box).rect,
        Rect::new(-10.0, -5.0, 10.0, 5.0)
    );
    assert_eq!(
        MediaFit::Cover.place(crop, tall_box).shown,
        Rect::new(18.75, 20.0, 21.25, 30.0)
    );
}

#[test]
fn a_picture_shaped_as_its_box_is_placed_as_fill_places_it() {
    use kurbo::Rect;
    let frame = Rect::new(-1920.0, -400.0, 1920.0, 400.0);
    // The same proportions, a page in fractional points over a box in
    // whole units, and nearly a unit off across: each is drawn as fill
    // draws it.
    for region in [
        Rect::new(0.0, 0.0, 384.0, 80.0),
        Rect::new(3.25, 7.5, 3843.6, 807.55),
        Rect::new(0.0, 0.0, 3840.9, 800.0),
    ] {
        let fill = MediaFit::Fill.place(region, frame);
        for fit in [MediaFit::Contain, MediaFit::Cover] {
            assert_eq!(fit.place(region, frame), fill, "{fit:?} {region:?}");
        }
    }
    // Fitted more than a unit inside the box, it is placed.
    let off = Rect::new(0.0, 0.0, 3845.0, 800.0);
    assert_ne!(
        MediaFit::Contain.place(off, frame),
        MediaFit::Fill.place(off, frame)
    );
}

#[test]
fn box_applies_to_text_and_images_only_and_an_image_is_its_only_content() {
    assert_eq!(
        fails(&scene(r#"{"id":"a","rect":"1x1","box":[1,1]}"#)),
        at(Kind::Conflict, "a.box")
    );
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","rect":"1x1","image":"a.png","box":[1,1]}"#
        )),
        at(Kind::Conflict, "a.image")
    );
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","image":"a.png","box":[1,1],"font":"Inter 9"}"#
        )),
        at(Kind::Conflict, "a.font")
    );
}

#[test]
fn ids_follow_the_id_rule_and_are_unique() {
    let e = err(&scene(r#"{"id":"Bad Id","rect":"1x1"}"#));
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Invalid, Some("layers[0].id"))
    );
    assert_eq!(e.expected.as_deref(), Some(ID_RULE));
    let e = err(&scene(r#"{"id":"scene","rect":"1x1"}"#));
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Conflict, Some("layers[0].id"))
    );
    assert!(e.expected.is_some());
    assert_eq!(
        fails(&scene(r#"{"id":"a","rect":"1x1"},{"id":"a","rect":"1x1"}"#)),
        at(Kind::Conflict, "layers[1].id")
    );
}

#[test]
fn an_entrance_names_a_preset_that_exists() {
    let e = err(&scene(
        r#"{"id":"a","rect":"10x10"},{"id":"b","rect":"10x10","in":"zoom"}"#,
    ));
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::UnknownName, Some("b.in"))
    );
    assert!(e.expected.is_some_and(|names| names.contains("fade-up")));
}

#[test]
fn a_value_that_is_not_finite_is_not_a_number() {
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","rect":"1x1","anim":{"x":"inf -> 1 @0-5f"}}"#,
        )),
        at(Kind::Syntax, "a.anim.x")
    );
}

#[test]
fn position_sets_an_exact_point_whatever_the_parent_box() {
    let d = doc(&scene(r#"{"id":"a","rect":"10x10","position":[-3.5,12]}"#));
    let layer = &d.scene().root.layers[0];
    use crate::Value;
    use crate::property::Prop;
    let shifted = kurbo::Rect::new(-40.0, -30.0, 60.0, 70.0);
    assert_eq!(
        layer.rest(
            Prop::POSITION,
            shifted,
            kurbo::Rect::new(0.0, 0.0, 10.0, 10.0)
        ),
        Value::Point([-3.5, 12.0])
    );
}

#[test]
fn property_keys_set_resting_values_of_their_type() {
    let d = doc(&scene(
        r#"{"id":"a","rect":"10x10","rotate":45,"scale":0.8,"anchor":[0,0],"opacity":"0.5"}"#,
    ));
    let layer = &d.scene().root.layers[0];
    use crate::Value;
    use crate::property::Prop;
    assert_eq!(layer.value(Prop::ROTATE), Some(Value::Number(45.0)));
    // One number scales both axes.
    assert_eq!(layer.value(Prop::SCALE), Some(Value::Point([0.8, 0.8])));
    assert_eq!(layer.value(Prop::OPACITY), Some(Value::Number(0.5)));
    assert_eq!(layer.value(Prop::POSITION), None);
    assert_eq!(
        layer.rest(
            Prop::ANCHOR,
            kurbo::Rect::new(0.0, 0.0, 100.0, 100.0),
            kurbo::Rect::new(0.0, 0.0, 10.0, 10.0)
        ),
        Value::Point([0.0, 0.0])
    );
    assert_eq!(
        layer.rest(
            Prop::POSITION,
            kurbo::Rect::new(0.0, 0.0, 100.0, 100.0),
            kurbo::Rect::new(0.0, 0.0, 10.0, 10.0)
        ),
        Value::Point([50.0, 50.0])
    );
}

#[test]
fn a_mixed_list_is_not_a_point() {
    // A list holds numbers only; a string inside it is a wrong type.
    assert_eq!(
        fails(&scene(r#"{"id":"a","rect":"10x10","anchor":[0,"x"]}"#)).0,
        Kind::WrongType
    );
}

#[test]
fn timing_and_parent_default_and_parse() {
    let d = doc(&scene(
        r#"{"id":"a","rect":"10x10"},{"id":"b","rect":"5x5","parent":"a","span":"0.5s-2s","offset":"12f","stretch":-1}"#,
    ));
    let [a, b] = &d.scene().root.layers[..] else {
        panic!("two layers");
    };
    assert_eq!(
        (a.parent.as_deref(), a.span, a.offset, a.stretch),
        (None, None, Time::Frames(0.0), 1.0)
    );
    assert_eq!(b.parent.as_deref(), Some("a"));
    let span = b.span.unwrap();
    assert_eq!(
        (span.start, span.end),
        (Time::Seconds(0.5), Time::Seconds(2.0))
    );
    assert_eq!((b.offset, b.stretch), (Time::Frames(12.0), -1.0));
}

#[test]
fn a_parent_chain_that_ends_is_fine_and_a_loop_is_not() {
    assert!(parse_document(&scene(
        r#"{"id":"a","rect":"1x1","parent":"b"},{"id":"b","rect":"1x1","parent":"c"},{"id":"c","rect":"1x1"}"#
    ))
    .is_ok());
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","rect":"1x1","parent":"b"},{"id":"b","rect":"1x1","parent":"c"},{"id":"c","rect":"1x1","parent":"b"}"#
        )),
        at(Kind::Invalid, "b.parent")
    );
}

#[test]
fn a_matte_names_a_layer_of_its_list_and_a_mode() {
    use crate::shorthand::{MATTE_MODES, Matte, MatteMode};
    let d = doc(&scene(
        r#"{"id":"a","rect":"1x1","matte":"b"},{"id":"b","rect":"1x1","matte":" c  luma-inverted "},{"id":"c","rect":"1x1","hidden":true}"#,
    ));
    let mattes: Vec<Option<Matte>> = d
        .scene()
        .root
        .layers
        .iter()
        .map(|l| l.matte.clone())
        .collect();
    let matte = |layer: &str, mode| {
        Some(Matte {
            layer: layer.into(),
            mode,
        })
    };
    assert_eq!(
        mattes,
        [
            matte("b", MatteMode::Alpha),
            matte("c", MatteMode::LumaInverted),
            None
        ]
    );
    for (name, mode) in MATTE_MODES {
        assert_eq!(mode.name(), name);
        assert_eq!(format!("x {name}").parse::<Matte>().unwrap().mode, mode);
    }
    assert_eq!(
        fails(&scene(
            r#"{"id":"a","rect":"1x1","matte":"b"},{"id":"b","rect":"1x1","matte":"c"},{"id":"c","rect":"1x1","matte":"b"}"#
        )),
        at(Kind::Invalid, "b.matte")
    );
}

#[test]
fn object_keys_carry_a_path_and_curves_per_component() {
    use crate::anim::Easing;
    use crate::{Curve, Value};
    let d = doc(&scene(
        r#"{"id":"a","rect":"10x10","anim":{
        "position":[{"t":0,"v":[0,0],"curve":"speed(0,0.5,0,0.5)","path":[[10,0],[0,-10]]},{"t":"1s","v":"100,100"}],
        "scale":[[0,1,["ease-in","hold"]],[10,[2,3]]]}}"#,
    ));
    let anim = &d.scene().root.layers[0].anim;
    let position = &anim[0].keys;
    assert_eq!(position[0].path, Some([[10.0, 0.0], [0.0, -10.0]]));
    assert_eq!(
        position[1].value,
        KeyValue::Set(Value::Point([100.0, 100.0]))
    );
    assert!(matches!(
        position[0].easing,
        Easing::All(Curve::Speed { .. })
    ));
    let scale = &anim[1].keys;
    assert_eq!(scale[0].value, KeyValue::Set(Value::Point([1.0, 1.0])));
    assert_eq!(
        scale[0].easing,
        Easing::Each(vec![Curve::named("ease-in").unwrap(), Curve::Hold])
    );
    assert_eq!(scale[0].easing.of(1), Curve::Hold);
}

#[test]
fn a_preset_may_scale_but_not_place_with_one_number() {
    assert!(
        parse_document(r#"{"nakkash":1,"dur":"1s","presets":{"grow":{"scale":0.2}},"layers":[]}"#)
            .is_ok()
    );
    let e = err(r#"{"nakkash":1,"dur":"1s","presets":{"jump":{"position":5}},"layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::WrongType, Some("presets.jump.position"))
    );
    let e = err(r#"{"nakkash":1,"dur":"1s","presets":{"far":{"scale":"+d"}},"layers":[]}"#);
    assert_eq!(e.kind, Kind::OutOfRange);
}

/// `label` holds `title` and `badge`; `card` holds a `label` layer. The
/// root's layers follow, with `kv` on a `label` layer called `second`.
fn instances(kv: &str) -> String {
    format!(
        r##"{{"nakkash":1,"dur":"1s","comps":{{
          "label":{{"size":"100x50","dur":"1s","layers":[
            {{"id":"badge","rect":"10x10","fill":"#00FF00"}},
            {{"id":"title","text":"Shared"}}]}},
          "card":{{"size":"200x100","dur":"1s","layers":[{{"id":"label","comp":"label"}}]}}}},
        "layers":[{{"id":"first","comp":"label"}},{{"id":"second","comp":"label",{kv}}},
          {{"id":"deep","comp":"card","overrides":{{"label/title":{{"text":"Deep"}}}}}}]}}"##
    )
}

/// The composition a layer draws, with its overrides set.
fn drawn(layer: &crate::Layer) -> &crate::CompContent {
    match &layer.content {
        Content::Comp(comp) => comp,
        other => panic!("not a comp layer: {other:?}"),
    }
}

/// The text of `layer`, a text layer.
fn words(layer: &crate::Layer) -> &str {
    match &layer.content {
        Content::Text(text) => &text.text,
        other => panic!("not a text layer: {other:?}"),
    }
}

#[test]
fn overrides_set_keys_over_the_inner_layer_of_one_instance() {
    let d = doc(&instances(
        r##""overrides":{"title":{"text":"Sale"},"badge":{"fill":"#FF0000"}}"##,
    ));
    let [first, second, deep] = &d.scene().root.layers[..] else {
        panic!("three layers");
    };
    // A layer without overrides draws the composition every such layer shares.
    assert_eq!(drawn(first).instance, None);
    let inner = &drawn(second).instance.as_ref().expect("an instance").layers;
    assert_eq!(words(&inner[1]), "Sale");
    assert_eq!(inner[0].fill, [1.0, 0.0, 0.0, 1.0]);
    // The composition itself does not change.
    assert_eq!(words(&d.scene().comps[0].layers[1]), "Shared");
    // Deeper addresses go on as the inner `comp` layer's own overrides.
    let label = &drawn(deep).instance.as_ref().expect("an instance").layers[0];
    let title = &drawn(label)
        .instance
        .as_ref()
        .expect("an inner instance")
        .layers[1];
    assert_eq!(words(title), "Deep");
}

#[test]
fn an_override_error_points_at_the_inner_layer() {
    assert_eq!(
        fails(&instances(r#""overrides":{"title":{"text":5}}"#)),
        at(Kind::WrongType, "second/title.text")
    );
    let deep = instances("\"hidden\":false").replace(r#""text":"Deep""#, r#""fill":"red""#);
    assert_eq!(fails(&deep), at(Kind::Syntax, "deep/label/title.fill"));
    assert_eq!(
        fails(&instances(r#""overrides":{"ghost":{}}"#)),
        at(Kind::UnknownName, "second.overrides")
    );
}

#[test]
fn an_entrance_on_parts_needs_a_text_layer() {
    let json = r#"{"nakkash":1,"dur":"1s","layers":[{"id":"r","rect":"10x10","in":"fade word"}]}"#;
    assert_eq!(fails(json), at(Kind::Conflict, "r.in"));
    assert!(err(json).message.contains("not a text layer"));
}

#[test]
fn an_entrance_on_parts_moves_only_what_an_animator_can() {
    let json = r#"{"nakkash":1,"dur":"1s","presets":{"shift":{"anchor-x":"+d"}},"layers":[{"id":"t","text":"a","in":"shift char"}]}"#;
    assert_eq!(fails(json), at(Kind::Conflict, "t.in"));
    assert!(
        err(json).message.contains("`anchor-x`"),
        "{}",
        err(json).message
    );
    // The same preset moves a whole layer.
    doc(
        r#"{"nakkash":1,"dur":"1s","presets":{"shift":{"anchor-x":"+d"}},"layers":[{"id":"t","text":"a","in":"shift"}]}"#,
    );
}

#[test]
fn an_entrance_on_parts_leaves_the_layer_tracks_to_anim() {
    // `anim` on opacity would clash with a whole-layer fade, not with a fade of the parts.
    doc(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"t","text":"ab","in":"fade char stagger 2f","anim":{"opacity":"0 -> 1 @0-4f"}}]}"#,
    );
}

#[rstest::rstest]
#[case::anim_on_its_property(
    r#","out":"fade","anim":{"opacity":"1 -> 0 @0-4f"}"#,
    Kind::Conflict,
    "a.anim.opacity"
)]
#[case::over_the_entrance(r#","in":"fade 20f","out":"fade 20f""#, Kind::Conflict, "a.out")]
#[case::parts(r#","out":"fade word""#, Kind::Invalid, "a.out")]
#[case::backwards(r#","stretch":-1,"out":"fade""#, Kind::Conflict, "a.out")]
#[case::no_such_preset(r#","out":"vanish""#, Kind::UnknownName, "a.out")]
fn an_exit_that_cannot_play_is_an_error(
    #[case] extra: &str,
    #[case] kind: Kind,
    #[case] path: &str,
) {
    // One second: an entrance of 20 frames and an exit of 20 would overlap.
    let json = format!(r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a","text":"ab"{extra}}}]}}"#);
    assert_eq!(fails(&json), at(kind, path), "{}", err(&json).message);
}

#[test]
fn an_exit_after_the_entrance_or_on_other_properties_is_fine() {
    doc(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10","in":"fade 12f","out":"fade 12f"}]}"#,
    );
    doc(
        r#"{"nakkash":1,"dur":"1s","presets":{"grow":{"scale":2}},"layers":[{"id":"a","rect":"10x10","in":"fade 30f","out":"grow 30f","anim":{"rotate":"0 -> 90 @0-30f"}}]}"#,
    );
}

#[test]
fn a_preset_that_turns_in_depth_needs_a_3d_layer() {
    let flat =
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"phone","rect":"10x10","in":"swing-in"}]}"#;
    assert_eq!(fails(flat), at(Kind::Invalid, "phone.in"));
    assert!(
        err(flat).message.contains("`rotate-x`"),
        "{}",
        err(flat).message
    );
    doc(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"phone","rect":"10x10","3d":true,"in":"swing-in"}]}"#,
    );
}

/// The span and offset of every root layer of `json`.
fn timings(json: &str) -> Vec<(Option<(Time, Time)>, Time)> {
    doc(json)
        .scene()
        .root
        .layers
        .iter()
        .map(|l| (l.span.map(|s| (s.start, s.end)), l.offset))
        .collect()
}

#[test]
fn layer_times_follow_labels_and_the_layer_before() {
    use Time::{Frames, Seconds};
    let t = timings(
        r#"{"nakkash":1,"fps":30,"dur":"10s","labels":{"outro":"cta+2s","intro":"0.5s","cta":"6s"},
        "comps":{"card":{"size":"100x100","dur":"2s","layers":[]}},
        "layers":[
        {"id":"title","text":"Hi","span":"intro-cta"},
        {"id":"card","comp":"card","offset":"<-6f","stretch":2},
        {"id":"next","rect":"1x1","span":"<<+1s-<+30f"},
        {"id":"cta","rect":"1x1","span":"cta-outro+1s"},
        {"id":"tail","rect":"1x1","offset":"<","span":"intro-2s"},
        {"id":"rest","rect":"1x1","offset":"1s"},
        {"id":"last","rect":"1x1","span":"<<-<"}]}"#,
    );
    assert_eq!(t[0], (Some((Seconds(0.5), Seconds(6.0))), Frames(0.0)));
    // Six frames before the title ends, in frames since the units differ.
    assert_eq!(t[1], (None, Frames(174.0)));
    // The card runs its 2 s composition at half speed: 4 s from frame 174.
    assert_eq!(t[2].0, Some((Frames(204.0), Frames(324.0))));
    // A label written after the one it follows still resolves.
    assert_eq!(t[3].0, Some((Seconds(6.0), Seconds(9.0))));
    // `intro-2s` has no end if the dash moves `intro`, so it separates.
    assert_eq!(t[4], (Some((Seconds(0.5), Seconds(2.0))), Seconds(9.0)));
    // A layer without a span lasts from its offset to the end of the timeline.
    assert_eq!(t[6].0, Some((Seconds(1.0), Seconds(10.0))));
    let labels = &doc(r#"{"nakkash":1,"dur":"1s","labels":{"b":"a+1f","a":"2f"},"layers":[]}"#)
        .scene()
        .root
        .labels
        .clone();
    assert_eq!(
        labels,
        &[("b".to_owned(), Frames(3.0)), ("a".to_owned(), Frames(2.0))]
    );
}

#[test]
fn relative_times_say_what_they_cannot_find() {
    let first =
        fails(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"1x1","offset":"<"}]}"#);
    assert_eq!(first, at(Kind::Invalid, "a.offset"));
    let e = err(
        r#"{"nakkash":1,"dur":"1s","labels":{"cta":"1s"},"layers":[{"id":"a","rect":"1x1","span":"intro-cta"}]}"#,
    );
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::UnknownName, Some("a.span"))
    );
    assert!(e.message.contains("`intro`"), "{}", e.message);
    let e = err(r#"{"nakkash":1,"dur":"1s","labels":{"a":"b","b":"c+1f","c":"a"},"layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Invalid, Some("labels.a"))
    );
    assert!(e.message.contains("a → b → c → a"), "{}", e.message);
    let e = err(r#"{"nakkash":1,"dur":"1s","labels":{"part-2":"1s"},"layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (Kind::Invalid, Some("labels.part-2"))
    );
    let e = err(r#"{"nakkash":1,"dur":"1s","labels":{"a":"<"},"layers":[]}"#);
    assert!(e.message.contains("cannot follow a layer"), "{}", e.message);
    let backwards = fails(
        r#"{"nakkash":1,"dur":"1s","labels":{"a":"10f"},"layers":[{"id":"x","rect":"1x1","span":"a-5f"}]}"#,
    );
    assert_eq!(backwards, at(Kind::Invalid, "x.span"));
    // A composition's labels are its own.
    let e = err(
        r#"{"nakkash":1,"dur":"1s","labels":{"a":"1f"},"comps":{"c":{"size":"1x1","dur":"1s","layers":[{"id":"x","rect":"1x1","offset":"a"}]}},"layers":[]}"#,
    );
    assert_eq!(e.kind, Kind::UnknownName);
}

#[test]
fn a_layer_blends_normally_unless_it_names_a_mode() {
    let layers = |blend: &str| scene(&format!(r#"{{"id":"a","rect":"1x1"{blend}}}"#));
    let blend = |json: &str| doc(json).scene().root.layers[0].blend;
    assert_eq!(blend(&layers("")), "normal");
    assert_eq!(blend(&layers(r#","blend":"screen""#)), "screen");
    assert_eq!(
        fails(&layers(r#","blend":"dissolve""#)),
        at(Kind::UnknownName, "a.blend")
    );
}

#[test]
fn compositions_keep_their_own_shutter_and_layers_ask_for_motion_blur() {
    use crate::shorthand::Shutter;
    let doc = doc(
        r#"{"nakkash":1,"dur":"1s","shutter":"360","comps":{"c":{"size":"10x10","dur":"1s","layers":[{"id":"x","rect":"1x1"}]}},"layers":[{"id":"a","rect":"1x1","mblur":true},{"id":"b","comp":"c"}]}"#,
    );
    let scene = doc.scene();
    assert_eq!(scene.root.shutter.angle, 360.0);
    assert_eq!(scene.comps[0].shutter, Shutter::DEFAULT);
    assert!(scene.root.layers[0].mblur && !scene.root.layers[1].mblur);
    assert_eq!(
        fails(&scene_with(r#""shutter":"999""#)),
        at(Kind::OutOfRange, "shutter")
    );
}

/// A scene of one rect layer with `keys` at the top level.
fn scene_with(keys: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s",{keys},"layers":[{{"id":"a","rect":"1x1"}}]}}"#)
}

/// A closed key whose closing point rounds off its start, and one that
/// ends on its start: read alone, the first keeps a vertex the second
/// joins to its first.
const ROUNDED: &str = r#"[[0,"M10,0 C20,0 20,10 10,10 C0,10 0,0.1 10,0.1 Z"],[9,"M240,0 C480,0 480,240 240,240 C0,240 0,0 240,0 Z"]]"#;

/// The vertex count of each key of the one path track of the scene's
/// first layer: its first mask's, or its first shape's.
fn key_counts(json: &str) -> Vec<usize> {
    let d = doc(json);
    let layer = &d.scene().root.layers[0];
    let item = match &layer.content {
        Content::Shapes(items) => &items[0],
        _ => &layer.mask[0],
    };
    item.anim[0]
        .keys
        .iter()
        .map(|key| key.value.set().unwrap().as_path().unwrap().len())
        .collect()
}

#[rstest::rstest]
// The finding's repro, `path-rounding.json`.
#[case::mask(format!(
    r##"{{"nakkash":1,"size":"400x400","fps":30,"dur":"10f","bg":"#FFFFFF","layers":[{{"id":"r","rect":"400x400","fill":"#000000","anchor":[0,0],"position":[0,0],"mask":[{{"mask":"M10,0 C20,0 20,10 10,10 C0,10 0,0.1 10,0.1 Z","anim":{{"path":{ROUNDED}}}}}]}}]}}"##
), [3, 2])]
#[case::shape(scene(&format!(
    r#"{{"id":"s","shapes":[{{"path":"M10,0 L20,0 Z","anim":{{"path":{ROUNDED}}}}}]}}"#
)), [3, 2])]
#[case::two_vertices_apart(
    scene(r#"{"id":"s","shapes":[{"path":"M0,0 L10,0 Z","anim":{"path":[[0,"M0,0 L10,0 Z"],[9,"M0,0 L10,0 L10,10 L0,10 Z"]]}}]}"#),
    [2, 4]
)]
#[case::open_and_closed(
    scene(r#"{"id":"s","shapes":[{"path":"M0,0 L10,0 Z","anim":{"path":[[0,"M0,0 L10,0"],[9,"M0,0 L10,0 L10,10 Z"]]}}]}"#),
    [2, 3]
)]
fn path_keys_of_different_vertex_counts_and_closures_are_kept_as_written(
    #[case] json: String,
    #[case] counts: [usize; 2],
) {
    assert_eq!(key_counts(&json), counts);
}

#[rstest::rstest]
#[case::to_none(r#"[[0,"M0,0 L10,0 Z"],[9,""]]"#, "s.shapes[0].anim.path[1]")]
#[case::from_none(r#"[[0,""],[5,""],[9,"M0,0 L10,0"]]"#, "s.shapes[0].anim.path[2]")]
fn path_keys_with_and_without_vertices_are_refused(#[case] keys: &str, #[case] place: &str) {
    let json = scene(&format!(
        r#"{{"id":"s","shapes":[{{"path":"M0,0 L10,0 Z","anim":{{"path":{keys}}}}}]}}"#
    ));
    assert_eq!(fails(&json), at(Kind::Invalid, place));
}

/// A value of the written form of each key of [`crate::ONLY_ON`].
fn only_on_value(key: &str) -> &'static str {
    match key {
        "fill" => r##""#FFFFFF""##,
        "overrides" => r#"{"t":{"opacity":0.5}}"#,
        "crop" => "[0,0,10,10]",
        "fit" => r#""shrink""#,
        "alpha" => r#""premultiplied""#,
        "box" => "[100,50]",
        "cutout" => r#"{"prompts":[{"frame":0,"box":[0,0,10,10]}]}"#,
        "tracks" => r#"[{"id":"a","corners":[[0,0],[1,0],[1,1],[0,1]]}]"#,
        "frame-rate" => "24",
        "font" => r#""Inter 20""#,
        "style" => r#"{"tracking":20}"#,
        "runs" | "paragraphs" | "animate" => "[]",
        "ik" => r#""goal""#,
        "falloff" => r#""smooth""#,
        _ => "true",
    }
}

#[test]
fn a_key_only_some_contents_take_is_refused_on_any_other() {
    for only in crate::ONLY_ON {
        assert!(crate::LAYER_KEYS.contains(&only.key), "{}", only.key);
        assert!(
            only.contents
                .iter()
                .all(|c| crate::CONTENT_KEYS.contains(c)),
            "{}",
            only.key
        );
        let json = format!(
            r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"p","pivot":true,"{}":{}}}]}}"#,
            only.key,
            only_on_value(only.key)
        );
        let e = err(&json);
        assert_eq!(e.kind, Kind::Conflict, "{}: {e}", only.key);
        assert!(
            e.message
                .contains(&format!("`{}` only applies to", only.key)),
            "{e}"
        );
    }
}

#[test]
fn a_filter_layer_is_held_only_to_the_rows_that_say_so() {
    for only in crate::ONLY_ON {
        let json = format!(
            r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"f","fx":[{{"gaussian-blur":4}}],"{}":{}}}]}}"#,
            only.key,
            only_on_value(only.key)
        );
        let refused = parse_document(&json)
            .err()
            .is_some_and(|e| e.message.contains("only applies to"));
        assert_eq!(refused, only.on_filter, "{}", only.key);
    }
}

#[test]
fn a_played_row_is_refused_on_every_content_but_its_own() {
    use crate::property::Prop;
    // A layer of each content that needs no file, and audio, whose file
    // validation does not open.
    let layers = [
        ("text", r#""text":"Hi""#),
        ("rect", r#""rect":"10x10""#),
        ("shapes", r#""shapes":[{"rect":[4,4]}]"#),
        ("comp", r#""comp":"c""#),
        ("pivot", r#""pivot":true"#),
        ("camera", r#""camera":true"#),
        ("audio", r#""audio":"a.wav""#),
    ];
    for (prop, contents) in Prop::PLAYED {
        for (content, written) in layers {
            let json = format!(
                r#"{{"nakkash":1,"dur":"1s","comps":{{"c":{{"size":"10x10","dur":"1s","layers":[]}}}},"layers":[{{"id":"l",{written},"{}":1}}]}}"#,
                prop.name()
            );
            let refused = parse_document(&json).err().is_some_and(|e| {
                e.message
                    .contains(&format!("`{}` only applies to", prop.name()))
            });
            assert_eq!(
                refused,
                !contents.contains(&content),
                "{} on {content}",
                prop.name()
            );
        }
    }
}

#[test]
fn collapse_applies_to_comp_shapes_and_text_layers_alone() {
    // A collapsed composition draws into its canvas (D54); a collapsed
    // shape or text layer runs its effects there (D120). Other contents
    // have no drawing of their own to collapse.
    let layers = [
        ("comp", r#""comp":"c""#, true),
        ("shapes", r#""shapes":[{"rect":[4,4]}]"#, true),
        ("text", r#""text":"Hi""#, true),
        ("rect", r#""rect":"10x10""#, false),
        ("pivot", r#""pivot":true"#, false),
    ];
    for (content, written, takes) in layers {
        let json = format!(
            r#"{{"nakkash":1,"dur":"1s","comps":{{"c":{{"size":"10x10","dur":"1s","layers":[]}}}},"layers":[{{"id":"l",{written},"collapse":true}}]}}"#
        );
        match takes {
            true => assert!(doc(&json).scene().root.layers[0].collapse, "{content}"),
            false => assert!(
                err(&json)
                    .message
                    .contains("`collapse` only applies to `comp` or `shapes` or `text` layers"),
                "{content}"
            ),
        }
    }
}

/// A layer's `auto-orient` ([D129]): `off` when left out, `path` on any
/// layer, `camera` on a plane in 3D space.
#[rstest::rstest]
#[case::left_out("", crate::AutoOrient::Off)]
#[case::path_on_a_flat_layer(r#","auto-orient":"path""#, crate::AutoOrient::Path)]
#[case::camera_on_a_3d_layer(r#","3d":true,"auto-orient":"camera""#, crate::AutoOrient::Camera)]
fn a_layer_reads_how_it_turns_by_itself(#[case] keys: &str, #[case] want: crate::AutoOrient) {
    let scene = crate::parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a","rect":"1x1"{keys}}}]}}"#
    ))
    .unwrap();
    assert_eq!(scene.scene().root.layers[0].auto_orient, want);
}

#[rstest::rstest]
#[case::unknown(r#""rect":"1x1","auto-orient":"spin""#, Kind::UnknownName)]
#[case::camera_on_a_flat_layer(r#""rect":"1x1","auto-orient":"camera""#, Kind::Conflict)]
#[case::camera_on_a_camera(r#""camera":true,"auto-orient":"camera""#, Kind::Conflict)]
#[case::path_on_an_aimed_camera(
    r#""camera":true,"target":[0,0],"auto-orient":"path""#,
    Kind::Conflict
)]
fn a_turn_the_layer_cannot_take_is_refused(#[case] keys: &str, #[case] kind: Kind) {
    let error = crate::parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a",{keys}}}]}}"#
    ))
    .unwrap_err();
    assert_eq!(error.kind, kind);
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some("a.auto-orient")
    );
    assert!(error.expected.is_some());
}

#[test]
fn a_camera_may_turn_along_its_path() {
    let scene = crate::parse_document(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"cam","camera":true,"auto-orient":"path"}]}"#,
    )
    .unwrap();
    assert_eq!(
        scene.scene().root.layers[0].auto_orient,
        crate::AutoOrient::Path
    );
}

/// A layer's `check` ([D132]): none when left out, else the rules it
/// names, in rule order, each once.
#[rstest::rstest]
#[case::left_out("", &[])]
#[case::empty(r#","check":{}"#, &[])]
#[case::two(
    r#","check":{"contrast":"intended","offscreen":"intended"}"#,
    &[crate::CheckRule::Offscreen, crate::CheckRule::Contrast]
)]
#[case::text_hold(r#","check":{"text_hold":"intended"}"#, &[crate::CheckRule::TextHold])]
fn a_layer_reads_what_it_breaks_on_purpose(#[case] keys: &str, #[case] want: &[crate::CheckRule]) {
    let scene = crate::parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a","rect":"1x1"{keys}}}]}}"#
    ))
    .unwrap();
    assert_eq!(scene.scene().root.layers[0].intended, want);
}

#[rstest::rstest]
#[case::not_an_object(r#"["offscreen"]"#, Kind::WrongType, "a.check")]
#[case::unknown_rule(r#"{"offscren":"intended"}"#, Kind::UnknownName, "a.check.offscren")]
#[case::a_scene_rule(r#"{"crowd":"intended"}"#, Kind::UnknownName, "a.check.crowd")]
#[case::not_intended(r#"{"offscreen":true}"#, Kind::UnknownName, "a.check.offscreen")]
fn a_check_the_layer_cannot_hold_is_refused(
    #[case] check: &str,
    #[case] kind: Kind,
    #[case] path: &str,
) {
    let error = crate::parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a","rect":"1x1","check":{check}}}]}}"#
    ))
    .unwrap_err();
    assert_eq!(error.kind, kind);
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some(path)
    );
    assert!(error.expected.is_some());
}

/// Cameras for the tests of `seen-by` and `hidden-from` ([D133]), then
/// the layer under test.
fn shot(keys: &str) -> String {
    format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[
            {{"id":"top","camera":true}},{{"id":"side","camera":true}},{{"id":"box","rect":"1x1"}},
            {{"id":"a",{keys}}}]}}"#
    )
}

#[rstest::rstest]
#[case::left_out(r#""rect":"1x1""#, crate::Cameras::All)]
#[case::seen_by(r#""rect":"1x1","seen-by":["side","top"]"#, crate::Cameras::Only(vec!["side".into(), "top".into()]))]
#[case::hidden_from(r#""text":"a","hidden-from":["top"]"#, crate::Cameras::Except(vec!["top".into()]))]
fn a_layer_reads_the_cameras_it_is_seen_through(#[case] keys: &str, #[case] want: crate::Cameras) {
    let scene = crate::parse_document(&shot(keys)).unwrap();
    assert_eq!(scene.scene().root.layers[3].cameras, want);
}

#[rstest::rstest]
#[case::not_a_list(r#""rect":"1x1","seen-by":"top""#, Kind::WrongType, "a.seen-by")]
#[case::empty(r#""rect":"1x1","seen-by":[]"#, Kind::WrongType, "a.seen-by")]
#[case::twice(
    r#""rect":"1x1","hidden-from":["top","top"]"#,
    Kind::Invalid,
    "a.hidden-from"
)]
#[case::both(
    r#""rect":"1x1","seen-by":["top"],"hidden-from":["side"]"#,
    Kind::Conflict,
    "a.hidden-from"
)]
#[case::unknown(r#""rect":"1x1","seen-by":["front"]"#, Kind::UnknownName, "a.seen-by")]
#[case::not_a_camera(r#""rect":"1x1","seen-by":["box"]"#, Kind::Invalid, "a.seen-by")]
#[case::on_a_camera(
    r#""camera":true,"hidden-from":["top"]"#,
    Kind::Conflict,
    "a.hidden-from"
)]
fn cameras_the_layer_cannot_be_seen_through_are_refused(
    #[case] keys: &str,
    #[case] kind: Kind,
    #[case] path: &str,
) {
    let error = crate::parse_document(&shot(keys)).unwrap_err();
    assert_eq!(error.kind, kind, "{error:?}");
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some(path)
    );
    assert!(error.expected.is_some());
}

#[test]
fn camera_depth_of_field_rows_are_camera_only_and_do_not_enable_aim() {
    let ok = r#"{"nakkash":1,"size":"100x100","fps":10,"dur":"1s","layers":[
        {"id":"cam","camera":true,"focus-distance":800,"aperture":50,"blur-level":1.2,
         "anim":{"focus-distance":"800 -> 1200 @0-10f","aperture":"50 -> 100 @0-10f","blur-level":"1.2 -> 1.5 @0-10f"}}
    ]}"#;
    let doc = crate::parse_document(ok).unwrap();
    let crate::Content::Camera(cam) = &doc.scene().root.layers[0].content else {
        panic!("expected camera");
    };
    assert!(
        !cam.aim,
        "animating depth-of-field rows must not turn on camera aim"
    );

    for prop in ["focus-distance", "aperture", "blur-level"] {
        let bad = format!(
            r#"{{"nakkash":1,"size":"100x100","fps":10,"dur":"1s","layers":[{{"id":"a","rect":"10x10","3d":true,"{prop}":10}}]}}"#
        );
        let err = crate::parse_document(&bad).unwrap_err();
        assert_eq!(err.kind, Kind::Invalid, "{prop}: {err:?}");
    }
}
