//! Unit tests for `src/gates/mod.rs`.

use super::*;
use rstest::rstest;
use std::num::NonZero;

#[rstest]
#[case::black([0, 0, 0], 0.0)]
#[case::white([255, 255, 255], 1.0)]
#[case::mid_grey([119, 119, 119], 0.184)]
fn luminance_is_wcags(#[case] rgb: [u8; 3], #[case] expected: f64) {
    assert!(
        (luminance(rgb) - expected).abs() < 1e-3,
        "{}",
        luminance(rgb)
    );
}

#[test]
fn a_clear_px_shows_black() {
    assert_eq!(over_black(&[255, 255, 255, 0]), [0, 0, 0]);
    assert_eq!(over_black(&[255, 128, 0, 255]), [255, 128, 0]);
}

/// The gates that draw measured the straightforward way, as before the one pass
/// ([D90]): for `flash`, each frame's list made afresh and drawn; for
/// `contrast`, each sample's texts measured on their own, each display
/// list made afresh, its motion blur's moments evaluated in its own graph,
/// and the frame whole drawn for each text. The reference [`pass`] is held
/// to.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
pub(super) fn reference(session: &Session) -> Result<Found> {
    let graph = session.graph()?;
    let frames = session.frames()?;
    let mut pictures = Vec::new();
    let flash = match frames.len() >= 2 {
        true => {
            let flash = Flash::new(small_size(session, SHRINK)?, graph.root.fps);
            for frame in frames.clone() {
                let list = session.display_list(f64::from(frame))?;
                let whole = shrunk(session, list)?;
                pictures.push(watch::picture(&whole));
                flash.take(frame, &whole);
            }
            flash.report()
        }
        false => Report {
            violations: Vec::new(),
            passed: 0,
        },
    };
    let texts = frames
        .clone()
        .map(|frame| Ok(watch::largest(graph, &session.frame(f64::from(frame))?)))
        .collect::<Result<Vec<_>>>()?;
    let watch = watch::report(graph, &pictures, &texts);
    let gate = Contrast::new(graph);
    let afresh = |graph: &SceneGraph, state: &FrameState| {
        session.list_in(graph, state, &Moments::new(graph))
    };
    let mut found = Vec::new();
    let mut stays: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for frame in frames {
        let state = session.frame(f64::from(frame))?;
        if gate.samples(frame) {
            let seen = gate.sample(session, frame, &state, &afresh, None, None);
            found.push((frame, seen));
        }
        for index in gate.readable(&state) {
            stays.entry(index).or_default().push(frame);
        }
    }
    for (frame, texts) in gate.between(stays) {
        let state = session.frame(f64::from(frame))?;
        let seen = gate.sample(session, frame, &state, &afresh, None, Some(&texts));
        found.push((frame, seen));
    }
    let contrast = gate.report(session, found)?;
    // None of the scenes held to the reference draws a file.
    let footage = Report::default();
    Ok(Found {
        flash,
        contrast,
        footage,
        watch,
    })
}

/// The gates' report on `session`, from the pass and from the
/// [`reference`], each in `nakkash check`'s words.
fn both(session: &Session) -> (String, String) {
    let passed = gates(session).expect("the gates").to_string();
    let Found {
        mut flash,
        contrast,
        watch,
        ..
    } = reference(session).expect("the reference");
    flash.join(contrast);
    flash.join(watch);
    (passed, flash.to_string())
}

/// What the pass shares work across, in one scene: compositions nested two
/// deep, an instance of one drawn twice, masks, a track matte, motion blur
/// on the root and in a composition, so their moments are shared by every
/// list of a frame, copies of one text stacked and in instances, a text a
/// growing mask covers whole, a held stretch of identical frames, and a
/// patch that flashes.
pub(super) const SHARED: &str = r##"{"nakkash":1,"size":"640x360","fps":12,"dur":"3s","bg":"#F1EEE7",
    "shutter":"180 -90 4",
    "comps":{
      "word":{"size":"640x360","dur":"3s","layers":[
        {"id":"t","text":"Shared","font":"Inter Variable 56 800","fill":"#15171C","at":"center center"}]},
      "tag":{"size":"320x120","dur":"3s","layers":[
        {"id":"t","text":"Tag","font":"Inter Variable 56 800","fill":"#15171C","at":"center center"}]},
      "card":{"size":"640x360","dur":"3s","bg":"#FFD23F","shutter":"180 -90 3","layers":[
        {"id":"inner","comp":"tag","anim":{"x":[[0,200],[24,440]]}},
        {"id":"label","text":"Label","font":"Inter Variable 30 600","fill":"#202020","at":"40 40",
         "mask":[{"mask":"M0,0 L200,0 L200,80 L0,80 Z"}]}]}},
    "layers":[
      {"id":"card","comp":"card","anim":{"y":[[0,150],[18,180],[36,180]]}},
      {"id":"echo-1","comp":"word","position":[322,62]},
      {"id":"echo","comp":"word","position":[320,60]},
      {"id":"a-0","text":"Twice","font":"Inter Variable 40 700","fill":"#FFFFFF","position":[500,300]},
      {"id":"a-1","text":"Twice","font":"Inter Variable 40 700","fill":"#FFFFFF","position":[501,300]},
      {"id":"ma","rect":"640x360","hidden":true,"anchor":[0,0],"position":[0,0],"anim":{"scale-x":[[0,1],[24,0.001]]}},
      {"id":"matted","text":"Wiped","font":"Inter Variable 48 800","fill":"#15171C","at":"80 300","matte":"ma alpha"},
      {"id":"word","text":"Covered","font":"Inter Variable 64 800","fill":"#15171C","at":"center 220"},
      {"id":"cover","rect":"640x360","fill":"#15171C","anchor":[0,0],"position":[0,0],
       "mask":[{"mask":"M300,200 L310,200 L310,210 L300,210 Z","anim":{"path":[[12,"M300,200 L310,200 L310,210 L300,210 Z"],[20,"M0,0 L640,0 L640,360 L0,360 Z"]]}}]},
      {"id":"blink","rect":"640x360","fill":"#FFFFFF","anchor":[0,0],"position":[0,0],"span":"24f-36f",
       "anim":{"opacity":[[24,1,"hold"],[25,0,"hold"],[26,1,"hold"],[27,0,"hold"],[28,1,"hold"],[29,0,"hold"],
         [30,1,"hold"],[31,0,"hold"],[32,1,"hold"],[33,0,"hold"],[34,1,"hold"],[35,0,"hold"]]}}]}"##;

/// The triage's repro of a text a growing mask covers whole
/// (`contrast-covered.json`).
const COVERED: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"30f","bg":"#F1EEE7","layers":[
    {"id":"word","text":"Covered","font":"Inter Variable 160 800","fill":"#15171C","at":"center center"},
    {"id":"cover","rect":"1920x1080","fill":"#15171C","anchor":[0,0],"position":[0,0],
     "mask":[{"mask":"M950,530 L970,530 L970,550 L950,550 Z","anim":{"path":[[0,"M950,530 L970,530 L970,550 L950,550 Z"],[10,"M0,0 L1920,0 L1920,1080 L0,1080 Z"]]}}]}]}"##;

/// The triage's repro of two texts in a wipe whose hidden track mattes
/// never let them meet (`wipe-overlap.json`).
const WIPE: &str = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"40f","bg":"#F1EEE7","layers":[
    {"id":"ma","rect":"1920x1080","fill":"#FFFFFF","hidden":true,"anchor":[0,540],"position":[0,540],"anim":{"x":[[10,0,"cubic(.65,0,.35,1)"],[28,1920]],"scale-x":[[10,1,"cubic(.65,0,.35,1)"],[28,0.001]]}},
    {"id":"a","text":"Draft one.","font":"Inter Variable 168 800","fill":"#15171C","at":"960 540","matte":"ma alpha"},
    {"id":"mb","rect":"1920x1080","fill":"#FFFFFF","hidden":true,"anchor":[0,540],"position":[0,540],"span":"10f-40f","anim":{"scale-x":[[10,0.001,"cubic(.65,0,.35,1)"],[28,1]]}},
    {"id":"b","text":"Final cut.","font":"Inter Variable 168 800","fill":"#15171C","at":"960 540","span":"10f-40f","matte":"mb alpha"}]}"##;

/// One frame: nothing flashes, and the text is measured with its frame
/// drawn for it.
const STILL: &str = r##"{"nakkash":1,"size":"320x180","dur":"1f","bg":"#666666","layers":[
    {"id":"title","text":"Still","font":"Inter Variable 40 700","fill":"#777777","at":"center center"}]}"##;

#[rstest]
#[case::shared(SHARED, 1)]
#[case::shared(SHARED, 3)]
#[case::shared(SHARED, 8)]
#[case::covered(COVERED, 3)]
#[case::wipe(WIPE, 3)]
#[case::one_frame(STILL, 3)]
fn the_pass_reports_what_each_drawing_made_afresh_reports(
    #[case] scene: &str,
    #[case] threads: usize,
) {
    let session: Session = scene.parse().expect("scene");
    let _turn = crate::test_support::machine_turn();
    crate::session::limit_threads(NonZero::new(threads).expect("a thread or more"));
    let (passed, reference) = both(&session);
    nakkash_machine::set_thread_limit(None);
    assert_eq!(passed, reference);
}

#[test]
fn the_shared_scene_is_read_where_it_shows() {
    // What the pass is compared on is measured, not passed over: the patch
    // flashing; the white copies failing together on the light ground
    // until the cover hides them; the echoes, the nested texts, the matted
    // one and the covered one passing.
    let session: Session = SHARED.parse().expect("scene");
    let report = gates(&session).expect("the gates").to_string();
    assert_eq!(
        report,
        "E flash scene 31-35f 6/s >3\nE contrast a-0 0-12f 1.4:1 <3\nE contrast a-1 0-12f 1.4:1 <3\nOK 7"
    );
}
