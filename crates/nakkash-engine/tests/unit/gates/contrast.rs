//! Unit tests for `src/gates/contrast.rs`.

use super::*;
use crate::render::Moments;
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::str::FromStr;

/// An image of `px`, straight RGBA, one row.
fn row(px: &[[u8; 4]]) -> Image {
    Image::new(px.len() as u32, 1, px.concat()).expect("image")
}

/// Nothing drawn over, the size of `like`.
fn clear(like: &Image) -> Image {
    let n = (like.width() * like.height()) as usize;
    Image::new(like.width(), like.height(), vec![0; n * 4]).expect("image")
}

/// [`ratio`] of `glyphs` laid over `behind`, as a text blended normally.
fn read(glyphs: &Image, behind: &Image) -> Option<f64> {
    let whole: Vec<u8> = glyphs
        .pixels()
        .chunks_exact(4)
        .zip(behind.pixels().chunks_exact(4))
        .flat_map(|(g, b)| {
            let a = f64::from(g[3]) / 255.0;
            let mix = |c: usize| (f64::from(g[c]) * a + f64::from(b[c]) * (1.0 - a)).round() as u8;
            [mix(0), mix(1), mix(2), 255]
        })
        .collect();
    let whole = Image::new(glyphs.width(), glyphs.height(), whole).expect("image");
    ratio(glyphs, behind, &whole, &clear(glyphs))
}

#[test]
fn a_text_reads_as_the_frame_shows_it() {
    // White glyphs that a template's compositions blend over a mid-grey
    // frame so that they lift it only a little read near 1:1, as they
    // show, not as the white they were set in.
    let glyphs = row(&[[255, 255, 255, 255], [255, 255, 255, 255], [0, 0, 0, 0]]);
    let behind = row(&[[128, 128, 128, 255]; 3]);
    let whole = row(&[
        [150, 150, 150, 255],
        [150, 150, 150, 255],
        [128, 128, 128, 255],
    ]);
    let ratio = ratio(&glyphs, &behind, &whole, &clear(&glyphs)).unwrap();
    assert!(ratio < 1.6, "{ratio}");
}

#[test]
fn white_on_black_is_21_to_1() {
    let glyphs = row(&[[255, 255, 255, 255], [0, 0, 0, 0]]);
    let behind = row(&[[0, 0, 0, 255], [0, 0, 0, 255]]);
    assert_eq!(read(&glyphs, &behind), Some(21.0));
}

#[test]
fn the_worst_tenth_of_the_coverage_may_fall_short() {
    // Nine px of white on black, one on white.
    let glyphs = row(&[[255, 255, 255, 255]; 10]);
    let mut back = [[0, 0, 0, 255]; 10];
    back[0] = [255, 255, 255, 255];
    assert_eq!(read(&glyphs, &row(&back)), Some(1.0));
    back[1] = [0, 0, 0, 255];
    let behind = row(&back[1..]);
    assert_eq!(read(&row(&[[255, 255, 255, 255]; 9]), &behind), Some(21.0));
}

#[test]
fn glyphs_covering_less_than_a_px_are_not_measured() {
    let glyphs = row(&[[255, 255, 255, 100], [255, 255, 255, 100]]);
    let behind = row(&[[0, 0, 0, 255], [0, 0, 0, 255]]);
    assert_eq!(read(&glyphs, &behind), None);
}

/// `contrast`'s report on `session` as the gates' one pass over its frames
/// measures it, held to the straightforward reference's.
fn contrast(session: &Session) -> Report {
    let passed = super::super::pass(session).expect("the gates").contrast;
    let reference = super::super::tests::reference(session).expect("the reference");
    assert_eq!(passed, reference.contrast, "pass and reference");
    passed
}

/// A scene of one title, `fill` on `bg`, at `size` px.
fn titled(fill: &str, bg: &str, size: u32) -> String {
    titled_on("1080p", fill, bg, size)
}

/// [`titled`] on a canvas of `canvas`.
fn titled_on(canvas: &str, fill: &str, bg: &str, size: u32) -> String {
    let report = contrast(&Session::from_str(&format!(
            r##"{{"nakkash":1,"size":"{canvas}","dur":"1s","bg":"{bg}","layers":[
                {{"id":"title","text":"Launch Week","font":"Inter Variable {size} 700","fill":"{fill}","at":"center center"}}]}}"##
        ))
        .expect("scene"));
    report.to_string()
}

#[test]
fn grey_on_grey_is_an_error_and_white_on_black_passes() {
    assert_eq!(
        titled("#777777", "#666666", 96),
        "E contrast title 0-15f 1.2:1 <3\nOK 0"
    );
    assert_eq!(titled("#FFFFFF", "#000000", 96), "OK 1");
}

#[test]
fn small_text_needs_more_contrast() {
    // 4:1, enough for large text only.
    assert_eq!(titled("#FFFFFF", "#7F7F7F", 96), "OK 1");
    assert_eq!(
        titled("#FFFFFF", "#7F7F7F", 20),
        "E contrast title 0-15f 4:1 <4.5\nOK 0"
    );
}

#[test]
fn text_is_large_by_the_canvas_short_side() {
    // 30 px is large on a portrait canvas 1080 px wide, as on a landscape
    // one 1080 px tall: a phone shows either at the same size.
    assert_eq!(titled_on("1080x1920", "#FFFFFF", "#7F7F7F", 30), "OK 1");
    assert_eq!(titled_on("1920x1080", "#FFFFFF", "#7F7F7F", 30), "OK 1");
    // On a canvas twice as large, 30 px reads as 15: small.
    assert_eq!(
        titled_on("2160x3840", "#FFFFFF", "#7F7F7F", 30),
        "E contrast title 0-15f 4:1 <4.5\nOK 0"
    );
}

#[test]
fn what_is_behind_leaves_out_the_layer_and_alone_keeps_only_it() {
    let session = Session::from_str(
        r##"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10"},{"id":"b","rect":"10x10"}]}"##,
    )
    .expect("scene");
    let state = session.frame(0.0).expect("frame");
    let hidden = |s: &FrameState| s.nodes.iter().map(|n| n.hidden).collect::<Vec<_>>();
    assert_eq!(hidden(&without(&state, &[vec!["a"]])), [true, false]);
    assert_eq!(hidden(&alone(&state, &[vec!["a"]])), [false, true]);
    // Two paths keep both, or hide both.
    assert_eq!(
        hidden(&alone(&state, &[vec!["a"], vec!["b"]])),
        [false, false]
    );
    assert_eq!(
        hidden(&without(&state, &[vec!["a"], vec!["b"]])),
        [true, true]
    );
}

/// A title drawn as `copies` stacked copies, a px apart as a split or an
/// echo stacks them, `fill` on `bg`.
fn stacked(fill: &str, bg: &str, copies: usize) -> String {
    let layers: Vec<String> = (0..copies)
        .map(|i| {
            format!(
                r##"{{"id":"title-{i}","text":"Launch Week","font":"Inter Variable 96 700","fill":"{fill}","position":[{},540]}}"##,
                400 + i
            )
        })
        .collect();
    let report = contrast(
        &Session::from_str(&format!(
            r##"{{"nakkash":1,"size":"1080p","dur":"1s","bg":"{bg}","layers":[{}]}}"##,
            layers.join(",")
        ))
        .expect("scene"),
    );
    report.to_string()
}

#[test]
fn copies_of_one_text_are_read_together_against_what_is_behind_them() {
    // Each copy alone would read 1:1 against the others.
    assert_eq!(stacked("#FFFFFF", "#000000", 3), "OK 3");
    // And a muddy title still is one, however many copies draw it.
    assert_eq!(
        stacked("#777777", "#666666", 3),
        "E contrast title-0 0-15f 1.2:1 <3\nE contrast title-1 0-15f 1.2:1 <3\nE contrast title-2 0-15f 1.2:1 <3\nOK 0"
    );
}

#[test]
fn instances_of_one_composition_are_copies_wherever_they_are_moved() {
    // Two instances of one title composition, the back one moved up by
    // most of a line, as a split or a glitch moves it: one white title
    // over black. Alone, the back one reads 1:1 where the front one
    // covers it in its own colour.
    let scene = r##"{"nakkash":1,"size":"1080p","dur":"1s","bg":"#000000",
        "comps":{"word":{"size":"1920x1080","dur":"1s","layers":[
            {"id":"t","text":"NAKKASH","font":"Inter Variable 120 800","fill":"#FFFFFF","at":"center center"}]}},
        "layers":[
            {"id":"c-1","comp":"word","position":[960,470]},
            {"id":"c","comp":"word"}]}"##;
    let report = contrast(&Session::from_str(scene).expect("scene"));
    assert_eq!(report.to_string(), "OK 2");
    assert!(instances(
        &["c-2".into(), "t".into()],
        &["c".into(), "t".into()]
    ));
    assert!(!instances(
        &["a".into(), "t".into()],
        &["a".into(), "u".into()]
    ));
}

/// A scene whose one layer is a composition with `bg`, holding a title in
/// `fill`, over a scene `bg` of off-white.
fn titled_in_comp(fill: &str, bg: &str) -> String {
    let report = contrast(&Session::from_str(&format!(
            r##"{{"nakkash":1,"size":"1920x1080","fps":30,"dur":"2s","bg":"#f5f4f0",
            "comps":{{"a":{{"size":"1920x1080","dur":"2s","bg":"{bg}","layers":[
                {{"id":"h","text":"Hello there","font":"Inter Variable 96 500","fill":"{fill}","at":"center center"}}]}}}},
            "layers":[{{"id":"a","comp":"a"}}]}}"##
        ))
        .expect("scene"));
    report.to_string()
}

#[test]
fn a_composition_background_is_behind_its_text_not_its_glyphs() {
    // Ink on yellow, about 13:1: the yellow drawn across the composition
    // read as glyphs on yellow, 1:1.
    assert_eq!(titled_in_comp("#0b0b0b", "#ffd23f"), "OK 1");
}

#[test]
fn text_on_a_composition_background_of_its_own_tone_is_an_error() {
    assert_eq!(
        titled_in_comp("#111111", "#0b0b0b"),
        "E contrast a/h 0-45f 1:1 <3\nOK 0"
    );
}

#[test]
fn each_instance_reads_against_the_background_its_slot_gives() {
    // One title composition whose `bg` follows a slot, drawn twice with
    // words of their own: the instance that gives it the title's own tone
    // fails, the one that gives it white passes, and the composition's own
    // black is read by neither.
    let scene = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"2s","bg":"#f5f4f0",
        "comps":{"a":{"size":"960x1080","dur":"2s","bg":"$ground",
            "slots":{"ground":"#000000","title":{"text":"Hello"}},
            "layers":[{"id":"h","text":"$title","font":"Inter Variable 96 500","fill":"#111111","at":"center center"}]}},
        "layers":[
            {"id":"dark","comp":"a","position":[480,540],"overrides":{"$ground":"#0b0b0b","$title":"Dark"}},
            {"id":"light","comp":"a","position":[1440,540],"overrides":{"$ground":"#FFFFFF","$title":"Light"}}]}"##;
    let report = contrast(&Session::from_str(scene).expect("scene"));
    assert_eq!(report.to_string(), "E contrast dark/h 0-45f 1:1 <3\nOK 1");
}

/// Texts: one plain, one too faint to read, one clipped to a sliver by a
/// matte, one scaled to nothing, so some glyphs cover under a px.
const SOME_UNSEEN: &str = r##"{"nakkash":1,"size":"640x360","fps":4,"dur":"2s","bg":"#202020","layers":[
    {"id":"plain","text":"Plain","font":"Inter Variable 40","fill":"#FFFFFF","at":"center 80"},
    {"id":"cut","rect":"1x1","at":"10 10"},
    {"id":"thin","text":"Clipped","font":"Inter Variable 40","fill":"#303030","at":"10 10","matte":"cut"},
    {"id":"tiny","text":"Gone","font":"Inter Variable 40","fill":"#222222","at":"center 250","scale":0.001}]}"##;

#[test]
fn passing_over_glyphs_under_a_px_changes_nothing() {
    // The pass draws no frame without a text whose glyphs show less than a
    // px; the reference draws it for every text. `contrast` holds the two
    // equal.
    let session = Session::from_str(SOME_UNSEEN).expect("scene");
    assert_eq!(contrast(&session).to_string(), "OK 1");
}

#[test]
fn a_glyph_counts_only_where_the_text_is_drawn() {
    // The shape covers two px; a wipe has taken the second away.
    let shape = row(&[[255, 255, 255, 255], [255, 255, 255, 255]]);
    let drawn = row(&[[255, 0, 0, 255], [0, 0, 0, 0]]);
    let glyphs = reached(&shape, &drawn).unwrap();
    assert_eq!(glyphs.pixels(), &[255, 255, 255, 255, 255, 255, 255, 0]);
}

#[test]
fn a_text_something_covers_is_not_read_where_it_is_covered() {
    // Dark glyphs on white: a grey card drawn over the first two px leaves
    // the frame as it is behind there; the third shows.
    let glyphs = row(&[[0, 0, 0, 255]; 3]);
    let behind = row(&[
        [220, 220, 220, 255],
        [220, 220, 220, 255],
        [255, 255, 255, 255],
    ]);
    let card = row(&[[220, 220, 220, 255], [220, 220, 220, 255], [0, 0, 0, 0]]);
    let whole = row(&[[220, 220, 220, 255], [220, 220, 220, 255], [0, 0, 0, 255]]);
    assert_eq!(ratio(&glyphs, &behind, &whole, &card), Some(21.0));
    // Covered whole, it is not read.
    let whole = row(&[
        [220, 220, 220, 255],
        [220, 220, 220, 255],
        [255, 255, 255, 255],
    ]);
    let card = row(&[[220, 220, 220, 255]; 3]);
    assert_eq!(ratio(&glyphs, &behind, &whole, &card), None);
}

#[test]
fn a_text_nothing_covers_reads_1_to_1_where_the_frame_does_not_show_it() {
    // White glyphs whose compositions draw nothing where they are (moved
    // away, matted out by a blend): the frame is what is behind, and with
    // nothing over them they read 1:1, as they show.
    let glyphs = row(&[[255, 255, 255, 255]; 2]);
    let behind = row(&[[0, 0, 0, 255]; 2]);
    let whole = row(&[[0, 0, 0, 255]; 2]);
    assert_eq!(ratio(&glyphs, &behind, &whole, &clear(&glyphs)), Some(1.0));
}

#[test]
fn a_text_set_in_the_colour_behind_it_still_reads_1_to_1() {
    // The frame does not change, and the glyphs would not stand out there
    // either: a faint text, read even under a veil, where it shows.
    let glyphs = row(&[[250, 250, 250, 255]; 3]);
    let behind = row(&[[255, 255, 255, 255]; 3]);
    let whole = row(&[[255, 255, 255, 255]; 3]);
    let veil = row(&[[255, 255, 255, 128]; 3]);
    let r = ratio(&glyphs, &behind, &whole, &veil).unwrap();
    assert!(r < 1.1, "{r}");
}

#[test]
fn a_text_set_in_the_colour_of_what_covers_it_is_not_read() {
    // Finding 5 of the showcase triage: ink glyphs under an opaque card of
    // the same ink. The frame is the card's, as it is without the text,
    // and the glyphs would not stand out against it; the card hides them.
    let glyphs = row(&[[21, 23, 28, 255]; 3]);
    let card = row(&[[21, 23, 28, 255]; 3]);
    assert_eq!(ratio(&glyphs, &card, &card, &card), None);
}

#[test]
fn a_text_under_a_veil_reads_as_the_veil_lets_it_show() {
    // White glyphs on black under a half-opaque black veil: the frame is
    // mid-grey where they are, black around them, about 5.3:1.
    let glyphs = row(&[[255, 255, 255, 255]; 4]);
    let behind = row(&[[0, 0, 0, 255]; 4]);
    let whole = row(&[[128, 128, 128, 255]; 4]);
    let veil = row(&[[0, 0, 0, 128]; 4]);
    let r = ratio(&glyphs, &behind, &whole, &veil).unwrap();
    assert!((5.0..5.6).contains(&r), "{r}");
    // Its coverage that shows is half of each px: two px of glyphs under
    // it show less than one, and are not read.
    let r = ratio(
        &row(&[[255, 255, 255, 255]; 2]),
        &row(&[[0, 0, 0, 255]; 2]),
        &row(&[[128, 128, 128, 255]; 2]),
        &row(&[[0, 0, 0, 128]; 2]),
    );
    assert_eq!(r, None);
}

#[test]
fn the_worst_tenth_is_of_the_coverage_that_shows() {
    // Twenty px of white glyphs: one on white, nineteen on black. With
    // nothing over them, the one on white is under a tenth: 21:1.
    let glyphs = row(&[[255, 255, 255, 255]; 20]);
    let mut behind = [[0, 0, 0, 255]; 20];
    behind[0] = [255, 255, 255, 255];
    let whole = row(&[[255, 255, 255, 255]; 20]);
    assert_eq!(
        ratio(&glyphs, &row(&behind), &whole, &clear(&glyphs)),
        Some(21.0)
    );
    // A black card covers seventeen of those on black: of the three px
    // that show, the one on white is more than a tenth, 1:1.
    let mut whole = [[0, 0, 0, 255]; 20];
    let mut card = [[0, 0, 0, 255]; 20];
    for px in 0..3 {
        whole[px] = [255, 255, 255, 255];
        card[px] = [0, 0, 0, 0];
    }
    assert_eq!(
        ratio(&glyphs, &row(&behind), &row(&whole), &row(&card)),
        Some(1.0)
    );
}

#[test]
fn glyphs_that_show_less_than_a_px_are_not_measured() {
    let glyphs = row(&[[255, 255, 255, 255]; 4]);
    let over = row(&[[0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 0]]);
    let half = row(&[
        [0, 0, 0, 255],
        [0, 0, 0, 255],
        [0, 0, 0, 128],
        [0, 0, 0, 128],
    ]);
    assert_eq!(showing(&glyphs, &over), 1.0);
    assert!(showing(&glyphs, &half) < 1.0);
}

/// The repro of finding 5 of the showcase triage (`contrast-covered.json`):
/// a full-frame opaque rect whose mask grows over an ink title, from a
/// 20 px square at frame 0 to the whole frame at 10. It was
/// `E contrast word 15-15f 1:1 <3` at frame 15, where no px of the title
/// shows.
const COVERED: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"30f","bg":"#F1EEE7","layers":[
    {"id":"word","text":"Covered","font":"Inter Variable 160 800","fill":"#15171C","at":"center center"},
    {"id":"cover","rect":"1920x1080","fill":"#15171C","anchor":[0,0],"position":[0,0],
     "mask":[{"mask":"M950,530 L970,530 L970,550 L950,550 Z","anim":{"path":[[0,"M950,530 L970,530 L970,550 L950,550 Z"],[10,"M0,0 L1920,0 L1920,1080 L0,1080 Z"]]}}]}]}"##;

#[test]
fn a_text_covered_whole_at_a_sample_is_not_measured_there() {
    let session = Session::from_str(COVERED).expect("scene");
    // Read at frame 0, where it shows but for the square, and passed.
    let report = contrast(&session);
    assert_eq!(report.to_string(), "OK 1");
}

/// A dark title on a light scene with `over`, a layer over it, after it.
fn under(over: &str) -> String {
    let scene = format!(
        r##"{{"nakkash":1,"size":"640x360","fps":4,"dur":"1s","bg":"#F1EEE7",
        "comps":{{"card":{{"size":"640x360","dur":"1s","bg":"#15171C","layers":[]}}}},
        "layers":[
        {{"id":"title","text":"Hidden","font":"Inter Variable 60 800","fill":"#15171C","at":"center center"}},
        {over}]}}"##
    );
    let report = contrast(&Session::from_str(&scene).expect("scene"));
    report.to_string()
}

#[rstest::rstest]
// An opaque card in the title's ink hides it: it is not read, and no frame
// shows it.
#[case::rect(
    r##"{"id":"card","rect":"640x360","fill":"#15171C","at":"center center"}"##,
    "W unseen title 0-3f the picture is the same without it\nOK 0"
)]
// So does a composition drawn over it, by the background it draws.
#[case::composition_background(
    r#"{"id":"card","comp":"card"}"#,
    "W unseen title 0-3f the picture is the same without it\nOK 0"
)]
// A layer that multiplies or adjusts changes what shows, not whether: the
// title is read, near 1:1 where ink multiplies it, as set under a tint.
#[case::multiplied(
    r##"{"id":"card","rect":"640x360","fill":"#15171C","at":"center center","blend":"multiply"}"##,
    "E contrast title 0-2f 1.1:1 <3\nOK 0"
)]
#[case::adjusting(
    r##"{"id":"card","rect":"640x360","fill":"#15171C","at":"center center","adjust":true,"fx":[{"tint":1}]}"##,
    "OK 1"
)]
// A card past the canvas hides nothing: dark on light passes.
#[case::aside(
    r##"{"id":"card","rect":"640x360","fill":"#15171C","at":"1500 center"}"##,
    "OK 1"
)]
fn what_is_drawn_over_a_text_hides_it_by_its_alpha(#[case] over: &str, #[case] report: &str) {
    assert_eq!(under(over), report);
}

#[test]
fn a_composition_holding_the_text_draws_its_background_behind_it_only() {
    // The text sits in `held`, whose background is behind it; `frame`,
    // drawn over it from frame 2, covers it with its own.
    let scene = r##"{"nakkash":1,"size":"640x360","fps":4,"dur":"1s","bg":"#000000",
        "comps":{
          "held":{"size":"640x360","dur":"1s","bg":"#F1EEE7","layers":[
            {"id":"title","text":"Inside","font":"Inter Variable 60 800","fill":"#15171C","at":"center center"}]},
          "frame":{"size":"640x360","dur":"1s","bg":"#15171C","layers":[]}},
        "layers":[{"id":"held","comp":"held"},{"id":"frame","comp":"frame","span":"0.5s-1s"}]}"##;
    let report = contrast(&Session::from_str(scene).expect("scene"));
    // Read at frame 0, under nothing; covered at frame 2.
    assert_eq!(report.to_string(), "OK 1");
}

#[test]
fn a_corner_pinned_text_is_read_where_its_pin_lays_it() {
    // The glyphs are drawn without the text's effects but its pins: a pin
    // lays the layer's plane in the frame, and without its effect the pin
    // had nothing to resolve.
    let report = contrast(&Session::from_str(
            r##"{"nakkash":1,"size":"1080p","dur":"1s","bg":"#000000","layers":[
            {"id":"screen-tl","pivot":true,"position":[700,300]},
            {"id":"screen-tr","pivot":true,"position":[1200,320]},
            {"id":"screen-br","pivot":true,"position":[1180,760]},
            {"id":"screen-bl","pivot":true,"position":[720,740]},
            {"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF","at":"center center",
             "fx":[{"corner-pin":[0,0],"pivots":"screen"}]}]}"##,
        )
        .expect("scene"));
    assert_eq!(report.to_string(), "OK 1");
}

#[test]
fn moments_shared_by_a_frame_s_lists_are_the_ones_each_list_evaluates() {
    // A list made with the moments another list of its frame evaluated,
    // in another graph, has the identity of the list made afresh.
    let session: Session = super::super::tests::SHARED.parse().expect("scene");
    let graph = session.graph().expect("graph");
    let bare = bare(graph, |_| true);
    for frame in [0.0, 7.0, 13.0] {
        let state = session.frame(frame).expect("frame");
        let moments = Moments::new(graph);
        let identity = |list: Frame| {
            nakkash_raster::frame_identity(
                &list,
                640,
                360,
                nakkash_raster::RenderOptions::default(),
            )
        };
        let shared =
            |graph: &SceneGraph| identity(session.list_in(graph, &state, &moments).expect("list"));
        let afresh = |graph: &SceneGraph| {
            identity(
                session
                    .list_in(graph, &state, &Moments::new(graph))
                    .expect("list"),
            )
        };
        assert_eq!(
            shared(graph),
            afresh(graph),
            "frame {frame}, the scene's graph"
        );
        assert_eq!(
            shared(&bare),
            afresh(&bare),
            "frame {frame}, with no background"
        );
    }
}

/// A white title on white at 96 px, ringed by a black stroke `width` px
/// wide, with the layer keys `more`.
fn ringed(width: f64, more: &str) -> Session {
    Session::from_str(&format!(
        r##"{{"nakkash":1,"size":"1080p","dur":"1s","bg":"#FFFFFF","layers":[
            {{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF",
              "style":{{"stroke":"#000000","stroke-width":{width}}},"at":"center center"{more}}}]}}"##
    ))
    .expect("scene")
}

#[test]
fn an_outline_thick_enough_frames_the_letters() {
    // White on white reads 1:1 against the frame; against its black ring
    // the fill reads as white on black does ([D132]).
    let report = contrast(&ringed(8.0, ""));
    assert_eq!(report.to_string(), "OK 1");
    // A hairline under the least outline is not read as one.
    let report = contrast(&ringed(1.0, ""));
    assert!(
        report.to_string().starts_with("E contrast title"),
        "{report}"
    );
}

#[test]
fn an_outline_of_the_fills_own_colour_frames_nothing() {
    // A white ring around white letters on white: the outline is read, and
    // reads 1:1 against the fill, so the text still fails.
    let report = contrast(
        &Session::from_str(
            r##"{"nakkash":1,"size":"1080p","dur":"1s","bg":"#FFFFFF","layers":[
            {"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF",
             "style":{"stroke":"#FFFFFF","stroke-width":8},"at":"center center"}]}"##,
        )
        .expect("scene"),
    );
    assert!(
        report.to_string().starts_with("E contrast title"),
        "{report}"
    );
}

#[test]
fn framed_reads_the_fill_against_the_ring() {
    // Two px of white fill, two of black ring, all over white.
    let glyphs = row(&[
        [255, 255, 255, 255],
        [255, 255, 255, 255],
        [0, 0, 0, 255],
        [0, 0, 0, 255],
    ]);
    let fill = row(&[
        [255, 255, 255, 255],
        [255, 255, 255, 255],
        [0, 0, 0, 0],
        [0, 0, 0, 0],
    ]);
    let behind = row(&[[255, 255, 255, 255]; 4]);
    let whole = row(&[
        [255, 255, 255, 255],
        [255, 255, 255, 255],
        [0, 0, 0, 255],
        [0, 0, 0, 255],
    ]);
    let ratio = framed(&glyphs, &fill, &behind, &whole, &clear(&glyphs)).expect("read");
    assert!((ratio - 21.0).abs() < 1e-9, "{ratio}");
    // With no ring left that shows, there is nothing to read it against.
    assert_eq!(framed(&fill, &fill, &behind, &whole, &clear(&glyphs)), None);
}

#[test]
fn a_layer_that_says_its_contrast_is_intended_is_not_reported() {
    let low = r##"{"nakkash":1,"size":"1080p","dur":"1s","bg":"#666666","layers":[
        {"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#777777",
         "at":"center center"CHECK}]}"##;
    let gates = |check: &str| {
        Session::from_str(&low.replace("CHECK", check))
            .expect("scene")
            .gates()
            .expect("gates")
            .to_string()
    };
    assert!(gates("").starts_with("E contrast title"));
    assert_eq!(gates(r#","check":{"contrast":"intended"}"#), "OK 2");
}

/// The `unseen` lines of a one-second scene of a title and `layers`.
fn unseen(title: &str, layers: &str) -> Vec<String> {
    let title = match title.contains("fill") {
        true => title.to_owned(),
        false => format!(r##"{title},"fill":"#FFFFFF""##),
    };
    let json = format!(
        r##"{{"nakkash":1,"size":"960x540","fps":10,"dur":"1s","bg":"#24303A","layers":[
            {{"id":"title","text":"Dana Okafor","font":"Inter Variable 60 700","at":"center center"{title}}}{layers}]}}"##
    );
    contrast(&Session::from_str(&json).expect("scene"))
        .violations
        .iter()
        .filter(|v| v.code == Code::Unseen)
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_text_no_frame_shows_is_told() {
    const CARD: &str = r##",{"id":"card","rect":"700x200","fill":"#C8102E","at":"center center""##;
    let told = ["W unseen title 0-9f the picture is the same without it"];
    assert_eq!(unseen("", &format!("{CARD}}}")), told);
    // In the colour of what is behind it, nobody reads it either.
    assert_eq!(unseen(r##","fill":"#24303A""##, ""), told);

    let shows = |title: &str, layers: &str| {
        let found = unseen(title, layers);
        assert!(found.is_empty(), "{title} {layers}: {found:?}");
    };
    shows("", "");
    // The card uncovers it between two samples, five frames apart.
    shows("", &format!(r#"{CARD},"span":"0f-7f"}}"#));
    shows(
        "",
        &format!(r#"{CARD},"anim":{{"opacity":[[0,1,"hold"],[6,0.5,"hold"],[8,1]]}}}}"#),
    );
    // It shines through a card that is blended with it.
    shows("", &format!(r#"{CARD},"blend":"multiply"}}"#));
}

#[test]
fn a_covered_text_within_a_composition_is_measured() {
    let scene = r##"{"nakkash":1,"size":"960x540","fps":10,"dur":"1s","bg":"#24303A",
        "comps":{"photo":{"size":"960x540","dur":"1s","layers":[
          {"id":"label","text":"Your photo here","font":"Inter Variable 60 700","fill":"#FFFFFF","at":"center center"},
          {"id":"picture","rect":"960x540","fill":"#C8102E","at":"center center"}]}},
        "layers":[{"id":"photo","comp":"photo"}]}"##;
    let report = contrast(&Session::from_str(scene).expect("scene"));
    assert_eq!(
        report.to_string(),
        "M unseen photo/label 0-9f the picture is the same without it\nOK 0"
    );
}

#[test]
fn copies_of_a_covered_text_are_told_together() {
    let copy = r##",{"id":"echo","text":"Dana Okafor","font":"Inter Variable 60 700","fill":"#FFFFFF","at":"center center"}"##;
    assert!(unseen("", copy).is_empty());
    let card = r##",{"id":"card","rect":"700x200","fill":"#C8102E","at":"center center"}"##;
    assert_eq!(
        unseen("", &format!("{copy}{card}")),
        ["W unseen title 0-9f the picture is the same without it (the same on echo)"]
    );
}

#[test]
fn a_line_that_never_scrolls_into_view_is_not_hidden() {
    // A list of numbers stops before its last one comes to the window.
    let json = r##"{"nakkash":1,"size":"960x540","fps":10,"dur":"1s","bg":"#24303A",
        "comps":{"tape":{"size":"400x200","dur":"1s","layers":[
            {"id":"one","text":"1","font":"Inter Variable 90 700","fill":"#FFFFFF","at":"center 100"},
            {"id":"two","text":"2","font":"Inter Variable 90 700","fill":"#FFFFFF","at":"center 400"}]}},
        "layers":[{"id":"tape","comp":"tape","at":"center center"}]}"##;
    let report = contrast(&Session::from_str(json).expect("scene"));
    assert_eq!(report.to_string(), "OK 1");
}

/// Words come and go between the samples at 0 s and 0.5 s: they are
/// measured in the middle of their stay, and a flicker of two frames is not.
#[rstest]
#[case::a_word_between_two_samples("3f-12f", "E contrast title 7-7f 1.2:1 <3\nOK 0")]
#[case::a_flicker("6f-8f", "OK 0")]
#[case::over_a_sample("3f-20f", "E contrast title 15-15f 1.2:1 <3\nOK 0")]
fn a_text_that_comes_and_goes_between_samples_is_measured(
    #[case] span: &str,
    #[case] report: &str,
) {
    let scene = format!(
        r##"{{"nakkash":1,"size":"1080p","fps":30,"dur":"1s","bg":"#666666","layers":[
            {{"id":"title","text":"Launch","font":"Inter Variable 96 700","fill":"#777777","at":"center center","span":"{span}"}},
            {{"id":"steady","text":"Week","font":"Inter Variable 96 700","fill":"#FFFFFF","at":"center 200","opacity":0.5}}]}}"##
    );
    let found = contrast(&Session::from_str(&scene).expect("scene"));
    assert_eq!(found.to_string(), report);
}
