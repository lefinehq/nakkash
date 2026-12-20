use rstest::rstest;

use super::*;

#[test]
fn an_aspect_takes_the_masters_short_side() {
    assert_eq!(parse_size("9:16", 1080).unwrap(), (1080, 1920));
    assert_eq!(parse_size("4:5", 1080).unwrap(), (1080, 1350));
    assert_eq!(parse_size("16:9", 1080).unwrap(), (1920, 1080));
    assert_eq!(parse_size("1080x1350", 720).unwrap(), (1080, 1350));
    assert!(parse_size("tall", 1080).is_err());
}

#[test]
fn a_wide_title_and_a_corner_logo_are_placed_apart_inside_the_new_safe_area() {
    let session: Session = r##"{"nakkash":1,"size":"1920x1080","dur":"1s","layers":[
        {"id":"bg","rect":"1920x1080","fill":"#101820"},
        {"id":"title","rect":"1400x200","at":"center center","fill":"#FFFFFF"},
        {"id":"logo","rect":"200x100","at":"1750 120","fill":"#E63946"}]}"##
        .parse()
        .expect("a scene");
    let (layout, _) = layout(&session, 1080, 1920).expect("a layout");
    // The background, then the title and the logo, each its own group.
    assert_eq!(layout.shown.len(), 3, "{layout:?}");
    let safe = Rect::new(54.0, 96.0, 1026.0, 1824.0);
    for shown in &layout.shown[1..] {
        assert!(shown.scale[0] <= 1.0 + 1e-9);
        let [x, y] = shown.position;
        assert!(safe.contains(kurbo::Point::new(x, y)), "{shown:?}");
    }
    // The 1400 px title is set to fit the 972 px safe width.
    let title = layout.shown[1..]
        .iter()
        .find(|s| !s.hide.iter().any(|h| h == "title"))
        .expect("the title's group");
    assert_eq!(title.scale[0], title.scale[1]);
    assert!((title.scale[0] - 972.0 / 1400.0).abs() < 1e-6, "{title:?}");
    // The background covers the portrait canvas, a hair past its edges.
    let [cover, _] = layout.shown[0].scale;
    assert!((cover - 1920.0 / 1080.0 * 1.004).abs() < 1e-6, "{cover}");
}

#[test]
fn a_group_keeps_its_whole_move_on_the_new_canvas() {
    let master = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    let canvas = Rect::new(0.0, 0.0, 1080.0, 1920.0);
    // Rests at 800..1100 x 500..580, swings out to 300..1600 on its way:
    // inside the master's canvas on every side.
    let anchor = [950.0, 540.0];
    let path = Rect::new(300.0, 460.0, 1600.0, 620.0);
    let mut placed = (
        Rect::new(390.0, 920.0, 690.0, 1000.0),
        BTreeSet::new(),
        1.0,
        anchor,
    );
    keep_on_canvas(&mut placed, path, master, canvas);
    let (rect, _, scale, _) = placed;
    let landed = |x: f64, y: f64| {
        (
            rect.center().x + (x - anchor[0]) * scale,
            rect.center().y + (y - anchor[1]) * scale,
        )
    };
    let (x0, _) = landed(path.x0, path.y0);
    let (x1, _) = landed(path.x1, path.y1);
    let margin = 1080.0 * ON_CANVAS;
    assert!(
        x0 >= margin - 1e-9 && x1 <= 1080.0 - margin + 1e-9,
        "{x0} {x1} {scale}"
    );
    assert!(scale < 1.0, "{scale}");
}

#[test]
fn a_group_that_enters_from_an_edge_may_still_leave_by_it() {
    let master = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    let canvas = Rect::new(0.0, 0.0, 1080.0, 1920.0);
    // Slides in from the left edge: its path touches it.
    let path = Rect::new(0.0, 500.0, 1100.0, 580.0);
    let before = (
        Rect::new(390.0, 920.0, 690.0, 1000.0),
        BTreeSet::new(),
        1.0,
        [950.0, 540.0],
    );
    let mut placed = before.clone();
    keep_on_canvas(&mut placed, path, master, canvas);
    // Its right end lands at 690 + 150 = 840, inside: nothing moves.
    assert_eq!(placed, before);
}

#[test]
fn a_move_that_peaks_between_samples_stays_on_the_new_canvas() {
    // 300 frames are sampled every third; the title darts right and back
    // at frame 31 alone, which no sample sees.
    let session: Session = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"10s","layers":[
        {"id":"bg","rect":"1920x1080","fill":"#101820"},
        {"id":"title","rect":"600x120","at":"center center","fill":"#FFFFFF",
         "anim":{"x":[{"t":"30f","v":960},{"t":"31f","v":1500},{"t":"32f","v":960}]}}]}"##
        .parse()
        .expect("a scene");
    let (layout, _) = layout(&session, 1080, 1920).expect("a layout");
    let title = layout.shown[1..]
        .iter()
        .find(|s| !s.hide.iter().any(|h| h == "title"))
        .expect("the title's group");
    // Its right edge at the peak, 1800 in the master, lands inside.
    let right = title.position[0] + (1800.0 - title.anchor[0]) * title.scale[0];
    assert!(right <= 1080.0, "{title:?} reaches {right}");
}

#[test]
fn a_flash_that_shows_only_between_samples_is_placed_with_the_content() {
    // 300 frames are sampled every third; the line flashes at frame 31
    // alone, which no sample sees.
    let session: Session = r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"10s","layers":[
        {"id":"bg","rect":"1920x1080","fill":"#101820"},
        {"id":"title","rect":"600x120","at":"center center","fill":"#FFFFFF"},
        {"id":"flash","rect":"800x10","at":"center 700","fill":"#FFFFFF",
         "anim":{"opacity":[{"t":"0f","v":0,"curve":"hold"},{"t":"31f","v":1,"curve":"hold"},{"t":"32f","v":0}]}}]}"##
        .parse()
        .expect("a scene");
    let (layout, _) = layout(&session, 1080, 1920).expect("a layout");
    // The cropped background does not draw it, and one group does, inside
    // the new canvas.
    assert!(
        layout.shown[0].hide.iter().any(|h| h == "flash"),
        "{layout:?}"
    );
    let drawn: Vec<&Shown> = layout.shown[1..]
        .iter()
        .filter(|s| !s.hide.iter().any(|h| h == "flash"))
        .collect();
    assert_eq!(drawn.len(), 1, "{layout:?}");
    let flash = drawn[0];
    for x in [560.0, 1360.0] {
        let at = flash.position[0] + (x - flash.anchor[0]) * flash.scale[0];
        assert!((0.0..=1080.0).contains(&at), "{flash:?} draws {x} at {at}");
    }
}

#[test]
fn a_cropped_background_is_not_cut_through_an_element() {
    // A 600 px window centred at 960 would cut the dot at 640..700.
    let dot = Rect::new(640.0, 500.0, 700.0, 560.0);
    let [x, y] = uncut(
        [960.0, 540.0],
        (600.0, 1080.0),
        &[vec![dot]],
        (1920.0, 1080.0),
    );
    let (x0, x1) = (x - 300.0, x + 300.0);
    assert!(x0 <= dot.x0 || x0 >= dot.x1, "{x}");
    assert!(x1 <= dot.x0 || x1 >= dot.x1, "{x}");
    assert!((x - 960.0).abs() <= 150.0 + 1e-9, "{x}");
    assert_eq!(y, 540.0);
    // An element that grows across the edge over its frames is cut at the
    // frames it crosses it, however wide its whole path.
    let grows = vec![
        Rect::new(640.0, 500.0, 700.0, 560.0),
        Rect::new(560.0, 420.0, 780.0, 640.0),
        Rect::new(200.0, 100.0, 1100.0, 1000.0),
    ];
    let [x, _] = uncut(
        [960.0, 540.0],
        (600.0, 1080.0),
        std::slice::from_ref(&grows),
        (1920.0, 1080.0),
    );
    let x0 = x - 300.0;
    assert!(grows[..2].iter().all(|r| x0 <= r.x0 || x0 >= r.x1), "{x}");
    // A centre that cuts nothing stays.
    assert_eq!(
        uncut([960.0, 540.0], (600.0, 1080.0), &[], (1920.0, 1080.0))[0],
        960.0
    );
}

/// The showcase film's first shot (the triage's finding 14): a 1920x360
/// band across the frame behind a line of text, a card and a title.
const FILM: &str = r##"{"nakkash":1,"size":"1080p","fps":30,"dur":"5s","bg":"#F1EEE7",
"layers":[
{"id":"band","rect":"1920x360","fill":"#15171C","at":"center 820","in":"fade-up 360px 14f out-expo","mblur":true},
{"id":"card","rect":"520x520 r32","fill":"#2F5D62","at":"1460 470","in":"rise 240px 16f out-back @4f","mblur":true},
{"id":"title","text":"Every","font":"Inter Variable 280 800","fill":"#15171C","at":"600 420","in":"rise 80px 12f out-back"},
{"id":"line","text":"frame.","font":"Inter Variable 280 800","fill":"#F1EEE7","at":"640 820","in":"fade-up 24px 12f out-cubic @8f"}
]}"##;

/// The layer of `layout` that draws `id`.
fn drawing<'a>(layout: &'a Layout, id: &str) -> &'a Shown {
    let drawn: Vec<&Shown> = layout
        .shown
        .iter()
        .filter(|s| !s.hide.iter().any(|h| h == id))
        .collect();
    assert_eq!(drawn.len(), 1, "{id} in {layout:?}");
    drawn[0]
}

#[rstest]
#[case::portrait(1080, 1920)]
#[case::square(1080, 1080)]
#[case::four_five(1080, 1350)]
fn a_band_across_the_frame_no_longer_makes_one_group(#[case] width: u32, #[case] height: u32) {
    let session: Session = FILM.parse().expect("a scene");
    let (layout, note) = layout(&session, width, height).expect("a layout");
    // Before, one layer drew all four at 0.50625 in 9:16: the band made
    // every piece one group as wide as the canvas. Now the band has its
    // layer, and the title, the card and the line each theirs.
    assert_eq!(layout.shown.len(), 4, "{note}: {layout:?}");
    let band = drawing(&layout, "band");
    assert!(
        ["title", "card", "line"]
            .iter()
            .all(|id| band.hide.iter().any(|h| h == id)),
        "{band:?}"
    );
    // Across, the master's canvas maps onto the new one: the band spans it,
    // stretched; down, it keeps the line's scale.
    let span = f64::from(width) / 1920.0 * 1.004;
    assert!((band.scale[0] - span).abs() < 1e-9, "{band:?}");
    assert_eq!(band.anchor[0], 960.0);
    assert_eq!(band.position[0], f64::from(width) / 2.0);
    let line = drawing(&layout, "line");
    assert_eq!(band.scale[1], line.scale[0], "{band:?} {line:?}");
    // It rides with the line it sits behind.
    let line_at = line.position[1] + (band.anchor[1] - line.anchor[1]) * line.scale[1];
    assert!(
        (band.position[1] - line_at).abs() < 1e-6,
        "{band:?} {line:?}"
    );
    // The words are drawn larger than the one group's 0.506: 1.00 in
    // 9:16, 0.81 in 4:5 and 0.65 in 1:1, where the three stacked fill the
    // height.
    for id in ["title", "line"] {
        let s = drawing(&layout, id).scale[0];
        assert!(s > 0.6, "{id} at {s}");
    }
}

#[test]
fn a_band_down_the_frame_spans_the_new_height() {
    // A portrait master with a strip down its left side, a word on it.
    let session: Session = r##"{"nakkash":1,"size":"1080x1920","dur":"1s","layers":[
        {"id":"strip","rect":"300x1920","at":"150 center","fill":"#101820"},
        {"id":"word","rect":"200x100","at":"150 960","fill":"#FFFFFF"},
        {"id":"title","rect":"500x200","at":"700 400","fill":"#E63946"}]}"##
        .parse()
        .expect("a scene");
    let (layout, _) = layout(&session, 1920, 1080).expect("a layout");
    let strip = drawing(&layout, "strip");
    let word = drawing(&layout, "word");
    assert!(
        (strip.scale[1] - 1080.0 / 1920.0 * 1.004).abs() < 1e-9,
        "{strip:?}"
    );
    assert_eq!(strip.scale[0], word.scale[0]);
    assert_eq!(strip.position[1], 540.0);
    let word_at = word.position[0] + (150.0 - word.anchor[0]) * word.scale[0];
    assert!(
        (strip.position[0] - word_at).abs() < 1e-6,
        "{strip:?} {word:?}"
    );
}

/// A piece of `kind` resting at `rect` on a 1920x1080 canvas.
fn piece(kind: Piece, rect: Rect) -> Seen {
    Seen {
        ids: vec!["p".into()],
        kind,
        boxes: vec![(0, rect), (1, rect)],
        coverage: 2.0 * rect.area() / (1920.0 * 1080.0),
        ..Seen::default()
    }
}

#[rstest]
#[case::band_across(Piece::Rect, Rect::new(0.0, 640.0, 1920.0, 1000.0), Part::Band(0))]
#[case::band_down(Piece::Rect, Rect::new(0.0, 0.0, 300.0, 1080.0), Part::Band(1))]
#[case::vector_shapes_that_wide(Piece::Shape, Rect::new(0.0, 640.0, 1920.0, 1000.0), Part::Content)]
#[case::picture_band(Piece::Picture, Rect::new(0.0, 0.0, 1920.0, 200.0), Part::Band(0))]
#[case::words_that_wide(Piece::Text, Rect::new(0.0, 400.0, 1920.0, 600.0), Part::Content)]
#[case::a_card_that_wide(Piece::Comp, Rect::new(0.0, 400.0, 1920.0, 600.0), Part::Content)]
#[case::inside_the_safe_area(Piece::Rect, Rect::new(100.0, 400.0, 1800.0, 600.0), Part::Content)]
#[case::past_the_safe_area_short_of_the_edges(
    Piece::Rect,
    Rect::new(95.0, 1021.0, 1825.0, 1023.0),
    Part::Content
)]
#[case::past_one_edge_only(Piece::Rect, Rect::new(0.0, 400.0, 1800.0, 600.0), Part::Content)]
#[case::wider_and_taller(Piece::Rect, Rect::new(0.0, 0.0, 1920.0, 1080.0), Part::Background)]
#[case::most_of_the_canvas(
    Piece::Picture,
    Rect::new(200.0, 100.0, 1700.0, 1000.0),
    Part::Background
)]
fn a_piece_is_a_band_on_the_axis_it_bleeds_on(
    #[case] kind: Piece,
    #[case] rect: Rect,
    #[case] expected: Part,
) {
    let canvas = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    assert_eq!(part(&piece(kind, rect), canvas), expected);
}

#[test]
fn a_strip_that_never_rests_is_content() {
    // A feed scrolling down through the frame: its path spans the canvas,
    // its box at any sample does not.
    let boxes: Vec<(usize, Rect)> = (0..6)
        .map(|n| {
            let y = n as f64 * 200.0;
            (n, Rect::new(0.0, y, 1920.0, y + 120.0))
        })
        .collect();
    let feed = Seen {
        ids: vec!["feed".into()],
        kind: Piece::Rect,
        coverage: 0.66,
        boxes,
        ..Seen::default()
    };
    let canvas = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    assert_eq!(part(&feed, canvas), Part::Content);
}
