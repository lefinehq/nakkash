//! The tracer's rules on synthetic pictures drawn by nakkash itself, and the
//! traced scenes drawn again by nakkash: thin dark is ink and wide dark a
//! fill, a dark-grey fill stays a fill, neighbours meet without a seam,
//! specks join their neighbour, and a small distinct colour is kept.

use std::path::PathBuf;

use nakkash_engine::{Image, Session};
use nakkash_trace::{Ink, Lab, Options, Role, Trace, delta_e_2000, report, trace};
use serde_json::{Value, json};

/// Where the fixtures' scenes say they are; nothing is read or written there.
fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixture.json")
}

/// A shape layer at the origin.
fn shape(id: &str, items: Value) -> Value {
    json!({ "id": id, "at": "0 0", "shapes": items })
}

/// A closed path through the corners of a rectangle.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0},{y0} L{x1},{y0} L{x1},{y1} L{x0},{y1} Z")
}

/// `layers` drawn on white, `width` by `height`.
fn draw(width: u32, height: u32, layers: Value) -> Image {
    let scene = json!({ "nakkash": 1, "size": format!("{width}x{height}"), "fps": 24, "dur": "1f", "bg": "#FFFFFF", "layers": layers });
    render(&scene)
}

fn render(scene: &Value) -> Image {
    Session::open_text(here(), scene.to_string())
        .expect("the scene reads")
        .render(0.0)
        .expect("it draws")
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 3] {
    let p = image.pixel(x, y).expect("inside the picture");
    [p[0], p[1], p[2]]
}

fn delta(a: [u8; 3], b: [u8; 3]) -> f64 {
    delta_e_2000(Lab::from_srgb(a), Lab::from_srgb(b))
}

fn ink_at(trace: &Trace, x: u32, y: u32) -> bool {
    trace.ink_mask[(y * trace.width + x) as usize]
}

/// The report of a trace, its scenes drawn by nakkash.
fn measured(source: &Image, trace: &Trace) -> report::Report {
    let drawn = render(&trace.scene());
    let ink = trace
        .ink_mask
        .contains(&true)
        .then(|| render(&trace.ink_scene()));
    report::measure(source, trace, &drawn, ink.as_ref()).expect("same sizes")
}

/// A 6 px line and an 80 px block, both near black.
fn line_and_block() -> Image {
    draw(
        200,
        200,
        json!([
            shape(
                "line",
                json!([{ "path": "M20,40 L180,40" }, { "stroke": "#101010", "width": 6 }])
            ),
            shape(
                "block",
                json!([{ "path": rect(60.0, 90.0, 140.0, 170.0) }, { "fill": "#101010" }])
            ),
        ]),
    )
}

#[test]
fn thin_dark_is_ink_and_wide_dark_is_a_fill() {
    let source = line_and_block();
    let traced = trace(&source, &Options::default()).expect("it traces");
    let roles: Vec<Role> = traced.layers.iter().map(|l| l.role).collect();
    assert!(
        roles.contains(&Role::Ink) && roles.contains(&Role::DarkFill),
        "{roles:?}"
    );
    assert!(ink_at(&traced, 100, 40), "the line is ink");
    assert!(!ink_at(&traced, 100, 130), "the block is not");
    let drawn = render(&traced.scene());
    assert!(
        delta(pixel(&drawn, 100, 130), [16, 16, 16]) < 2.0,
        "the block is drawn dark"
    );
    assert!(
        delta(pixel(&drawn, 100, 40), [16, 16, 16]) < 2.0,
        "and the line"
    );
    let report = measured(&source, &traced);
    assert!(report.ink_iou.expect("there is ink") > 0.9, "{report:?}");
    assert!(report.fill_delta_e < 1.0, "{report:?}");
}

#[test]
fn a_dark_grey_fill_with_grain_stays_one_fill_under_its_ink() {
    // Dark-grey cloth outlined in near black, with a black seam drawn on it
    // and grain a little darker and lighter than the cloth.
    let mut items = vec![
        json!({ "path": rect(30.0, 30.0, 170.0, 170.0) }),
        json!({ "fill": "#44454A" }),
    ];
    let mut grain = Vec::new();
    for i in 0..48u32 {
        let (x, y) = (40 + (i * 37) % 120, 40 + (i * 53) % 120);
        let colour = if i % 2 == 0 { "#393A3F" } else { "#50515A" };
        grain.push(shape(&format!("g{i}"), json!([{ "path": rect(f64::from(x), f64::from(y), f64::from(x + 2), f64::from(y + 1)) }, { "fill": colour }])));
    }
    items.push(json!({ "stroke": "#0A0A0A", "width": 5 }));
    let mut layers = vec![shape("cloth", Value::Array(items))];
    layers.extend(grain);
    layers.push(shape(
        "seam",
        json!([{ "path": "M60,100 L140,104" }, { "stroke": "#0A0A0A", "width": 4 }]),
    ));
    let source = draw(200, 200, Value::Array(layers));
    let traced = trace(&source, &Options::default()).expect("it traces");
    let drawn = render(&traced.scene());
    for (x, y) in [(60, 60), (150, 150), (100, 140)] {
        assert!(!ink_at(&traced, x, y), "the cloth at {x},{y} is not ink");
        assert!(
            delta(pixel(&drawn, x, y), [0x44, 0x45, 0x4A]) < 3.0,
            "the cloth at {x},{y} keeps its grey"
        );
    }
    assert!(ink_at(&traced, 100, 102), "the seam on the cloth is ink");
    assert_eq!(
        traced.stats.ink_regions, 2,
        "the outline and the seam, and no speckle"
    );
    let cloth: Vec<_> = traced
        .layers
        .iter()
        .filter(|l| delta(l.colour, [0x44, 0x45, 0x4A]) < 3.0)
        .collect();
    assert_eq!(cloth.len(), 1);
    assert_eq!(
        cloth[0].outlines.len(),
        1,
        "one outline, no holes from grain"
    );
}

/// A red square with a blue quadrilateral laid on it, meeting along a
/// slanted line.
fn red_and_blue() -> Image {
    draw(
        200,
        200,
        json!([
            shape(
                "red",
                json!([{ "path": rect(40.0, 40.0, 160.0, 160.0) }, { "fill": "#D02020" }])
            ),
            shape(
                "blue",
                json!([{ "path": "M120,40 L160,40 L160,160 L80,160 Z" }, { "fill": "#2040D0" }])
            ),
        ]),
    )
}

/// The most green on the slanted boundary: red and blue mix to at most
/// 0x40 of it, so anything more is white showing through.
fn most_green_on_the_seam(drawn: &Image) -> u8 {
    let mut most = 0;
    for y in 50..150u32 {
        let x = 120.0 - f64::from(y - 40) / 3.0;
        for dx in -2..=2 {
            let px = (x.floor() as i64 + dx) as u32;
            most = most.max(pixel(drawn, px, y)[1]);
        }
    }
    most
}

#[test]
fn neighbours_meet_without_a_seam() {
    let source = red_and_blue();
    let options = Options {
        ink: Ink::Off,
        ..Options::default()
    };
    let traced = trace(&source, &options).expect("it traces");
    assert_eq!(traced.stats.fill_regions, 2, "{:?}", traced.stats);
    let drawn = render(&traced.scene());
    assert!(
        most_green_on_the_seam(&drawn) <= 0x40 + 6,
        "{}",
        most_green_on_the_seam(&drawn)
    );
    // Without the trap the same shared boundary lets the white through:
    // the measure above sees a gap when there is one.
    let bare = trace(
        &source,
        &Options {
            trap: 0.0,
            ..options
        },
    )
    .expect("it traces");
    assert!(most_green_on_the_seam(&render(&bare.scene())) > 0x40 + 20);
}

#[test]
fn specks_join_the_fill_they_sit_in() {
    let mut layers = vec![shape(
        "square",
        json!([{ "path": rect(30.0, 30.0, 170.0, 170.0) }, { "fill": "#808080" }]),
    )];
    for i in 0..30u32 {
        let (x, y) = (40 + (i % 6) * 20, 40 + (i / 6) * 25);
        layers.push(shape(&format!("s{i}"), json!([{ "path": rect(f64::from(x), f64::from(y), f64::from(x + 2), f64::from(y + 2)) }, { "fill": "#5A5A5A" }])));
    }
    let source = draw(200, 200, Value::Array(layers));
    let traced = trace(&source, &Options::default()).expect("it traces");
    assert_eq!(traced.stats.fill_regions, 1, "{:?}", traced.stats);
    assert_eq!(
        traced.stats.colours, 2,
        "white and the grey: no colour for the specks"
    );
    assert!(delta(pixel(&render(&traced.scene()), 41, 41), [0x80, 0x80, 0x80]) < 2.0);
}

#[test]
fn a_small_saturated_region_is_kept_and_a_dull_one_joins() {
    let source = draw(
        200,
        200,
        json!([
            shape(
                "cloth",
                json!([{ "path": rect(30.0, 30.0, 170.0, 170.0) }, { "fill": "#7A7A8A" }])
            ),
            shape(
                "pin",
                json!([{ "path": rect(60.0, 60.0, 66.0, 66.0) }, { "fill": "#8A1CAA" }])
            ),
            shape(
                "stain",
                json!([{ "path": rect(120.0, 120.0, 126.0, 126.0) }, { "fill": "#6E6E80" }])
            ),
        ]),
    );
    // Both are 36 px, under the minimum area asked for.
    let options = Options {
        min_area: 64,
        ..Options::default()
    };
    let traced = trace(&source, &options).expect("it traces");
    assert!(
        traced
            .layers
            .iter()
            .any(|l| delta(l.colour, [0x8A, 0x1C, 0xAA]) < 5.0),
        "the pin has its layer"
    );
    let drawn = render(&traced.scene());
    assert!(
        delta(pixel(&drawn, 63, 63), [0x8A, 0x1C, 0xAA]) < 5.0,
        "and is drawn violet"
    );
    assert!(
        delta(pixel(&drawn, 123, 123), [0x7A, 0x7A, 0x8A]) < 3.0,
        "the stain joined the cloth"
    );
}

#[test]
fn a_trace_is_the_same_every_time_and_checks_clean() {
    let source = line_and_block();
    let one = trace(&source, &Options::default()).expect("it traces");
    let two = trace(&source, &Options::default()).expect("it traces");
    assert_eq!(one.scene().to_string(), two.scene().to_string());
    let session = Session::open_text(here(), one.scene().to_string()).expect("it reads");
    let report = session.check().expect("it checks");
    assert!(!report.has_errors(), "{report:?}");
}

#[test]
fn a_fixed_palette_is_drawn_as_given() {
    let source = red_and_blue();
    let options = Options {
        palette: Some(vec![[255, 255, 255], [200, 0, 0], [0, 0, 200]]),
        ink: Ink::Off,
        ..Options::default()
    };
    let traced = trace(&source, &options).expect("it traces");
    let mut colours: Vec<[u8; 3]> = traced.layers.iter().map(|l| l.colour).collect();
    colours.sort_unstable();
    assert_eq!(colours, vec![[0, 0, 200], [200, 0, 0]]);
    assert_eq!(traced.background, Some([255, 255, 255]));
}
