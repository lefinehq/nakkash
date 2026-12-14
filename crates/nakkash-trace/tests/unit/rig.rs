//! Parts for a rig (D141) on a figure drawn by nakkash itself: its parts
//! and joints are found where it was drawn, a bent elbow or knee leaves no
//! hole with the overlap and leaves one without, and the scene draws the
//! figure again at rest.

use std::path::PathBuf;

use nakkash_engine::{Image, Session};
use serde_json::{Value, json};

use super::{PartKind, Rig, RigOptions, rig};

const INK: &str = "#141414";
const JACKET: &str = "#6A5AA0";
const GLOVE: &str = "#3E6B2A";
const PANTS: &str = "#8A9A7A";
const SKIN: &str = "#9CC46A";

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixture.json")
}

pub(crate) fn render(scene: &Value) -> Image {
    Session::open_text(here(), scene.to_string())
        .expect("the scene reads")
        .render(0.0)
        .expect("it draws")
}

/// A box filled and inked.
fn piece(id: &str, x0: f64, y0: f64, x1: f64, y1: f64, colour: &str) -> Value {
    json!({ "id": id, "at": "0 0", "shapes": [
        { "path": format!("M{x0},{y0} L{x1},{y0} L{x1},{y1} L{x0},{y1} Z") },
        { "stroke": INK, "width": 3 },
        { "fill": colour },
    ]})
}

/// A figure in a T-pose: gloves past its sleeves, feet past its trousers,
/// a round head.
fn figure() -> Image {
    let layers = json!([
        piece("leg-l", 155.0, 300.0, 195.0, 440.0, PANTS),
        piece("leg-r", 205.0, 300.0, 245.0, 440.0, PANTS),
        piece("foot-l", 120.0, 440.0, 195.0, 466.0, SKIN),
        piece("foot-r", 205.0, 440.0, 280.0, 466.0, SKIN),
        piece("arm-l", 56.0, 160.0, 152.0, 192.0, JACKET),
        piece("arm-r", 248.0, 160.0, 344.0, 192.0, JACKET),
        piece("hand-l", 22.0, 154.0, 56.0, 198.0, GLOVE),
        piece("hand-r", 344.0, 154.0, 378.0, 198.0, GLOVE),
        piece("torso", 150.0, 150.0, 250.0, 302.0, JACKET),
        { "id": "head", "position": [200, 92], "shapes": [
            { "ellipse": [120, 110] }, { "stroke": INK, "width": 3 }, { "fill": SKIN },
        ]},
    ]);
    render(
        &json!({ "nakkash": 1, "size": "400x500", "fps": 24, "dur": "1f", "bg": "#FFFFFF", "layers": layers }),
    )
}

fn part<'a>(rig: &'a Rig, name: &str) -> &'a super::Part {
    rig.parts
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("a part `{name}`"))
}

fn near(p: [f64; 2], q: [f64; 2], within: f64) -> bool {
    libm::hypot(p[0] - q[0], p[1] - q[1]) <= within
}

#[test]
fn finds_every_part_with_its_parent() {
    let rig = rig(&figure(), &RigOptions::default()).expect("it splits");
    let names: Vec<&str> = rig.parts.iter().map(|p| p.name.as_str()).collect();
    for name in [
        "torso",
        "head",
        "upper-arm-left",
        "forearm-left",
        "hand-left",
        "upper-arm-right",
        "forearm-right",
        "hand-right",
        "thigh-left",
        "shin-left",
        "foot-left",
        "thigh-right",
        "shin-right",
        "foot-right",
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    assert_eq!(
        rig.parts[0].kind,
        PartKind::Torso,
        "the torso is drawn first"
    );
    let parent = |n: &str| part(&rig, n).parent.map(|q| rig.parts[q].name.as_str());
    assert_eq!(parent("hand-left"), Some("forearm-left"));
    assert_eq!(parent("forearm-left"), Some("upper-arm-left"));
    assert_eq!(parent("upper-arm-left"), Some("torso"));
    assert_eq!(parent("foot-right"), Some("shin-right"));
    assert_eq!(parent("head"), Some("torso"));
    // Each part is drawn after its parent.
    for (i, p) in rig.parts.iter().enumerate() {
        assert!(
            p.parent.is_none_or(|q| q < i),
            "{} after its parent",
            p.name
        );
    }
}

#[test]
fn joints_lie_where_colours_change_and_halfway() {
    let rig = rig(&figure(), &RigOptions::default()).expect("it splits");
    // Gloves begin at x 56 and 344, feet at y 440.
    assert!(
        near(part(&rig, "hand-left").pivot, [56.0, 176.0], 6.0),
        "{:?}",
        part(&rig, "hand-left").pivot
    );
    assert!(
        near(part(&rig, "hand-right").pivot, [344.0, 176.0], 6.0),
        "{:?}",
        part(&rig, "hand-right").pivot
    );
    assert!(
        near(part(&rig, "foot-left").pivot, [175.0, 440.0], 6.0),
        "{:?}",
        part(&rig, "foot-left").pivot
    );
    assert!(
        near(part(&rig, "foot-right").pivot, [225.0, 440.0], 6.0),
        "{:?}",
        part(&rig, "foot-right").pivot
    );
    // A shoulder at the torso's side, an elbow halfway to the wrist.
    let shoulder = part(&rig, "upper-arm-left").pivot;
    assert!((130.0..=175.0).contains(&shoulder[0]), "{shoulder:?}");
    let elbow = part(&rig, "forearm-left").pivot;
    let wrist = part(&rig, "hand-left").pivot;
    assert!(near(
        elbow,
        [
            (shoulder[0] + wrist[0]) / 2.0,
            (shoulder[1] + wrist[1]) / 2.0
        ],
        3.0
    ));
    // The neck between the torso's top and the head.
    let neck = part(&rig, "head").pivot;
    assert!(
        (130.0..=165.0).contains(&neck[1]) && (190.0..=210.0).contains(&neck[0]),
        "{neck:?}"
    );
}

/// The rig's scene with each elbow and knee bent by `bend` degrees through
/// its IK target, on a transparent background.
pub(crate) fn posed(rig: &Rig, bend: f64) -> Value {
    let mut scene = rig.scene();
    scene["bg"] = json!("#00000000");
    let layers = scene["layers"].as_array_mut().expect("layers");
    let mut moves = Vec::new();
    for layer in layers.iter_mut() {
        let Some(ik) = layer.get("ik").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        let lower = part(
            rig,
            layer["id"]
                .as_str()
                .expect("an id")
                .trim_start_matches("bone-"),
        );
        let upper = &rig.parts[lower.parent.expect("a parent")];
        let (m, e) = (lower.pivot, lower.tip);
        let (c, s) = (libm::cos(bend.to_radians()), libm::sin(bend.to_radians()));
        let v = [e[0] - m[0], e[1] - m[1]];
        let to = [m[0] + c * v[0] - s * v[1], m[1] + s * v[0] + c * v[1]];
        let rest = super::wrapped(super::angle(m, e) - super::angle(upper.pivot, m));
        let target = ik.split(' ').next().expect("a target").to_owned();
        layer["ik"] = json!(format!(
            "{target} {}",
            if rest + bend >= 0.0 { "cw" } else { "ccw" }
        ));
        moves.push((target, to));
    }
    for (target, to) in moves {
        let t = layers
            .iter_mut()
            .find(|l| l["id"] == json!(target))
            .expect("the target");
        t["position"] = json!(to);
    }
    scene
}

/// Pixels with nothing drawn inside the disc of each elbow and knee.
pub(crate) fn holes(rig: &Rig, image: &Image) -> u64 {
    let mut count = 0;
    for p in rig
        .parts
        .iter()
        .filter(|p| matches!(p.kind, PartKind::Forearm | PartKind::Shin))
    {
        for y in 0..image.height() {
            for x in 0..image.width() {
                let d = libm::hypot(
                    f64::from(x) + 0.5 - p.pivot[0],
                    f64::from(y) + 0.5 - p.pivot[1],
                );
                if d <= p.radius && image.pixel(x, y).expect("inside")[3] < 128 {
                    count += 1;
                }
            }
        }
    }
    count
}

#[test]
fn a_bent_joint_is_covered_only_with_the_overlap() {
    let source = figure();
    let with = rig(&source, &RigOptions::default()).expect("it splits");
    let without = rig(
        &source,
        &RigOptions {
            caps: false,
            ..RigOptions::default()
        },
    )
    .expect("it splits");
    for bend in [45.0, -45.0] {
        let covered = holes(&with, &render(&posed(&with, bend)));
        let open = holes(&without, &render(&posed(&without, bend)));
        assert!(
            covered <= 2,
            "{covered} px open at {bend}° with the overlap"
        );
        assert!(open > 100, "only {open} px open at {bend}° without it");
    }
    assert!(with.parts.iter().map(|p| p.completed).sum::<u64>() > 0);
    assert_eq!(without.parts.iter().map(|p| p.completed).sum::<u64>(), 0);
}

/// The share of the figure's pixels `drawn` within 24 levels of `source`.
pub(crate) fn drawn_again(rig: &Rig, source: &Image, drawn: &Image) -> f64 {
    let (mut same, mut figure_px) = (0u64, 0u64);
    for y in 0..source.height() {
        for x in 0..source.width() {
            if rig.owner[(y * source.width() + x) as usize] == u8::MAX {
                continue;
            }
            figure_px += 1;
            let (a, b) = (
                source.pixel(x, y).expect("in"),
                drawn.pixel(x, y).expect("in"),
            );
            let d = (0..3)
                .map(|k| i32::from(a[k]).abs_diff(i32::from(b[k])))
                .max()
                .unwrap_or(0);
            same += u64::from(d <= 24);
        }
    }
    same as f64 / figure_px as f64
}

#[test]
fn the_scene_draws_the_figure_again_at_rest() {
    let source = figure();
    let rig = rig(&source, &RigOptions::default()).expect("it splits");
    let parts = drawn_again(&rig, &source, &render(&rig.scene()));
    let whole = crate::trace(&source, &crate::Options::default()).expect("it traces");
    let traced = drawn_again(&rig, &source, &render(&whole.scene()));
    assert!(
        parts > 0.94 && parts >= traced - 0.03,
        "{parts} of the figure drawn again by its parts, {traced} by its trace"
    );
}

#[test]
fn the_same_picture_gives_the_same_scene() {
    let source = figure();
    let a = rig(&source, &RigOptions::default())
        .expect("it splits")
        .scene();
    let b = rig(&source, &RigOptions::default())
        .expect("it splits")
        .scene();
    assert_eq!(a.to_string(), b.to_string());
}

#[test]
fn a_plain_picture_has_no_figure() {
    let plain = render(
        &json!({ "nakkash": 1, "size": "64x64", "fps": 24, "dur": "1f", "bg": "#FFFFFF", "layers": [] }),
    );
    let error = rig(&plain, &RigOptions::default()).expect_err("nothing to split");
    assert!(error.to_string().contains("no figure"), "{error}");
}
