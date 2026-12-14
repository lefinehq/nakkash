//! Arms drawn over the body (D164) on figures drawn by nakkash itself, each
//! with the truth map of its parts: which part each pixel was drawn as.
//! Part assignment is measured against it with the search off (D141 alone),
//! with the torso's ink regions, and with a segmentation that answers with
//! the drawn parts (standing in for a model, which is not run in tests).

use nakkash_engine::Image;
use rstest::rstest;
use serde_json::{Value, json};

use crate::rig::tests::{holes, posed, render};
use crate::rig::{PartKind, Prompt, Rig, RigOptions, Segment, Segmentation, rig, rig_with};

const INK: &str = "#141414";
const JACKET: &str = "#6A5AA0";
const GLOVE: &str = "#3E6B2A";
const PANTS: &str = "#8A9A7A";
const SKIN: &str = "#9CC46A";
const POCKET: &str = "#C8A050";
const BELT: &str = "#4A2E1E";

/// A shape of a test figure: where it is drawn, and which part it is.
#[derive(Clone)]
struct Shape {
    /// The part it is, as the rig names it.
    part: &'static str,
    /// A box (`[x0, y0, x1, y1]`), or an ellipse (`[cx, cy, w, h]`).
    rect: [f64; 4],
    ellipse: bool,
    colour: &'static str,
    /// Which sides are inked: left, top, right, bottom.
    inked: [bool; 4],
    /// Ink lines drawn as well, `[x0, y0, x1, y1]`.
    lines: Vec<[f64; 4]>,
}

fn boxed(part: &'static str, rect: [f64; 4], colour: &'static str) -> Shape {
    Shape {
        part,
        rect,
        ellipse: false,
        colour,
        inked: [true; 4],
        lines: Vec::new(),
    }
}

/// A figure: its shapes, top first.
struct Figure {
    shapes: Vec<Shape>,
}

impl Figure {
    /// The part drawn at a pixel, by its centre within the ink's half
    /// width of a shape; `None` off the figure.
    fn truth(&self, x: u32, y: u32) -> Option<&'static str> {
        let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        self.shapes
            .iter()
            .find(|s| {
                let [a, b, c, d] = s.rect;
                match s.ellipse {
                    true => {
                        let (rx, ry) = (c / 2.0 + 1.5, d / 2.0 + 1.5);
                        ((px - a) / rx).powi(2) + ((py - b) / ry).powi(2) <= 1.0
                    }
                    false => px >= a - 1.5 && px <= c + 1.5 && py >= b - 1.5 && py <= d + 1.5,
                }
            })
            .map(|s| s.part)
    }

    fn image(&self) -> Image {
        // Layers draw bottom first: the last shape first, its fill under
        // its ink.
        let layers: Vec<Value> = self
            .shapes
            .iter()
            .enumerate()
            .rev()
            .flat_map(|(i, s)| {
                let [a, b, c, d] = s.rect;
                if s.ellipse {
                    return vec![json!({ "id": format!("s{i}"), "position": [a, b], "shapes": [
                        { "ellipse": [c, d] }, { "stroke": INK, "width": 3 }, { "fill": s.colour },
                    ]})];
                }
                let corners = [[a, d], [a, b], [c, b], [c, d]];
                let mut ink: Vec<Value> = (0..4)
                    .filter(|&k| s.inked[k])
                    .map(|k| {
                        let (p, q) = (corners[k], corners[(k + 1) % 4]);
                        json!({ "path": format!("M{},{} L{},{}", p[0], p[1], q[0], q[1]) })
                    })
                    .chain(s.lines.iter().map(|l| {
                        json!({ "path": format!("M{},{} L{},{}", l[0], l[1], l[2], l[3]) })
                    }))
                    .collect();
                ink.push(json!({ "stroke": INK, "width": 3, "cap": "square" }));
                vec![
                    json!({ "id": format!("s{i}"), "at": "0 0", "shapes": [
                        { "path": format!("M{a},{b} L{c},{b} L{c},{d} L{a},{d} Z") },
                        { "fill": s.colour },
                    ]}),
                    json!({ "id": format!("s{i}-ink"), "at": "0 0", "shapes": ink }),
                ]
            })
            .collect();
        render(
            &json!({ "nakkash": 1, "size": "400x500", "fps": 24, "dur": "1f", "bg": "#FFFFFF", "layers": layers }),
        )
    }
}

/// The body: legs, feet, a torso, a head; an arm out to the left unless
/// `left` is drawn over the body too.
fn body(left_out: bool, right_out: bool) -> Vec<Shape> {
    let mut s = Vec::new();
    if left_out {
        s.push(boxed("hand-left", [22.0, 154.0, 56.0, 198.0], GLOVE));
        s.push(boxed("forearm-left", [56.0, 160.0, 142.0, 192.0], JACKET));
    }
    if right_out {
        s.push(boxed("hand-right", [344.0, 154.0, 378.0, 198.0], GLOVE));
        s.push(boxed("forearm-right", [258.0, 160.0, 344.0, 192.0], JACKET));
    }
    s.push(boxed("torso", [140.0, 150.0, 260.0, 302.0], JACKET));
    s.push(boxed("thigh-left", [155.0, 300.0, 195.0, 440.0], PANTS));
    s.push(boxed("thigh-right", [205.0, 300.0, 245.0, 440.0], PANTS));
    s.push(boxed("foot-left", [120.0, 440.0, 195.0, 466.0], SKIN));
    s.push(boxed("foot-right", [205.0, 440.0, 280.0, 466.0], SKIN));
    s.push(Shape {
        part: "head",
        rect: [200.0, 92.0, 120.0, 110.0],
        ellipse: true,
        colour: SKIN,
        inked: [true; 4],
        lines: Vec::new(),
    });
    s
}

/// The right arm over the body: the upper arm down the right side, the
/// forearm across the belly, the hand on it; top first.
fn right_over() -> Vec<Shape> {
    vec![
        boxed("hand-right", [168.0, 198.0, 196.0, 248.0], GLOVE),
        boxed("forearm-right", [196.0, 206.0, 260.0, 240.0], JACKET),
        boxed("upper-arm-right", [224.0, 150.0, 260.0, 240.0], JACKET),
    ]
}

/// The right arm hanging down the right side over the body, the hand in
/// front of the hip; top first.
fn hanging() -> Vec<Shape> {
    vec![
        boxed("hand-right", [232.0, 276.0, 256.0, 300.0], GLOVE),
        boxed("forearm-right", [228.0, 224.0, 260.0, 276.0], JACKET),
        boxed("upper-arm-right", [228.0, 150.0, 260.0, 224.0], JACKET),
    ]
}

/// The same, mirrored onto the left.
fn left_over() -> Vec<Shape> {
    mirrored(right_over())
}

/// Right arm shapes mirrored onto the left.
fn mirrored(shapes: Vec<Shape>) -> Vec<Shape> {
    shapes
        .into_iter()
        .map(|mut s| {
            let [a, b, c, d] = s.rect;
            s.rect = [400.0 - c, b, 400.0 - a, d];
            s.part = match s.part {
                "hand-right" => "hand-left",
                "forearm-right" => "forearm-left",
                _ => "upper-arm-left",
            };
            s.inked = [s.inked[2], s.inked[1], s.inked[0], s.inked[3]];
            s
        })
        .collect()
}

/// The test figures, by name.
fn figures() -> Vec<(&'static str, Figure)> {
    let with = |arms: Vec<Shape>, rest: Vec<Shape>| Figure {
        shapes: arms.into_iter().chain(rest).collect(),
    };
    let mut open = right_over();
    // The upper arm open into the body at the shoulder: its inner line
    // stops short of the armpit, so no ink parts it from the jacket there.
    open[2].inked = [false, true, true, true];
    open[2].lines = vec![[224.0, 186.0, 224.0, 240.0]];
    let mut distracted = right_over();
    distracted.push(boxed("torso", [150.0, 278.0, 180.0, 298.0], POCKET));
    distracted.push(boxed("torso", [140.0, 260.0, 260.0, 270.0], BELT));
    vec![
        ("right arm over", with(right_over(), body(true, false))),
        ("left arm over", with(left_over(), body(false, true))),
        (
            "both arms hanging over",
            with(
                hanging().into_iter().chain(mirrored(hanging())).collect(),
                body(false, false),
            ),
        ),
        (
            "arm over, pocket and belt",
            with(distracted, body(true, false)),
        ),
        ("arm over, open shoulder", with(open, body(true, false))),
    ]
}

/// A part's limb: what the truth map can say of parts the axis splits by
/// its own joints.
fn limb(name: &str) -> &str {
    match name {
        "torso" | "head" => name,
        n if n.ends_with("left") && (n.contains("arm") || n.starts_with("hand")) => "arm-left",
        n if n.ends_with("right") && (n.contains("arm") || n.starts_with("hand")) => "arm-right",
        n if n.ends_with("left") => "leg-left",
        n if n.ends_with("right") => "leg-right",
        n => n,
    }
}

/// Part assignment against the truth map.
#[derive(Debug, Clone, Copy)]
struct Score {
    /// The share of the figure's pixels given to the right limb.
    limbs: f64,
    /// Over the arms drawn over the body: the mean IoU of their upper arm,
    /// forearm and hand against the drawn ones.
    arm_iou: f64,
    /// Parts found.
    parts: usize,
}

fn score(rig: &Rig, figure: &Figure, over: &[&str]) -> Score {
    let (mut right, mut total) = (0u64, 0u64);
    let mut inter = vec![0u64; over.len()];
    let mut union = vec![0u64; over.len()];
    for y in 0..rig.height {
        for x in 0..rig.width {
            let o = rig.owner[(y * rig.width + x) as usize];
            let truth = figure.truth(x, y);
            let got = (o != u8::MAX).then(|| rig.parts[o as usize].name.as_str());
            if let Some(t) = truth {
                total += 1;
                right += u64::from(got.is_some_and(|g| limb(g) == limb(t)));
            }
            for (k, name) in over.iter().enumerate() {
                let (a, b) = (truth == Some(name), got == Some(name));
                inter[k] += u64::from(a && b);
                union[k] += u64::from(a || b);
            }
        }
    }
    let ious: Vec<f64> = inter
        .iter()
        .zip(&union)
        .map(|(&i, &u)| if u == 0 { 1.0 } else { i as f64 / u as f64 })
        .collect();
    Score {
        limbs: right as f64 / total as f64,
        arm_iou: if ious.is_empty() {
            1.0
        } else {
            ious.iter().sum::<f64>() / ious.len() as f64
        },
        parts: rig.parts.len(),
    }
}

/// The arms each figure draws over the body.
fn over_parts(name: &str) -> Vec<&'static str> {
    let right = ["upper-arm-right", "forearm-right", "hand-right"];
    let left = ["upper-arm-left", "forearm-left", "hand-left"];
    match name {
        "left arm over" => left.to_vec(),
        "both arms hanging over" => left.into_iter().chain(right).collect(),
        _ => right.to_vec(),
    }
}

/// A segmentation that answers each prompt with the drawn part's whole
/// arm, as a model that sees the arm would: the truth map's arm under the
/// point, or nothing.
struct Drawn<'f> {
    figure: &'f Figure,
    calls: usize,
}

impl Segment for Drawn<'_> {
    fn name(&self) -> String {
        "drawn-parts".to_owned()
    }

    fn masks(
        &mut self,
        image: &nakkash_raster::Image,
        prompts: &[Prompt],
    ) -> nakkash_format::Result<Vec<Vec<bool>>> {
        self.calls += 1;
        let (w, h) = (image.width(), image.height());
        Ok(prompts
            .iter()
            .map(|p| {
                let at = self
                    .figure
                    .truth(p.include[0] as u32, p.include[1] as u32)
                    .map(limb);
                (0..h)
                    .flat_map(|y| (0..w).map(move |x| (x, y)))
                    .map(|(x, y)| {
                        at.is_some_and(|a| a.starts_with("arm"))
                            && self.figure.truth(x, y).map(limb) == at
                    })
                    .collect()
            })
            .collect())
    }
}

fn off() -> RigOptions {
    RigOptions {
        over: false,
        ..RigOptions::default()
    }
}

#[rstest]
#[case::right_arm_over("right arm over")]
#[case::left_arm_over("left arm over")]
#[case::both_arms_hanging_over("both arms hanging over")]
#[case::pocket_and_belt("arm over, pocket and belt")]
#[case::open_shoulder("arm over, open shoulder")]
fn arms_over_the_body_are_found_by_their_ink(#[case] name: &str) {
    let (_, figure) = figures()
        .into_iter()
        .find(|(n, _)| *n == name)
        .expect("the figure");
    let image = figure.image();
    let over = over_parts(name);
    let before = rig(&image, &off()).expect("it splits");
    let after = rig(&image, &RigOptions::default()).expect("it splits");
    let mut model = Drawn {
        figure: &figure,
        calls: 0,
    };
    let modelled = rig_with(&image, &RigOptions::default(), Some(&mut model)).expect("it splits");
    let (b, a, m) = (
        score(&before, &figure, &over),
        score(&after, &figure, &over),
        score(&modelled, &figure, &over),
    );
    // The numbers for the record: `--no-capture` prints them.
    let line = format!(
        "{name}: limbs {:.3} -> {:.3} (model {:.3}); arm IoU {:.3} -> {:.3} (model {:.3}); parts {} -> {} (model {})",
        b.limbs, a.limbs, m.limbs, b.arm_iou, a.arm_iou, m.arm_iou, b.parts, a.parts, m.parts
    );
    eprintln!("{line}");
    assert_eq!(before.segmentation, Segmentation::Off);
    assert_eq!(after.segmentation, Segmentation::InkRegions);
    assert_eq!(
        modelled.segmentation,
        Segmentation::Model("drawn-parts".to_owned())
    );
    assert_eq!(model.calls, 1, "{line}: one call, every prompt at once");
    assert_eq!(m.parts, 14, "{line}");
    assert!(m.arm_iou > 0.85 && m.limbs > 0.98, "{line}: {m:?}");
    if name == "arm over, open shoulder" {
        // No ink closes the arm at the shoulder: the regions cannot.
        assert_eq!(a.parts, b.parts, "{line}");
        return;
    }
    assert_eq!(a.parts, 14, "{line}");
    assert!(a.limbs > b.limbs + 0.05 && a.limbs > 0.98, "{line}");
    assert!(a.arm_iou > 0.85, "{line}: {a:?}");
}

#[test]
fn an_arm_over_the_body_is_drawn_above_it_and_hangs_from_it() {
    let (_, figure) = figures().remove(0);
    let rig = rig(&figure.image(), &RigOptions::default()).expect("it splits");
    let index = |n: &str| {
        rig.parts
            .iter()
            .position(|p| p.name == n)
            .unwrap_or_else(|| panic!("{n}"))
    };
    let (torso, upper, fore, hand) = (
        index("torso"),
        index("upper-arm-right"),
        index("forearm-right"),
        index("hand-right"),
    );
    assert_eq!(rig.parts[upper].parent, Some(torso));
    assert_eq!(rig.parts[fore].parent, Some(upper));
    assert_eq!(rig.parts[hand].parent, Some(fore));
    assert_eq!(rig.parts[hand].kind, PartKind::Hand);
    assert!(upper > torso && fore > upper && hand > fore);
    // The shoulder lies high on the right side, the wrist at the glove.
    let s = rig.parts[upper].pivot;
    assert!(s[0] > 224.0 && s[1] < 200.0, "shoulder at {s:?}");
    let wrist = rig.parts[hand].pivot;
    assert!(
        (wrist[0] - 196.0).abs() <= 8.0 && (206.0..=240.0).contains(&wrist[1]),
        "wrist at {wrist:?}"
    );
    // The torso is completed under the arm.
    assert!(
        rig.parts[torso].completed > 2000,
        "{}",
        rig.parts[torso].completed
    );
}

/// Pixels with nothing drawn where the arm lay at rest.
fn bare(rig: &Rig, rest: &[bool], image: &Image) -> u64 {
    let mut count = 0;
    for y in 0..rig.height {
        for x in 0..rig.width {
            if rest[(y * rig.width + x) as usize] && image.pixel(x, y).expect("in")[3] < 128 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn an_arm_over_the_body_swings_away_without_a_hole() {
    let (_, figure) = figures().remove(0);
    let image = figure.image();
    let with = rig(&image, &RigOptions::default()).expect("it splits");
    let without = rig(
        &image,
        &RigOptions {
            caps: false,
            ..RigOptions::default()
        },
    )
    .expect("it splits");
    for r in [&with, &without] {
        assert!(r.parts.iter().any(|p| p.name == "hand-right"));
    }
    let rest: Vec<bool> = with
        .owner
        .iter()
        .map(|&o| {
            o != u8::MAX
                && with.parts[o as usize].name.ends_with("-right")
                && limb(&with.parts[o as usize].name) == "arm-right"
        })
        .collect();
    for bend in [60.0, -60.0] {
        let covered = bare(&with, &rest, &render(&posed(&with, bend)));
        let open = bare(&without, &rest, &render(&posed(&without, bend)));
        assert!(
            covered <= 4,
            "{covered} px bare at {bend}° with the torso completed"
        );
        assert!(open > 200, "only {open} px bare at {bend}° without");
        let joints = holes(&with, &render(&posed(&with, bend)));
        assert!(joints <= 4, "{joints} px open at the joints at {bend}°");
    }
}

#[test]
fn a_figure_with_both_arms_out_needs_no_segmentation() {
    let figure = Figure {
        shapes: body(true, true),
    };
    let mut model = Drawn {
        figure: &figure,
        calls: 0,
    };
    let rig =
        rig_with(&figure.image(), &RigOptions::default(), Some(&mut model)).expect("it splits");
    assert_eq!(rig.segmentation, Segmentation::NotNeeded);
    assert_eq!(model.calls, 0, "the model is not run");
    assert_eq!(rig.parts.len(), 14);
}

/// A segmentation that answers with the wrong number of masks.
struct Short;

impl Segment for Short {
    fn name(&self) -> String {
        "short".to_owned()
    }

    fn masks(
        &mut self,
        _: &nakkash_raster::Image,
        _: &[Prompt],
    ) -> nakkash_format::Result<Vec<Vec<bool>>> {
        Ok(Vec::new())
    }
}

#[test]
fn a_segmentation_that_answers_wrong_is_refused() {
    let (_, figure) = figures().remove(0);
    let error =
        rig_with(&figure.image(), &RigOptions::default(), Some(&mut Short)).expect_err("no masks");
    assert!(error.to_string().contains("gave 0 masks"), "{error}");
}

#[test]
fn an_arm_over_the_body_gives_the_same_scene_each_time() {
    let (_, figure) = figures().remove(0);
    let image = figure.image();
    let a = rig(&image, &RigOptions::default()).expect("it splits");
    let b = rig(&image, &RigOptions::default()).expect("it splits");
    assert_eq!(a.scene().to_string(), b.scene().to_string());
    assert_eq!(a.owner, b.owner);
}
