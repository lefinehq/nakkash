//! The failure modes the tracer was built against (D125, D132), each on
//! a synthetic picture drawn by nakkash with a map of what each pixel
//! truly is, traced and drawn again:
//!
//! - a dark-grey fill near the ink's threshold stays one grey fill;
//! - ink lines inside a near-black fill, and a light line inside a black
//!   one, are kept;
//! - small saturated regions keep their colours;
//! - grain adds no paths;
//! - saturated mid-dark fills are never ink, and a dark shading on one is
//!   kept as its own colour;
//! - a soft gradient is not cut at an edge it does not have;
//!
//! and the report's gate passes each trace, and fails a render that lost
//! a region.

use std::path::PathBuf;

use nakkash_engine::{Image, Session};
use nakkash_trace::report::{self, Gate};
use nakkash_trace::{Lab, Options, Trace, delta_e_2000, trace};
use serde_json::{Value, json};

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixture.json")
}

fn render(scene: &Value) -> Image {
    Session::open_text(here(), scene.to_string())
        .expect("the scene reads")
        .render(0.0)
        .expect("it draws")
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0},{y0} L{x1},{y0} L{x1},{y1} L{x0},{y1} Z")
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// What a part is painted with.
#[derive(Clone, Copy)]
enum Paint {
    Fill,
    Stroke(f64),
    /// A gradient across the picture from one colour to another; in the
    /// truth map, its class's flat colour.
    Gradient([u8; 3], [u8; 3]),
}

/// A part of a picture: a path painted in its class's colour. The first
/// part is on top.
struct Part {
    path: String,
    paint: Paint,
    class: usize,
}

fn fill(path: String, class: usize) -> Part {
    Part {
        path,
        paint: Paint::Fill,
        class,
    }
}

fn line(path: &str, width: f64, class: usize) -> Part {
    Part {
        path: path.into(),
        paint: Paint::Stroke(width),
        class,
    }
}

fn outlined(path: String, width: f64, class: usize, ink: usize) -> [Part; 2] {
    [
        Part {
            path: path.clone(),
            paint: Paint::Stroke(width),
            class: ink,
        },
        fill(path, class),
    ]
}

/// The parts drawn in `colours`, one a class; `truth` draws gradients
/// flat.
fn scene(size: [u32; 2], parts: &[Part], colours: &[[u8; 3]], truth: bool) -> Value {
    let layers: Vec<Value> = parts
        .iter()
        .enumerate()
        .rev()
        .map(|(i, p)| {
            let colour = hex(colours[p.class]);
            let paint = match p.paint {
                Paint::Fill => json!({ "fill": colour }),
                Paint::Gradient(..) if truth => json!({ "fill": colour }),
                Paint::Gradient(a, b) => json!({
                    "gradient-fill": [{ "stop": hex(a) }, { "stop": hex(b), "offset": 1 }],
                    "start": [0, 0],
                    "end": [size[0], 0],
                }),
                Paint::Stroke(width) => json!({ "stroke": colour, "width": width, "cap": "round" }),
            };
            json!({ "id": format!("p{i}"), "at": "0 0", "shapes": [{ "path": p.path }, paint] })
        })
        .collect();
    json!({
        "nakkash": 1, "size": format!("{}x{}", size[0], size[1]), "fps": 24, "dur": "1f",
        "bg": hex(colours[0]), "layers": layers,
    })
}

/// Grain of up to `amount` levels, the same on every channel, from a hash
/// of the pixel's place.
fn grain(image: &Image, amount: u32) -> Image {
    let (w, h) = (image.width(), image.height());
    let mut px = image.pixels().to_vec();
    for y in 0..h {
        for x in 0..w {
            let mut s =
                (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)).wrapping_add(0x9E37_79B9);
            s ^= s >> 13;
            s = s.wrapping_mul(0x5BD1_E995);
            s ^= s >> 15;
            let n = i32::try_from(s % (2 * amount + 1)).expect("small") - amount as i32;
            let i = ((y * w + x) * 4) as usize;
            for c in &mut px[i..i + 3] {
                *c = (i32::from(*c) + n).clamp(0, 255) as u8;
            }
        }
    }
    Image::new(w, h, px).expect("the same size")
}

/// Colours far apart, one a class, for the truth map.
const CLASS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [255, 255, 0],
    [0, 255, 255],
    [255, 0, 255],
    [0, 0, 0],
];

const INK: [u8; 3] = [10, 10, 10];

/// The least ink IoU of these small pictures' thin lines.
const SMALL_INK_IOU: f64 = 0.7;

fn de(a: [u8; 3], b: [u8; 3]) -> f64 {
    delta_e_2000(Lab::from_srgb(a), Lab::from_srgb(b))
}

/// A synthetic picture: its parts, its classes' colours (the background
/// first, the ink second), and its grain.
struct Case {
    size: [u32; 2],
    parts: Vec<Part>,
    colours: Vec<[u8; 3]>,
    grain: u32,
}

/// One class of a traced case, over the pixels the truth map holds wholly
/// that class.
#[derive(Debug, Clone, Copy)]
struct Class {
    /// The share drawn within 6 of its colour.
    kept: f64,
    /// The share drawn within 6 of the ink's colour.
    inked: f64,
    /// The mean CIEDE2000 from its colour.
    delta_e: f64,
}

struct Traced {
    source: Image,
    trace: Trace,
    drawn: Image,
    classes: Vec<Class>,
}

impl Case {
    fn source(&self) -> Image {
        let clean = render(&scene(self.size, &self.parts, &self.colours, false));
        match self.grain {
            0 => clean,
            g => grain(&clean, g),
        }
    }

    fn traced(&self) -> Traced {
        let n = self.colours.len();
        let source = self.source();
        let truth = render(&scene(self.size, &self.parts, &CLASS[..n], true));
        let trace = trace(&source, &Options::default()).expect("it traces");
        let drawn = render(&trace.scene());
        let mut sums = vec![[0.0f64; 4]; n];
        for (t, d) in truth
            .pixels()
            .chunks_exact(4)
            .zip(drawn.pixels().chunks_exact(4))
        {
            let Some(c) = CLASS[..n].iter().position(|k| k[..] == t[..3]) else {
                continue;
            };
            let d = [d[0], d[1], d[2]];
            let e = de(d, self.colours[c]);
            let s = &mut sums[c];
            s[0] += 1.0;
            s[1] += f64::from(u8::from(e < 6.0));
            s[2] += f64::from(u8::from(c != 1 && de(d, INK) < 6.0));
            s[3] += e;
        }
        let classes = sums
            .iter()
            .map(|s| {
                let n = s[0].max(1.0);
                Class {
                    kept: s[1] / n,
                    inked: s[2] / n,
                    delta_e: s[3] / n,
                }
            })
            .collect();
        Traced {
            source,
            trace,
            drawn,
            classes,
        }
    }
}

impl Traced {
    fn report(&self) -> report::Report {
        let ink = self
            .trace
            .ink_mask
            .contains(&true)
            .then(|| render(&self.trace.ink_scene()));
        report::measure(&self.source, &self.trace, &self.drawn, ink.as_ref()).expect("the sizes")
    }

    fn paths(&self) -> usize {
        let s = &self.trace.stats;
        s.fill_paths + s.ink_paths + s.ink_strokes
    }

    /// Every class's measures and the report, for a failing assertion.
    fn says(&self) -> String {
        format!("{:?} {:?}", self.classes, self.trace.stats)
    }

    /// The report has nothing wrong, and passes the default gate but for
    /// the ink IoU, which lines 2 to 4 px wide on a picture this small
    /// hold under it (D126).
    fn passes(&self) {
        let report = self.report();
        assert_eq!(report.wrong_pieces, 0, "{report:?}");
        let gate = Gate {
            ink_iou: SMALL_INK_IOU,
            ..Gate::default()
        };
        assert_eq!(gate.check(&report), Vec::new(), "{report:?}");
    }
}

/// A box of `fill` outlined in ink, with two seams of ink across it.
fn cloth(fill: [u8; 3], grain: u32) -> Case {
    let mut parts = vec![
        line("M60,140 L190,130", 2.0, 1),
        line("M70,80 C110,70 140,110 180,95", 3.0, 1),
    ];
    parts.extend(outlined(rect(40.0, 30.0, 200.0, 170.0), 4.0, 2, 1));
    Case {
        size: [240, 200],
        parts,
        colours: vec![[255, 255, 255], INK, fill],
        grain,
    }
}

#[test]
fn a_dark_grey_fill_near_the_ink_stays_one_grey_fill() {
    // L* about 20, 26 and 32: under the ink's lightness, every one.
    for grey in [[0x30, 0x31, 0x35], [0x3C, 0x3D, 0x42], [0x4A, 0x4B, 0x50]] {
        let traced = cloth(grey, 7).traced();
        let cloth = traced.classes[2];
        assert!(cloth.kept > 0.99, "{grey:?}: {}", traced.says());
        assert!(
            cloth.inked < 0.001,
            "{grey:?}: none of it ink: {}",
            traced.says()
        );
        assert_eq!(
            traced.trace.stats.ink_regions, 3,
            "the outline and two seams, no speckle"
        );
        assert!(traced.classes[1].kept > 0.97, "{grey:?}: {}", traced.says());
        traced.passes();
    }
}

#[test]
fn ink_lines_inside_a_near_black_fill_are_kept() {
    // The ink is 7.8 from the fill by CIEDE2000, under the merge distance:
    // only its crisp edge holds it apart.
    let parts = |fill| {
        let mut parts = vec![
            line("M60,140 L190,130", 2.5, 1),
            line("M70,80 C110,70 140,110 180,95", 3.0, 1),
            line("M90,50 L100,150", 2.0, 1),
        ];
        parts.extend(outlined(rect(40.0, 30.0, 200.0, 170.0), 4.0, 2, 1));
        Case {
            size: [240, 200],
            parts,
            colours: vec![[255, 255, 255], INK, fill],
            grain: 4,
        }
    };
    for fill in [[0x26, 0x26, 0x2A], [0x1C, 0x1C, 0x1E]] {
        let traced = parts(fill).traced();
        assert!(traced.classes[1].kept > 0.95, "{fill:?}: {}", traced.says());
        assert!(traced.classes[2].kept > 0.99, "{fill:?}: {}", traced.says());
        assert!(traced.trace.stats.ink_strokes >= 3, "{}", traced.says());
        traced.passes();
    }
}

#[test]
fn a_light_line_inside_a_black_fill_is_kept() {
    // A grey highlight 3 px wide in a block of the ink's own colour (a
    // hair), beside a skin panel outlined in ink: a light line on a dark
    // fill, not ink drawn faintly.
    let mut parts = vec![
        line("M50,90 C70,80 90,120 125,105", 3.0, 2),
        fill(rect(40.0, 30.0, 135.0, 170.0), 1),
        line("M165,100 L205,110", 3.0, 1),
    ];
    parts.extend(outlined(rect(150.0, 30.0, 220.0, 170.0), 3.0, 3, 1));
    let case = Case {
        size: [240, 200],
        parts,
        colours: vec![[255, 255, 255], INK, [0x4D, 0x4D, 0x4B], [0xE8, 0xC4, 0xA0]],
        grain: 2,
    };
    let traced = case.traced();
    assert!(traced.classes[2].kept > 0.9, "{}", traced.says());
    assert!(traced.classes[1].kept > 0.99, "{}", traced.says());
    traced.passes();
}

#[test]
fn small_saturated_regions_keep_their_colours() {
    // A grey blazer with a violet pin 6 px square and a red dot 4 px
    // square, under a rust collar 5 px tall, under skin.
    let mut parts = vec![
        fill(rect(120.0, 60.0, 126.0, 66.0), 3),
        fill(rect(60.0, 100.0, 64.0, 104.0), 6),
        fill(rect(70.0, 40.0, 170.0, 45.0), 4),
    ];
    parts.extend(outlined(rect(40.0, 45.0, 200.0, 170.0), 3.0, 2, 1));
    parts.push(fill(rect(60.0, 10.0, 180.0, 45.0), 5));
    let colours = vec![
        [255, 255, 255],
        INK,
        [0x6E, 0x6E, 0x74],
        [0x7A, 0x3F, 0xD0],
        [0xB5, 0x56, 0x2A],
        [0xE8, 0xC4, 0xA0],
        [0xD0, 0x20, 0x20],
    ];
    let traced = Case {
        size: [240, 200],
        parts,
        colours: colours.clone(),
        grain: 3,
    }
    .traced();
    assert!(traced.classes[3].kept > 0.95, "the pin: {}", traced.says());
    assert!(
        traced.classes[4].kept > 0.9,
        "the collar: {}",
        traced.says()
    );
    // The dot is drawn rounder than its four pixels, but red.
    let dot = traced.drawn.pixel(62, 102).expect("inside");
    assert!(
        de([dot[0], dot[1], dot[2]], colours[6]) < 3.0,
        "the dot: {dot:?}"
    );
    // The antialiased rims of the thin ink are no colours of their own.
    assert_eq!(
        traced.trace.stats.colours,
        colours.len(),
        "{}",
        traced.says()
    );
    assert!(traced.paths() <= 12, "{}", traced.says());
    traced.passes();
}

/// Two fills outlined in ink on paper, a curve across them.
fn paper(grain: u32) -> Case {
    let mut parts = vec![line("M70,80 C110,70 140,110 180,95", 3.0, 1)];
    parts.extend(outlined(rect(30.0, 30.0, 120.0, 170.0), 3.0, 2, 1));
    parts.extend(outlined(rect(120.0, 30.0, 210.0, 170.0), 3.0, 3, 1));
    let colours = vec![
        [0xF4, 0xEF, 0xE4],
        INK,
        [0xC8, 0x8A, 0x5A],
        [0x5A, 0x7A, 0xA8],
    ];
    Case {
        size: [240, 200],
        parts,
        colours,
        grain,
    }
}

#[test]
fn grain_adds_no_paths() {
    let clean = paper(0).traced();
    for amount in [8, 14] {
        let grainy = paper(amount).traced();
        assert!(
            grainy.paths() <= clean.paths(),
            "{amount}: {}",
            grainy.says()
        );
        assert_eq!(grainy.trace.stats.colours, 4, "{amount}: {}", grainy.says());
        assert!(
            grainy.classes.iter().all(|c| c.kept > 0.99),
            "{}",
            grainy.says()
        );
        grainy.passes();
    }
}

#[test]
fn saturated_mid_dark_fills_are_never_ink() {
    // A teal and a purple panel outlined in ink, a teal strap 5 px wide on
    // the purple, and a dark teal shading on the teal, 7 from it.
    let mut parts = vec![
        line("M150,60 L150,160", 5.0, 4),
        fill(rect(60.0, 110.0, 110.0, 160.0), 5),
    ];
    parts.extend(outlined(rect(30.0, 30.0, 120.0, 170.0), 3.0, 2, 1));
    parts.extend(outlined(rect(120.0, 30.0, 210.0, 170.0), 3.0, 3, 1));
    let colours = vec![
        [255, 255, 255],
        INK,
        [0x1E, 0x5A, 0x5E],
        [0x4A, 0x2C, 0x6E],
        [0x1E, 0x5A, 0x5E],
        [0x16, 0x46, 0x4A],
    ];
    let traced = Case {
        size: [240, 200],
        parts,
        colours,
        grain: 4,
    }
    .traced();
    for (c, what) in [(2, "teal"), (3, "purple"), (4, "strap"), (5, "shading")] {
        let class = traced.classes[c];
        assert_eq!(class.inked, 0.0, "the {what}: {}", traced.says());
        assert!(class.kept > 0.95, "the {what}: {}", traced.says());
        assert!(class.delta_e < 1.0, "the {what}: {}", traced.says());
    }
    traced.passes();
}

#[test]
fn a_soft_gradient_is_not_cut_at_an_edge() {
    let parts = vec![
        Part {
            path: rect(30.0, 30.0, 210.0, 170.0),
            paint: Paint::Stroke(3.0),
            class: 1,
        },
        Part {
            path: rect(30.0, 30.0, 210.0, 170.0),
            paint: Paint::Gradient([0x2A, 0x62, 0x68], [0x4A, 0x9A, 0xA0]),
            class: 2,
        },
    ];
    let case = Case {
        size: [240, 200],
        parts,
        colours: vec![[255, 255, 255], INK, [0x3A, 0x7E, 0x84]],
        grain: 4,
    };
    let traced = case.traced();
    // Bands at the merge distance at most, as before the split: no edge
    // the gradient does not have.
    assert!(traced.trace.stats.colours <= 4, "{}", traced.says());
    assert!(traced.paths() <= 4, "{}", traced.says());
}

#[test]
fn the_gate_fails_a_render_that_lost_a_region() {
    // The pin of the blazer, painted over in the blazer's grey.
    let mut parts = vec![fill(rect(120.0, 60.0, 132.0, 72.0), 3)];
    parts.extend(outlined(rect(40.0, 45.0, 200.0, 170.0), 3.0, 2, 1));
    let colours = vec![[255, 255, 255], INK, [0x6E, 0x6E, 0x74], [0x7A, 0x3F, 0xD0]];
    let case = Case {
        size: [240, 200],
        parts,
        colours: colours.clone(),
        grain: 0,
    };
    let traced = case.traced();
    traced.passes();
    let lost = render(&scene(case.size, &case.parts[1..], &colours, false));
    let ink = render(&traced.trace.ink_scene());
    let report =
        report::measure(&traced.source, &traced.trace, &lost, Some(&ink)).expect("the sizes");
    assert_eq!(report.wrong_pieces, 1, "{report:?}");
    assert_eq!(report.wrong_largest, 12 * 12, "{report:?}");
    let breaches = Gate::default().check(&report);
    let named: Vec<&str> = breaches.iter().map(|b| b.measure).collect();
    assert_eq!(named, ["wrong", "wrong-largest"], "{breaches:?}");
    // A gate file sets the limits it names and keeps the rest.
    let loose = Gate::from_text(r#"{ "wrong": 0.01, "wrong-largest": 200 }"#).expect("it reads");
    assert_eq!(loose.check(&report), Vec::new());
    assert_eq!(loose.ink_iou, Gate::default().ink_iou);
    let refused = Gate::from_text(r#"{ "wrongs": 1 }"#).expect_err("no such limit");
    assert!(refused.to_string().contains("wrongs"), "{refused}");
}
